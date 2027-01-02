//! The reimplementation-tests battery: the harness detours that drive the whole comparison
//! run (hooked onto real vanilla boot/tick functions - see each detour's own doc comment for
//! why that particular hook point was chosen), plus the ordered `RegisteredTest` lists
//! (`early_tests`/`always_late_tests`/`live_zoo_tests`) that determine what runs and in what
//! order. The test bodies live in `tests/<class>.rs`.

#[cfg(target_os = "windows")]
use crate::detour_mod;

use super::harness::{RegisteredTest, record_timing, run_registered_tests, write_battery_marker, write_success_line};
use super::tests;

#[cfg(target_os = "windows")]
#[detour_mod]
pub(super) mod detour_zoo_main {
    use std::{
        backtrace::Backtrace,
        cell::Cell,
        ffi::CString,
        fs::OpenOptions,
        io::Write,
        sync::{
            atomic::{AtomicBool, Ordering},
            Once,
        },
    };

    thread_local! {
        static BACKTRACE: Cell<Option<Backtrace>> = const { Cell::new(None) };
    }

    #[cfg(target_os = "windows")]
    use openzt_detour::generated::bfapp::LOAD_LANG_DLLS;
    use openzt_detour::generated::standalone;
    use openzt_detour::generated::ztapp::UPDATE_SIM;
    use openzt_detour::generated::ztui_gameopts::LOAD_FILE as ZTUI_GAMEOPTS_LOAD_FILE;
    use tracing::{error, info};

    use super::tests;
    use super::{RegisteredTest, record_timing, run_registered_tests, write_battery_marker, write_success_line};

    /// Runs `BFTILE_GET_LOCAL_ELEVATION` first (the position this battery's formerly hand-inlined
    /// version occupied - the very first thing run after `detour_target` creates the log), then
    /// every other early-phase entry; folded into one ordinary `RegisteredTest` list (previously the first nine of
    /// these ran as hand-inlined proptest blocks sharing a single `proptest::TestRunner`, tracked
    /// by a separate `INLINE_TEST_COUNT` constant instead of this list's own length).
    fn early_tests() -> Vec<RegisteredTest> {
        vec![
            RegisteredTest { name: "HOOK_REGISTRY_ROUTES_VANILLA", run: tests::hook_registry::run_hook_registry_routes_vanilla_test },
            RegisteredTest { name: "ZTMARKETING_DETOURS_ENABLED", run: tests::ztmarketing::run_marketing_detours_enabled_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_DETOURS_ENABLED", run: tests::ztthoughtmgr::run_thoughtmgr_detours_enabled_test },
            RegisteredTest { name: "BFTILE_GET_LOCAL_ELEVATION", run: tests::ztresearch::run_bftile_get_local_elevation_test },
            RegisteredTest { name: "BFENTITY_GET_FOOTPRINT", run: tests::footprints::run_bfentity_get_footprint_tests },
            RegisteredTest { name: "ZTUNIT_GET_FOOTPRINT", run: tests::footprints::run_ztunit_get_footprint_tests },
            RegisteredTest { name: "ZTANIMAL_GET_FOOTPRINT", run: tests::footprints::run_ztanimal_get_footprint_tests },
            RegisteredTest { name: "ZTRESEARCHBRANCH_FUNDING", run: tests::ztresearch::run_research_branch_funding_test },
            RegisteredTest { name: "ZTRESEARCHBRANCH_PCT_DAYS_REMAINING", run: tests::ztresearch::run_research_branch_pct_days_remaining_test },
            RegisteredTest { name: "ZTMARKETING_INCREASE_FUNDING", run: tests::ztmarketing::run_marketing_increase_funding_test },
            RegisteredTest { name: "ZTMARKETING_DECREASE_FUNDING", run: tests::ztmarketing::run_marketing_decrease_funding_test },
            RegisteredTest { name: "ZTMARKETING_SET_FUNDING_LEVEL", run: tests::ztmarketing::run_marketing_set_funding_level_test },
            RegisteredTest { name: "ZTMARKETINGMGR_UPDATE", run: tests::ztmarketing::run_marketingmgr_update_test },
            RegisteredTest { name: "ZTMARKETINGMGR_SAVE", run: tests::ztmarketing::run_marketingmgr_save_test },
            RegisteredTest { name: "ZTMARKETINGMGR_LOAD", run: tests::ztmarketing::run_marketingmgr_load_test },
            RegisteredTest { name: "ZTMARKETINGMGR_CLEAR_CONFIGURATIONS", run: tests::ztmarketing::run_marketingmgr_clear_configurations_test },
            RegisteredTest { name: "ZTMARKETINGMGR_DTOR", run: tests::ztmarketing::run_marketingmgr_dtor_test },
            RegisteredTest { name: "ZTMARKETINGMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztmarketing::run_marketingmgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_ADD_THOUGHT", run: tests::ztthoughtmgr::run_thoughtmgr_add_thought_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_REMOVE_THOUGHTS_BY_THINKER", run: tests::ztthoughtmgr::run_thoughtmgr_remove_thoughts_by_thinker_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_REMOVE_THOUGHTS_BY_OBJECT", run: tests::ztthoughtmgr::run_thoughtmgr_remove_thoughts_by_object_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_REMOVE_THOUGHTS_BY_HABITAT", run: tests::ztthoughtmgr::run_thoughtmgr_remove_thoughts_by_habitat_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_GET_THOUGHTS_BY_THINKER", run: tests::ztthoughtmgr::run_thoughtmgr_get_thoughts_by_thinker_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_GET_THOUGHTS_BY_OBJECT", run: tests::ztthoughtmgr::run_thoughtmgr_get_thoughts_by_object_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_GET_THOUGHTS_BY_HABITAT", run: tests::ztthoughtmgr::run_thoughtmgr_get_thoughts_by_habitat_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_DESTRUCT_VANILLA_LAYOUT", run: tests::ztthoughtmgr::run_thoughtmgr_destruct_vanilla_layout_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_SAVE", run: tests::ztthoughtmgr::run_thoughtmgr_save_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_LOAD", run: tests::ztthoughtmgr::run_thoughtmgr_load_test },
            RegisteredTest { name: "ZTMEGATILEMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztmegatilemgr::run_megatilemgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTMEGATILEMGR_DESTRUCT_MATCHES_REAL", run: tests::ztmegatilemgr::run_megatilemgr_destruct_matches_real_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztthoughtmgr::run_thoughtmgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTAWARDMGR_ADD_AWARD_SAVE_LOAD", run: tests::ztawardmgr::run_awardmgr_add_award_save_load_test },
            RegisteredTest { name: "ZTAWARDMGR_START", run: tests::ztawardmgr::run_awardmgr_start_test },
            RegisteredTest { name: "ZTAWARDMGR_GET_AWARD", run: tests::ztawardmgr::run_awardmgr_get_award_test },
            // ZTShowScriptMgr save/load wire format - independent of any live zoo/manager state, so these
            // run from the early battery alongside the award tests above.
            RegisteredTest { name: "ZTSHOWSCRIPTMGR_SAVE_LOAD_ROUNDTRIP_LIVE", run: tests::ztshowscriptmgr::run_ztshowscriptmgr_save_load_roundtrip_live_test },
            RegisteredTest { name: "ZTSHOWSCRIPTMGR_LOAD_VERSION_GATES_LIVE", run: tests::ztshowscriptmgr::run_ztshowscriptmgr_load_version_gates_live_test },
            RegisteredTest { name: "ZTSHOWSCRIPTMGR_FRESH_SAVE_LIVE", run: tests::ztshowscriptmgr::run_ztshowscriptmgr_fresh_save_live_test },
            // The following seven ran as hand-inlined proptest blocks in `detour_target`, straight after
            // this list, until Stage 6 of the refactor plan folded them into ordinary `RegisteredTest`
            // entries at the same position - order preserved exactly.
            RegisteredTest { name: "ZTRESEARCHBRANCH_DETOURS_ENABLED", run: tests::ztresearch::run_ztresearchbranch_detours_enabled_test },
            RegisteredTest { name: "ZTRESEARCHBRANCH_PICK_RANDOM_PROGRAM", run: tests::ztresearch::run_ztresearchbranch_pick_random_program_test },
            RegisteredTest { name: "ZTRESEARCHMGR_DESTRUCT_VANILLA_LAYOUT", run: tests::ztresearch::run_ztresearchmgr_destruct_vanilla_layout_test },
            RegisteredTest { name: "ZTRESEARCHMGR_SAVE", run: tests::ztresearch::run_ztresearchmgr_save_test },
            RegisteredTest { name: "ZTRESEARCHMGR_LOAD", run: tests::ztresearch::run_ztresearchmgr_load_test },
            RegisteredTest { name: "ZTRESEARCHMGR_LOAD_CORRUPT_STREAM", run: tests::ztresearch::run_ztresearchmgr_load_corrupt_stream_test },
            RegisteredTest { name: "ZTRESEARCHMGR_UPDATE", run: tests::ztresearch::run_ztresearchmgr_update_test },
            RegisteredTest { name: "ZTRESEARCHMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztresearch::run_ztresearchmgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTRESEARCHMGR_FORCE_RESEARCH", run: tests::ztresearch::run_ztresearchmgr_force_research_test },
            RegisteredTest { name: "ZTRESEARCHMGR_LOOKUPS", run: tests::ztresearch::run_ztresearchmgr_lookups_test },
            RegisteredTest { name: "ZTRESEARCHMGR_SET_EFFECT_DISCOUNT", run: tests::ztresearch::run_ztresearchmgr_set_effect_discount_test },
        ]
    }

    /// Runs unconditionally in `run_on_completion_reset_test_and_exit`, before the live-zoo gate. The
    /// two `*_ORIGINAL_ROUTES_TO_TRAMPOLINE` entries only exist in debug builds - see `generated.rs`'s
    /// module doc comment on `.original()`'s per-profile routing. `ZTRESEARCHPROGRAM_ON_COMPLETION_RESET`
    /// is first - the position this battery's formerly hand-inlined version occupied (it ran before
    /// this whole list, straight after `run_on_completion_reset_test_and_exit` opened the log for
    /// appending).
    fn always_late_tests() -> Vec<RegisteredTest> {
        let mut tests = vec![
            // First, so the capture sees the types exactly as vanilla boot left them.
            RegisteredTest { name: "TYPE_SNAPSHOT_CAPTURE", run: tests::type_snapshot::run_type_snapshot_capture_test },
            RegisteredTest { name: "TYPE_SNAPSHOT_DECODER", run: tests::type_snapshot::run_type_snapshot_decoder_test },
            RegisteredTest { name: "TYPE_SNAPSHOT_DIFF", run: tests::type_snapshot::run_type_snapshot_diff_test },
            RegisteredTest { name: "SCRIPTING_LUAU_LIVE", run: tests::scripting::run_scripting_luau_live_test },
            RegisteredTest { name: "SCRIPTING_MOD_LIVE", run: tests::scripting::run_scripting_mod_live_test },
            RegisteredTest { name: "SCRIPTING_CONSOLE_LIVE", run: tests::scripting::run_scripting_console_live_test },
            RegisteredTest { name: "SCRIPTING_CONSOLE_HOOK_LIVE", run: tests::scripting::run_scripting_console_hook_live_test },
            RegisteredTest { name: "STRING_IDS_FREE_COUNT_LIVE", run: tests::string_ids::run_free_string_ids_test },
            RegisteredTest { name: "STRING_REGISTRY_DETOURS_ENABLED", run: tests::string_ids::run_string_registry_detours_enabled_test },
            RegisteredTest { name: "STRING_IDS_ALLOCATED_LIVE", run: tests::string_ids::run_allocated_string_ids_test },
            RegisteredTest { name: "LOAD_STRING_BOUNDED_LIVE", run: tests::load_string::run_load_string_bounded_test },
            RegisteredTest { name: "LOAD_STRING_MATCHES_VANILLA_LIVE", run: tests::load_string::run_load_string_matches_vanilla_test },
            RegisteredTest { name: "SAVE_TRAILER_DETOURS_ENABLED", run: tests::string_ids::run_save_trailer_detours_enabled_test },
            RegisteredTest { name: "MISSING_CONTENT_DETOURS_ENABLED", run: tests::missing_content::run_missing_content_detours_enabled_test },
            RegisteredTest { name: "ATOMIC_SAVE_DETOURS_ENABLED", run: tests::atomic_save::run_atomic_save_detours_enabled_test },
            RegisteredTest { name: "TYPE_PROVENANCE_LIVE", run: tests::type_members::run_type_provenance_live_test },
            RegisteredTest { name: "ZTHABITAT_NEIGHBOR_SET_INSERT_CLEAR_MATCHES_REAL", run: tests::zthabitatmgr::run_neighbor_set_insert_clear_matches_real_test },
            RegisteredTest { name: "ZTHABITAT_NEIGHBOR_SET_ERASE_MATCHES_REAL", run: tests::zthabitatmgr::run_neighbor_set_erase_matches_real_test },
            RegisteredTest { name: "ZTHABITAT_SHOW_UNIT_CLUSTER_MATCHES_REAL", run: tests::zthabitatmgr::run_show_unit_cluster_matches_real_test },
            RegisteredTest { name: "ZTHABITAT_SHOW_PORTAL_ERASE_MATCHES_REAL", run: tests::zthabitatmgr::run_show_portal_erase_matches_real_test },
            RegisteredTest { name: "ZTRESEARCHPROGRAM_ON_COMPLETION_RESET", run: tests::ztresearch::run_ztresearchprogram_on_completion_reset_test },
            RegisteredTest { name: "ZTRESEARCHBRANCH_FUNDING_TEXT", run: tests::ztresearch::run_funding_text_test },
            RegisteredTest { name: "ZTRESEARCHBRANCH_UPDATE", run: tests::ztresearch::run_branch_update_test },
            RegisteredTest { name: "ZTRESEARCHBRANCH_UPDATE_REIMPL_BOUNDARY_REPRO", run: tests::ztresearch::run_branch_update_reimpl_boundary_test },
            RegisteredTest { name: "ZTRESEARCHMGR_UPDATE_BRANCHES", run: tests::ztresearch::run_research_mgr_update_branches_test },
            RegisteredTest { name: "ZTMARKETING_UPDATE", run: tests::ztmarketing::run_marketing_update_test },
            RegisteredTest { name: "ZTMARKETING_UPDATE_BOUNDARY_REPRO", run: tests::ztmarketing::run_marketing_update_boundary_test },
            RegisteredTest { name: "ZTMARKETING_UPDATE_REIMPL_BOUNDARY_REPRO", run: tests::ztmarketing::run_marketing_update_reimpl_boundary_test },
            RegisteredTest { name: "ZTMARKETING_GET_FUNDING_TEXT", run: tests::ztmarketing::run_marketing_funding_text_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_LOAD_MODERN", run: tests::ztthoughtmgr::run_thoughtmgr_load_modern_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_ADD_THOUGHT_ANIMAL_OVERRIDE", run: tests::ztthoughtmgr::run_thoughtmgr_add_thought_animal_override_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_POPULATE_THOUGHTS", run: tests::ztthoughtmgr::run_thoughtmgr_populate_thoughts_test },
            RegisteredTest { name: "ZTTHOUGHT_GET_STRING", run: tests::ztthoughtmgr::run_thought_get_string_test },
            RegisteredTest { name: "ZTGAMEMGR_STANDALONE_ROUNDTRIP", run: tests::ztgamemgr::run_gamemgr_standalone_roundtrip_test },
            RegisteredTest { name: "MENUMUSICHANDLER_DETOURS_ENABLED", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_detours_enabled_test },
        ];
        // `*_ORIGINAL_ROUTES_TO_TRAMPOLINE` entries only exist in debug builds - see `generated.rs`'s
        // module doc comment on `.original()`'s per-profile routing.
        #[cfg(debug_assertions)]
        tests.extend([RegisteredTest { name: "MENUMUSICHANDLER_ORIGINAL_ROUTES_TO_TRAMPOLINE", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_original_routes_to_trampoline_test }]);
        tests.push(RegisteredTest { name: "AMBIENTS_DETOURS_ENABLED", run: tests::ambients::run_ambients_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTSOUNDSCAPE_DETOURS_ENABLED", run: tests::ztsoundscape::run_ztsoundscape_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTUNIT_DETOURS_ENABLED", run: tests::ztunit::run_ztunit_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTSTAFF_DETOURS_ENABLED", run: tests::ztstaff::run_ztstaff_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTBUILDING_DETOURS_ENABLED", run: tests::ztbuilding::run_ztbuilding_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTKEEPER_DETOURS_ENABLED", run: tests::ztkeeper::run_ztkeeper_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTMAINT_DETOURS_ENABLED", run: tests::ztmaint::run_ztmaint_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGAMEOPTS_CLICK_GO_DETOURS_ENABLED", run: tests::ztgameopts::run_ztgameopts_click_go_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTHELICOPTER_DETOURS_ENABLED", run: tests::zthelicopter::run_zthelicopter_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALHELI_DETOURS_ENABLED", run: tests::ztgoalheli::run_ztgoalheli_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALBUILDING_DETOURS_ENABLED", run: tests::ztgoalbuilding::run_ztgoalbuilding_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALBUILDINGTRAVEL_DETOURS_ENABLED", run: tests::ztgoalbuildingtravel::run_ztgoalbuildingtravel_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALLADDER_DETOURS_ENABLED", run: tests::ztgoalladder::run_ztgoalladder_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALTANK_DETOURS_ENABLED", run: tests::ztgoaltank::run_ztgoaltank_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALSCENERY_DETOURS_ENABLED", run: tests::ztgoalscenery::run_ztgoalscenery_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALWATER_DETOURS_ENABLED", run: tests::ztgoalwater::run_ztgoalwater_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALEAT_DETOURS_ENABLED", run: tests::ztgoaleat::run_ztgoaleat_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALCHASE_DETOURS_ENABLED", run: tests::ztgoalchase::run_ztgoalchase_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALPREATTACK_DETOURS_ENABLED", run: tests::ztgoalpreattack::run_ztgoalpreattack_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALSICK_DETOURS_ENABLED", run: tests::ztgoalsick::run_ztgoalsick_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALGAWK_DETOURS_ENABLED", run: tests::ztgoalgawk::run_ztgoalgawk_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALGUEST_DETOURS_ENABLED", run: tests::ztgoalguest::run_ztgoalguest_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALGUIDE_DETOURS_ENABLED", run: tests::ztgoalguide::run_ztgoalguide_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALSHOW_DETOURS_ENABLED", run: tests::ztgoalshow::run_ztgoalshow_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALOTHERFOOD_DETOURS_ENABLED", run: tests::ztgoalotherfood::run_ztgoalotherfood_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALSITE_DETOURS_ENABLED", run: tests::ztgoalsite::run_ztgoalsite_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALLITTER_DETOURS_ENABLED", run: tests::ztgoallitter::run_ztgoallitter_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALHABITAT_DETOURS_ENABLED", run: tests::ztgoalhabitat::run_ztgoalhabitat_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALKEEPERFOOD_DETOURS_ENABLED", run: tests::ztgoalkeeperfood::run_ztgoalkeeperfood_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALKEEPERCARE_DETOURS_ENABLED", run: tests::ztgoalkeepercare::run_ztgoalkeepercare_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALRESCUE_DETOURS_ENABLED", run: tests::ztgoalrescue::run_ztgoalrescue_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALMAINT_DETOURS_ENABLED", run: tests::ztgoalmaint::run_ztgoalmaint_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALFENCE_DETOURS_ENABLED", run: tests::ztgoalfence::run_ztgoalfence_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGOALTANKUPKEEP_DETOURS_ENABLED", run: tests::ztgoaltankupkeep::run_ztgoaltankupkeep_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTANIMAL_DETOURS_ENABLED", run: tests::ztanimal::run_ztanimal_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGUIDE_DETOURS_ENABLED", run: tests::ztguide::run_ztguide_detours_enabled_test });
        tests.push(RegisteredTest { name: "ZTGUEST_DETOURS_ENABLED", run: tests::ztguest_leaf::run_ztguest_detours_enabled_test });
        tests.extend([
            RegisteredTest { name: "ZTAIMGR_DETOURS_ENABLED", run: tests::ztaimgr::run_ztaimgr_detours_enabled_test },
            RegisteredTest { name: "ZTAIMGR_GET_RANDOM_XY", run: tests::ztaimgr::run_ztaimgr_get_random_xy_test },
            RegisteredTest { name: "ZTAIMGR_MOVE_FUNCTIONS", run: tests::ztaimgr::run_ztaimgr_move_functions_test },
            RegisteredTest { name: "BFAIMGR_BASE_VIRTUALS_LIVE", run: tests::ztaimgr::run_bfaimgr_base_virtuals_test },
            RegisteredTest { name: "ZTAIMGR_CONVERT_CONSTANT_PARAM", run: tests::ztaimgr::run_ztaimgr_convert_constant_param_test },
            RegisteredTest { name: "ZTAIMGR_BUILDING_AND_TRICK_HANDLERS", run: tests::ztaimgr::run_ztaimgr_building_and_trick_handlers_test },
            RegisteredTest { name: "ZTAIMGR_BUILDING_WRAPPERS", run: tests::ztaimgr::run_ztaimgr_building_wrappers_test },
            RegisteredTest { name: "ZTAIMGR_F_WRAPPER_RETURNS", run: tests::ztaimgr::run_ztaimgr_f_wrapper_returns_test },
            RegisteredTest { name: "ZTAIMGR_EXECUTE_CALL", run: tests::ztaimgr::run_ztaimgr_execute_call_test },
            RegisteredTest { name: "ZTAIMGR_BASE_EXECUTE_CALL", run: tests::ztaimgr::run_ztaimgr_base_execute_call_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_UPDATE", run: tests::ztaimgr::run_ztaimgr_bfaimgr_update_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_SAVE", run: tests::ztaimgr::run_ztaimgr_bfaimgr_save_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_LOAD_DATA", run: tests::ztaimgr::run_ztaimgr_bfaimgr_load_data_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_REMOVE_ENTITIES", run: tests::ztaimgr::run_ztaimgr_bfaimgr_remove_entities_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_LOAD", run: tests::ztaimgr::run_ztaimgr_bfaimgr_load_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_SEND_EVENT", run: tests::ztaimgr::run_ztaimgr_bfaimgr_send_event_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_GET_EVENTS", run: tests::ztaimgr::run_ztaimgr_bfaimgr_get_events_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_GET_PATH_TILES", run: tests::ztaimgr::run_ztaimgr_bfaimgr_get_path_tiles_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_CALL_DONE", run: tests::ztaimgr::run_ztaimgr_bfaimgr_call_done_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET_TANK", run: tests::ztaimgr::run_ztaimgr_f_play_set_tank_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET_TERRAIN_F", run: tests::ztaimgr::run_ztaimgr_f_play_set_terrain_f_test },
            RegisteredTest { name: "ZTAIMGR_F_DUST_BALL", run: tests::ztaimgr::run_ztaimgr_f_dust_ball_test },
            RegisteredTest { name: "ZTAIMGR_F_TARGET_BUILDING", run: tests::ztaimgr::run_ztaimgr_f_target_building_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE_SPEED_F", run: tests::ztaimgr::run_ztaimgr_f_move_speed_f_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE_F", run: tests::ztaimgr::run_ztaimgr_f_move_f_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE", run: tests::ztaimgr::run_ztaimgr_f_move_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE_REAL_VS_PORT", run: tests::ztaimgr::run_ztaimgr_f_move_real_vs_port_test },
            RegisteredTest { name: "ZTAIMGR_PLAY_FAMILY_REAL_VS_PORT", run: tests::ztaimgr::run_ztaimgr_play_family_real_vs_port_test },
            RegisteredTest { name: "ZTAIMGR_WRAPPERS_REAL_VS_PORT", run: tests::ztaimgr::run_ztaimgr_wrappers_real_vs_port_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET_PROB_REAL_VS_PORT", run: tests::ztaimgr::run_ztaimgr_f_play_set_prob_real_vs_port_test },
            RegisteredTest { name: "ZTAIMGR_F_RANDOM_WALK_REAL_VS_PORT", run: tests::ztaimgr::run_ztaimgr_f_random_walk_real_vs_port_test },
            RegisteredTest { name: "ZTAIMGR_DISPATCH_ROUTING", run: tests::ztaimgr::run_ztaimgr_dispatch_routing_test },
            RegisteredTest { name: "ZTAIMGR_ANIM_REFCOUNT_BALANCE", run: tests::ztaimgr::run_ztaimgr_anim_refcount_balance_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SPECIAL", run: tests::ztaimgr::run_ztaimgr_f_play_special_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SPECIAL_F", run: tests::ztaimgr::run_ztaimgr_f_play_special_f_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SOUND", run: tests::ztaimgr::run_ztaimgr_f_play_sound_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET_PROB", run: tests::ztaimgr::run_ztaimgr_f_play_set_prob_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET", run: tests::ztaimgr::run_ztaimgr_f_play_set_test },
            RegisteredTest { name: "ZTAIMGR_F_FLY", run: tests::ztaimgr::run_ztaimgr_f_fly_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_WITH_SOUND", run: tests::ztaimgr::run_ztaimgr_f_play_with_sound_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_TIME", run: tests::ztaimgr::run_ztaimgr_f_play_time_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE_REVERSE_F", run: tests::ztaimgr::run_ztaimgr_f_move_reverse_f_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_F", run: tests::ztaimgr::run_ztaimgr_f_play_f_test },
            RegisteredTest { name: "ZTAIMGR_F_FLY_F", run: tests::ztaimgr::run_ztaimgr_f_fly_f_test },
            RegisteredTest { name: "ZTAIMGR_F_RANDOM_WALK", run: tests::ztaimgr::run_ztaimgr_f_random_walk_test },
            RegisteredTest { name: "ZTAIMGR_BASE_WRAPPER_GUARDS", run: tests::ztaimgr::run_ztaimgr_base_wrapper_guards_test },
            RegisteredTest { name: "ZTAIMGR_BASE_WRAPPER_FORWARDING", run: tests::ztaimgr::run_ztaimgr_base_wrapper_forwarding_test },
        ]);
        tests.push(RegisteredTest { name: "ZTSOUNDSCAPE_RUST_ALLOCATION_LIFECYCLE", run: tests::ztsoundscape::run_ztsoundscape_rust_allocation_lifecycle_test });
        #[cfg(debug_assertions)]
        tests.extend([RegisteredTest { name: "ZTSOUNDSCAPE_ORIGINAL_ROUTES_TO_TRAMPOLINE", run: tests::ztsoundscape::run_ztsoundscape_original_routes_to_trampoline_test }]);
        tests.extend([
            RegisteredTest { name: "MENUMUSICHANDLER_STANDALONE_ROUNDTRIP", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_standalone_roundtrip_test },
            RegisteredTest { name: "AMBIENTS_STANDALONE_ROUNDTRIP", run: tests::ambients::run_ambients_standalone_roundtrip_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_STANDALONE_ROUNDTRIP", run: tests::ztsoundscape::run_ztsoundscape_standalone_roundtrip_test },
            RegisteredTest { name: "ZTSHOWMGR_STANDALONE_ROUNDTRIP", run: tests::ztshowmgr::run_ztshowmgr_standalone_roundtrip_test },
            RegisteredTest { name: "ZTSHOWMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztshowmgr::run_ztshowmgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTSHOWMGR_INIT_SHOW_PARAMS", run: tests::ztshowmgr::run_ztshowmgr_init_show_params_test },
            RegisteredTest { name: "ZTSHOWMGR_REGISTER_UNREGISTER_SHOW", run: tests::ztshowmgr::run_ztshowmgr_register_unregister_show_test },
            RegisteredTest { name: "ZTSHOWMGR_GET_SHOW_INFO_GET_SCRIPT_ID", run: tests::ztshowmgr::run_ztshowmgr_get_show_info_get_script_id_test },
            RegisteredTest { name: "ZTSHOWMGR_ENTER_NEW_MONTH", run: tests::ztshowmgr::run_ztshowmgr_enter_new_month_test },
            RegisteredTest { name: "ZTSHOWMGR_UPDATE", run: tests::ztshowmgr::run_ztshowmgr_update_test },
            RegisteredTest { name: "ZTSHOWMGR_SAVE_LOAD", run: tests::ztshowmgr::run_ztshowmgr_save_load_test },
            RegisteredTest { name: "ZTSHOWMGR_IS_DOING_SHOW", run: tests::ztshowmgr::run_ztshowmgr_is_doing_show_test },
            RegisteredTest { name: "ZTSHOWMGR_IS_SHOW_SCRIPT_DONE", run: tests::ztshowmgr::run_ztshowmgr_is_show_script_done_test },
            RegisteredTest { name: "ZTSHOWMGR_REGISTER_UNREGISTER_GET_SCRIPT", run: tests::ztshowmgr::run_ztshowmgr_register_unregister_get_script_test },
            RegisteredTest { name: "ZTSHOW_GET_SHOW_SCRIPT_STATE", run: tests::ztshow::run_ztshow_get_show_script_state_test },
            RegisteredTest { name: "ZTSHOW_LIFECYCLE_DETOURS_ENABLED", run: tests::ztshow_lifecycle::run_ztshow_lifecycle_detours_enabled_test },
            RegisteredTest { name: "ZTSHOW_CONSTRUCTORS_FIXTURE", run: tests::ztshow_lifecycle::run_ztshow_constructors_fixture_test },
            RegisteredTest { name: "ZTSHOW_DESTRUCTORS_FIXTURE", run: tests::ztshow_lifecycle::run_ztshow_destructors_fixture_test },
            RegisteredTest { name: "ZTSHOW_SCRIPT_CONSTRUCTOR_FIXTURE", run: tests::ztshow_lifecycle::run_ztshow_script_constructor_fixture_test },
            RegisteredTest { name: "ZTSHOW_STATE_MAP_FIXTURE", run: tests::ztshow_lifecycle::run_ztshow_state_map_fixture_test },
            RegisteredTest { name: "ZTSHOW_INIT_CLEAR_REAL_VS_PORT", run: tests::ztshow_lifecycle::run_ztshow_init_clear_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_DELETE_ASSIGN_REAL_VS_PORT", run: tests::ztshow_lifecycle::run_ztshow_delete_assign_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_SAVE_LOAD_REAL_VS_PORT", run: tests::ztshow_lifecycle::run_ztshow_save_load_real_vs_port_test },
            RegisteredTest { name: "ZTSHOWSTATE_DETOURS_ENABLED", run: tests::ztshowstate::run_ztshowstate_detours_enabled_test },
            RegisteredTest { name: "ZTSHOWSTATE_INIT", run: tests::ztshowstate::run_ztshowstate_init_test },
            RegisteredTest { name: "ZTSHOWSTATE_SAVE_LOAD_ROUNDTRIP", run: tests::ztshowstate::run_ztshowstate_save_load_roundtrip_test },
            RegisteredTest { name: "ZTSHOWSCRIPTSTATE_DETOURS_ENABLED", run: tests::ztshowscriptstate::run_ztshowscriptstate_detours_enabled_test },
            RegisteredTest { name: "ZTSHOWSCRIPTSTATE_INIT", run: tests::ztshowscriptstate::run_ztshowscriptstate_init_test },
            RegisteredTest { name: "ZTSHOWSCRIPTSTATE_SAVE_LOAD_ROUNDTRIP", run: tests::ztshowscriptstate::run_ztshowscriptstate_save_load_roundtrip_test },
            RegisteredTest { name: "ZTSHOWSCRIPTSTATE_SET_NEXT_ITEM", run: tests::ztshowscriptstate::run_ztshowscriptstate_set_next_item_test },
            RegisteredTest { name: "ZTSHOWSCRIPTSTATE_CREATE_OR_FIND", run: tests::ztshowscriptstate::run_ztshowscriptstate_create_or_find_test },
            RegisteredTest { name: "BFEVENT_DETOURS_ENABLED", run: tests::bfevent::run_bfevent_detours_enabled_test },
            RegisteredTest { name: "BFEVENT_CONSTRUCT_INIT", run: tests::bfevent::run_bfevent_construct_init_test },
            RegisteredTest { name: "BFEVENT_SAVE_LOAD", run: tests::bfevent::run_bfevent_save_load_test },
            RegisteredTest { name: "BFEVENTMGR_DETOURS_ENABLED", run: tests::bfeventmgr::run_bfeventmgr_detours_enabled_test },
            RegisteredTest { name: "BFEVENTMGR_CONSTRUCT_INIT", run: tests::bfeventmgr::run_bfeventmgr_construct_init_test },
            RegisteredTest { name: "BFEVENTMGR_POST_UPDATE_GET_EVENTS", run: tests::bfeventmgr::run_bfeventmgr_event_flow_test },
            RegisteredTest { name: "BFEVENTMGR_SAVE_LOAD", run: tests::bfeventmgr::run_bfeventmgr_save_load_test },
            RegisteredTest { name: "BFSCRIPTMGR_DETOURS_ENABLED", run: tests::bfscriptmgr::run_bfscriptmgr_detours_enabled_test },
            RegisteredTest { name: "BFSCRIPTMGR_PARSE_FUNCTION", run: tests::bfscriptmgr::run_bfscriptmgr_parse_function_test },
            RegisteredTest { name: "BFSCRIPTMGR_PARSE_FUNCTION_REAL_DATA", run: tests::bfscriptmgr::run_bfscriptmgr_parse_function_real_data_test },
            RegisteredTest { name: "BFSCRIPTMGR_PARSE_FUNCTION_LONG_ARG", run: tests::bfscriptmgr::run_bfscriptmgr_parse_function_long_arg_test },
            RegisteredTest { name: "BFSCRIPTMGR_RUST_OWNED_CALL", run: tests::bfscriptmgr::run_bfscriptmgr_rust_owned_call_test },
            RegisteredTest { name: "BFBEHAVIORSET_DETOURS_ENABLED", run: tests::bfbehaviorset::run_bfbehaviorset_detours_enabled_test },
            RegisteredTest { name: "BFBEHAVIORSET_SET_NAME", run: tests::bfbehaviorset::run_bfbehaviorset_set_name_test },
            RegisteredTest { name: "BFBEHAVIORSET_REMOVE_HEAD", run: tests::bfbehaviorset::run_bfbehaviorset_remove_head_test },
            RegisteredTest { name: "BFBEHAVIORSET_CLEAR", run: tests::bfbehaviorset::run_bfbehaviorset_clear_test },
            RegisteredTest { name: "BFBEHAVIORSET_KILL_CHILD", run: tests::bfbehaviorset::run_bfbehaviorset_kill_child_test },
            RegisteredTest { name: "BFBEHAVIORSET_DESTRUCTOR", run: tests::bfbehaviorset::run_bfbehaviorset_destructor_test },
            RegisteredTest { name: "BFBEHAVIORSET_RUST_OWNED", run: tests::bfbehaviorset::run_bfbehaviorset_rust_owned_test },
            RegisteredTest { name: "BFBEHAVIORSET_LOAD_FILE", run: tests::bfbehaviorset::run_bfbehaviorset_load_file_test },
            RegisteredTest { name: "BFBEHAVIORSET_CONSTRUCTOR", run: tests::bfbehaviorset::run_bfbehaviorset_constructor_test },
            RegisteredTest { name: "BFBEHAVIORSET_SAVE", run: tests::bfbehaviorset::run_bfbehaviorset_save_test },
            RegisteredTest { name: "BFFUNCTIONCALL_SAVE_LOAD", run: tests::bfbehaviorset::run_bffunctioncall_save_load_test },
            RegisteredTest { name: "BFENTITY_DETOURS_ENABLED", run: tests::bfentity::run_bfentity_detours_enabled_test },
            RegisteredTest { name: "BFENTITY_CONSTRUCTOR", run: tests::bfentity::run_bfentity_constructor_test },
            RegisteredTest { name: "BFENTITY_DESTRUCTOR", run: tests::bfentity::run_bfentity_destructor_test },
            RegisteredTest { name: "BFENTITY_SET_BS", run: tests::bfentity::run_bfentity_set_bs_test },
            RegisteredTest { name: "BFENTITY_SET_BS_NEW", run: tests::bfentity::run_bfentity_set_bs_new_test },
            RegisteredTest { name: "BFENTITY_CLEAR_BS",run: tests::bfentity::run_bfentity_clear_bs_test },
            RegisteredTest { name: "BFENTITY_CLEAR_QUEUE", run: tests::bfentity::run_bfentity_clear_queue_test },
            RegisteredTest { name: "BFENTITY_SET_PENDING_BS", run: tests::bfentity::run_bfentity_set_pending_bs_test },
            RegisteredTest { name: "BFENTITY_SET_QUEUED_CALL_NEW", run: tests::bfentity::run_bfentity_set_queued_call_new_test },
            RegisteredTest { name: "BFENTITY_SET_NAME", run: tests::bfentity::run_bfentity_set_name_test },
            RegisteredTest { name: "BFENTITY_LEAVES", run: tests::bfentity_leaves::run_bfentity_leaves_test },
            RegisteredTest { name: "BFENTITYTYPE_DETOURS_ENABLED", run: tests::bfentitytype_leaves::run_bfentitytype_detours_enabled_test },
            RegisteredTest { name: "BFENTITYTYPE_LEAVES", run: tests::bfentitytype_leaves::run_bfentitytype_leaves_test },
            RegisteredTest { name: "BFENTITYTYPE_SET_CHARACTERISTIC", run: tests::bfentitytype_leaves::run_bfentitytype_set_characteristic_test },
            RegisteredTest { name: "BFENTITYTYPE_ORCHESTRATION_LOAD_DATA", run: tests::bfentitytype_orchestration::run_bfentitytype_orchestration_load_data_test },
            RegisteredTest { name: "BFENTITYTYPE_ORCHESTRATION_UNLOAD_DATA", run: tests::bfentitytype_orchestration::run_bfentitytype_orchestration_unload_data_test },
            RegisteredTest { name: "BFENTITYTYPE_ORCHESTRATION_CREATE", run: tests::bfentitytype_orchestration::run_bfentitytype_orchestration_create_test },
            RegisteredTest { name: "BFENTITYTYPE_ORCHESTRATION_CREATE_ENTITY", run: tests::bfentitytype_orchestration::run_bfentitytype_orchestration_create_entity_test },
            RegisteredTest { name: "BFENTITYTYPE_NO_CONFIG", run: tests::bfentitytype_config::run_bfentitytype_no_config_test },
            RegisteredTest { name: "BFENTITYTYPE_CONFIG_GETTERS_SYNTHETIC", run: tests::bfentitytype_config::run_bfentitytype_config_getters_synthetic_test },
            RegisteredTest { name: "BFENTITYTYPE_PALETTE_PUSH_GROWTH", run: tests::bfentitytype_config::run_bfentitytype_palette_push_growth_test },
            RegisteredTest { name: "BFENTITYTYPE_UNIT_COUNT", run: tests::bfentitytype_lookup::run_bfentitytype_unit_count_test },
            RegisteredTest { name: "BFENTITYTYPE_CONSTRUCTOR", run: tests::bfentitytype_lifecycle::run_bfentitytype_constructor_test },
            RegisteredTest { name: "BFENTITYTYPE_DESTRUCTOR", run: tests::bfentitytype_lifecycle::run_bfentitytype_destructor_test },
            RegisteredTest { name: "BFENTITYTYPE_DELETING_DESTRUCTOR", run: tests::bfentitytype_lifecycle::run_bfentitytype_deleting_destructor_test },
            RegisteredTest { name: "BFENTITYTYPE_DERIVED_CHAIN", run: tests::bfentitytype_lifecycle::run_bfentitytype_derived_chain_test },
            RegisteredTest { name: "BFENTITYTYPE_SET_TYPE", run: tests::bfentitytype_lifecycle::run_bfentitytype_set_type_test },
            RegisteredTest { name: "BFENTITYTYPE_UNLOAD_TABLES", run: tests::bfentitytype_unload::run_bfentitytype_unload_tables_test },
            RegisteredTest { name: "BFENTITYTYPE_CLASS_SLOTS", run: tests::bfentitytype_unload::run_bfentitytype_class_slots_test },
            RegisteredTest { name: "BFENTITY_GEOMETRY_FAKE", run: tests::bfentity_geometry::run_bfentity_geometry_fake_test },
            RegisteredTest { name: "BFENTITY_DIR_TO_SET_FAKE", run: tests::bfentity_orientation::run_bfentity_dir_to_set_fake_test },
            RegisteredTest { name: "GXMIXER_GET_CURRENT_FRAME_FAKE", run: tests::bfentity_orientation::run_gxmixer_get_current_frame_fake_test },
            RegisteredTest { name: "BFENTITY_SAVE", run: tests::bfentity_io::run_bfentity_save_test },
            RegisteredTest { name: "BFENTITY_INIT_FAKE", run: tests::bfentity_lifecycle::run_bfentity_init_fake_test },
            RegisteredTest { name: "BFENTITY_MORPH_FAKE", run: tests::bfentity_lifecycle::run_bfentity_morph_fake_test },
            RegisteredTest { name: "BFENTITY_COLORS_FAKE", run: tests::bfentity_lifecycle::run_bfentity_colors_fake_test },
            RegisteredTest { name: "BFENTITY_CLEAR_BS_AND_QUEUE", run: tests::bfentity_lifecycle::run_bfentity_clear_bs_and_queue_test },
            RegisteredTest { name: "BFENTITY_UPDATE_FAKE", run: tests::bfentity_tick::run_bfentity_update_fake_test },
            RegisteredTest { name: "BFENTITY_EVENTS_FAKE", run: tests::bfentity_tick::run_bfentity_events_fake_test },
            RegisteredTest { name: "ZTSCENERY_DETOURS_ENABLED", run: tests::ztscenery::run_ztscenery_detours_enabled_test },
            RegisteredTest { name: "ZTSCENERY_FAKE", run: tests::ztscenery::run_ztscenery_fake_test },
            RegisteredTest { name: "ZTFENCE_DETOURS_ENABLED", run: tests::ztfence::run_ztfence_detours_enabled_test },
            RegisteredTest { name: "ZTFENCE_FAKE", run: tests::ztfence::run_ztfence_fake_test },
            RegisteredTest { name: "ZTTANKWALL_DETOURS_ENABLED", run: tests::zttankwall::run_zttankwall_detours_enabled_test },
            RegisteredTest { name: "BFOVERLAY_DETOURS_ENABLED", run: tests::bfoverlay::run_bfoverlay_detours_enabled_test },
            RegisteredTest { name: "BFOVERLAY_FAKE", run: tests::bfoverlay::run_bfoverlay_fake_test },
            RegisteredTest { name: "ZTAMBIENT_DETOURS_ENABLED", run: tests::ztambient::run_ztambient_detours_enabled_test },
            RegisteredTest { name: "ZTAMBIENT_FAKE", run: tests::ztambient::run_ztambient_fake_test },
            RegisteredTest { name: "ZTFOOD_DETOURS_ENABLED", run: tests::ztfood::run_ztfood_detours_enabled_test },
            RegisteredTest { name: "ZTRUBBLE_DETOURS_ENABLED", run: tests::ztrubble::run_ztrubble_detours_enabled_test },
            RegisteredTest { name: "ZTPATH_DETOURS_ENABLED", run: tests::ztpath::run_ztpath_detours_enabled_test },
            RegisteredTest { name: "ZTTANKFILTER_DETOURS_ENABLED", run: tests::zttankfilter::run_zttankfilter_detours_enabled_test },
            RegisteredTest { name: "BFMAP_DETOURS_ENABLED", run: tests::bfmap::run_bfmap_detours_enabled_test },
            RegisteredTest { name: "MAP_WRITERS_DETOURS_ENABLED", run: tests::map_writers::run_map_writers_detours_enabled_test },
            RegisteredTest { name: "BFMAP_GEOMETRY_FIXTURE", run: tests::bfmap_geometry::run_bfmap_geometry_fixture_test },
            RegisteredTest { name: "LEAF_QUERIES_DETOURS_ENABLED", run: tests::leaf_queries::run_leaf_queries_detours_enabled_test },
            RegisteredTest { name: "LEAF_QUERIES_FIXTURE", run: tests::leaf_queries::run_leaf_queries_fixture_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_DETOURS_ENABLED", run: tests::ztadvterrainmgr::run_ztadvterrainmgr_detours_enabled_test },
            RegisteredTest { name: "UI_LEAVES_DETOURS_ENABLED", run: tests::ui_leaves::run_ui_leaves_detours_enabled_test },
            RegisteredTest { name: "UI_LEAVES_FIXTURE", run: tests::ui_leaves::run_ui_leaves_fixture_test },
            RegisteredTest { name: "APP_CONFIG_DETOURS_ENABLED", run: tests::app_config::run_app_config_detours_enabled_test },
            RegisteredTest { name: "APP_CONFIG_FIXTURE", run: tests::app_config::run_app_config_fixture_test },
            RegisteredTest { name: "STD_CONTAINERS_DETOURS_ENABLED", run: tests::std_containers::run_std_containers_detours_enabled_test },
            RegisteredTest { name: "STD_CONTAINERS_FIXTURE", run: tests::std_containers::run_std_containers_fixture_test },
            RegisteredTest { name: "STD_CONTAINERS_UPGRADE_LIST_LIVE", run: tests::std_containers::run_std_containers_upgrade_list_live_test },
            RegisteredTest { name: "STD_CONTAINERS_PATH_STEP_CLEAR_LIVE", run: tests::std_containers::run_std_containers_path_step_clear_live_test },
            RegisteredTest { name: "STD_CONTAINERS_COPY_BYTES_LIVE", run: tests::std_containers::run_std_containers_copy_bytes_live_test },
            RegisteredTest { name: "STD_VECTORS_DETOURS_ENABLED", run: tests::std_vectors::run_std_vectors_detours_enabled_test },
            RegisteredTest { name: "STD_VECTORS_FIXTURE", run: tests::std_vectors::run_std_vectors_fixture_test },
            RegisteredTest { name: "STD_STRINGS_FIXTURE", run: tests::std_strings::run_std_strings_fixture_test },
            RegisteredTest { name: "STD_STRINGS_CONSTRUCT_CSTR_LIVE", run: tests::std_strings::run_std_strings_construct_cstr_live_test },
            RegisteredTest { name: "STD_STRINGS_DEFAULT_CONSTRUCT_LIVE", run: tests::std_strings::run_std_strings_default_construct_live_test },
            RegisteredTest { name: "STD_STRINGS_RESIZE_LIVE", run: tests::std_strings::run_std_strings_resize_live_test },
            RegisteredTest { name: "CRT_ATOL_ATOI_LIVE", run: tests::std_strings::run_crt_atol_atoi_live_test },
            RegisteredTest { name: "STD_STRING_VECTORS_FIXTURE", run: tests::std_strings::run_std_string_vectors_fixture_test },
            RegisteredTest { name: "STD_SORT_DETOURS_ENABLED", run: tests::std_strings::run_std_sort_detours_enabled_test },
            RegisteredTest { name: "STD_SORT_FIXTURE", run: tests::std_strings::run_std_sort_fixture_test },
            RegisteredTest { name: "SOUND_MIXER_DETOURS_ENABLED", run: tests::sound_mixer::run_sound_mixer_detours_enabled_test },
            RegisteredTest { name: "SOUND_MIXER_FIXTURE", run: tests::sound_mixer::run_sound_mixer_fixture_test },
            RegisteredTest { name: "SOUND_DETOURS_ENABLED", run: tests::sound::run_sound_detours_enabled_test },
            RegisteredTest { name: "SOUND_FIXTURE", run: tests::sound::run_sound_fixture_test },
            RegisteredTest { name: "ZTCHEAT_DETOURS_ENABLED", run: tests::ztcheat::run_ztcheat_detours_enabled_test },
            RegisteredTest { name: "ZTCHEAT_SAVE_LOAD", run: tests::ztcheat::run_ztcheat_save_load_test },
            RegisteredTest { name: "ZTCHEAT_ENTITY_REMOVED", run: tests::ztcheat::run_ztcheat_entity_removed_test },
            RegisteredTest { name: "ZTCHEAT_CLEAR_LIVE", run: tests::ztcheat::run_ztcheat_clear_live_test },
            RegisteredTest { name: "ZTCHEAT_INIT_LIVE", run: tests::ztcheat::run_ztcheat_init_live_test },
            RegisteredTest { name: "GAME_QUERIES_DETOURS_ENABLED", run: tests::game_queries::run_game_queries_detours_enabled_test },
            RegisteredTest { name: "GAME_QUERIES_FIXTURE", run: tests::game_queries::run_game_queries_fixture_test },
            RegisteredTest { name: "BFBSCALL_FIXTURE", run: tests::constructors_loaders::run_bfbscall_fixture_test },
            RegisteredTest { name: "ZTSHOWSCRIPTITEM_CONSTRUCTOR", run: tests::constructors_loaders::run_ztshowscriptitem_constructor_test },
            RegisteredTest { name: "ZTSHOWSCRIPTITEM_LOAD_LIVE", run: tests::constructors_loaders::run_ztshowscriptitem_load_live_test },
            RegisteredTest { name: "GXLLEANIM_DETOURS_ENABLED", run: tests::gxlleanim::run_gxlleanim_detours_enabled_test },
            RegisteredTest { name: "GXLLEANIM_TEARDOWN_FIXTURE", run: tests::gxlleanim::run_gxlleanim_teardown_fixture_test },
            RegisteredTest { name: "STD_TREES_DETOURS_ENABLED", run: tests::std_trees::run_std_trees_detours_enabled_test },
            RegisteredTest { name: "STD_TREES_FIXTURE", run: tests::std_trees::run_std_trees_fixture_test },
            RegisteredTest { name: "BFWORLDMGR_DETOURS_ENABLED", run: tests::bfworldmgr::run_bfworldmgr_detours_enabled_test },
            RegisteredTest { name: "BFPATHFINDER_DETOURS_ENABLED", run: tests::bfpathfinder::run_bfpathfinder_detours_enabled_test },
            RegisteredTest { name: "BFPATHFINDER_FIXTURE", run: tests::bfpathfinder::run_bfpathfinder_fixture_test },
            RegisteredTest { name: "BFCOGGOAL_DETOURS_ENABLED", run: tests::bfgoal::run_bfcoggoal_detours_enabled_test },
            RegisteredTest { name: "BFGOAL_DETOURS_ENABLED", run: tests::bfgoal::run_bfgoal_detours_enabled_test },
            RegisteredTest { name: "BFSUBGOAL_DETOURS_ENABLED", run: tests::bfgoal::run_bfsubgoal_detours_enabled_test },
            RegisteredTest { name: "BFOLDGOAL_DETOURS_ENABLED", run: tests::bfgoal::run_bfoldgoal_detours_enabled_test },
            RegisteredTest { name: "BFOLDSUBGOAL_DETOURS_ENABLED", run: tests::bfgoal::run_bfoldsubgoal_detours_enabled_test },
            RegisteredTest { name: "BFGOALFACTORY_DETOURS_ENABLED", run: tests::bfgoal::run_bfgoalfactory_detours_enabled_test },
            RegisteredTest { name: "ZTGOALFACTORY_DETOURS_ENABLED", run: tests::bfgoal::run_ztgoalfactory_detours_enabled_test },
            RegisteredTest { name: "BFUNIT_DETOURS_ENABLED", run: tests::bfunit::run_bfunit_detours_enabled_test },
            RegisteredTest { name: "BFUNITTYPE_DETOURS_ENABLED", run: tests::bfunittype::run_bfunittype_detours_enabled_test },
            RegisteredTest { name: "BFUNITTYPE_CLASS_SLOTS", run: tests::bfunittype::run_bfunittype_class_slots_test },
            RegisteredTest { name: "BFUNITTYPE_FORWARDS", run: tests::bfunittype::run_bfunittype_forwards_test },
            RegisteredTest { name: "BFUNITTYPE_CONSTRUCTOR", run: tests::bfunittype::run_bfunittype_constructor_test },
            RegisteredTest { name: "BFUNITTYPE_LOAD_GLOBAL", run: tests::bfunittype::run_bfunittype_load_global_test },
            RegisteredTest { name: "ZTUNITTYPE_DETOURS_ENABLED", run: tests::ztunittype::run_ztunittype_detours_enabled_test },
            RegisteredTest { name: "ZTUNITTYPE_FIXTURE_LAYOUT_LIVE", run: tests::ztunittype::run_ztunittype_fixture_layout_live_test },
            RegisteredTest { name: "ZTUNITTYPE_READERS", run: tests::ztunittype::run_ztunittype_readers_test },
            RegisteredTest { name: "ZTUNITTYPE_CLASS_SLOTS", run: tests::ztunittype::run_ztunittype_class_slots_test },
            RegisteredTest { name: "ZTUNITTYPE_TRICKS", run: tests::ztunittype::run_ztunittype_tricks_test },
            RegisteredTest { name: "ZTUNITTYPE_SHOW_ITEM", run: tests::ztunittype::run_ztunittype_show_item_test },
            RegisteredTest { name: "ZTUNITTYPE_CONSTRUCTOR", run: tests::ztunittype::run_ztunittype_constructor_test },
            RegisteredTest { name: "ZTUNITTYPE_DESTRUCTOR", run: tests::ztunittype::run_ztunittype_destructor_test },
            RegisteredTest { name: "ZTUNITTYPE_DELETING_DESTRUCTOR", run: tests::ztunittype::run_ztunittype_deleting_destructor_test },
            RegisteredTest { name: "ZTUNITTYPE_LOAD_DATA", run: tests::ztunittype::run_ztunittype_load_data_test },
            RegisteredTest { name: "ZTGUESTTYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_ztguesttype_detours_enabled_test },
            RegisteredTest { name: "ZTSTAFFTYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_ztstafftype_detours_enabled_test },
            RegisteredTest { name: "ZTKEEPERTYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_ztkeepertype_detours_enabled_test },
            RegisteredTest { name: "ZTMAINTTYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_ztmainttype_detours_enabled_test },
            RegisteredTest { name: "ZTGUIDETYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_ztguidetype_detours_enabled_test },
            RegisteredTest { name: "ZTHELICOPTERTYPE_DETOURS_ENABLED", run: tests::ztunittypes::run_zthelicoptertype_detours_enabled_test },
            RegisteredTest { name: "ZTUNITTYPES_FIXTURE_LAYOUT_LIVE", run: tests::ztunittypes::run_ztunittypes_fixture_layout_live_test },
            RegisteredTest { name: "ZTUNITTYPES_CLASS_SLOTS", run: tests::ztunittypes::run_ztunittypes_class_slots_test },
            RegisteredTest { name: "ZTUNITTYPES_STAFF_ROOTS", run: tests::ztunittypes::run_ztunittypes_staff_roots_test },
            RegisteredTest { name: "ZTUNITTYPES_CHANGE_CHARACTERISTIC", run: tests::ztunittypes::run_ztunittypes_change_characteristic_test },
            RegisteredTest { name: "ZTUNITTYPES_MAINT_INIT_TASK_AVAILABILITY", run: tests::ztunittypes::run_ztunittypes_maint_init_task_availability_test },
            RegisteredTest { name: "UNITTYPES_CONSTRUCTORS", run: tests::unit_type_lifecycle::run_unittypes_constructors_test },
            RegisteredTest { name: "UNITTYPES_DTORS", run: tests::unit_type_lifecycle::run_unittypes_dtors_test },
            RegisteredTest { name: "ZTANIMALTYPE_DETOURS_ENABLED", run: tests::ztanimaltype::run_ztanimaltype_detours_enabled_test },
            RegisteredTest { name: "ZTANIMALTYPE_FIXTURE_LAYOUT_LIVE", run: tests::ztanimaltype::run_ztanimaltype_fixture_layout_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_READERS", run: tests::ztanimaltype::run_ztanimaltype_readers_test },
            RegisteredTest { name: "ZTANIMALTYPE_CLASS_SLOTS", run: tests::ztanimaltype::run_ztanimaltype_class_slots_test },
            RegisteredTest { name: "ZTANIMALTYPE_TYPE_FROM_ID", run: tests::ztanimaltype_registry::run_ztanimaltype_type_from_id_test },
            RegisteredTest { name: "ZTANIMALTYPE_RANDOM_TYPE_ID", run: tests::ztanimaltype_registry::run_ztanimaltype_random_type_id_test },
            RegisteredTest { name: "ZTANIMALTYPE_LOAD_DATA", run: tests::ztanimaltype_mutators::run_ztanimaltype_load_data_test },
            RegisteredTest { name: "ZTANIMALTYPE_RESOLVE_USER_TYPES", run: tests::ztanimaltype_mutators::run_ztanimaltype_resolve_user_types_test },
            RegisteredTest { name: "ZTANIMALTYPE_CHANGE_CHARACTERISTIC", run: tests::ztanimaltype_mutators::run_ztanimaltype_change_characteristic_test },
            RegisteredTest { name: "ZTANIMALTYPE_IDLE_ANIMATION", run: tests::ztanimaltype_mutators::run_ztanimaltype_idle_animation_test },
            RegisteredTest { name: "ZTSCENERYTYPE_DETOURS_ENABLED", run: tests::ztscenerytype::run_ztscenerytype_detours_enabled_test },
            RegisteredTest { name: "ZTSCENERYTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztscenerytype_config::run_ztscenerytype_config_detours_enabled_test },
            RegisteredTest { name: "ZTBUILDINGTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztbuildingtype_config::run_ztbuildingtype_config_detours_enabled_test },
            RegisteredTest { name: "ZTANIMALTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztanimaltype_config::run_ztanimaltype_config_detours_enabled_test },
            RegisteredTest { name: "ZTANIMALTYPE_LOAD_GLOBAL", run: tests::ztanimaltype_config::run_ztanimaltype_load_global_test },
            RegisteredTest { name: "ZTSTAFFTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztunittypes_config::run_ztstafftype_config_detours_enabled_test },
            RegisteredTest { name: "ZTGUESTTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztunittypes_config::run_ztguesttype_config_detours_enabled_test },
            RegisteredTest { name: "ZTUNITTYPE_CONFIG_DETOURS_ENABLED", run: tests::ztunittypes_config::run_ztunittype_config_detours_enabled_test },
            RegisteredTest { name: "ZTUNITTYPE_LOAD_GLOBAL", run: tests::ztunittypes_config::run_ztunittype_load_global_test },
            RegisteredTest { name: "ZTGUIDETYPE_LOAD_GLOBAL", run: tests::ztunittypes_config::run_ztguidetype_load_global_test },
            RegisteredTest { name: "ZTGUESTTYPE_LOAD_GLOBAL", run: tests::ztunittypes_config::run_ztguesttype_load_global_test },
            RegisteredTest { name: "ZTSCENERYTYPE_PUSH_SATISFIER", run: tests::ztscenerytype_config::run_ztscenerytype_config_push_satisfier_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LOAD_GLOBAL", run: tests::ztscenerytype_config::run_ztscenerytype_config_load_global_test },
            RegisteredTest { name: "ZTSCENERYTYPE_CLASS_SLOTS", run: tests::ztscenerytype::run_ztscenerytype_class_slots_test },
            RegisteredTest { name: "ZTSCENERYTYPE_ACCESSORS", run: tests::ztscenerytype::run_ztscenerytype_accessors_test },
            RegisteredTest { name: "ZTSCENERYTYPE_WALKABLE_BY", run: tests::ztscenerytype::run_ztscenerytype_walkable_by_test },
            RegisteredTest { name: "ZTSCENERYTYPE_SLOT_QUERIES", run: tests::ztscenerytype::run_ztscenerytype_slot_queries_test },
            RegisteredTest { name: "ZTSCENERYTYPE_UPGRADES", run: tests::ztscenerytype::run_ztscenerytype_upgrades_test },
            RegisteredTest { name: "ZTSCENERYTYPE_CONSTRUCTORS", run: tests::ztscenerytype_factory::run_ztscenerytype_constructors_test },
            RegisteredTest { name: "ZTSCENERYTYPE_SLOT_TYPE_CTOR", run: tests::ztscenerytype_factory::run_ztscenerytype_slot_type_ctor_test },
            RegisteredTest { name: "ZTSCENERYTYPE_SLOT_TYPE_DTOR", run: tests::ztscenerytype_factory::run_ztscenerytype_slot_type_dtor_test },
            RegisteredTest { name: "ZTSCENERYTYPE_GXIMAGE_DTOR", run: tests::ztscenerytype_factory::run_ztscenerytype_gximage_dtor_test },
            RegisteredTest { name: "ZTSCENERYTYPE_DTORS", run: tests::ztscenerytype_factory::run_ztscenerytype_dtors_test },
            RegisteredTest { name: "ZTSCENERYTYPE_ANIM_ROOTS", run: tests::ztscenerytype_roots::run_ztscenerytype_anim_roots_test },
            RegisteredTest { name: "ZTSCENERYTYPE_RESOLVE_USER_TYPES", run: tests::ztscenerytype_roots::run_ztscenerytype_resolve_user_types_test },
            RegisteredTest { name: "BFOVERLAYTYPE_DETOURS_ENABLED", run: tests::bfoverlaytype::run_bfoverlaytype_detours_enabled_test },
            RegisteredTest { name: "BFOVERLAYTYPE_LIFECYCLE", run: tests::bfoverlaytype::run_bfoverlaytype_lifecycle_test },
            RegisteredTest { name: "BFOVERLAYTYPE_CLASS_SLOTS", run: tests::bfoverlaytype::run_bfoverlaytype_class_slots_test },
            RegisteredTest { name: "BFOVERLAYTYPE_ACCESSORS", run: tests::bfoverlaytype::run_bfoverlaytype_accessors_test },
            RegisteredTest { name: "BFOVERLAYTYPE_CREATE_ENTITY", run: tests::bfoverlaytype_factory::run_bfoverlaytype_create_entity_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_DETOURS_ENABLED", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_detours_enabled_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_CONSTRUCTORS", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_constructors_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_DTORS", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_dtors_test },
            RegisteredTest { name: "TYPE_MEMBERS_DETOURS_ENABLED", run: tests::type_members::run_type_members_detours_enabled_test },
            RegisteredTest { name: "TYPE_MEMBERS_NULL_WORLD", run: tests::type_members::run_type_members_null_world_test },
            RegisteredTest { name: "TYPE_MEMBERS_SCRATCH_WORLD_LIVE", run: tests::type_members::run_type_members_scratch_world_live_test },
            RegisteredTest { name: "TYPE_MEMBERS_USER_CONTENT_SYNTHETIC", run: tests::type_members::run_type_members_user_content_synthetic_test },
            RegisteredTest { name: "ZTITEM_DETOURS_ENABLED", run: tests::ztitem::run_ztitem_detours_enabled_test },
            RegisteredTest { name: "ZTITEM_LOAD_CHARACTERISTICS_SYNTHETIC", run: tests::ztitem::run_ztitem_load_characteristics_synthetic_test },
            RegisteredTest { name: "ZTITEM_LOAD_TYPE_MEMBERS_AND_LOOKUP", run: tests::ztitem::run_ztitem_load_type_members_and_lookup_test },
            RegisteredTest { name: "LAZYRESOURCEMAP_DETOURS_ENABLED", run: tests::lazyresourcemap::run_lazyresourcemap_detours_enabled_test },
            RegisteredTest { name: "LAZYRESOURCEMAP_HOOK_REF_LIFECYCLE", run: tests::lazyresourcemap::run_hook_ref_lifecycle_test },
            RegisteredTest { name: "LAZYRESOURCEMAP_HANDLE_COPY_KEEPS_REFERENCE", run: tests::lazyresourcemap::run_handle_copy_keeps_reference_test },
            RegisteredTest { name: "LAZYRESOURCEMAP_UNLOAD_WHILE_HELD", run: tests::lazyresourcemap::run_unload_while_held_test },
            RegisteredTest { name: "LAZYRESOURCEMAP_REMOVE_WHILE_HELD", run: tests::lazyresourcemap::run_remove_while_held_test },
            RegisteredTest { name: "BFRESOURCEMGR_MAKE_NAME", run: tests::resource_lookup::run_make_name_test },
            RegisteredTest { name: "BFRESOURCE_FIND", run: tests::resource_lookup::run_find_test },
            RegisteredTest { name: "BFRESOURCE_ATTEMPT_PREPARE", run: tests::resource_lookup::run_attempt_prepare_test },
            RegisteredTest { name: "BFRESOURCE_STAGE12_LIVE", run: tests::resource_lookup::run_stage12_resource_io_live_test },
            RegisteredTest { name: "BFRESOURCE_STAGE13_LIVE", run: tests::resource_lookup::run_stage13_resource_indexing_live_test },
            RegisteredTest { name: "SYNTHETIC_CONFIG_VISIBILITY", run: tests::synthetic_config::run_synthetic_config_visibility_test },
            RegisteredTest { name: "SYNTHETIC_CONFIG_SMOKE", run: tests::synthetic_config::run_synthetic_config_smoke_test },
            RegisteredTest { name: "BFENTITYTYPE_LOADERS_SYNTHETIC", run: tests::bfentitytype_config::run_bfentitytype_loaders_synthetic_test },
            RegisteredTest { name: "BFUNITTYPE_LOADERS_SYNTHETIC", run: tests::bfunittype::run_bfunittype_loaders_synthetic_test },
            RegisteredTest { name: "ZTSCENERYTYPE_SYNTHETIC", run: tests::ztscenerytype_config::run_ztscenerytype_synthetic_test },
            RegisteredTest { name: "ZTBUILDINGTYPE_SYNTHETIC", run: tests::ztbuildingtype_config::run_ztbuildingtype_synthetic_test },
            RegisteredTest { name: "ZTANIMALTYPE_SYNTHETIC", run: tests::ztanimaltype_config::run_ztanimaltype_synthetic_test },
            RegisteredTest { name: "ZTUNITTYPES_SYNTHETIC", run: tests::ztunittypes_config::run_ztunittypes_synthetic_test },
            RegisteredTest { name: "LOAD_GLOBAL_FIRST_RUN_ALL", run: tests::synthetic_config::run_load_global_first_run_all_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_CLASS_SLOTS", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_class_slots_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_RUBBLE_IS_WALKABLE_BY", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_rubble_is_walkable_by_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_FOOD_CHANGE_CHARACTERISTIC", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_food_change_characteristic_test },
            // Known issue (cause not found): takes under 0.1s alone but 4-9s here and in a shard that runs only the late tests,
            // so an earlier late test leaves state that makes it slow. See "Known Test-State Leaks" in AGENTS.md.
            RegisteredTest { name: "ZTSCENERYSUBTYPES_TANK_FILTER_CHANGE_CHARACTERISTIC", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_tank_filter_change_characteristic_test },
            RegisteredTest { name: "BFMOVE_UPDATE_LIVE", run: tests::bfmove::run_bfmove_update_test },
            RegisteredTest { name: "BFMOVEMOD_UPDATE_LIVE", run: tests::bfmove::run_bfmovemod_update_test },
            RegisteredTest { name: "BFMOVEMOD_SAVE_LOAD_LIVE", run: tests::bfmove::run_bfmovemod_save_load_test },
            RegisteredTest { name: "GXMIXER_DETOURS_ENABLED", run: tests::gxmixer::run_gxmixer_detours_enabled_test },
            RegisteredTest { name: "GXMIXER_READERS_FAKE", run: tests::gxmixer::run_gxmixer_readers_fake_test },
            RegisteredTest { name: "ZTSHOWINFO_DETOURS_ENABLED", run: tests::ztshowinfo::run_ztshowinfo_detours_enabled_test },
            RegisteredTest { name: "ZTSHOWINFO_STATUS_PREDICATES_LIVE", run: tests::ztshowinfo::run_ztshowinfo_status_predicates_live_test },
            RegisteredTest { name: "ZTSHOWINFO_ACCUMULATORS_LIVE", run: tests::ztshowinfo::run_ztshowinfo_accumulators_live_test },
            RegisteredTest { name: "ZTSHOWINFO_CALCULATE_ALL_FROM_TYPES_FIXTURE", run: tests::ztshowinfo::run_ztshowinfo_calculate_all_from_types_fixture_test },
            RegisteredTest { name: "ZTSHOWINFO_ADD_REMOVE_SHOW_LIVE", run: tests::ztshowinfo::run_ztshowinfo_add_remove_show_live_test },
            RegisteredTest { name: "ZTSHOWINFO_EVENT_SYSTEM_LIVE", run: tests::ztshowinfo::run_ztshowinfo_event_system_live_test },
            RegisteredTest { name: "ZTSHOWINFO_UNIT_ROSTER_READ_LIVE", run: tests::ztshowinfo::run_ztshowinfo_unit_roster_read_live_test },
            RegisteredTest { name: "ZTSHOWINFO_REMOVE_UNIT_LIVE", run: tests::ztshowinfo::run_ztshowinfo_remove_unit_live_test },
            RegisteredTest { name: "ZTSHOWINFO_SET_SHOW_INFO_ID_LIVE", run: tests::ztshowinfo::run_ztshowinfo_set_show_info_id_live_test },
            RegisteredTest { name: "ZTSHOWINFO_SAVE_LOAD_ROUNDTRIP", run: tests::ztshowinfo::run_ztshowinfo_save_load_roundtrip_test },
            RegisteredTest { name: "ZTSHOWINFO_LOAD_OLD_VERSION_REAL_VS_PORT", run: tests::ztshowinfo::run_ztshowinfo_load_old_version_real_vs_port_test },
            RegisteredTest { name: "ZTSHOWINFO_UPDATE_FROM_LOAD_LIVE", run: tests::ztshowinfo::run_ztshowinfo_update_from_load_live_test },
            RegisteredTest { name: "ZTSHOWINFO_STANDALONE_ROUNDTRIP", run: tests::ztshowinfo::run_ztshowinfo_standalone_roundtrip_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_FADE_CONSTANTS", run: tests::ztsoundscape::run_ztsoundscape_fade_constants_test },
            RegisteredTest { name: "MENUMUSICHANDLER_INIT", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_init_test },
            RegisteredTest { name: "MENUMUSICHANDLER_START_PLAY", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_start_play_test },
            RegisteredTest { name: "MENUMUSICHANDLER_START_FADE", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_start_fade_test },
            RegisteredTest { name: "MENUMUSICHANDLER_UPDATE", run: tests::ztgamemgr_menumusichandler::run_menumusichandler_update_test },
            RegisteredTest { name: "ZTGAMEMGR_CONSTRUCT", run: tests::ztgamemgr::run_gamemgr_construct_test },
            RegisteredTest { name: "ZTGAMEMGR_SET_NEW_GAME_DEFAULTS", run: tests::ztgamemgr::run_gamemgr_set_new_game_defaults_test },
            RegisteredTest { name: "ZOOSTATUS_DETOURS_ENABLED", run: tests::zoostatus::run_zoostatus_detours_enabled_test },
        ]);
        #[cfg(debug_assertions)]
        tests.extend([RegisteredTest { name: "ZOOSTATUS_ORIGINAL_ROUTES_TO_TRAMPOLINE", run: tests::zoostatus::run_zoostatus_original_routes_to_trampoline_test }]);
        tests.extend([
            RegisteredTest { name: "ZOOSTATUS_F_CHANCE", run: tests::zoostatus::run_zoostatus_f_chance_test },
            RegisteredTest { name: "ZOOSTATUS_INIT", run: tests::zoostatus::run_zoostatus_init_test },
            RegisteredTest { name: "ZOOSTATUS_ACCUMULATORS", run: tests::zoostatus::run_zoostatus_accumulators_test },
            RegisteredTest { name: "ZOOSTATUS_GET_STATUS", run: tests::zoostatus::run_zoostatus_get_status_test },
            RegisteredTest { name: "ZTGAMEMGR_SAVE_LOAD", run: tests::ztgamemgr::run_gamemgr_save_load_test },
            RegisteredTest { name: "ZTGAMEMGR_UPDATE_SIM", run: tests::ztgamemgr::run_gamemgr_update_sim_test },
            RegisteredTest { name: "ZTGAMEMGR_FINANCE_DATE_HELPERS", run: tests::ztgamemgr::run_gamemgr_finance_date_helpers_test },
            RegisteredTest { name: "ZOOSTATUS_CHECKS", run: tests::zoostatus::run_zoostatus_checks_test },
            RegisteredTest { name: "ZOOSTATUS_F_GRANT_DONATION_NO_OP", run: tests::zoostatus::run_zoostatus_f_grant_donation_no_op_test },
            RegisteredTest { name: "ZOOSTATUS_NEWGUEST_CHECKS_SMOKE", run: tests::zoostatus::run_zoostatus_newguest_checks_smoke_test },
            RegisteredTest { name: "ZOOSTATUS_PRICING", run: tests::zoostatus::run_zoostatus_pricing_test },
            RegisteredTest { name: "ZOOSTATUS_CALCULATE_SUMS", run: tests::zoostatus::run_zoostatus_calculate_sums_test },
            RegisteredTest { name: "ZOOSTATUS_SHOW_PRICES_SMOKE", run: tests::zoostatus::run_zoostatus_show_prices_smoke_test },
            RegisteredTest { name: "ZOOSTATUS_OVERRIDE", run: tests::zoostatus::run_zoostatus_override_test },
            RegisteredTest { name: "ZOOSTATUS_SAVE_LOAD", run: tests::zoostatus::run_zoostatus_save_load_test },
            RegisteredTest { name: "ZOOSTATUS_LOAD_LEGACY", run: tests::zoostatus::run_zoostatus_load_legacy_test },
            RegisteredTest { name: "ZOOSTATUS_LOAD_COUNTS", run: tests::zoostatus::run_zoostatus_load_counts_test },
            RegisteredTest { name: "ZOOSTATUS_GET_OLD_DATE_LIVE", run: tests::zoostatus::run_zoostatus_get_old_date_live_test },
            RegisteredTest { name: "ZTSCENARIO_LOOKUP_TABLES_MATCH_VANILLA", run: tests::ztscenarioeval::run_ztscenario_lookup_tables_test },
            RegisteredTest { name: "ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD_LIVE", run: tests::ztmaint::run_ztmaint_is_matching_entity_in_world_live_test },
        ]);
        tests
    }

    /// Needs `run_load_live_zoo` to have succeeded first - run from within
    /// `run_on_completion_reset_test_and_exit`. When it hasn't, every entry here is skipped with an
    /// explicit `Test Passed NAME (skipped: live zoo not loaded)` line instead of silently vanishing -
    /// see the call site in `run_on_completion_reset_test_and_exit`.
    fn live_zoo_tests() -> Vec<RegisteredTest> {
        vec![
            // Wiring check first (see its own doc comment), then the per-habitat getter comparisons.
            RegisteredTest { name: "TYPE_SNAPSHOT_LIVE_ZOO", run: tests::type_snapshot::run_type_snapshot_live_zoo_test },
            // These place animals/scenery near the zoo entrance, which needs the free tiles of the zoo as loaded: later
            // entries (the habitat tests, one of which empties a real habitat) leave no tile the placement accepts.
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_ANIMAL_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_animal_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_REMOVE_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_remove_test },
            RegisteredTest { name: "ZTCHEAT_STAGE14_LIVE", run: tests::ztcheat::run_ztcheat_stage14_live_test },
            RegisteredTest { name: "ZTCHEAT_RENAME_ENTITY_LIVE", run: tests::ztcheat::run_ztcheat_rename_entity_live_test },
            RegisteredTest { name: "BFENTITY_GEOMETRY_LIVE", run: tests::bfentity_geometry::run_bfentity_geometry_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LEAVES_LIVE", run: tests::bfentitytype_leaves::run_bfentitytype_leaves_live_test },
            RegisteredTest { name: "BFUNITTYPE_SMALL_BODIES_LIVE", run: tests::bfunittype::run_bfunittype_small_bodies_live_test },
            RegisteredTest { name: "BFUNITTYPE_FORWARDS_LIVE", run: tests::bfunittype::run_bfunittype_forwards_live_test },
            RegisteredTest { name: "BFUNITTYPE_CONSTRUCTOR_LIVE", run: tests::bfunittype::run_bfunittype_constructor_live_test },
            RegisteredTest { name: "BFUNITTYPE_CREATE_ENTITY_LIVE", run: tests::bfunittype::run_bfunittype_create_entity_live_test },
            RegisteredTest { name: "BFUNITTYPE_LOADERS_LIVE", run: tests::bfunittype::run_bfunittype_loaders_live_test },
            RegisteredTest { name: "ZTSCENERYTYPE_NOARGS_LIVE", run: tests::ztscenerytype_config::run_ztscenerytype_config_noargs_live_test },
            RegisteredTest { name: "ZTFENCETYPE_LOADERS_LIVE", run: tests::ztscenerytype_config::run_ztfencetype_loaders_live_test },
            RegisteredTest { name: "ZTTANKTYPE_LOADERS_LIVE", run: tests::ztscenerytype_config::run_zttanktype_loaders_live_test },
            RegisteredTest { name: "ZTBUILDINGTYPE_NOARGS_LIVE", run: tests::ztbuildingtype_config::run_ztbuildingtype_config_noargs_live_test },
            RegisteredTest { name: "ZTBUILDINGTYPE_LOAD_COLOR_REP_INFO_LIVE", run: tests::ztbuildingtype_config::run_ztbuildingtype_load_color_rep_info_live_test },
            RegisteredTest { name: "ZTBUILDINGTYPE_NOARGS_SECTIONS", run: tests::ztbuildingtype_config::run_ztbuildingtype_config_noargs_sections_test },
            RegisteredTest { name: "ZTANIMALTYPE_SMALL_LOADERS_LIVE", run: tests::ztanimaltype_config::run_ztanimaltype_small_loaders_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_NOARGS_LIVE", run: tests::ztanimaltype_config::run_ztanimaltype_noargs_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_CHARACTERISTICS_SECTIONS", run: tests::ztanimaltype_config::run_ztanimaltype_characteristics_sections_test },
            RegisteredTest { name: "ZTSTAFFTYPE_NOARGS_LIVE", run: tests::ztunittypes_config::run_ztstafftype_noargs_live_test },
            RegisteredTest { name: "ZTSTAFFTYPE_LOAD_CHARACTERISTICS_LIVE", run: tests::ztunittypes_config::run_ztstafftype_load_characteristics_live_test },
            RegisteredTest { name: "ZTGUIDETYPE_SMALL_LOADERS_LIVE", run: tests::ztunittypes_config::run_ztguidetype_small_loaders_live_test },
            RegisteredTest { name: "ZTGUESTTYPE_NOARGS_LIVE", run: tests::ztunittypes_config::run_ztguesttype_noargs_live_test },
            RegisteredTest { name: "ZTGUESTTYPE_LOAD_CHARACTERISTICS_LIVE", run: tests::ztunittypes_config::run_ztguesttype_load_characteristics_live_test },
            RegisteredTest { name: "ZTGUESTTYPE_SMALL_LOADERS_LIVE", run: tests::ztunittypes_config::run_ztguesttype_small_loaders_live_test },
            RegisteredTest { name: "ZTUNITTYPE_NOARGS_LIVE", run: tests::ztunittypes_config::run_ztunittype_noargs_live_test },
            RegisteredTest { name: "ZTUNITTYPE_LOAD_CHARACTERISTICS_LIVE", run: tests::ztunittypes_config::run_ztunittype_load_characteristics_live_test },
            RegisteredTest { name: "UNIT_TYPE_VIRTUALS_LIVE", run: tests::unit_type_virtuals::run_unit_type_virtuals_live_test },
            RegisteredTest { name: "ZTUNITTYPE_READERS_LIVE", run: tests::ztunittype::run_ztunittype_readers_live_test },
            RegisteredTest { name: "ZTUNITTYPE_TANK_ANIM_SYMBOLS_LIVE", run: tests::ztunittype::run_ztunittype_tank_anim_symbols_live_test },
            RegisteredTest { name: "ZTUNITTYPE_SET_IDLE_ANIMATION_LIVE", run: tests::ztunittype::run_ztunittype_set_idle_animation_live_test },
            RegisteredTest { name: "ZTUNITTYPE_TYPE_ID_CACHES_LIVE", run: tests::ztunittype::run_ztunittype_type_id_caches_live_test },
            RegisteredTest { name: "ZTUNITTYPE_TRICKS_LIVE", run: tests::ztunittype::run_ztunittype_tricks_live_test },
            RegisteredTest { name: "ZTUNITTYPE_CREATE_ENTITY_LIVE", run: tests::ztunittype::run_ztunittype_create_entity_live_test },
            RegisteredTest { name: "ZTUNITTYPES_CLASS_SLOTS_LIVE", run: tests::ztunittypes::run_ztunittypes_class_slots_live_test },
            RegisteredTest { name: "ZTUNITTYPES_STAFF_ROOTS_LIVE", run: tests::ztunittypes::run_ztunittypes_staff_roots_live_test },
            RegisteredTest { name: "ZTUNITTYPES_CREATE_ENTITY_LIVE", run: tests::ztunittypes::run_ztunittypes_create_entity_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_REGISTRY_LAYOUT_LIVE", run: tests::ztanimaltype::run_ztanimaltype_registry_layout_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_SLOTS_LIVE", run: tests::ztanimaltype::run_ztanimaltype_slots_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_REGISTRY_LIVE", run: tests::ztanimaltype_registry::run_ztanimaltype_registry_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_CREATE_ENTITY_LIVE", run: tests::ztanimaltype_registry::run_ztanimaltype_create_entity_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_CHANGE_CHARACTERISTIC_LIVE", run: tests::ztanimaltype_mutators::run_ztanimaltype_change_characteristic_live_test },
            RegisteredTest { name: "ZTANIMALTYPE_IDLE_ANIMATION_LIVE", run: tests::ztanimaltype_mutators::run_ztanimaltype_idle_animation_live_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LIVE_TYPES", run: tests::ztscenerytype::run_ztscenerytype_live_types_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LIVE_SLOT_QUERIES", run: tests::ztscenerytype::run_ztscenerytype_live_slot_queries_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LIVE_UPGRADES", run: tests::ztscenerytype::run_ztscenerytype_live_upgrades_test },
            RegisteredTest { name: "ZTSCENERYTYPE_UPGRADES_MUTATION_LIVE", run: tests::ztscenerytype::run_ztscenerytype_upgrades_mutation_live_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LIVE_CREATE_ENTITY", run: tests::ztscenerytype_factory::run_ztscenerytype_live_create_entity_test },
            RegisteredTest { name: "ZTSCENERYTYPE_LIVE_ANIM_ROOTS", run: tests::ztscenerytype_roots::run_ztscenerytype_live_anim_roots_test },
            RegisteredTest { name: "BFOVERLAYTYPE_LIVE_TYPES", run: tests::bfoverlaytype::run_bfoverlaytype_live_types_test },
            RegisteredTest { name: "BFOVERLAYTYPE_LIVE_CREATE_ENTITY", run: tests::bfoverlaytype_factory::run_bfoverlaytype_live_create_entity_test },
            RegisteredTest {
                name: "ZTAMBIENTTYPE_LOAD_CHARACTERISTICS_NOARGS_LIVE",
                run: tests::bfoverlaytype::run_ztambienttype_load_characteristics_noargs_live_test,
            },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_LIVE_TYPES", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_live_types_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_BEHAVIOUR_LIVE", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_behaviour_live_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_CREATE_ENTITY_LIVE", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_create_entity_live_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_FENCE_GET_ANIM_ROOT", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_fence_get_anim_root_test },
            RegisteredTest { name: "ZTSCENERYSUBTYPES_FENCE_SOUNDS", run: tests::ztscenerysubtypes::run_ztscenerysubtypes_fence_sounds_test },
            RegisteredTest { name: "ZTUNITTYPES_CHANGE_CHARACTERISTIC_LIVE", run: tests::ztunittypes::run_ztunittypes_change_characteristic_live_test },
            RegisteredTest { name: "BFENTITYTYPE_CONFIG_GETTERS_LIVE", run: tests::bfentitytype_config::run_bfentitytype_config_getters_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_CHARACTERISTICS_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_characteristics_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_ICONS_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_icons_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_SOUNDS_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_sounds_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_BS_FUNCTIONS_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_bs_functions_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_PREFIX_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_prefix_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_COLOR_REP_INFO_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_color_rep_info_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_USER_DATA_LIVE", run: tests::bfentitytype_config::run_bfentitytype_load_user_data_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOOKUP_ROOTS", run: tests::bfentitytype_lookup::run_bfentitytype_lookup_roots_test },
            RegisteredTest { name: "BFENTITYTYPE_FIND_ANIM_LIVE", run: tests::bfentitytype_lookup::run_bfentitytype_find_anim_live_test },
            RegisteredTest { name: "BFENTITYTYPE_FIND_SOUND_LIVE", run: tests::bfentitytype_lookup::run_bfentitytype_find_sound_live_test },
            RegisteredTest { name: "BFENTITYTYPE_CONSTRUCTOR_LIVE", run: tests::bfentitytype_lifecycle::run_bfentitytype_constructor_live_test },
            RegisteredTest { name: "BFENTITYTYPE_LOAD_ANIMATIONS_LIVE", run: tests::bfentitytype_unload::run_bfentitytype_load_animations_live_test },
            RegisteredTest { name: "BFENTITYTYPE_FULL_CYCLE", run: tests::bfentitytype_unload::run_bfentitytype_full_cycle_test },
            RegisteredTest { name: "BFENTITYTYPE_DEAD_MEMBERS_LIVE", run: tests::bfentitytype_unload::run_bfentitytype_dead_members_live_test },
            RegisteredTest { name: "BFENTITY_ORIENTATION_LIVE", run: tests::bfentity_orientation::run_bfentity_orientation_live_test },
            RegisteredTest { name: "BFENTITY_LIFECYCLE_LIVE", run: tests::bfentity_lifecycle::run_bfentity_lifecycle_live_test },
            RegisteredTest { name: "ZTSCENERY_LIVE", run: tests::ztscenery::run_ztscenery_live_test },
            RegisteredTest { name: "ZTFENCE_LIVE", run: tests::ztfence::run_ztfence_live_test },
            RegisteredTest { name: "ZTFENCE_STATE_LIVE", run: tests::ztfence::run_ztfence_state_live_test },
            RegisteredTest { name: "ZTFENCE_LIFECYCLE", run: tests::ztfence::run_ztfence_lifecycle_test },
            RegisteredTest { name: "ZTFENCE_MAP_LIVE", run: tests::ztfence::run_ztfence_map_live_test },
            RegisteredTest { name: "ZTFENCE_MAP_FIXTURE", run: tests::ztfence::run_ztfence_map_fixture_test },
            RegisteredTest { name: "ZTFENCE_MAP_VIEWING_AREAS_LIVE", run: tests::ztfence::run_ztfence_map_viewing_areas_live_test },
            RegisteredTest { name: "ZTFENCE_TICK_LIVE", run: tests::ztfence::run_ztfence_tick_live_test },
            RegisteredTest { name: "ZTTANKWALL_FIXTURE", run: tests::zttankwall::run_zttankwall_fixture_test },
            RegisteredTest { name: "ZTSCENERY_LOAD_KEEPS_FOOD_UNITS_LIVE", run: tests::ztscenery::run_ztscenery_load_keeps_food_units_live_test },
            RegisteredTest { name: "ZTSCENERY_LOAD_VERSIONS", run: tests::ztscenery::run_ztscenery_load_versions_test },
            RegisteredTest { name: "ZTSCENERY_MAP_LIVE", run: tests::ztscenery::run_ztscenery_map_live_test },
            RegisteredTest { name: "ZTSCENERY_ANIM_LIVE", run: tests::ztscenery::run_ztscenery_anim_live_test },
            RegisteredTest { name: "ZTSCENERY_INIT_STATUS_VARS_LIVE", run: tests::ztscenery::run_ztscenery_init_status_vars_live_test },
            RegisteredTest { name: "ZTSCENERY_RUBBLE_LIVE", run: tests::ztscenery::run_ztscenery_rubble_live_test },
            RegisteredTest { name: "BFOVERLAY_MAP_LIVE", run: tests::bfoverlay::run_bfoverlay_map_live_test },
            RegisteredTest { name: "BFOVERLAY_SAVE_LOAD", run: tests::bfoverlay::run_bfoverlay_save_load_test },
            RegisteredTest { name: "ZTAMBIENT_LIVE", run: tests::ztambient::run_ztambient_live_test },
            RegisteredTest { name: "ZTAMBIENT_SAVE_LOAD", run: tests::ztambient::run_ztambient_save_load_test },
            RegisteredTest { name: "ZTFOOD_LIVE", run: tests::ztfood::run_ztfood_live_test },
            RegisteredTest { name: "FLUENT_FOOD_NAME_LIVE", run: tests::fluent_arguments::run_fluent_food_name_test },
            RegisteredTest { name: "ZTRUBBLE_LIVE", run: tests::ztrubble::run_ztrubble_live_test },
            RegisteredTest { name: "ZTPATH_LIVE", run: tests::ztpath::run_ztpath_live_test },
            RegisteredTest { name: "ZTTANKFILTER_LIVE", run: tests::zttankfilter::run_zttankfilter_live_test },
            RegisteredTest { name: "ZTTANKFILTER_HABITAT_FIXTURE", run: tests::zttankfilter::run_zttankfilter_habitat_fixture_test },
            RegisteredTest { name: "ZTTANKFILTER_CONDITION_LIVE", run: tests::zttankfilter::run_zttankfilter_condition_live_test },
            RegisteredTest { name: "ZTTANKFILTER_SOUND_LIVE", run: tests::zttankfilter::run_zttankfilter_sound_live_test },
            RegisteredTest { name: "ZTTANKFILTER_UPKEEP_LIVE", run: tests::zttankfilter::run_zttankfilter_upkeep_live_test },
            RegisteredTest { name: "ZTTANKFILTER_FILTER_LIVE", run: tests::zttankfilter::run_zttankfilter_filter_live_test },
            RegisteredTest { name: "ZTTANKFILTER_BUBBLES_FIXTURE", run: tests::zttankfilter::run_zttankfilter_bubbles_fixture_test },
            RegisteredTest { name: "ZTTANKFILTER_UPDATE_FIXTURE", run: tests::zttankfilter::run_zttankfilter_update_fixture_test },
            RegisteredTest { name: "ZTTANKFILTER_MAP_FIXTURE", run: tests::zttankfilter::run_zttankfilter_map_fixture_test },
            RegisteredTest { name: "BFMAP_LIVE", run: tests::bfmap::run_bfmap_live_test },
            RegisteredTest { name: "BFMAP_GEOMETRY_LIVE", run: tests::bfmap_geometry::run_bfmap_geometry_live_test },
            RegisteredTest { name: "MAP_WRITERS_FIXTURE", run: tests::map_writers::run_map_writers_fixture_test },
            RegisteredTest { name: "MAP_WRITERS_LIVE", run: tests::map_writers::run_map_writers_live_test },
            RegisteredTest { name: "MAP_QUERIES_FIXTURE", run: tests::map_queries::run_map_queries_fixture_test },
            RegisteredTest { name: "MAP_QUERIES_LIVE", run: tests::map_queries::run_map_queries_live_test },
            RegisteredTest { name: "MAP_OCCUPANCY_FIXTURE", run: tests::map_occupancy::run_map_occupancy_fixture_test },
            RegisteredTest { name: "MAP_OCCUPANCY_LIVE", run: tests::map_occupancy::run_map_occupancy_live_test },
            RegisteredTest { name: "MAP_RECOMPUTE_FIXTURE", run: tests::map_recompute::run_map_recompute_fixture_test },
            RegisteredTest { name: "MAP_RECOMPUTE_LIVE", run: tests::map_recompute::run_map_recompute_live_test },
            RegisteredTest { name: "MAP_ELEVATION_FIXTURE", run: tests::map_elevation::run_map_elevation_fixture_test },
            RegisteredTest { name: "MAP_ELEVATION_LIVE", run: tests::map_elevation::run_map_elevation_live_test },
            RegisteredTest { name: "MAP_PAINTING_FIXTURE", run: tests::map_painting::run_map_painting_fixture_test },
            RegisteredTest { name: "MAP_PAINTING_LIVE", run: tests::map_painting::run_map_painting_live_test },
            RegisteredTest { name: "MAP_PERSISTENCE_FIXTURE", run: tests::map_persistence::run_map_persistence_fixture_test },
            RegisteredTest { name: "MAP_PERSISTENCE_LIVE", run: tests::map_persistence::run_map_persistence_live_test },
            RegisteredTest { name: "MAP_SIZING_FIXTURE", run: tests::map_sizing::run_map_sizing_fixture_test },
            RegisteredTest { name: "MAP_SIZING_LIVE", run: tests::map_sizing::run_map_sizing_live_test },
            RegisteredTest { name: "LEAF_QUERIES_LIVE", run: tests::leaf_queries::run_leaf_queries_live_test },
            RegisteredTest { name: "SOUND_LIVE", run: tests::sound::run_sound_live_test },
            RegisteredTest { name: "ZTCHEAT_TYPE_SETTERS_LIVE", run: tests::ztcheat::run_ztcheat_type_setters_live_test },
            RegisteredTest { name: "ZTCHEAT_ENTITY_WALKS_LIVE", run: tests::ztcheat::run_ztcheat_entity_walks_live_test },
            RegisteredTest { name: "ZTCHEAT_CHEATS_LIVE", run: tests::ztcheat::run_ztcheat_cheats_live_test },
            RegisteredTest { name: "ZTCHEAT_ASSIGN_IF_POSITIVE_LIVE", run: tests::ztcheat::run_ztcheat_assign_if_positive_live_test },
            RegisteredTest { name: "ZTSHOWINFO_COPY_CONSTRUCTOR_LIVE", run: tests::constructors_loaders::run_ztshowinfo_copy_constructor_live_test },
            RegisteredTest { name: "ENTITY_CONSTRUCTORS_LIVE", run: tests::constructors_loaders::run_entity_constructors_live_test },
            RegisteredTest { name: "BFENTITYTYPE_CHECK_TYPE_LIVE", run: tests::constructors_loaders::run_bfentitytype_check_type_live_test },
            RegisteredTest { name: "ZTFOODTYPE_CREATE_LIVE", run: tests::constructors_loaders::run_ztfoodtype_create_live_test },
            RegisteredTest { name: "ZTCHEAT_GUEST_ENTERS_LIVE", run: tests::constructors_loaders::run_ztcheat_guest_enters_live_test },
            RegisteredTest { name: "ZOOSTATUS_CREATE_GUEST_LIVE", run: tests::constructors_loaders::run_zoostatus_create_guest_live_test },
            RegisteredTest { name: "ZOOSTATUS_FINANCE_CHECKS_LIVE", run: tests::zoostatus::run_zoostatus_finance_checks_live_test },
            RegisteredTest { name: "UI_LEAVES_LIVE", run: tests::ui_leaves::run_ui_leaves_live_test },
            RegisteredTest { name: "GAME_QUERIES_ENTITIES_LIVE", run: tests::game_queries::run_game_queries_entities_live_test },
            RegisteredTest { name: "GAME_QUERIES_LOS_LIVE", run: tests::game_queries::run_game_queries_los_live_test },
            RegisteredTest { name: "GAME_QUERIES_FENCES_LIVE", run: tests::game_queries::run_game_queries_fences_live_test },
            RegisteredTest { name: "GAME_QUERIES_TRASH_LIVE", run: tests::game_queries::run_game_queries_trash_live_test },
            RegisteredTest { name: "GAME_QUERIES_ZOO_DOO_LIVE", run: tests::game_queries::run_game_queries_zoo_doo_live_test },
            RegisteredTest { name: "GAME_QUERIES_SATISFIERS_LIVE", run: tests::game_queries::run_game_queries_satisfiers_live_test },
            RegisteredTest { name: "GAME_QUERIES_VIEW_EXHIBIT_LIVE", run: tests::game_queries::run_game_queries_view_exhibit_live_test },
            RegisteredTest { name: "GAME_QUERIES_SPECIES_LIVE", run: tests::game_queries::run_game_queries_species_live_test },
            RegisteredTest { name: "GAME_QUERIES_TRICK_LIVE", run: tests::game_queries::run_game_queries_trick_live_test },
            RegisteredTest { name: "BFCONFIGFILE_CLEAR_SECTIONS", run: tests::app_config::run_bfconfigfile_clear_sections_test },
            RegisteredTest { name: "BFCONFIGFILE_RELEASE", run: tests::app_config::run_bfconfigfile_release_test },
            RegisteredTest { name: "BFCONFIGFILE_GETTERS", run: tests::app_config::run_bfconfigfile_getters_test },
            RegisteredTest { name: "BFCONFIGFILE_BUILD_STEPS", run: tests::bfconfigfile_build::run_bfconfigfile_build_steps_test },
            RegisteredTest { name: "BFCONFIGFILE_PARSE", run: tests::bfconfigfile_build::run_bfconfigfile_parse_test },
            RegisteredTest { name: "BFCONFIGFILE_LOAD", run: tests::bfconfigfile_load::run_bfconfigfile_load_test },
            RegisteredTest { name: "BFINIFILE_DETOURS_ENABLED", run: tests::bfinifile::run_bfinifile_detours_enabled_test },
            RegisteredTest { name: "BFINIFILE_SETTINGS", run: tests::bfinifile::run_bfinifile_settings_test },
            RegisteredTest { name: "ZTSCENARIO_S_GET_KEY_LIVE", run: tests::bfinifile::run_ztscenario_s_get_key_live_test },
            RegisteredTest { name: "ZTSCENARIO_S_SET_KEY_LIVE", run: tests::bfinifile::run_ztscenario_s_set_key_live_test },
            RegisteredTest { name: "BFINIFILE_FILE_NAME", run: tests::bfinifile::run_bfinifile_file_name_test },
            RegisteredTest { name: "BFPATHFINDERINFO_LIVE", run: tests::bfinifile::run_bfpathfinderinfo_live_test },
            RegisteredTest { name: "ZTAPP_UPDATE_SIM", run: tests::app_config::run_ztapp_update_sim_test },
            RegisteredTest { name: "ZTHELICOPTERTYPE_SYMBOLS", run: tests::app_config::run_helicopter_symbols_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_START_D3D", run: tests::app_config::run_start_d3d_test },
            RegisteredTest { name: "BFUIMGR_ZTUI_PANELS_DETOURS_ENABLED", run: tests::ui_panels::run_ui_detours_enabled_test },
            RegisteredTest { name: "BFUIMGR_GET_ELEMENT", run: tests::ui_panels::run_bfuimgr_get_element_test },
            RegisteredTest { name: "ZTUI_ENTITY_PANELS", run: tests::ui_panels::run_ztui_entity_panels_test },
            RegisteredTest { name: "ZTUI_EXPANSION_SELECT", run: tests::ui_panels::run_ztui_expansion_select_test },
            RegisteredTest { name: "UI_ACTIONS_CURSOR", run: tests::ui_actions::run_cursor_test },
            RegisteredTest { name: "UI_ACTIONS_MONEY", run: tests::ui_actions::run_money_test },
            RegisteredTest { name: "UI_ACTIONS_MESSAGE", run: tests::ui_actions::run_message_test },
            RegisteredTest { name: "UI_ACTIONS_CALLBACKS", run: tests::ui_actions::run_callbacks_test },
            RegisteredTest { name: "UI_ACTIONS_UNDO", run: tests::ui_actions::run_undo_test },
            RegisteredTest { name: "UI_ACTIONS_PANELS", run: tests::ui_actions::run_panels_test },
            RegisteredTest { name: "STD_SORT_POSITIONS", run: tests::containers_misc::run_sort_positions_test },
            RegisteredTest { name: "BFANIMCACHE_GET_KEY", run: tests::containers_misc::run_anim_cache_get_key_test },
            RegisteredTest { name: "BFANIMCACHE_FIND_ANIM_LIVE", run: tests::containers_misc::run_anim_cache_find_anim_live_test },
            RegisteredTest { name: "STD_VECTOR_INT_COLUMNS_RESIZE", run: tests::containers_misc::run_int_columns_resize_test },
            RegisteredTest { name: "ZTSHOWSCRIPTITEM_COPY_AND_INSERT", run: tests::containers_misc::run_show_item_copy_test },
            RegisteredTest { name: "UILISTBOX_CLEAR", run: tests::ui_habitat_panel::run_list_box_clear_test },
            RegisteredTest { name: "UISCROLLBAR_THUMB_POSITION", run: tests::ui_habitat_panel::run_scroll_bar_thumb_test },
            RegisteredTest { name: "ZTUI_INFO_IMAGE_NAME", run: tests::ui_habitat_panel::run_info_image_name_test },
            RegisteredTest { name: "ZTUI_HABITAT_PANEL", run: tests::ui_habitat_panel::run_habitat_panel_test },
            RegisteredTest { name: "ZTUNITTYPE_GET_TRICK_LIST", run: tests::ui_tricks::run_get_trick_list_test },
            RegisteredTest { name: "ZTUI_AVAILABLE_TRICKS", run: tests::ui_tricks::run_available_tricks_test },
            RegisteredTest { name: "APP_CONFIG_LOOKUPS_LIVE", run: tests::app_config::run_app_config_lookups_live_test },
            RegisteredTest { name: "BFENTITYTYPE_CONVERT_STRING_TO_ID_LIVE", run: tests::app_config::run_bfentitytype_convert_string_to_id_live_test },
            RegisteredTest { name: "BFCATEGORY_SET_FROM_STRING_LIST_LIVE", run: tests::app_config::run_bfcategory_set_from_string_list_live_test },
            RegisteredTest { name: "STD_CONTAINERS_LIVE", run: tests::std_containers::run_std_containers_live_test },
            RegisteredTest { name: "STD_CONTAINERS_BASIC_STRING_5_LIVE", run: tests::std_containers::run_std_containers_basic_string_5_live_test },
            RegisteredTest { name: "STD_VECTORS_LIVE", run: tests::std_vectors::run_std_vectors_live_test },
            RegisteredTest { name: "STD_VECTORS_STAGE26_LIVE", run: tests::std_vectors::run_std_vectors_stage26_live_test },
            RegisteredTest { name: "STD_VECTORS_COPY4_UNCHECKED_LIVE", run: tests::std_vectors::run_std_vectors_copy4_unchecked_live_test },
            RegisteredTest { name: "STD_VECTORS_COPY4_MEMMOVE_LIVE", run: tests::std_vectors::run_std_vectors_copy4_memmove_live_test },
            RegisteredTest { name: "STD_VECTORS_WORD_ASSIGN_LIVE", run: tests::std_vectors::run_std_vectors_word_assign_live_test },
            RegisteredTest { name: "STD_VECTORS_SLOT_TYPE_INSERT_N_LIVE", run: tests::std_vectors::run_std_vectors_slot_type_insert_n_live_test },
            RegisteredTest { name: "STD_VECTORS_SLOT_TYPE_RESIZE_LIVE", run: tests::std_vectors::run_std_vectors_slot_type_resize_live_test },
            RegisteredTest { name: "STD_VECTORS_POD_INIT_LIVE", run: tests::std_vectors::run_std_vectors_pod_init_live_test },
            RegisteredTest { name: "STD_TREES_LIVE", run: tests::std_trees::run_std_trees_live_test },
            RegisteredTest { name: "STD_TREES_STAGE26_LIVE", run: tests::std_trees::run_std_trees_stage26_live_test },
            RegisteredTest { name: "STD_TREES_STRING_MAP_FIND_LIVE", run: tests::std_trees::run_std_trees_string_map_find_live_test },
            RegisteredTest { name: "STD_TREES_STRING_MAP_LOWER_BOUND_LIVE", run: tests::std_trees::run_std_trees_string_map_lower_bound_live_test },
            RegisteredTest { name: "STD_TREES_BFMAP_TREE_CTOR_LIVE", run: tests::std_trees::run_std_trees_bfmap_tree_ctor_live_test },
            RegisteredTest { name: "STD_TREES_DISTANCE_LIVE", run: tests::std_trees::run_std_trees_distance_live_test },
            RegisteredTest { name: "STD_TREES_MAP_STRING_WORD_INSERT_LIVE", run: tests::std_trees::run_std_trees_map_string_word_insert_live_test },
            RegisteredTest { name: "STD_TREES_STRING_WORD_MAP_INSERT_HINT_LIVE", run: tests::std_trees::run_std_trees_string_word_map_insert_hint_live_test },
            RegisteredTest { name: "STD_TREES_STRING_SET_INSERT_LIVE", run: tests::std_trees::run_std_trees_string_set_insert_live_test },
            RegisteredTest { name: "STD_TREES_PTR_SET_INSERT_LIVE", run: tests::std_trees::run_std_trees_ptr_set_insert_live_test },
            RegisteredTest { name: "STD_TREES_ITERATOR_HELPERS_LIVE", run: tests::std_trees::run_std_trees_iterator_helpers_live_test },
            RegisteredTest { name: "STD_TREES_TREE32_BASE_CTOR_LIVE", run: tests::std_trees::run_std_trees_tree32_base_ctor_live_test },
            RegisteredTest { name: "ZTWORLDMGR_ALLOCATED_BY_RUST", run: tests::bfworldmgr::run_ztworldmgr_allocated_by_rust_test },
            RegisteredTest { name: "BFWORLDMGR_LOOKUPS_LIVE", run: tests::bfworldmgr::run_bfworldmgr_lookups_live_test },
            RegisteredTest { name: "BFWORLDMGR_TYPES_MUTATORS_LIVE", run: tests::bfworldmgr::run_bfworldmgr_types_mutators_live_test },
            RegisteredTest { name: "BFWORLDMGR_MEMBERSHIP_LIVE", run: tests::bfworldmgr::run_bfworldmgr_membership_live_test },
            RegisteredTest { name: "BFWORLDMGR_LIFECYCLE_UNLOCKS_LIVE", run: tests::bfworldmgr::run_bfworldmgr_lifecycle_unlocks_live_test },
            RegisteredTest { name: "ZTWORLDMGR_NEEDS_AND_BUILDINGS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_needs_and_buildings_live_test },
            RegisteredTest { name: "ZTWORLDMGR_GAWK_OBJECT_SHOWS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_gawk_object_shows_live_test },
            RegisteredTest { name: "ZTWORLDMGR_PLAY_SHOW_END_SOUND_LIVE", run: tests::bfworldmgr::run_ztworldmgr_play_show_end_sound_live_test },
            RegisteredTest { name: "ZTWORLDMGR_PLAY_TRICK_SOUND_LIVE", run: tests::bfworldmgr::run_ztworldmgr_play_trick_sound_live_test },
            RegisteredTest { name: "ZTWORLDMGR_OBJECT_LIST_OBJECTS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_object_list_objects_live_test },
            RegisteredTest { name: "ZTWORLDMGR_GRANDSTAND_PRICE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_grandstand_price_live_test },
            RegisteredTest { name: "ZTWORLDMGR_SWEEPS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_sweeps_live_test },
            RegisteredTest { name: "ZTWORLDMGR_PLACEMENT_AND_FENCE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_placement_and_fence_live_test },
            RegisteredTest { name: "ZTWORLDMGR_UPDATE_AND_EFFECTS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_update_and_effects_live_test },
            RegisteredTest { name: "ZTWORLDMGR_LISTEN_AND_SOUNDS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_listen_and_sounds_live_test },
            RegisteredTest { name: "ZTWORLDMGR_TRANS_VER_LIVE", run: tests::bfworldmgr::run_ztworldmgr_trans_ver_live_test },
            RegisteredTest { name: "WORLD_SNAPSHOT_HARNESS_LIVE", run: tests::bfworldmgr::run_world_snapshot_harness_live_test },
            RegisteredTest { name: "ZTWORLDMGR_LOAD_COMPARE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_load_compare_live_test },
            RegisteredTest { name: "ZTWORLDMGR_LOAD_TRUNCATED_LIVE", run: tests::bfworldmgr::run_ztworldmgr_load_truncated_live_test },
            RegisteredTest { name: "ZTWORLDMGR_LOAD_TYPES_COMPARE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_load_types_compare_live_test },
            RegisteredTest { name: "ZTWORLDMGR_REAL_ZOO_SWEEPS_LIVE", run: tests::bfworldmgr::run_ztworldmgr_real_zoo_sweeps_live_test },
            RegisteredTest { name: "ZTWORLDMGR_REAL_ZOO_PLACEMENT_AND_FENCE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_real_zoo_placement_and_fence_live_test },
            RegisteredTest { name: "ZTWORLDMGR_REAL_ZOO_UPDATE_AND_MEMBERSHIP_LIVE", run: tests::bfworldmgr::run_ztworldmgr_real_zoo_update_and_membership_live_test },
            RegisteredTest { name: "BFWORLDMGR_LOAD_FUZZ_LIVE", run: tests::bfworldmgr::run_bfworldmgr_load_fuzz_live_test },
            RegisteredTest { name: "ZTWORLDMGR_GAWK_SCENERY_STORE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_gawk_scenery_store_live_test },
            RegisteredTest { name: "ZTWORLDMGR_TYPE_INDEX_AND_UNLOCK_STORE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_type_index_and_unlock_store_live_test },
            RegisteredTest { name: "ZTWORLDMGR_NEEDS_AND_BUILDINGS_STORE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_needs_and_buildings_store_live_test },
            RegisteredTest { name: "ZTWORLDMGR_OBJECT_LISTS_STORE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_object_lists_store_live_test },
            RegisteredTest { name: "ZTWORLDMGR_COUNTER_MAP_STORE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_counter_map_store_live_test },
            RegisteredTest { name: "ZTWORLDMGR_ENTITY_ID_INDEX_LIVE", run: tests::bfworldmgr::run_ztworldmgr_entity_id_index_live_test },
            RegisteredTest { name: "BFPATHFINDER_STORAGE", run: tests::bfpathfinder::run_bfpathfinder_storage_test },
            RegisteredTest { name: "BFPATHFINDER_MAKE_ID", run: tests::bfpathfinder::run_bfpathfinder_make_id_test },
            RegisteredTest { name: "BFPATHFINDER_FAILURE_CACHE", run: tests::bfpathfinder::run_bfpathfinder_failure_cache_test },
            RegisteredTest { name: "BFPATHFINDER_HEAP_GROWTH", run: tests::bfpathfinder::run_bfpathfinder_heap_growth_test },
            RegisteredTest { name: "BFPATHFINDER_LIVE", run: tests::bfpathfinder::run_bfpathfinder_live_test },
            RegisteredTest { name: "BFPATHFINDER_SEARCH", run: tests::bfpathfinder::run_bfpathfinder_search_test },
            RegisteredTest { name: "BFPATHFINDER_GETPATH", run: tests::bfpathfinder::run_bfpathfinder_getpath_test },
            RegisteredTest { name: "BFPATHFINDER_PERF_COMPARE_LIVE", run: tests::bfpathfinder::run_bfpathfinder_perf_compare_live_test },
            RegisteredTest { name: "BFPATHFINDER_RECORDER", run: tests::bfpathfinder::run_bfpathfinder_recorder_test },
            RegisteredTest { name: "ZTAIMGR_UPDATE", run: tests::ztaimgr::run_ztaimgr_update_test },
            RegisteredTest { name: "ZTAIMGR_CREATE", run: tests::ztaimgr::run_ztaimgr_create_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_CONSTRUCT_DESTRUCT", run: tests::ztaimgr::run_ztaimgr_bfaimgr_construct_destruct_test },
            RegisteredTest { name: "ZTAIMGR_INIT_AI_PARAMS", run: tests::ztaimgr::run_ztaimgr_init_ai_params_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_INIT_AI_PARAMS", run: tests::ztaimgr::run_ztaimgr_bfaimgr_init_ai_params_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_INIT", run: tests::ztaimgr::run_ztaimgr_bfaimgr_init_test },
            RegisteredTest { name: "ZTAIMGR_BFAIMGR_CHECK_PATH", run: tests::ztaimgr::run_ztaimgr_bfaimgr_check_path_test },
            RegisteredTest { name: "ZTHABITATMGR_DETOURS_ENABLED", run: tests::zthabitatmgr::run_zthabitatmgr_detours_enabled_test },
            RegisteredTest { name: "ZTHABITATMGR_NAME_HABITAT_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_name_habitat_live_test },
            RegisteredTest { name: "ZTMAINT_UPDATE_FENCE_LIST_LIVE", run: tests::ztmaint::run_ztmaint_update_fence_list_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_DETOURS_ENABLED", run: tests::zthabitatmgr::run_tankexhibit_detours_enabled_test },
            RegisteredTest { name: "ZTVIEWINGAREA_GRID_WRITERS_MATCH_REAL_LIVE", run: tests::ztviewingarea::run_ztviewingarea_grid_writers_live_test },
            RegisteredTest { name: "ZTVIEWINGAREA_DETOURS_ENABLED", run: tests::ztviewingarea::run_ztviewingarea_detours_enabled_test },
            RegisteredTest { name: "ZTVIEWINGAREA_LEAVES_MATCH_REAL", run: tests::ztviewingarea::run_ztviewingarea_leaves_match_real_test },
            RegisteredTest { name: "ZTVIEWINGAREA_RECALCULATE_CHARACTERISTICS_MATCHES_REAL", run: tests::ztviewingarea::run_ztviewingarea_recalculate_characteristics_test },
            RegisteredTest { name: "ZTOBSERVABLEAREA_ADD_TILE_MATCHES_REAL", run: tests::ztviewingarea::run_ztobservablearea_add_tile_test },
            RegisteredTest { name: "ZTVIEWINGAREA_RECALCULATE_OA_MATCHES_REAL", run: tests::ztviewingarea::run_ztviewingarea_recalculate_oa_test },
            RegisteredTest { name: "ZTVIEWINGAREA_CONSTRUCT_DESTRUCT_MATCHES_REAL_LIVE", run: tests::ztviewingarea::run_ztviewingarea_lifecycle_live_test },
            RegisteredTest { name: "ZTVIEWINGAREA_CREATE_OA_MATCHES_REAL_LIVE", run: tests::ztviewingarea::run_ztviewingarea_create_oa_live_test },
            RegisteredTest { name: "ZTHABITATMGR_GET_HABITAT_PTR_LIVE", run: tests::zthabitatmgr::run_habitat_get_habitat_ptr_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_ATTRACTIVENESS_LIVE", run: tests::zthabitatmgr::run_habitat_get_attractiveness_live_test },
            RegisteredTest { name: "ZTHABITAT_HAS_KEEPER_ASSIGNED_LIVE", run: tests::zthabitatmgr::run_habitat_has_keeper_assigned_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_GATE_TILE_OUT_LIVE", run: tests::zthabitatmgr::run_habitat_get_gate_tile_out_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_SHOW_INFO_ID_LIVE", run: tests::zthabitatmgr::run_habitat_get_show_info_id_live_test },
            RegisteredTest { name: "ZTHABITAT_IS_SHOW_STOPPED_LIVE", run: tests::zthabitatmgr::run_habitat_is_show_stopped_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_POPULARITY_LIVE", run: tests::zthabitatmgr::run_habitat_get_popularity_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_POPULARITY_ROUNDING_LIVE", run: tests::zthabitatmgr::run_habitat_get_popularity_rounding_live_test },
            RegisteredTest { name: "ZTHABITAT_DO_TANK_CHECK_LIVE", run: tests::zthabitatmgr::run_habitat_do_tank_check_live_test },
            RegisteredTest { name: "ZTHABITAT_IS_RIGHT_SALINITY_LIVE", run: tests::zthabitatmgr::run_habitat_is_right_salinity_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_IS_RIGHT_SALINITY_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_tankexhibit_is_right_salinity_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_HABITAT_TILES_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_habitat_tiles_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_RECLAIM_TILES_AND_DEPTH_SUITABILITY_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_reclaim_tiles_and_depth_suitability_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_LEAF_GETTERS_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_leaf_getters_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_POSITIONS_AND_MIN_DEPTH_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_positions_and_min_depth_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_COSTS_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_costs_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_CLEAN_WATER_AMOUNT_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_clean_water_amount_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_WATER_LEVEL_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_water_level_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_WATER_PURITY_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_water_purity_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_BASE_TERRAIN_TYPE_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_base_terrain_type_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_DRAIN_TANK_DESTRUCTIVE_BRANCHES_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_drain_tank_destructive_branches_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_BLOCKED_FILL_AND_DRAIN_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_blocked_fill_and_drain_match_real_live_test },
            RegisteredTest { name: "NAMED_GAME_STRINGS_LIVE", run: tests::named_strings::run_named_game_strings_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_CHECK_ENTITIES_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_check_entities_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_FILL_AND_SALINITY_NOOP_BRANCHES_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_fill_and_salinity_noop_branches_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SPARKLES_AND_RIPPLES_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_sparkles_and_ripples_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_ENTITY_SCANS_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_entity_scans_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_WALLS_FILTER_AND_TRANSIENTS_MATCH_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_walls_filter_and_transients_match_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_LEVEL_ALL_TILES_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_level_all_tiles_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_REMOVE_ILLEGAL_ENTITIES_EMPTY_SET_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_remove_illegal_entities_empty_set_matches_real_live_test },
            RegisteredTest { name: "ZTHABITATMGR_DO_SHOW_CHECK_DISPATCHES_TANK_OVERRIDES_LIVE", run: tests::zttankexhibit::run_zthabitatmgr_do_show_check_dispatches_tank_overrides_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SAVE_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_save_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_WATER_CLEAN_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_water_clean_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_LOAD_PROPERTIES_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_load_properties_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_CONFIRM_SELL_OFF_LOAD_IN_PROGRESS_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_confirm_sell_off_load_in_progress_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_IS_SHOW_EXHIBIT_ON_SHOW_TANKS_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_is_show_exhibit_on_show_tanks_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_UPDATE_TANK_INFO_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_update_tank_info_matches_real_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_SET_TANK_HEIGHT_MATCHES_REAL_LIVE", run: tests::zttankexhibit::run_tankexhibit_set_tank_height_matches_real_live_test },
            // The tank tests above leave the zoo changed: the real `setWaterPurity`, `updateTankInfo` and the ripple tests add
            // thousands of ripple entities that nothing removes (the world's entity count goes from 3646 to 15549), which makes
            // every later test that walks the world's entities several times slower (`ZTHABITATMGR_ENTITY_PLACED_SMOKE_LIVE`
            // takes 0.2s on a fresh zoo and 8s after them). A reload is the only thing that clears them: retiring them one by
            // one, or ticking the world, leaves them in the entity array.
            RegisteredTest { name: "RELOAD_TEST_ZOO_AFTER_TANK_TESTS", run: run_reload_test_zoo_test },
            RegisteredTest { name: "ZTHABITAT_LISTEN_SMOKE_LIVE", run: tests::zthabitatmgr::run_habitat_listen_smoke_live_test },
            RegisteredTest {
                name: "ZTHABITAT_SET_IS_SHOW_EXHIBIT_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_is_show_exhibit_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_OWNED_TILES_COUNT_MATCHES_GET_SIZE_LIVE",
                run: tests::zthabitatmgr::run_habitat_owned_tiles_count_matches_get_size_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_SIZE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_size_matches_real_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_VALIDATE_POSITIONS_SMOKE_LIVE", run: tests::zthabitatmgr::run_habitat_validate_positions_smoke_live_test },
            RegisteredTest { name: "ZTHABITAT_RESET_UNIT_AI_SMOKE_LIVE", run: tests::zthabitatmgr::run_habitat_reset_unit_ai_smoke_live_test },
            RegisteredTest {
                name: "ZTHABITAT_ADD_HABITAT_TILES_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_habitat_tiles_roundtrip_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_RECALCULATE_CHARACTERISTICS_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_habitat_recalculate_characteristics_matches_real_live_test },
            RegisteredTest { name: "ZTHABITAT_RECALCULATE_WRONG_WATER_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_habitat_recalculate_wrong_water_matches_real_live_test },
            RegisteredTest { name: "ZTHABITAT_PURITY_ROUNDING_LIVE", run: tests::zthabitatmgr::run_habitat_purity_rounding_live_test },
            RegisteredTest { name: "ZTHABITAT_SURROUNDING_SPACE_TOTAL_LIVE", run: tests::zthabitatmgr::run_habitat_surrounding_space_total_live_test },
            RegisteredTest { name: "ZTHABITAT_UPDATE_SMOKE_LIVE", run: tests::zthabitatmgr::run_habitat_update_smoke_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_UPDATE_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_tankexhibit_update_matches_real_live_test },
            RegisteredTest { name: "ZTHABITAT_SAVE_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_habitat_save_matches_real_live_test },
            RegisteredTest { name: "ZTHABITATMGR_SAVE_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_save_matches_real_live_test },
            RegisteredTest { name: "ZTHABITATMGR_LOAD_MATCHES_REAL_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_load_matches_real_live_test },
            RegisteredTest { name: "ZTHABITATMGR_NAME_LOADED_HABITATS_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_name_loaded_habitats_live_test },
            RegisteredTest { name: "ZTHABITATMGR_ADD_HABITAT_ROUNDTRIP_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_add_habitat_roundtrip_live_test },
            RegisteredTest { name: "ZTHABITATMGR_CREATE_HABITAT_SMOKE_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_create_habitat_smoke_live_test },
            RegisteredTest { name: "ZTHABITATMGR_GET_ZOO_ENTRANCE_TILE_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_get_zoo_entrance_tile_live_test },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_AVERAGE_HABITAT_ATTRACTIVENESS_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_average_habitat_attractiveness_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_NUM_FAMILIES_SPECIES_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_num_families_species_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_NUM_NON_SHOW_NON_WORLD_HABITATS_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_num_non_show_non_world_habitats_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_NONEMPTY_NON_WORLD_HABITATS_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_nonempty_non_world_habitats_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_NEXT_NUM_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_next_num_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_GRANDSTANDS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_grandstands_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_EMPTY_GRANDSTANDS_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_empty_grandstands_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_IS_SHOW_TANK_AND_SPECIES_LIST_MATCH_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_is_show_tank_and_species_list_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_DIRT_TILES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_dirt_tiles_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_CONSTRUCT_SURROUNDING_SPECIES_LIST_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_construct_surrounding_species_list_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_HIGHLIGHT_UNHIGHLIGHT_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_highlight_unhighlight_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_ENTER_NEW_MONTH_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_enter_new_month_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_DECREMENT_HABITAT_NUM_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_decrement_habitat_num_live_test,
            },
            RegisteredTest { name: "ZTHABITATMGR_REPLACE_GATE_SMOKE_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_replace_gate_smoke_live_test },
            RegisteredTest {
                name: "ZTHABITATMGR_HABITAT_TILE_CHANGED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_habitat_tile_changed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_TERRAIN_TILE_CHANGED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_terrain_tile_changed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_SCENERY_ENTITY_CHANGE_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_scenery_entity_change_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_ENTITY_ABOUT_TO_BE_REMOVED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_entity_about_to_be_removed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_ENTITY_REMOVED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_entity_removed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_ENTITY_ABOUT_TO_BE_PLACED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_entity_about_to_be_placed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_ENTITY_PLACED_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_entity_placed_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_TERRAIN_CHANGED_CLUSTER_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_terrain_changed_cluster_smoke_live_test,
            },
            RegisteredTest { name: "ZTHABITATMGR_TERRAIN_CHANGED_ORDER_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_terrain_changed_order_live_test },
            RegisteredTest {
                name: "ZTHABITAT_HILITE_NEIGHBORS_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_hilite_neighbors_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CHECK_AMPHIBIOUS_NEIGHBOR_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_check_amphibious_neighbor_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_UPDATE_AMPHIBIOUS_NEIGHBORS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_update_amphibious_neighbors_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CHECK_SHOW_NEIGHBOR_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_check_show_neighbor_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_UPDATE_SHOW_NEIGHBORS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_update_show_neighbors_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_DO_SHOW_CHECK_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_do_show_check_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_BUILDING_VISIBILITY_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_building_visibility_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CAN_FIND_PATH_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_can_find_path_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CLEAR_PATHFINDING_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_clear_pathfinding_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_ALL_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_all_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_SURROUNDING_SPECIES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_surrounding_species_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_REMOVE_SPECIES_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_remove_species_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_REMOVE_FOOD_TARGET_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_remove_food_target_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ACCEPT_DONATION_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_accept_donation_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SET_DIRTY_CHARACTERISTICS_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_dirty_characteristics_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SET_TIME_LAST_SERVICED_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_time_last_serviced_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_CREATE_EDGE_PAIRS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_create_edge_pairs_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_REMOVE_VIEWING_AREA_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_remove_viewing_area_roundtrip_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_RECREATE_OAS_SMOKE_LIVE", run: tests::zthabitatmgr::run_habitat_recreate_oas_smoke_live_test },
            // ZTHABITAT_RECALCULATE_VIEWING_AREAS is deliberately NOT exercised by its own live test - it's
            // a pure call-through to real vanilla `ZTViewingArea::recalculateCharacteristics` with nothing
            // observable in `ZTHabitat`'s own state to assert against; covered by `DETOURS_ENABLED` only.
            // ZTHABITAT_PATH_PLACED / ZTHABITATMGR_PATH_PLACED / ZTHABITATMGR_PATH_REMOVED are deliberately
            // NOT exercised by a live test - same "no known safe way to exercise this live" reasoning as
            // `ZTHabitatMgr::clear_staff_habitat`/`can_see_habitat_from_building`: they allocate and can
            // permanently mutate real `ZTViewingArea`/path-tile state, and this harness has no existing way
            // to find a real path tile in the loaded save to exercise them against without risking
            // corrupting that save's own path/viewing-area state for later tests. Detoured (byte-for-byte
            // reproducing real vanilla's own call graph adds no new risk over baseline) and covered by
            // `DETOURS_ENABLED`.
            // ZTHABITAT_RESIZE is deliberately NOT exercised by a live test - it's destructive on its own
            // main path (re-tears the habitat's tile ownership down and can destroy the habitat outright
            // via `ZTHabitatMgr::removeHabitat` on the empty-owned-tile path), the same "no synthetic-safe
            // input" class as `fence_placed`/`morph_exhibit`. Detoured (its port composes the already
            // live-verified `add/removeHabitatTiles`/`create_edge_pairs`/`recalculate_viewing_areas` ports
            // plus two real-vanilla call-throughs) and covered by `DETOURS_ENABLED`.
            // ZTHABITAT_TRIGGER_DEATH_ARRIVED is deliberately NOT registered - see
            // `ZTHabitat::trigger_death_arrived`'s own doc comment: its `species_key == 0` branch marks every
            // animal in the habitat with an unidentified "death arrived" flag with no known reader, so the
            // real consequence of exercising it against a live zoo's real animals is unconfirmed.
            // ZTHABITAT_MOVE_GATE_TO_ROUNDTRIP_LIVE is deliberately NOT registered - see
            // `ZTHabitat::move_gate_to`/`move_gate_to_inner`'s own doc comments: the two correctness bugs
            // the earlier crash-captures traced to are fixed (candidate discovery now matches `get_gate`'s
            // own indexing, and a null-habitat-owner guard prevents the unguarded real-vanilla
            // `dirtyHabitatEscapability` deref), but this still isn't detoured - moving a gate mutates real
            // habitat/fence state with no known synthetic-safe candidate to exercise it against, the same
            // "unsafe for automated testing" class as `nameHabitat`/`morphExhibit`.
            // Step 6k batch (zthabitatmgr-implementation-plan.md). Resets/re-derives shared
            // `tank_walk_visited_marker` state on `is_tank()` habitats only.
            RegisteredTest { name: "ZTHABITAT_GET_OUTERMOST_TANK_LIVE", run: tests::zthabitatmgr::run_habitat_get_outermost_tank_live_test },
            // `ZTHabitatMgr::getOutermostTank`'s own `generated.rs` entry was missing a return type
            // (fixed upstream, see `ZTHabitatMgr::get_outermost_tank`'s own doc comment) - now detoured;
            // this remains a smoke test rather than a real-vanilla comparison since it's not yet been
            // upgraded to one.
            RegisteredTest {
                name: "ZTHABITATMGR_GET_OUTERMOST_TANK_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_outermost_tank_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEEDY_NESTED_TANK_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_needy_nested_tank_smoke_live_test,
            },
            RegisteredTest { name: "ZTHABITATMGR_GET_TANK_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_get_tank_live_test },
            RegisteredTest { name: "ZTHABITATMGR_LEADS_TO_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_leads_to_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_GATE_LIVE", run: tests::zthabitatmgr::run_habitat_get_gate_live_test },
            RegisteredTest {
                name: "ZTHABITATMGR_BREAK_AMPHIBIOUS_CONNECTION_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_break_amphibious_connection_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_RECALCULATE_DETERIORATION_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_recalculate_deterioration_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_RECALCULATE_CHARACTERISTICS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_recalculate_characteristics_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_SPECIES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_species_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_REVISE_SPECIES_LIST_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_revise_species_list_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_FOUND_SPECIES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_found_species_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SET_DETERIORATION_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_deterioration_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_MARK_ZOO_EXTERIOR_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_mark_zoo_exterior_matches_real_live_test,
            },
            RegisteredTest { name: "ZTHABITATMGR_UPDATE_SMOKE_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_update_smoke_live_test },
            RegisteredTest {
                name: "ZTHABITAT_BLOCK_SERVICE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_block_service_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CHECK_ENTER_HABITAT_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_check_enter_habitat_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CHECK_EXHIBIT_MORPH_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_check_exhibit_morph_live_test,
            },
            // Step 6o: guest/animal-experience and donation/upkeep leaf getters (see
            // zthabitatmgr-implementation-plan.md).
            RegisteredTest { name: "ZTHABITAT_GET_NUM_KEEPERS_LIVE", run: tests::zthabitatmgr::run_habitat_get_num_keepers_live_test },
            RegisteredTest { name: "ZTHABITAT_IS_BEING_SERVICED_LIVE", run: tests::zthabitatmgr::run_habitat_is_being_serviced_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_ANIMALS_LIVE", run: tests::zthabitatmgr::run_habitat_get_animals_live_test },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_HUNGRY_FOODLESS_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_hungry_foodless_animals_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_GET_NUM_ADULT_ANIMALS_LIVE", run: tests::zthabitatmgr::run_habitat_get_num_adult_animals_live_test },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_ADULT_ANIMALS_BY_SPECIES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_adult_animals_by_species_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_SPECIES_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_species_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_ADULT_GENDER_SPECIES_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_adult_gender_species_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_ANIMAL_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_animal_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_TILE_IN_DIRECTION_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_tile_in_direction_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_CLEAR_TILE_AHEAD_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_clear_tile_ahead_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_CLEAR_TILES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_clear_tiles_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_CLEAR_TILE_FOR_ANIMAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_clear_tile_for_animal_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_CLEAR_TILE_DEFAULT_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_clear_tile_default_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_ADJACENT_CLEAR_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_adjacent_clear_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAREST_CLEAR_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_nearest_clear_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAR_CLEAR_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_near_clear_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAREST_CLEAR_WATER_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_nearest_clear_water_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_LAND_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_land_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_WATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_water_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_UNDERWATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_underwater_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_LAND_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_land_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_WATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_water_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_UNDERWATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_underwater_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_LAND_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_land_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_WATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_water_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_UNDERWATER_TILES_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_underwater_tiles_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_LAND_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_land_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_WATER_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_water_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_UNDERWATER_TILE_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_underwater_tile_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_GATE_TILE_PASS_IN_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_gate_tile_pass_in_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_GATE_TILE_PASS_OUT_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_gate_tile_pass_out_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_BABY_BORN_BONUS_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_baby_born_bonus_live_test,
            },
            // Multi-reimplementation integration stage 32 (zthabitat-additional-functions-plan.md):
            // population/demographics invariants across the population getters over the live zoo. The
            // test mutates only `animal+0x2ac` and restores it, so ordering is otherwise free.
            RegisteredTest {
                name: "ZTHABITAT_POPULATION_METRICS_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_population_metrics_multi_reimpl_live_test,
            },
            // Multi-reimplementation integration stage 33 (zthabitat-additional-functions-plan.md):
            // terrain-passability / clear-tile navigation cross-getter contracts over the live zoo.
            // Read-only: scratch vectors are freed, seeds restored where cross-agreement is asserted.
            RegisteredTest {
                name: "ZTHABITAT_TERRAIN_PASSABILITY_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_terrain_passability_multi_reimpl_live_test,
            },
            // Multi-reimplementation integration stage 34 (zthabitat-additional-functions-plan.md):
            // gate in/out navigation & connectivity contracts (gate resolution, gate-pass
            // membership, gate-out chain continuity vs leadsTo) over the live zoo. Read-only:
            // pass draws advance the shared game RNG, the chain derivations touch only the shared
            // scratch marker each leadsTo call resets itself.
            RegisteredTest {
                name: "ZTHABITAT_GATE_PASS_TRAVERSAL_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_gate_pass_traversal_multi_reimpl_live_test,
            },
            // Multi-reimplementation integration stage 35 (zthabitat-additional-functions-plan.md):
            // multi-layer biome aggregation & subhabitat inheritance cross-getter contracts over the
            // live zoo. Read-only: scratch vectors are freed; the random-draw leg advances the
            // shared game RNG (no restore needed - no cross-draw seed agreement is asserted).
            RegisteredTest {
                name: "ZTHABITAT_BIOME_AGGREGATION_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_biome_aggregation_multi_reimpl_live_test,
            },
            // Multi-reimplementation integration stage 36 (zthabitat-additional-functions-plan.md):
            // keeper service, food management & dirt maintenance across the Stage 20-25 ports over
            // the live zoo. Legs 1/4 and leg 5's decomposition arm need a live ZTKeeper (skipped
            // with explicit summary notes when the save has none); leg 1 snapshot/restores habitat
            // counters + animal alert flags; leg 3 is destructive-with-restore (the food entity's
            // teardown flag bytes) and runs last; the random-membership draws advance the shared
            // game RNG unrestored.
            RegisteredTest {
                name: "ZTHABITAT_KEEPER_MAINTENANCE_FLOW_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_keeper_maintenance_flow_multi_reimpl_live_test,
            },
            // Multi-reimplementation integration stage 37 (zthabitat-additional-functions-plan.md):
            // multi-exhibit topology, shows, portals & manager census across the Stage 26-31 ports
            // over the live zoo. Census/show-topology legs are read-only; leg 3 mutates one live
            // animal's +0x170/+0x234 and restores both (restoration proven by baseline-row
            // equality), running last.
            RegisteredTest {
                name: "ZTHABITATMGR_TOPOLOGY_SHOW_CENSUS_MULTI_REIMPL_LIVE",
                run: tests::zthabitatmgr::run_habitat_topology_show_census_multi_reimpl_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_TRIGGER_KEEPER_ARRIVED_LIVE",
                run: tests::zthabitatmgr::run_habitat_trigger_keeper_arrived_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_ANGRY_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_angry_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_SICK_ANIMALS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_sick_animals_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_AVG_ANIMAL_HAPPINESS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_avg_animal_happiness_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_GET_AMOUNT_KEEPER_FOOD_LIVE", run: tests::zthabitatmgr::run_habitat_get_amount_keeper_food_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_FOOD_TO_LEAVE_LIVE", run: tests::zthabitatmgr::run_habitat_get_food_to_leave_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_NUM_KEEPER_FOOD_TILES_LIVE", run: tests::zthabitatmgr::run_habitat_get_num_keeper_food_tiles_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_SMALLEST_KEEPER_FOOD_LIVE", run: tests::zthabitatmgr::run_habitat_get_smallest_keeper_food_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_NEAREST_KEEPER_FOOD_LIVE", run: tests::zthabitatmgr::run_habitat_get_nearest_keeper_food_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_RANDOM_KEEPER_FOOD_LIVE", run: tests::zthabitatmgr::run_habitat_get_random_keeper_food_live_test },
            RegisteredTest { name: "ZTHABITAT_HAS_BLDG_LIVE", run: tests::zthabitatmgr::run_habitat_has_bldg_live_test },
            RegisteredTest { name: "ZTHABITAT_LIFECYCLE_DETOURS_ENABLED", run: tests::zthabitat_lifecycle::run_habitat_lifecycle_detours_enabled_test },
            RegisteredTest { name: "ZTHABITAT_SEND_EVENT_MATCHES_REAL_LIVE", run: tests::zthabitat_lifecycle::run_habitat_send_event_matches_real_live_test },
            RegisteredTest { name: "ZTHABITAT_GET_EVENTS_MATCHES_REAL_LIVE", run: tests::zthabitat_lifecycle::run_habitat_get_events_matches_real_live_test },
            RegisteredTest {
                name: "ZTHABITAT_PLAY_SHOW_START_SOUND_MATCHES_REAL_LIVE",
                run: tests::zthabitat_lifecycle::run_habitat_play_show_start_sound_matches_real_live_test,
            },
            RegisteredTest { name: "ZTHABITAT_CREATE_NAME_MATCHES_REAL_LIVE", run: tests::zthabitat_lifecycle::run_habitat_create_name_matches_real_live_test },
            RegisteredTest { name: "ZTHABITAT_CONSTRUCTOR_MATCHES_REAL_LIVE", run: tests::zthabitat_lifecycle::run_habitat_constructor_matches_real_live_test },
            RegisteredTest { name: "ALLOC_POISON_REACHES_ORIGINAL_CALLS_LIVE", run: tests::zthabitat_lifecycle::run_alloc_poison_reaches_original_calls_test },
            RegisteredTest { name: "ZTITEM_CONSTRUCTOR", run: tests::record_lifecycle::run_ztitem_constructor_test },
            RegisteredTest { name: "ZTOBSERVABLEAREA_LIFECYCLE", run: tests::record_lifecycle::run_ztobservablearea_lifecycle_test },
            RegisteredTest { name: "ZTSHOWSCRIPT_DESTRUCTOR", run: tests::record_lifecycle::run_ztshowscript_destructor_test },
            RegisteredTest { name: "ZTHABITAT_DELETING_DESTRUCTORS", run: tests::record_lifecycle::run_zthabitat_deleting_destructors_test },
            RegisteredTest { name: "MANAGER_LIFECYCLE_DETOURS_ENABLED", run: tests::manager_lifecycle::run_manager_lifecycle_detours_enabled_test },
            RegisteredTest { name: "BFMGR_DESTRUCTORS", run: tests::manager_lifecycle::run_bfmgr_destructors_test },
            RegisteredTest { name: "MANAGER_CONSTRUCTORS", run: tests::manager_lifecycle::run_manager_constructors_test },
            RegisteredTest { name: "ZTHABITATMGR_CONSTRUCTOR", run: tests::manager_lifecycle::run_zthabitatmgr_constructor_test },
            RegisteredTest { name: "ZTHABITATMGR_INSTANTIATE", run: tests::manager_lifecycle::run_zthabitatmgr_instantiate_test },
            RegisteredTest { name: "BFMAP_CONSTRUCTOR_LIVE", run: tests::manager_lifecycle::run_bfmap_constructor_live_test },
            RegisteredTest { name: "BFMAP_DESTRUCTOR_LIVE", run: tests::manager_lifecycle::run_bfmap_destructor_live_test },
            RegisteredTest { name: "BFMGR_LOOKUP_CREATE_LIVE", run: tests::manager_lifecycle::run_bfmgr_lookup_create_live_test },
            RegisteredTest { name: "BFWORLDMGR_LIFECYCLE", run: tests::manager_lifecycle::run_bfworldmgr_lifecycle_test },
            RegisteredTest { name: "ZTWORLDMGR_LIFECYCLE", run: tests::manager_lifecycle::run_ztworldmgr_lifecycle_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_DESTRUCTOR", run: tests::manager_lifecycle::run_ztsoundscape_destructor_test },
            RegisteredTest {
                name: "ZTHABITATMGR_CREATE_WORLD_HABITAT_FROM_FIELDS_LIVE",
                run: tests::zthabitat_lifecycle::run_zthabitatmgr_create_world_habitat_from_fields_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CREATE_WORLD_HABITAT_GRID_RESIZE_LIVE",
                run: tests::zthabitat_lifecycle::run_zthabitatmgr_create_world_habitat_grid_resize_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SEND_MAINT_WORKER_CLEANUP_EVENTS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_send_maint_worker_cleanup_events_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_SICKLY_ANIMALS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_sickly_animals_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_UNDESIRABLE_SCENERY_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_undesirable_scenery_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SET_ANIMAL_CONDITIONS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_animal_conditions_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_CHECK_ESCAPABILITY_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_check_escapability_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SET_NAME_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_set_name_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_VIEWING_AREAS_WITH_GUESTS_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_viewing_areas_with_guests_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_SICKLY_ANIMALS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_num_sickly_animals_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAREST_SICK_ANIMAL_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_nearest_sick_animal_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_EGG_SERVICE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_egg_service_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAREST_DIRT_PILE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_nearest_dirt_pile_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SUITABILITY_GETTERS_MATCH_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_suitability_getters_match_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SPECIES_RATING_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_species_rating_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_CREATE_VIEWING_AREAS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_create_viewing_areas_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_EDGE_TILES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_edge_tiles_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NEAREST_VIEWING_AREA_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_nearest_viewing_area_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_VIEWING_AREA_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_random_viewing_area_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTTANKEXHIBIT_SET_TANK_HEIGHT_MARKS_VIEWING_AREAS_LIVE",
                run: tests::zthabitatmgr::run_tank_set_tank_height_marks_viewing_areas_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_VIEWING_AREA_STORE_HAS_NO_STALE_ENTRIES",
                run: tests::zthabitatmgr::run_habitat_viewing_area_store_has_no_stale_entries_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SUITABILITY_STORE_HAS_NO_STALE_ENTRIES",
                run: tests::zthabitatmgr::run_habitat_suitability_store_has_no_stale_entries_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_NEIGHBOUR_STORE_HAS_NO_STALE_ENTRIES",
                run: tests::zthabitatmgr::run_habitat_neighbour_store_has_no_stale_entries_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_NEEDS_SHOW_KEEPER_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_needs_show_keeper_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_IS_TANK_LIVE",
                run: tests::zthabitatmgr::run_habitat_is_tank_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_HAS_PORTAL_ANIMAL_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_has_portal_animal_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_TILES_COPY_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_tiles_copy_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_IS_SHOW_NEIGHBOR_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_is_show_neighbor_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_NEIGHBOR_QUERIES_MATCH_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_neighbor_queries_match_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_MOST_SUITABLE_HABITAT_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_most_suitable_habitat_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_FIND_BEST_RATING_NEAR_TIE_LIVE",
                run: tests::zthabitatmgr::run_find_best_rating_near_tie_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_NEEDS_SERVICE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_needs_service_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_NUM_ANIMALS_BY_SPECIES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_get_num_animals_by_species_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_RANDOM_HUNGRY_ANIMAL_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_get_random_hungry_animal_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GENERATE_FACES_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_generate_faces_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_HABITAT_RATING_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_get_habitat_rating_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_after_entity_change_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_scenario_goal_eval06_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_SHOW_PORTAL_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_add_show_portal_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_GET_SHOW_PORTAL_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_get_show_portal_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_UPDATE_PORTALS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_update_portals_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADD_TO_BUILDING_LIST_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_add_to_building_list_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_ADDITIONAL_SCENERY_SUITABILITY_CHANGE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_additional_scenery_suitability_change_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_NEXT_FENCE_PAIR_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_next_fence_pair_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_GET_MERGE_TANK_WALLS_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_get_merge_tank_walls_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_REMOVE_HABITAT_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_remove_habitat_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_CHECK_GATE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_check_gate_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_UPDATE_NEIGHBORS_FROM_TILE_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_update_neighbors_from_tile_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_REMOVE_FROM_ALL_VAS_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_remove_from_all_vas_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_PATH_REMOVED_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_path_removed_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_PATH_PLACED_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_habitat_path_placed_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_PATH_PLACED_MATCHES_REAL_LIVE",
                run: tests::zthabitatmgr::run_zthabitatmgr_path_placed_matches_real_live_test,
            },
            RegisteredTest {
                name: "ZTHABITAT_REMOVE_VIEWING_AREAS_ROUNDTRIP_LIVE",
                run: tests::zthabitatmgr::run_habitat_remove_viewing_areas_roundtrip_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_FORMAT_HABITAT_MESSAGE_LIVE",
                run: tests::zthabitatmgr::run_format_habitat_message_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_FIND_BETTER_GATES_FOR_NEIGHBORS_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_find_better_gates_for_neighbors_smoke_live_test,
            },
            RegisteredTest {
                name: "ZTHABITATMGR_UPDATE_GATES_SMOKE_LIVE",
                run: tests::zthabitatmgr::run_update_gates_smoke_live_test,
            },
            // ZTHABITATMGR_FENCE_REPLACED is deliberately NOT exercised by a live test - it calls
            // `check_exhibit_morph` unconditionally, whose own `morph_exhibit` happy path can destroy and
            // recreate a tank-mismatched real habitat in place (see `ZTHabitatMgr::fence_replaced`'s own doc
            // comment and this file's own `morphExhibit` deferral notes) - same "no known safe way to
            // exercise this live" reasoning as `ZTHabitatMgr::clear_staff_habitat`. Detoured (byte-for-byte
            // reproducing real vanilla's own call graph adds no new risk over baseline) and covered by
            // `DETOURS_ENABLED`.
            // Destructive/irreversible - must stay last among the ZTHABITAT_*/ZTHABITATMGR_* entries
            // (see its own doc comment): empties exactly one real habitat's owned-tile list.
            RegisteredTest { name: "ZTHABITAT_REMOVE_HABITAT_TILES_LIVE", run: tests::zthabitatmgr::run_habitat_remove_habitat_tiles_live_test },
            // Diagnosing a real save-corruption report: round-trips whatever real show-script data
            // run_load_live_zoo just populated (not synthetic data) through encode_mgr/load_mgr directly -
            // run first, before any other live_zoo_tests entry (several add/mutate scripts) can change the
            // as-loaded state being diffed.
            RegisteredTest { name: "ZTSHOWSCRIPTMGR_REAL_ZOO_ROUNDTRIP_LIVE", run: tests::ztshowscriptmgr::run_ztshowscriptmgr_real_zoo_roundtrip_live_test },
            RegisteredTest { name: "ZTSHOWMGR_REAL_ZOO_STORE_CONSISTENCY_LIVE", run: tests::ztshowmgr::run_ztshowmgr_real_zoo_store_consistency_live_test },
            RegisteredTest { name: "ZTSHOW_PENDING_SCRIPT_TREE_REAL_ZOO_INTEGRITY_LIVE", run: tests::ztshow::run_ztshow_species_tree_real_zoo_integrity_live_test },
            RegisteredTest { name: "ZTSHOWINFO_REAL_SAVE_LOAD_BYTE_COUNT_LIVE", run: tests::ztshow::run_ztshowinfo_real_save_load_byte_count_live_test },
            RegisteredTest { name: "ZTRESEARCHMGR_REAL_ZOO_SAVE_ROUNDTRIP_LIVE", run: tests::ztresearch::run_ztresearchmgr_real_zoo_save_roundtrip_live_test },
            RegisteredTest { name: "ZTRESEARCHMGR_LOAD_BRANCHES_LIVE", run: tests::ztresearch::run_ztresearchmgr_load_branches_live_test },
            RegisteredTest { name: "ZTRESEARCHMGR_LOAD_BRANCHES_PARSE_FAILURE", run: tests::ztresearch::run_ztresearchmgr_load_branches_parse_failure_test },
            // Order-independent: none of these three mutates real vanilla memory (marketing's real
            // singleton round-trips its own reimplemented state; award/thought read real vanilla memory
            // read-only and only ever mutate their own independent Rust-side stores, reset back to empty
            // afterward where relevant).
            RegisteredTest { name: "ZTMARKETINGMGR_LOAD_CONFIGURATIONS", run: tests::ztmarketing::run_marketingmgr_load_configurations_test },
            RegisteredTest { name: "ZTMARKETINGMGR_REAL_ZOO_SAVE_LOAD_ROUNDTRIP_LIVE", run: tests::ztmarketing::run_ztmarketingmgr_real_zoo_save_load_roundtrip_live_test },
            RegisteredTest { name: "ZTAWARDMGR_REAL_ZOO_SAVE_LOAD_ROUNDTRIP_LIVE", run: tests::ztawardmgr::run_ztawardmgr_real_zoo_save_load_roundtrip_live_test },
            RegisteredTest { name: "ZTTHOUGHTMGR_REAL_ZOO_SAVE_ROUNDTRIP_LIVE", run: tests::ztthoughtmgr::run_ztthoughtmgr_real_zoo_save_roundtrip_live_test },
            // Risk-sequenced: update() first (trivial scalar logic), then recalculate_characteristics()
            // (in-place map mutation, no vector resize), then the category-map node-layout live check,
            // then init() last (the only vector-resize path).
            RegisteredTest { name: "ZTMEGATILEMGR_UPDATE", run: tests::ztmegatilemgr::run_megatilemgr_update_test },
            RegisteredTest { name: "ZTMEGATILEMGR_RECALCULATE_CHARACTERISTICS", run: tests::ztmegatilemgr::run_megatilemgr_recalculate_characteristics_test },
            RegisteredTest { name: "ZTMEGATILE_CATEGORY_MAP_LAYOUT", run: tests::ztmegatilemgr::run_megatile_category_map_layout_test },
            RegisteredTest { name: "ZTMEGATILEMGR_INIT", run: tests::ztmegatilemgr::run_megatilemgr_init_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_PIECE_VECTOR", run: tests::ztadvterrainmgr::run_ztadvterrainmgr_piece_vector_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_SET_AUX_IMAGE_LIVE", run: tests::ztadvterrainmgr::run_ztadvterrainmgr_set_aux_image_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_START", run: tests::ztadvterrainmgr::run_ztadvterrainmgr_start_test },
            RegisteredTest { name: "ZTADVTERRAINMGR_UPDATE", run: tests::ztadvterrainmgr::run_ztadvterrainmgr_update_test },
            RegisteredTest { name: "ZTGUEST_MEGATILE_METHODS_LIVE", run: tests::ztguest::run_ztguest_megatile_methods_live_test },
            RegisteredTest { name: "ZTSCENARIOSIMPLEGOAL_EVAL_AWARD_COUNT", run: tests::ztscenariosimplegoal::run_ztscenariosimplegoal_eval_award_count_test },
            RegisteredTest { name: "ZTSCENARIO_AWARD_TRIGGER_TO_EVAL", run: tests::ztscenariosimplegoal::run_ztscenario_award_trigger_eval_test },
            RegisteredTest { name: "ZTAWARDMGR_SHOW_AWARDS", run: tests::ztawardmgr::run_awardmgr_show_awards_test },
            RegisteredTest { name: "ZTSCENARIO_DETOURS_ENABLED", run: tests::ztscenariosimplegoal::run_ztscenario_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIO_SHOW_INCOME_REAL_VS_PORT", run: tests::ztscenariosimplegoal::run_ztscenario_show_income_test },
            RegisteredTest { name: "ZTSCENARIO_SHOW_TRICKS_REAL_VS_PORT", run: tests::ztscenariosimplegoal::run_ztscenario_show_tricks_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_DETOURS_ENABLED", run: tests::ztscenarioeval::run_ztscenarioeval_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_REAL_VS_PORT", run: tests::ztscenarioeval::run_ztscenarioeval_real_vs_port_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_EVAL02_OOB_ARGB", run: tests::ztscenarioeval::run_ztscenarioeval_eval02_oob_argb_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_EVAL10_UI_REAL_VS_PORT", run: tests::ztscenarioeval::run_ztscenarioeval_eval10_ui_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_EVAL11_LISTBOX_REAL_VS_PORT", run: tests::ztscenarioeval::run_ztscenarioeval_eval11_listbox_test },
            RegisteredTest { name: "ZTSCENARIOEVAL_RESEARCH_REAL_VS_PORT", run: tests::ztscenarioeval::run_ztscenarioeval_research_test },
            RegisteredTest { name: "ZTRESEARCHMGR_IS_COMPLETED_REAL_VS_PORT", run: tests::ztscenarioeval::run_ztresearchmgr_is_completed_test },
            RegisteredTest { name: "ZTSCENARIOGOALS_DETOURS_ENABLED", run: tests::ztscenariogoals::run_ztscenariogoals_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOGOALS_SIMPLE_CTOR_REAL_VS_PORT", run: tests::ztscenariogoals::run_ztscenariogoals_simple_ctor_test },
            RegisteredTest { name: "ZTSCENARIOGOALS_GROUP_CTOR_REAL_VS_PORT", run: tests::ztscenariogoals::run_ztscenariogoals_group_ctor_test },
            RegisteredTest { name: "ZTSCENARIOGOALS_TIMER_CTOR_REAL_VS_PORT", run: tests::ztscenariogoals::run_ztscenariogoals_timer_ctor_test },
            RegisteredTest { name: "ZTSCENARIOGOALS_DESTRUCTORS", run: tests::ztscenariogoals::run_ztscenariogoals_destructors_test },
            RegisteredTest { name: "ZTSCENARIOSTATE_DETOURS_ENABLED", run: tests::ztscenariostate::run_ztscenariostate_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOSTATE_SIMPLE_REAL_VS_PORT", run: tests::ztscenariostate::run_ztscenariostate_simple_test },
            RegisteredTest { name: "ZTSCENARIOSTATE_GROUP_REAL_VS_PORT", run: tests::ztscenariostate::run_ztscenariostate_group_test },
            RegisteredTest { name: "ZTSCENARIOSTATE_TIMER_REAL_VS_PORT", run: tests::ztscenariostate::run_ztscenariostate_timer_test },
            RegisteredTest { name: "ZTSCENARIOSTATE_SAVE_LOAD_REAL_VS_PORT", run: tests::ztscenariostate::run_ztscenariostate_save_load_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_DETOURS_ENABLED", run: tests::ztscenariotriggers::run_ztscenariotriggers_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_MESSAGES_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_messages_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_CASH_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_cash_test },
            RegisteredTest { name: "FLUENT_SCENARIO_MONEY_LIVE", run: tests::fluent_arguments::run_fluent_scenario_money_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_AWARD_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_award_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_AVAILABILITY_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_availability_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_UI_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_ui_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_CLICK_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_click_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_UNLOCK_ENTITY_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_unlock_entity_test },
            RegisteredTest { name: "ZTSCENARIOTRIGGERS_SELL_RESEARCH_REAL_VS_PORT", run: tests::ztscenariotriggers::run_ztscenariotriggers_sell_research_test },
            RegisteredTest { name: "BFSCENARIOMGR_DETOURS_ENABLED", run: tests::bfscenariomgr::run_bfscenariomgr_detours_enabled_test },
            RegisteredTest { name: "BFSCENARIOMGR_CONSTRUCTOR_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_constructor_test },
            RegisteredTest { name: "BFSCENARIOMGR_STATE_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_state_test },
            RegisteredTest { name: "BFSCENARIOMGR_UPDATE_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_update_test },
            RegisteredTest { name: "BFSCENARIOMGR_END_SCENARIO_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_end_scenario_test },
            RegisteredTest { name: "BFSCENARIOMGR_UNLOCK_ALL_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_unlock_all_test },
            RegisteredTest { name: "BFSCENARIOMGR_LOAD_SCENARIO_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_load_scenario_test },
            RegisteredTest { name: "BFSCENARIOMGR_SAVE_LOAD_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_save_load_test },
            RegisteredTest { name: "BFSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_destructor_test },
            RegisteredTest { name: "BFSCENARIOMGR_LIFECYCLE_REAL_VS_PORT", run: tests::bfscenariomgr::run_bfscenariomgr_lifecycle_test },
            RegisteredTest { name: "BFSCENARIOMGR_STAGE14_QUERIES_LIVE", run: tests::bfscenariomgr::run_bfscenariomgr_stage14_queries_test },
            RegisteredTest { name: "ZTSCENARIOMGR_DETOURS_ENABLED", run: tests::ztscenariomgr::run_ztscenariomgr_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::ztscenariomgr::run_ztscenariomgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTSCENARIOMGR_CASH_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_cash_test },
            RegisteredTest { name: "ZTSCENARIOMGR_CONFIG_GETTERS_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_config_getters_test },
            RegisteredTest { name: "ZTSCENARIOMGR_BEGIN_RESUME_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_begin_resume_test },
            RegisteredTest { name: "ZTSCENARIOMGR_PREPARE_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_prepare_test },
            RegisteredTest { name: "ZTSCENARIOMGR_DESTRUCTOR_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_destructor_test },
            RegisteredTest { name: "ZTSCENARIOMGR_END_SCENARIO_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_end_scenario_test },
            RegisteredTest { name: "ZTSCENARIOMGR_END_SCENARIO_UNLOCK_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_end_scenario_unlock_test },
            RegisteredTest { name: "ZTSCENARIOMGR_END_SCENARIO_STOP_GAME_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_end_scenario_stop_game_test },
            RegisteredTest { name: "ZTSCENARIOMGR_COMMON_SETUP_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_common_setup_test },
            RegisteredTest { name: "ZTSCENARIOMGR_BEGIN_SCENARIO_REAL_VS_PORT", run: tests::ztscenariomgr::run_ztscenariomgr_begin_scenario_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_DETOURS_ENABLED", run: tests::ztscenariodisplay::run_ztscenariodisplay_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_TEXT_REAL_VS_PORT", run: tests::ztscenariodisplay::run_ztscenariodisplay_text_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_DISPLAY_GOAL_REAL_VS_PORT", run: tests::ztscenariodisplay::run_ztscenariodisplay_display_goal_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_SET_ICONS_REAL_VS_PORT", run: tests::ztscenariodisplay::run_ztscenariodisplay_set_icons_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_MULTI_TRIGGER_REAL_VS_PORT", run: tests::ztscenariodisplay::run_ztscenariodisplay_multi_trigger_test },
            RegisteredTest { name: "ZTSCENARIODISPLAY_RESTORE_UI_REAL_VS_PORT", run: tests::ztscenariodisplay::run_ztscenariodisplay_restore_ui_test },
            RegisteredTest { name: "ZTSCENARIOUITRIGGERS_DETOURS_ENABLED", run: tests::ztscenariouitriggers::run_ztscenariouitriggers_detours_enabled_test },
            RegisteredTest { name: "ZTSCENARIOUITRIGGERS_CHECK_AND_CLICK_REAL_VS_PORT", run: tests::ztscenariouitriggers::run_ztscenariouitriggers_check_and_click_test },
            RegisteredTest { name: "ZTSCENARIOUITRIGGERS_GRAY_HIDE_REAL_VS_PORT", run: tests::ztscenariouitriggers::run_ztscenariouitriggers_gray_hide_test },
            RegisteredTest { name: "ZTSCENARIOUITRIGGERS_HANDLE_ELE_DISABLE_REAL_VS_PORT", run: tests::ztscenariouitriggers::run_ztscenariouitriggers_handle_ele_disable_test },
            RegisteredTest { name: "ZTMAPVIEW_CHECK_TANK_PLACEMENT_REAL_VS_PORT", run: tests::ztmapview::run_ztmapview_check_tank_placement_test },
            RegisteredTest { name: "ZTMAPVIEW_TEMP_ENTITIES_LIVE", run: tests::ztmapview::run_ztmapview_temp_entities_live_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE2_CONTAINERS_AND_UNDO_LIVE", run: tests::ztmapview::run_ztmapview_stage2_containers_and_undo_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE3_PLACEMENT_CHECKS_LIVE", run: tests::ztmapview::run_ztmapview_stage3_placement_checks_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE4_PLACEMENT_PREVIEW_LIVE", run: tests::ztmapview::run_ztmapview_stage4_placement_preview_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE5_FENCES_AND_HABITATS_LIVE", run: tests::ztmapview::run_ztmapview_stage5_fences_and_habitats_test },
        // ZTShowScriptMgr/ZTShow live coverage: all three need a real, loaded zoo - Group 1
        // (ADD_SCRIPT/CHECK_PENDING_SCRIPTS) needs a live GLOBAL_ZTGameMgr for GET_DATE, Groups 2/3
        // need real GLOBAL_ZTHabitatMgr/GLOBAL_ZTWorldMgr data.
        //
        // Harness wiring: `openzt-test-dll`'s DllMain calls `openztlib::reimplementation_tests::init()`
        // directly and never runs `lib.rs`'s production boot cascade, so the only detours in this
        // harness are the ones this file's own `init()` installs - no per-module detour (`ztshow`,
        // `ztshowscriptmgr`, `ztawardmgr`, `ztthoughtmgr`, `ztmegatilemgr`, ...) exists unless that
        // includes it. The ZTShowScriptMgr/ZTShow detours are installed unconditionally near the top
        // of this file's `init()` (alongside `research_save_reimplementation`/
        // `marketing_save_reimplementation`), not gated behind `run_load_live_zoo`.
        //
        // `SHOW_AWARDS` is compared through a `retour` trampoline (`call_real`); only
        // `ztawardmgr::show_awards_detour::init` is installed from that module, deliberately *not* the whole
        // `ztawardmgr::init`, which would also hook `ADD_AWARD`/`GET_AWARD`/`SAVE`/`LOAD`/`START` and
        // break the three other award tests' use of `.original()` for real-vanilla comparison.
            RegisteredTest { name: "ZTSHOWINFO_ADD_SCRIPT_CHECK_PENDING_SCRIPTS_LIVE", run: tests::ztshow::run_ztshowinfo_add_script_check_pending_scripts_live_test },
            RegisteredTest { name: "ZTSHOWINFO_ADD_SCRIPT_NEW_ENTRY_LIVE", run: tests::ztshow::run_ztshowinfo_add_script_new_entry_live_test },
            RegisteredTest { name: "ZTSHOWINFO_PENDING_SCRIPT_TREE_STRESS_LIVE",run: tests::ztshow::run_ztshowinfo_species_tree_stress_live_test },
            RegisteredTest { name: "ZTSHOWINFO_PENDING_SCRIPT_TREE_INSERT_REAL_VS_PORT", run: tests::ztshow::run_ztshowinfo_species_tree_insert_test },
            RegisteredTest { name: "ZTSHOW_CHECK_OWNING_HABITAT_LIVE", run: tests::ztshow::run_ztshow_check_owning_habitat_live_test },
            RegisteredTest { name: "ZTSHOW_EVENT_SENDS_REAL_VS_PORT", run: tests::ztshow_events::run_ztshow_event_sends_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_SCORES_REAL_VS_PORT", run: tests::ztshow_events::run_ztshow_scores_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_ABOUT_TO_START_REAL_VS_PORT", run: tests::ztshow_events::run_ztshow_about_to_start_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_CLEAR_UNIT_GOALS_REAL_VS_PORT", run: tests::ztshow_events::run_ztshow_clear_unit_goals_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_NUM_ITEMS_REAL_VS_PORT", run: tests::ztshow_events::run_ztshow_num_items_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_TRICK_EVENT_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_trick_event_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_DO_CURRENT_ITEM_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_do_current_item_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_VALIDATE_ITEM_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_validate_item_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_CURRENT_ITEM_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_current_item_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_RUN_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_run_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_STOP_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_stop_real_vs_port_test },
            RegisteredTest { name: "ZTSHOW_UPDATE_REAL_VS_PORT", run: tests::ztshow_tick::run_ztshow_update_real_vs_port_test },
            RegisteredTest { name: "ZTSHOWINFO_SCHEDULE_FREQUENCY_LIVE", run: tests::ztshowinfo::run_ztshowinfo_schedule_frequency_live_test },
            RegisteredTest { name: "ZTSHOWINFO_KEEPER_PREDICATES_LIVE", run: tests::ztshowinfo::run_ztshowinfo_keeper_predicates_live_test },
            RegisteredTest { name: "ZTSHOWINFO_CREATE_DEFAULT_SCRIPT_LIVE", run: tests::ztshowinfo::run_ztshowinfo_create_default_script_live_test },
            RegisteredTest { name: "ZTSHOWINFO_CHECK_UNIT_LIVE", run: tests::ztshowinfo::run_ztshowinfo_check_unit_live_test },
            RegisteredTest { name: "ZTSHOWINFO_CLEAR_PENDING_SCRIPT_TREE_LIVE", run: tests::ztshowinfo::run_ztshowinfo_clear_species_tree_live_test },
            RegisteredTest { name: "ZTSHOWINFO_ADD_UNIT_LIVE", run: tests::ztshowinfo::run_ztshowinfo_add_unit_live_test },
            RegisteredTest { name: "ZTSHOWINFO_GATHER_UNITS_LIVE", run: tests::ztshowinfo::run_ztshowinfo_gather_units_live_test },
            RegisteredTest { name: "ZTSHOWINFO_ENTER_NEW_MONTH_LIVE", run: tests::ztshowinfo::run_ztshowinfo_enter_new_month_live_test },
            RegisteredTest { name: "ZTSHOWINFO_UPDATE_LIVE", run: tests::ztshowinfo::run_ztshowinfo_update_live_test },
            RegisteredTest { name: "ZTSHOW_GROUP3_TRICK_LIVE", run: tests::ztshow::run_ztshow_group3_trick_live_test },
            RegisteredTest { name: "ZTSHOWUI_FILL_TRICK_LISTS_LIVE", run: tests::ztshowui::run_ztshowui_fill_trick_lists_live_test },
            RegisteredTest { name: "ZTSHOWUI_COPY_LIST_SATISFACTION_LIVE", run: tests::ztshowui::run_ztshowui_copy_list_satisfaction_live_test },
            RegisteredTest { name: "ZTSHOWSCRIPT_CTOR_REGISTRATION_LIVE", run: tests::ztshowscriptmgr::run_ztshowscript_ctor_registration_live_test },
            RegisteredTest { name: "ZTSHOW_LIFECYCLE_LIVE", run: tests::ztshow_lifecycle::run_ztshow_lifecycle_live_test },
            RegisteredTest { name: "ZTSHOW_SAVE_LOAD_LIVE", run: tests::ztshow_lifecycle::run_ztshow_save_load_live_test },
            RegisteredTest { name: "ZTSHOW_TICK_LIVE", run: tests::ztshow_tick::run_ztshow_tick_live_test },
            RegisteredTest { name: "BFENTITY_LOAD", run: tests::bfentity_io::run_bfentity_load_test },
            RegisteredTest { name: "BFUNIT_STANDALONE_LAYOUT_LIVE", run: tests::bfunit::run_bfunit_standalone_layout_test },
            RegisteredTest { name: "BFUNIT_GET_MOVE_ANIM_SPEED", run: tests::bfunit::run_bfunit_get_move_anim_speed_test },
            RegisteredTest { name: "BFUNIT_GET_MOVE_ANIM_SYMBOL", run: tests::bfunit::run_bfunit_get_move_anim_symbol_test },
            RegisteredTest { name: "ZTAIMGR_F_SET_BASE_F_REAL_UNIT_LIVE", run: tests::real_unit::run_f_set_base_f_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_WITH_BASE_F_REAL_UNIT_LIVE", run: tests::real_unit::run_f_play_with_base_f_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_LIVE", run: tests::real_unit::run_f_play_live_test },
            RegisteredTest { name: "ZTAIMGR_F_DUST_BALL_REAL_UNIT_LIVE", run: tests::real_unit::run_f_dust_ball_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SPECIAL_F_REAL_UNIT_LIVE", run: tests::real_unit::run_f_play_special_f_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_MOVE_REAL_UNIT_LIVE", run: tests::real_unit::run_f_move_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_PLAY_SET_PROB_REAL_UNIT_LIVE", run: tests::real_unit::run_f_play_set_prob_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_F_RANDOM_WALK_REAL_UNIT_LIVE", run: tests::real_unit::run_f_random_walk_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_TARGET_LIST_REAL_UNIT_LIVE", run: tests::real_unit::run_target_list_real_unit_test },
            RegisteredTest { name: "BFUNIT_STOP_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_stop_real_unit_test },
            RegisteredTest { name: "BFUNIT_SET_MOVING_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_set_moving_real_unit_test },
            RegisteredTest { name: "BFUNIT_CLEAR_GOAL_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_clear_goal_real_unit_test },
            RegisteredTest { name: "BFUNIT_QUERIES_LIVE", run: tests::bfunit_queries::run_bfunit_queries_live_test },
            RegisteredTest { name: "BFUNIT_QUERIES_PERF_LIVE", run: tests::bfunit_queries::run_bfunit_queries_perf_live_test },
            RegisteredTest { name: "BFUNIT_ANIM_GETTERS_LIVE", run: tests::bfunit_queries::run_bfunit_anim_getters_live_test },
            RegisteredTest { name: "BFUNIT_PLAYBACK_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_playback_real_unit_test },
            RegisteredTest { name: "BFUNIT_AMBIENT_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_ambient_real_unit_test },
            RegisteredTest { name: "BFUNIT_HEIGHT_REAL_UNIT_LIVE", run: tests::real_unit::run_bfunit_height_real_unit_test },
            RegisteredTest { name: "BFUNIT_CONSTRUCT_DESTRUCT_LIVE", run: tests::bfunit_lifecycle::run_bfunit_construct_destruct_test },
            RegisteredTest { name: "ENTITY_DTORS", run: tests::entity_destructors::run_entity_dtors_test },
            RegisteredTest { name: "BFUNIT_INIT_LIVE", run: tests::bfunit_lifecycle::run_bfunit_init_test },
            RegisteredTest { name: "BFUNIT_MORPH_LIVE", run: tests::bfunit_lifecycle::run_bfunit_morph_test },
            RegisteredTest { name: "BFUNIT_SAVE_LOAD_LIVE", run: tests::bfunit_lifecycle::run_bfunit_save_load_test },
            RegisteredTest { name: "BFUNIT_LOAD_MOVE_LAYOUTS_LIVE", run: tests::bfunit_lifecycle::run_bfunit_load_move_layouts_test },
            RegisteredTest { name: "BFUNIT_MAP_MEMBERSHIP_LIVE", run: tests::bfunit_lifecycle::run_bfunit_map_membership_test },
            RegisteredTest { name: "BFUNIT_INIT_AMBIENT_ANIMS_LIVE", run: tests::bfunit_lifecycle::run_bfunit_init_ambient_anims_test },
            RegisteredTest { name: "BFUNIT_DESTINATION_SETTERS_LIVE", run: tests::bfunit_destinations::run_bfunit_destination_setters_test },
            RegisteredTest { name: "BFENTITY_DRAW_LIVE", run: tests::bfentity_draw::run_bfentity_draw_live_test },
            RegisteredTest { name: "BFUNIT_AI_OVERLAY_LIVE", run: tests::bfentity_draw::run_bfunit_ai_overlay_live_test },
            RegisteredTest { name: "GAME_VIRTUALS_SMALL_LIVE", run: tests::bfentity_draw::run_game_virtuals_small_live_test },
            RegisteredTest { name: "UNIT_DRAW_VIRTUALS_LIVE", run: tests::bfentity_draw::run_unit_draw_virtuals_live_test },
            RegisteredTest { name: "SCENERY_DRAW_VIRTUALS_LIVE", run: tests::bfentity_draw::run_scenery_draw_virtuals_live_test },
            RegisteredTest { name: "BUILDING_AI_OVERLAY_LIVE", run: tests::bfentity_draw::run_building_ai_overlay_live_test },
            RegisteredTest { name: "ZTTANKWALL_DRAW_LIVE", run: tests::bfentity_draw::run_zttankwall_draw_live_test },
            RegisteredTest { name: "UNIT_VIRTUALS_LIVE", run: tests::unit_virtuals::run_unit_virtuals_live_test },
            RegisteredTest { name: "GAME_VIRTUALS_MISC_LIVE", run: tests::game_virtuals_misc::run_game_virtuals_misc_live_test },
            RegisteredTest { name: "STAFF_VIRTUALS_LIVE", run: tests::staff_virtuals::run_staff_virtuals_live_test },
            RegisteredTest { name: "STAFF_DRAW_VIRTUALS_LIVE", run: tests::bfentity_draw::run_staff_draw_virtuals_live_test },
            RegisteredTest { name: "BFUNIT_GO_TO_DEST_LIVE", run: tests::bfunit_destinations::run_bfunit_go_to_dest_test },
            RegisteredTest { name: "BFUNIT_GET_PATH_LIVE", run: tests::bfunit_destinations::run_bfunit_get_path_test },
            RegisteredTest { name: "BFUNIT_TELEPORT_LIVE", run: tests::bfunit_destinations::run_bfunit_teleport_test },
            RegisteredTest { name: "BFUNIT_GOAL_METHODS_LIVE", run: tests::bfunit_tick::run_bfunit_goal_methods_test },
            RegisteredTest { name: "BFUNIT_CHECK_DONE_LIVE", run: tests::bfunit_tick::run_bfunit_check_done_test },
            RegisteredTest { name: "BFUNIT_ARRIVAL_LIVE", run: tests::bfunit_tick::run_bfunit_arrival_test },
            RegisteredTest { name: "BFUNIT_DECIDE_LIVE", run: tests::bfunit_tick::run_bfunit_decide_test },
            RegisteredTest { name: "BFMOVE_FREE_PROGRESS_LIVE", run: tests::bfmove::run_bfmove_free_progress_test },
            RegisteredTest { name: "BFMOVE_PATH_PROGRESS_LIVE", run: tests::bfmove::run_bfmove_path_progress_test },
            RegisteredTest { name: "BFMOVE_3D_PROGRESS_LIVE", run: tests::bfmove::run_bfmove_path_3d_progress_test },
            RegisteredTest { name: "BFMOVE_3D_SAVE_LOAD_LIVE", run: tests::bfmove::run_bfmove_path_3d_save_load_test },
            RegisteredTest { name: "BFMOVE_3D_VTABLE_LIVE", run: tests::bfmove::run_bfmove_path_3d_vtable_test },
            RegisteredTest { name: "BFMOVE_UPDATE_POSITION_LIVE", run: tests::bfmove::run_bfmove_update_position_test },
            RegisteredTest { name: "BFMOVE_VTABLE_LIVE", run: tests::bfmove::run_bfmove_vtable_test },
            RegisteredTest { name: "BFMOVE_FACTORY_AND_DTORS_LIVE", run: tests::bfmove::run_bfmove_factory_and_dtors_test },
            RegisteredTest { name: "BFUNIT_MOVEMENT_TICK_LIVE", run: tests::bfunit_tick::run_bfunit_movement_tick_test },
            RegisteredTest { name: "BFUNIT_PATHED_MOVEMENT_LIVE", run: tests::bfunit_tick::run_bfunit_pathed_movement_test },
            RegisteredTest { name: "BFUNIT_TICK_PERF_LIVE", run: tests::bfunit_tick::run_bfunit_tick_perf_test },
            RegisteredTest { name: "BFUNIT_RUN_BEHAVIOR_SET_LIVE", run: tests::bfunit_tick::run_bfunit_run_behavior_set_test },
            RegisteredTest { name: "BFUNIT_EVENTS_LIVE", run: tests::bfunit_events::run_bfunit_events_test },
            RegisteredTest { name: "BFUNIT_SELECTION_LIVE", run: tests::bfunit_events::run_bfunit_selection_test },
            RegisteredTest { name: "GXLLEANIM_REAL_SET_LIVE", run: tests::gxlleanim::run_gxlleanim_real_set_live_test },
            RegisteredTest { name: "GXLLEANIM_UNINITIALIZED_COPY_LIVE", run: tests::gxlleanim::run_gxlleanim_uninitialized_copy_live_test },
            RegisteredTest { name: "GXLLEANIM_DELETING_DTOR_LIVE", run: tests::gxlleanim::run_gxlleanim_deleting_dtor_live_test },
            RegisteredTest { name: "GXMIXER_READERS_REAL_UNIT_LIVE", run: tests::real_unit::run_gxmixer_readers_real_unit_test },
            RegisteredTest { name: "GXMIXER_PLAYBACK_REAL_UNIT_LIVE", run: tests::real_unit::run_gxmixer_playback_real_unit_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE_CALL", run: tests::bfbehaviorset::run_bfbehaviorset_execute_call_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE_HEAD", run: tests::bfbehaviorset::run_bfbehaviorset_execute_head_test },
            RegisteredTest { name: "BFBEHAVIORSET_LOAD", run: tests::bfbehaviorset::run_bfbehaviorset_load_test },
            RegisteredTest { name: "BFBEHAVIORSET_INIT_CHILD", run: tests::bfbehaviorset::run_bfbehaviorset_init_child_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE", run: tests::bfbehaviorset::run_bfbehaviorset_execute_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE_CHILD", run: tests::bfbehaviorset::run_bfbehaviorset_execute_child_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE_RUNNING", run: tests::bfbehaviorset::run_bfbehaviorset_execute_running_test },
            RegisteredTest { name: "BFBEHAVIORSET_EXECUTE_CHILD_RUNNING", run: tests::bfbehaviorset::run_bfbehaviorset_execute_child_running_test },
            // Run last (see this test's own doc comment): a one-shot wiring smoke test for
            // set_new_game_defaults's is_new_game=true branch, which calls through GLOBAL_ZTAIMgr's real
            // vtable slot and so may have real side effects on live AI state.
            RegisteredTest { name: "ZTGAMEMGR_SET_NEW_GAME_DEFAULTS_IS_NEW_GAME_SMOKE", run: tests::ztgamemgr::run_gamemgr_set_new_game_defaults_is_new_game_smoke_test },
            // These three (only ZTGAMEMGR_START_STOP_SMOKE runs after them): need the live, zoo-loaded
            // GLOBAL_ZTScenarioMgr registry for the four config/name getters - pre-zoo the registry is
            // non-null-but-uninitialized and both BFConfigFile::attempt calls would fail, silently
            // leaving the tests covering only init's defaults/tail while looking green.
            // ZTSOUNDSCAPE_UPDATE and ZTSOUNDSCAPE_UPDATE_ATTEMPT_FAILURE additionally need the live
            // GLOBAL_ZTGameMgr guest count. AMBIENTS_LIVE_GROUP_COMPARE and AMBIENTSGROUP_STANDALONE_COMPARE
            // need the same live scenario registry (for a real ambients config to open) and run first
            // since they're independent of ZTSoundscape's own state. AMBIENTSGROUP_STANDALONE_COMPARE
            // doesn't touch `Ambients` at all - it builds `AmbientsGroup` blocks directly against the
            // same config, independently verifying the construction logic AMBIENTS_LIVE_GROUP_COMPARE's
            // own real-vanilla pole can't (see that test's own doc comment for why).
            RegisteredTest { name: "AMBIENTS_LIVE_GROUP_COMPARE", run: tests::ambients::run_ambients_live_group_compare_test },
            RegisteredTest { name: "AMBIENTSGROUP_STANDALONE_COMPARE", run: tests::ambients::run_ambientsgroup_standalone_compare_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_INIT", run: tests::ztsoundscape::run_ztsoundscape_init_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_UPDATE", run: tests::ztsoundscape::run_ztsoundscape_update_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_UPDATE_ATTEMPT_FAILURE", run: tests::ztsoundscape::run_ztsoundscape_update_attempt_failure_test },
            RegisteredTest { name: "ZTUNIT_LEAF_LIVE", run: tests::ztunit::run_ztunit_leaf_live_test },
            RegisteredTest { name: "ZTUNIT_ANIM_LIVE", run: tests::ztunit::run_ztunit_anim_live_test },
            RegisteredTest { name: "ZTUNIT_AMBIENT_LIVE", run: tests::ztunit::run_ztunit_ambient_live_test },
            RegisteredTest { name: "ZTUNIT_LIFECYCLE_LIVE", run: tests::ztunit::run_ztunit_lifecycle_live_test },
            RegisteredTest { name: "ZTUNIT_SAVE_LOAD_LIVE", run: tests::ztunit::run_ztunit_save_load_live_test },
            RegisteredTest { name: "ZTUNIT_GOALS_LIVE", run: tests::ztunit::run_ztunit_goals_live_test },
            RegisteredTest { name: "ZTUNIT_TICK_LIVE", run: tests::ztunit::run_ztunit_tick_live_test },
            RegisteredTest { name: "ZTUNIT_TANK_LIVE", run: tests::ztunit::run_ztunit_tank_live_test },
            RegisteredTest { name: "ZTUNIT_ADD_TO_MAP_LIVE", run: tests::ztunit::run_ztunit_add_to_map_live_test },
            RegisteredTest { name: "ZTUNIT_CREATE_NAME_LIVE", run: tests::ztunit::run_ztunit_create_name_live_test },
            RegisteredTest { name: "ZTUNIT_DEBUG_CHECK_HABITAT_LIVE", run: tests::ztunit::run_ztunit_debug_check_habitat_live_test },
            RegisteredTest { name: "ZTUNIT_INIT_AFTER_LOAD_LIVE", run: tests::ztunit::run_ztunit_init_after_load_live_test },
            RegisteredTest { name: "ZTUNIT_TARGETS_LIVE", run: tests::ztunit::run_ztunit_targets_live_test },
            RegisteredTest { name: "ZTUNIT_BLOCKING_LIVE", run: tests::ztunit::run_ztunit_blocking_live_test },
            RegisteredTest { name: "ZTUNIT_SATISFIERS_LIVE", run: tests::ztunit::run_ztunit_satisfiers_live_test },
            RegisteredTest { name: "ZTUNIT_PATHS_LIVE", run: tests::ztunit::run_ztunit_paths_live_test },
            RegisteredTest { name: "ZTUNIT_Z_DEST_LIVE", run: tests::ztunit::run_ztunit_z_dest_live_test },
            RegisteredTest { name: "ZTUNIT_PATH_AWAY_LIVE", run: tests::ztunit::run_ztunit_path_away_live_test },
            RegisteredTest { name: "ZTUNIT_FIND_PREDATOR_LIVE", run: tests::ztunit::run_ztunit_find_predator_live_test },
            RegisteredTest { name: "ZTUNIT_FIND_NEAREST_LIVE", run: tests::ztunit::run_ztunit_find_nearest_live_test },
            RegisteredTest { name: "ZTUNIT_FIND_ANY_LIVE", run: tests::ztunit::run_ztunit_find_any_live_test },
            RegisteredTest { name: "ZTUNIT_F_WAS_CAUGHT_LIVE", run: tests::ztunit::run_ztunit_f_was_caught_live_test },
            RegisteredTest { name: "ZTUNIT_BUILDINGS_LIVE", run: tests::ztunit::run_ztunit_buildings_live_test },
            RegisteredTest { name: "ZTSTAFF_FIXTURE_LAYOUT_LIVE", run: tests::ztstaff::run_ztstaff_fixture_layout_live_test },
            RegisteredTest { name: "ZTSTAFF_ASSIGNED_HABITATS_LIVE", run: tests::ztstaff::run_ztstaff_assigned_habitats_live_test },
            RegisteredTest { name: "ZTSTAFF_LEAF_LIVE", run: tests::ztstaff::run_ztstaff_leaf_live_test },
            RegisteredTest { name: "ZTSTAFF_LIFECYCLE_LIVE", run: tests::ztstaff::run_ztstaff_lifecycle_live_test },
            RegisteredTest { name: "ZTSTAFF_INIT_STATUS_VARS_LIVE", run: tests::ztstaff::run_ztstaff_init_status_vars_live_test },
            RegisteredTest { name: "ZTSTAFF_SAVE_LOAD_LIVE", run: tests::ztstaff::run_ztstaff_save_load_live_test },
            RegisteredTest { name: "ZTSTAFF_ADD_REMOVE_LIVE", run: tests::ztstaff::run_ztstaff_add_remove_live_test },
            RegisteredTest { name: "ZTSTAFF_ADD_REMOVE_HELICOPTER_LIVE", run: tests::ztstaff::run_ztstaff_add_remove_helicopter_live_test },
            RegisteredTest { name: "ZTSTAFF_TERRAIN_COST_LIVE", run: tests::ztstaff::run_ztstaff_terrain_cost_live_test },
            RegisteredTest { name: "ZTSTAFF_DO_CONDITIONALS_LIVE", run: tests::ztstaff::run_ztstaff_do_conditionals_live_test },
            RegisteredTest { name: "ZTSTAFF_SET_TARGET_TILE_LIVE", run: tests::ztstaff::run_ztstaff_set_target_tile_live_test },
            RegisteredTest { name: "ZTSTAFF_PICK_RANDOM_DEST_LIVE", run: tests::ztstaff::run_ztstaff_pick_random_dest_live_test },
            RegisteredTest { name: "ZTSTAFF_FENCES_OK_LIVE", run: tests::ztstaff::run_ztstaff_fences_ok_live_test },
            RegisteredTest { name: "ZTSTAFF_FOUND_ESCAPED_ANIMAL_LIVE", run: tests::ztstaff::run_ztstaff_found_escaped_animal_live_test },
            RegisteredTest { name: "ZTKEEPER_FIXTURE_LAYOUT_LIVE", run: tests::ztkeeper::run_ztkeeper_fixture_layout_live_test },
            RegisteredTest { name: "ZTKEEPER_LIFECYCLE_LIVE", run: tests::ztkeeper::run_ztkeeper_lifecycle_live_test },
            RegisteredTest { name: "ZTKEEPER_SET_SPEED_LIVE", run: tests::ztkeeper::run_ztkeeper_set_speed_live_test },
            RegisteredTest { name: "ZTKEEPER_GET_EVENTS_LIVE", run: tests::ztkeeper::run_ztkeeper_get_events_live_test },
            RegisteredTest { name: "ZTKEEPER_BEHAVIOUR_LIVE", run: tests::ztkeeper::run_ztkeeper_behaviour_live_test },
            RegisteredTest { name: "ZTKEEPER_CLEANS_UP_LIVE", run: tests::ztkeeper::run_ztkeeper_cleans_up_live_test },
            RegisteredTest { name: "ZTKEEPER_IN_TARGET_HABITAT_LIVE", run: tests::ztkeeper::run_ztkeeper_in_target_habitat_live_test },
            RegisteredTest { name: "ZTKEEPER_HABITAT_QUERIES_LIVE", run: tests::ztkeeper::run_ztkeeper_habitat_queries_live_test },
            RegisteredTest { name: "ZTKEEPER_DROP_LIVE", run: tests::ztkeeper::run_ztkeeper_drop_live_test },
            RegisteredTest { name: "ZTKEEPER_F_ROUTINE_LIVE", run: tests::ztkeeper::run_ztkeeper_f_routine_live_test },
            RegisteredTest { name: "ZTKEEPER_INIT_STATUS_VARS_LIVE", run: tests::ztkeeper::run_ztkeeper_init_status_vars_live_test },
            RegisteredTest { name: "ZTKEEPER_TERRAIN_COST_LIVE", run: tests::ztkeeper::run_ztkeeper_terrain_cost_live_test },
            RegisteredTest { name: "ZTKEEPER_PERF_COMPARE_LIVE", run: tests::ztkeeper::run_ztkeeper_perf_compare_live_test },
            RegisteredTest { name: "ZTGUIDE_PERF_COMPARE_LIVE", run: tests::ztguide::run_ztguide_perf_compare_live_test },
            RegisteredTest { name: "ZTMAINT_PERF_COMPARE_LIVE", run: tests::ztmaint::run_ztmaint_perf_compare_live_test },
            RegisteredTest { name: "ZTANIMAL_PERF_COMPARE_LIVE", run: tests::ztanimal_movement::run_ztanimal_perf_compare_live_test },
            RegisteredTest { name: "ZTGUEST_PERF_COMPARE_LIVE", run: tests::ztguest_movement::run_ztguest_perf_compare_live_test },
            RegisteredTest { name: "ZTKEEPER_NOTIFY_REMOVE_LIVE", run: tests::ztkeeper::run_ztkeeper_notify_remove_live_test },
            RegisteredTest { name: "ZTKEEPER_SAVE_LOAD_LIVE", run: tests::ztkeeper::run_ztkeeper_save_load_live_test },
            RegisteredTest { name: "ZTKEEPER_LISTEN_LIVE", run: tests::ztkeeper::run_ztkeeper_listen_live_test },
            RegisteredTest { name: "ZTKEEPER_DO_CONDITIONALS_LIVE", run: tests::ztkeeper::run_ztkeeper_do_conditionals_live_test },
            RegisteredTest { name: "ZTKEEPER_REMOVE_ARMS_LIVE", run: tests::ztkeeper::run_ztkeeper_remove_arms_live_test },
            RegisteredTest { name: "ZTKEEPER_UPDATE_GOALS_LIVE", run: tests::ztkeeper::run_ztkeeper_update_goals_live_test },
            RegisteredTest { name: "ZTANIMAL_LEAF_FIELDS_LIVE", run: tests::ztanimal::run_ztanimal_leaf_fields_live_test },
            RegisteredTest { name: "ZTANIMAL_LEAF_HABITAT_LIVE", run: tests::ztanimal::run_ztanimal_leaf_habitat_live_test },
            RegisteredTest { name: "ZTANIMAL_ENTITY_STATE_LIVE", run: tests::ztanimal::run_ztanimal_entity_state_live_test },
            RegisteredTest { name: "ZTANIMAL_CHECK_DONE_LIVE", run: tests::ztanimal::run_ztanimal_check_done_live_test },
            RegisteredTest { name: "ZTANIMAL_LIFECYCLE_LIVE", run: tests::ztanimal_lifecycle::run_ztanimal_lifecycle_live_test },
            RegisteredTest { name: "ZTANIMAL_MOVEMENT_TILES_LIVE", run: tests::ztanimal_movement::run_ztanimal_movement_tiles_live_test },
            RegisteredTest { name: "ZTANIMAL_MOVEMENT_MODE_LIVE", run: tests::ztanimal_movement::run_ztanimal_movement_mode_live_test },
            RegisteredTest { name: "ZTANIMAL_MOVEMENT_ESCAPE_LIVE", run: tests::ztanimal_movement::run_ztanimal_movement_escape_live_test },
            RegisteredTest { name: "ZTANIMAL_MOVEMENT_TARGETS_LIVE", run: tests::ztanimal_movement::run_ztanimal_movement_targets_live_test },
            RegisteredTest { name: "ZTANIMAL_MOVEMENT_PREY_LIVE", run: tests::ztanimal_movement::run_ztanimal_movement_prey_live_test },
            RegisteredTest { name: "ZTANIMAL_FENCES_OK_LIVE", run: tests::ztanimal_movement::run_ztanimal_fences_ok_live_test },
            RegisteredTest { name: "ZTANIMAL_PICK_RANDOM_DEST_LIVE", run: tests::ztanimal_movement::run_ztanimal_pick_random_dest_live_test },
            RegisteredTest { name: "ZTANIMAL_FEEDING_PATH_LIVE", run: tests::ztanimal_movement::run_ztanimal_feeding_path_live_test },
            RegisteredTest { name: "ZTANIMAL_EVALUATE_ESCAPE_LIVE", run: tests::ztanimal_movement::run_ztanimal_evaluate_escape_live_test },
            RegisteredTest { name: "ZTANIMAL_CHECKS_LIVE", run: tests::ztanimal_checks::run_ztanimal_checks_live_test },
            RegisteredTest { name: "ZTANIMAL_FEEDING_HELPERS_LIVE", run: tests::ztanimal_feeding::run_ztanimal_feeding_helpers_live_test },
            RegisteredTest { name: "ZTANIMAL_HANDLING_LIVE", run: tests::ztanimal_feeding::run_ztanimal_handling_live_test },
            RegisteredTest { name: "ZTANIMAL_FACES_PREY_LIVE", run: tests::ztanimal_feeding::run_ztanimal_faces_prey_live_test },
            RegisteredTest { name: "ZTANIMAL_GET_MATE_LIVE", run: tests::ztanimal_feeding::run_ztanimal_get_mate_live_test },
            RegisteredTest { name: "ZTANIMAL_HABITAT_CHECKS_LIVE", run: tests::ztanimal_checks::run_ztanimal_habitat_checks_live_test },
            RegisteredTest { name: "ZTANIMAL_HUNGER_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_hunger_check_live_test },
            RegisteredTest { name: "ZTANIMAL_UPDATE_STATUS_LIVE", run: tests::ztanimal_checks::run_ztanimal_update_status_live_test },
            RegisteredTest { name: "ZTANIMAL_BORED_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_bored_check_live_test },
            RegisteredTest { name: "ZTANIMAL_SLEEP_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_sleep_check_live_test },
            RegisteredTest { name: "ZTANIMAL_ZAP_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_zap_check_live_test },
            RegisteredTest { name: "ZTANIMAL_HATCH_EAT_LIVE", run: tests::ztanimal_checks::run_ztanimal_hatch_eat_live_test },
            RegisteredTest { name: "ZTANIMAL_CHECK_REPRODUCTION_LIVE", run: tests::ztanimal_checks::run_ztanimal_check_reproduction_live_test },
            RegisteredTest { name: "ZTANIMAL_CHECK_REPRODUCTION_SPAWN_LIVE", run: tests::ztanimal_checks::run_ztanimal_check_reproduction_spawn_live_test },
            RegisteredTest { name: "ZTANIMAL_PUT_DOWN_DIRT_LIVE", run: tests::ztanimal_checks::run_ztanimal_put_down_dirt_live_test },
            RegisteredTest { name: "ZTANIMAL_F_EAT_LIVE", run: tests::ztanimal_checks::run_ztanimal_f_eat_live_test },
            RegisteredTest { name: "ZTANIMAL_CONSUME_LIVE", run: tests::ztanimal_checks::run_ztanimal_consume_live_test },
            RegisteredTest { name: "ZTANIMAL_ESCAPED_ALERT_LIVE", run: tests::ztanimal_checks::run_ztanimal_escaped_alert_live_test },
            RegisteredTest { name: "ZTANIMAL_BOXED_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_boxed_check_live_test },
            RegisteredTest { name: "ZTANIMAL_HEALTH_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_health_check_live_test },
            RegisteredTest { name: "ZTANIMAL_REPRODUCE_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_reproduce_check_live_test },
            RegisteredTest { name: "ZTANIMAL_AMBIENT_ANIMS_LIVE", run: tests::ztanimal_checks::run_ztanimal_ambient_anims_live_test },
            RegisteredTest { name: "ZTANIMAL_BABY_TO_ADULT_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_baby_to_adult_check_live_test },
            RegisteredTest { name: "ZTANIMAL_SOCIAL_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_social_check_live_test },
            RegisteredTest { name: "ZTANIMAL_WATER_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_water_check_live_test },
            RegisteredTest { name: "ZTANIMAL_UPDATE_LIVE", run: tests::ztanimal_checks::run_ztanimal_update_live_test },
            RegisteredTest { name: "ZTANIMAL_CONDITIONALS_LIVE", run: tests::ztanimal_checks::run_ztanimal_conditionals_live_test },
            RegisteredTest { name: "ZTANIMAL_BUILDING_USE_LIVE", run: tests::ztanimal_checks::run_ztanimal_building_use_live_test },
            RegisteredTest { name: "ZTANIMAL_ESCAPED_CHECK_LIVE", run: tests::ztanimal_checks::run_ztanimal_escaped_check_live_test },
            RegisteredTest { name: "ZTANIMAL_SAVE_LIVE", run: tests::ztanimal_save::run_ztanimal_save_live_test },
            RegisteredTest { name: "ZTANIMAL_LOAD_LIVE", run: tests::ztanimal_load::run_ztanimal_load_live_test },
            RegisteredTest { name: "ZTANIMAL_INIT_STATUS_VARS_LIVE", run: tests::ztanimal_load::run_ztanimal_init_status_vars_live_test },
            RegisteredTest { name: "ZTANIMAL_MULTIANIMAL_SET_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_multianimal_set_live_test },
            RegisteredTest { name: "ZTANIMAL_IS_ON_GRASS_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_is_on_grass_live_test },
            RegisteredTest { name: "ZTANIMAL_SET_BOUNDS_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_set_bounds_live_test },
            RegisteredTest { name: "ZTANIMAL_SET_INSERT_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_set_insert_live_test },
            RegisteredTest { name: "ZTANIMAL_SET_ERASE_RANGE_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_set_erase_range_live_test },
            RegisteredTest { name: "ZTANIMAL_ADD_REMOVE_LIVE", run: tests::ztanimal_multianimal::run_ztanimal_add_remove_live_test },
            RegisteredTest { name: "ZTANIMAL_REPRODUCE_DYING_LIVE", run: tests::ztanimal_checks::run_ztanimal_reproduce_dying_live_test },
            RegisteredTest { name: "ZTANIMAL_F_REDUCE_FOOD_LIVE", run: tests::ztanimal_checks::run_ztanimal_f_reduce_food_live_test },
            RegisteredTest { name: "ZTANIMAL_CHANGE_TO_DIRT_LIVE", run: tests::ztanimal_feeding::run_ztanimal_change_to_dirt_live_test },
            RegisteredTest { name: "ZTANIMAL_PICK_RANDOM_DEST_ESCAPE_LIVE", run: tests::ztanimal_movement::run_ztanimal_pick_random_dest_escape_live_test },
            RegisteredTest { name: "ZTANIMAL_ESCAPED_INSIDE_LIVE", run: tests::ztanimal_checks::run_ztanimal_escaped_inside_live_test },
            RegisteredTest { name: "ZTANIMAL_DROP_LIVE", run: tests::ztanimal_drop_visible::run_ztanimal_drop_live_test },
            RegisteredTest { name: "ZTANIMAL_SET_VISIBLE_LIVE", run: tests::ztanimal_drop_visible::run_ztanimal_set_visible_live_test },
            RegisteredTest { name: "ZTANIMAL_UPDATE_GOALS_LIVE", run: tests::ztanimal_goals::run_ztanimal_update_goals_live_test },
            RegisteredTest { name: "ZTANIMAL_DECIDE_LIVE", run: tests::ztanimal_goals::run_ztanimal_decide_live_test },
            RegisteredTest { name: "ZTANIMAL_INTO_NEW_TILE_LIVE", run: tests::ztanimal_goals::run_ztanimal_into_new_tile_live_test },
            RegisteredTest { name: "ZTHELICOPTER_LIFECYCLE_LIVE", run: tests::zthelicopter::run_zthelicopter_lifecycle_live_test },
            RegisteredTest { name: "ZTHELICOPTER_INIT_LIVE", run: tests::zthelicopter::run_zthelicopter_init_live_test },
            RegisteredTest { name: "ZTHELICOPTER_SAVE_LOAD_LIVE", run: tests::zthelicopter::run_zthelicopter_save_load_live_test },
            RegisteredTest { name: "ZTHELICOPTER_INIT_AFTER_LOAD_LIVE", run: tests::zthelicopter::run_zthelicopter_init_after_load_live_test },
            RegisteredTest { name: "ZTHELICOPTER_SOUND_LIVE", run: tests::zthelicopter::run_zthelicopter_sound_live_test },
            RegisteredTest { name: "ZTHELICOPTER_UPDATE_FAKE", run: tests::zthelicopter::run_zthelicopter_update_fake_test },
            RegisteredTest { name: "ZTHELICOPTER_AMBIENT_LIVE", run: tests::zthelicopter::run_zthelicopter_ambient_live_test },
            RegisteredTest { name: "ZTHELICOPTER_MOVEMENT_LIVE", run: tests::zthelicopter::run_zthelicopter_movement_live_test },
            RegisteredTest { name: "ZTHELICOPTER_HELIBASE_LIVE", run: tests::zthelicopter::run_zthelicopter_helibase_live_test },
            RegisteredTest { name: "ZTGOALHELI_LIFECYCLE_LIVE", run: tests::ztgoalheli::run_ztgoalheli_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALHELI_BEHAVIOR_LIVE", run: tests::ztgoalheli::run_ztgoalheli_behavior_live_test },
            RegisteredTest { name: "ZTGOALHELI_INIT_LIVE", run: tests::ztgoalheli::run_ztgoalheli_init_live_test },
            RegisteredTest { name: "BFCOGGOAL_STATE_AND_SETTERS_LIVE", run: tests::bfgoal::run_bfcoggoal_state_and_setters_live_test },
            RegisteredTest { name: "BFCOGGOAL_UPDATE_LIVE", run: tests::bfgoal::run_bfcoggoal_update_live_test },
            RegisteredTest { name: "BFCOGGOAL_SAVE_LOAD_LIVE", run: tests::bfgoal::run_bfcoggoal_save_load_live_test },
            RegisteredTest { name: "BFGOAL_LIFECYCLE_AND_ACCESSORS_LIVE", run: tests::bfgoal::run_bfgoal_lifecycle_and_accessors_live_test },
            RegisteredTest { name: "BFGOAL_UPDATE_LIVE", run: tests::bfgoal::run_bfgoal_update_live_test },
            RegisteredTest { name: "BFSUBGOAL_LIFECYCLE_AND_ACCESSORS_LIVE", run: tests::bfgoal::run_bfsubgoal_lifecycle_and_accessors_live_test },
            RegisteredTest { name: "BFOLDGOAL_LIVE", run: tests::bfgoal::run_bfoldgoal_live_test },
            RegisteredTest { name: "BFOLDSUBGOAL_LIVE", run: tests::bfgoal::run_bfoldsubgoal_live_test },
            RegisteredTest { name: "BFGOALFACTORY_LIVE", run: tests::bfgoal::run_bfgoalfactory_live_test },
            RegisteredTest { name: "ZTGOALFACTORY_LIVE", run: tests::bfgoal::run_ztgoalfactory_live_test },
            RegisteredTest { name: "ZTGOALBUILDING_LIFECYCLE_LIVE", run: tests::ztgoalbuilding::run_ztgoalbuilding_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALBUILDING_AND_DO_LIVE", run: tests::ztgoalbuilding::run_ztgoalbuilding_and_do_live_test },
            RegisteredTest { name: "ZTGOALBUILDING_ENTER_LIVE", run: tests::ztgoalbuilding::run_ztgoalbuilding_enter_live_test },
            RegisteredTest { name: "ZTGOALBUILDING_EXIT_LIVE", run: tests::ztgoalbuilding::run_ztgoalbuilding_exit_live_test },
            RegisteredTest { name: "ZTGOALBUILDINGTRAVEL_LIFECYCLE_LIVE", run: tests::ztgoalbuildingtravel::run_ztgoalbuildingtravel_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALBUILDINGENTRANCE_LIVE", run: tests::ztgoalbuildingtravel::run_ztgoalbuildingentrance_live_test },
            RegisteredTest { name: "ZTGOALBUILDINGRETURN_LIVE", run: tests::ztgoalbuildingtravel::run_ztgoalbuildingreturn_live_test },
            RegisteredTest { name: "ZTGOALTARGETBUILDING_LIVE", run: tests::ztgoalbuildingtravel::run_ztgoaltargetbuilding_live_test },
            RegisteredTest { name: "ZTGOALLADDER_LIFECYCLE_LIVE", run: tests::ztgoalladder::run_ztgoalladder_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALLADDERBASEINSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderbaseinside_live_test },
            RegisteredTest { name: "ZTGOALLADDERBASEOUTSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderbaseoutside_live_test },
            RegisteredTest { name: "ZTGOALLADDERDOWNINSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderdowninside_live_test },
            RegisteredTest { name: "ZTGOALLADDERDOWNOUTSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderdownoutside_live_test },
            RegisteredTest { name: "ZTGOALLADDERUPINSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderupinside_live_test },
            RegisteredTest { name: "ZTGOALLADDERUPOUTSIDE_LIVE", run: tests::ztgoalladder::run_ztgoalladderupoutside_live_test },
            RegisteredTest { name: "ZTGOALTANK_LIFECYCLE_LIVE", run: tests::ztgoaltank::run_ztgoaltank_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALTANKENTER_LIVE", run: tests::ztgoaltank::run_ztgoaltankenter_live_test },
            RegisteredTest { name: "ZTGOALTANKEXIT_LIVE", run: tests::ztgoaltank::run_ztgoaltankexit_live_test },
            RegisteredTest { name: "ZTGOALSCENERY_LIFECYCLE_LIVE", run: tests::ztgoalscenery::run_ztgoalscenery_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALSCENERY_LIVE", run: tests::ztgoalscenery::run_ztgoalscenery_live_test },
            RegisteredTest { name: "ZTGOALSCENERYDO_LIVE", run: tests::ztgoalscenery::run_ztgoalscenerydo_live_test },
            RegisteredTest { name: "ZTGOALWATER_LIFECYCLE_LIVE", run: tests::ztgoalwater::run_ztgoalwater_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALSURFACEBREATH_LIVE", run: tests::ztgoalwater::run_ztgoalsurfacebreath_live_test },
            RegisteredTest { name: "ZTGOALWATERDROWN_LIVE", run: tests::ztgoalwater::run_ztgoalwaterdrown_live_test },
            RegisteredTest { name: "ZTGOALWATERRECOVER_LIVE", run: tests::ztgoalwater::run_ztgoalwaterrecover_live_test },
            RegisteredTest { name: "ZTGOALEAT_LIFECYCLE_LIVE", run: tests::ztgoaleat::run_ztgoaleat_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALEAT_LIVE", run: tests::ztgoaleat::run_ztgoaleat_live_test },
            RegisteredTest { name: "ZTGOALEATSTANDING_LIVE", run: tests::ztgoaleat::run_ztgoaleatstanding_live_test },
            RegisteredTest { name: "ZTGOALEATINGSTANDING_LIVE", run: tests::ztgoaleat::run_ztgoaleatingstanding_live_test },
            RegisteredTest { name: "ZTGOALDRINKWATER_LIVE", run: tests::ztgoaleat::run_ztgoaldrinkwater_live_test },
            RegisteredTest { name: "ZTGOALCHASE_LIFECYCLE_LIVE", run: tests::ztgoalchase::run_ztgoalchase_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALCHASE_LIVE", run: tests::ztgoalchase::run_ztgoalchase_live_test },
            RegisteredTest { name: "ZTGOALCHASEANIMAL_LIVE", run: tests::ztgoalchase::run_ztgoalchaseanimal_live_test },
            RegisteredTest { name: "ZTGOALAVOID_LIVE", run: tests::ztgoalchase::run_ztgoalavoid_live_test },
            RegisteredTest { name: "ZTGOALPREATTACK_LIVE", run: tests::ztgoalpreattack::run_ztgoalpreattack_live_test },
            RegisteredTest { name: "ZTGOALSICK_LIVE", run: tests::ztgoalsick::run_ztgoalsick_live_test },
            RegisteredTest { name: "ZTGOALGAWK_LIFECYCLE_AND_MIMIC_LIVE", run: tests::ztgoalgawk::run_ztgoalgawk_lifecycle_and_mimic_live_test },
            RegisteredTest { name: "ZTGOALGAWK_VA_AND_COMPLETE_LIVE", run: tests::ztgoalgawk::run_ztgoalgawk_va_and_complete_live_test },
            RegisteredTest { name: "ZTGOALGAWK_INIT_AND_INTERACT_LIVE", run: tests::ztgoalgawk::run_ztgoalgawk_init_and_interact_live_test },
            RegisteredTest { name: "ZTGOALGUEST_LIFECYCLE_LIVE", run: tests::ztgoalguest::run_ztgoalguest_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALGUESTHABITAT_LIVE", run: tests::ztgoalguest::run_ztgoalguesthabitat_live_test },
            RegisteredTest { name: "ZTGOALGUESTVA_LIVE", run: tests::ztgoalguest::run_ztgoalguestva_live_test },
            RegisteredTest { name: "ZTGOALLEAVE_LIVE", run: tests::ztgoalguest::run_ztgoalleave_live_test },
            RegisteredTest { name: "ZTGOALGUIDE_LIFECYCLE_LIVE", run: tests::ztgoalguide::run_ztgoalguide_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALGUIDEVA_LIVE", run: tests::ztgoalguide::run_ztgoalguideva_live_test },
            RegisteredTest { name: "ZTGOALGUIDEDUTIES_LIVE", run: tests::ztgoalguide::run_ztgoalguideduties_live_test },
            RegisteredTest { name: "ZTGOALSHOW_LIFECYCLE_LIVE", run: tests::ztgoalshow::run_ztgoalshow_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALGOTOSHOW_LIVE", run: tests::ztgoalshow::run_ztgoalgotoshow_live_test },
            RegisteredTest { name: "ZTGOALRETURNFROMSHOW_LIVE", run: tests::ztgoalshow::run_ztgoalreturnfromshow_live_test },
            RegisteredTest { name: "ZTGOALCONDUCTSHOW_LIVE", run: tests::ztgoalshow::run_ztgoalconductshow_live_test },
            RegisteredTest { name: "ZTGOALTRICKFOOD_LIVE", run: tests::ztgoalshow::run_ztgoaltrickfood_live_test },
            RegisteredTest { name: "ZTGOALOTHERFOOD_LIVE", run: tests::ztgoalotherfood::run_ztgoalotherfood_live_test },
            RegisteredTest { name: "ZTGOALSITE_LIVE", run: tests::ztgoalsite::run_ztgoalsite_live_test },
            RegisteredTest { name: "ZTGOALLITTER_LIFECYCLE_LIVE", run: tests::ztgoallitter::run_ztgoallitter_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALZOODOO_LIVE", run: tests::ztgoallitter::run_ztgoalzoodoo_live_test },
            RegisteredTest { name: "ZTGOALBAGDOO_LIVE", run: tests::ztgoallitter::run_ztgoalbagdoo_live_test },
            RegisteredTest { name: "ZTGOALTRASHCAN_LIVE", run: tests::ztgoallitter::run_ztgoaltrashcan_live_test },
            RegisteredTest { name: "ZTGOALHABITAT_LIFECYCLE_LIVE", run: tests::ztgoalhabitat::run_ztgoalhabitat_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALHABITATDUTIES_LIVE", run: tests::ztgoalhabitat::run_ztgoalhabitatduties_live_test },
            RegisteredTest { name: "ZTGOALKEEPERHABITAT_LIVE", run: tests::ztgoalhabitat::run_ztgoalkeeperhabitat_live_test },
            RegisteredTest { name: "ZTGOALKEEPERFOOD_LIFECYCLE_LIVE", run: tests::ztgoalkeeperfood::run_ztgoalkeeperfood_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALKEEPERFOOD_LIVE", run: tests::ztgoalkeeperfood::run_ztgoalkeeperfood_live_test },
            RegisteredTest { name: "ZTGOALPUTFOOD_LIVE", run: tests::ztgoalkeeperfood::run_ztgoalputfood_live_test },
            RegisteredTest { name: "ZTGOALPUTTINGFOOD_LIVE", run: tests::ztgoalkeeperfood::run_ztgoalputtingfood_live_test },
            RegisteredTest { name: "ZTGOALKEEPERCARE_LIFECYCLE_LIVE", run: tests::ztgoalkeepercare::run_ztgoalkeepercare_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALHEALANIMAL_LIVE", run: tests::ztgoalkeepercare::run_ztgoalhealanimal_live_test },
            RegisteredTest { name: "ZTGOALHEALINGANIMAL_LIVE", run: tests::ztgoalkeepercare::run_ztgoalhealinganimal_live_test },
            RegisteredTest { name: "ZTGOALCLEANDIRT_LIVE", run: tests::ztgoalkeepercare::run_ztgoalcleandirt_live_test },
            RegisteredTest { name: "ZTGOALCLEANINGDIRT_LIVE", run: tests::ztgoalkeepercare::run_ztgoalcleaningdirt_live_test },
            RegisteredTest { name: "ZTGOALRESCUE_LIFECYCLE_LIVE", run: tests::ztgoalrescue::run_ztgoalrescue_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALCAPTUREANIMAL_LIVE", run: tests::ztgoalrescue::run_ztgoalcaptureanimal_live_test },
            RegisteredTest { name: "ZTGOALTRANQANIMAL_LIVE", run: tests::ztgoalrescue::run_ztgoaltranqanimal_live_test },
            RegisteredTest { name: "ZTGOALRETRIEVEANIMAL_LIVE", run: tests::ztgoalrescue::run_ztgoalretrieveanimal_live_test },
            RegisteredTest { name: "ZTGOALMAINT_LIFECYCLE_LIVE", run: tests::ztgoalmaint::run_ztgoalmaint_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALMAINTDUTIES_LIVE", run: tests::ztgoalmaint::run_ztgoalmaintduties_live_test },
            RegisteredTest { name: "ZTGOALTRASHPILE_LIVE", run: tests::ztgoalmaint::run_ztgoaltrashpile_live_test },
            RegisteredTest { name: "ZTGOALSWEEPTRASH_LIVE", run: tests::ztgoalmaint::run_ztgoalsweeptrash_live_test },
            RegisteredTest { name: "ZTGOALEMPTYTRASH_LIVE", run: tests::ztgoalmaint::run_ztgoalemptytrash_live_test },
            RegisteredTest { name: "ZTGOALFENCE_LIFECYCLE_LIVE", run: tests::ztgoalfence::run_ztgoalfence_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALGOTOFENCE_LIVE", run: tests::ztgoalfence::run_ztgoalgotofence_live_test },
            RegisteredTest { name: "ZTGOALFIXFENCE_LIVE", run: tests::ztgoalfence::run_ztgoalfixfence_live_test },
            RegisteredTest { name: "ZTGOALTANKUPKEEP_LIFECYCLE_LIVE", run: tests::ztgoaltankupkeep::run_ztgoaltankupkeep_lifecycle_live_test },
            RegisteredTest { name: "ZTGOALCLEANTANK_LIVE", run: tests::ztgoaltankupkeep::run_ztgoalcleantank_live_test },
            RegisteredTest { name: "ZTGOALCLEANINGTANK_LIVE", run: tests::ztgoaltankupkeep::run_ztgoalcleaningtank_live_test },
            RegisteredTest { name: "ZTGOALGOTOFILTER_LIVE", run: tests::ztgoaltankupkeep::run_ztgoalgotofilter_live_test },
            RegisteredTest { name: "ZTGOALFIXFILTER_LIVE", run: tests::ztgoaltankupkeep::run_ztgoalfixfilter_live_test },
            RegisteredTest { name: "ZTMAINT_FIXTURE_LAYOUT_LIVE", run: tests::ztmaint::run_ztmaint_fixture_layout_live_test },
            RegisteredTest { name: "ZTMAINT_CONSTRUCT_LIVE", run: tests::ztmaint::run_ztmaint_construct_live_test },
            RegisteredTest { name: "ZTMAINT_F_ROUTINE_LIVE", run: tests::ztmaint::run_ztmaint_f_routine_live_test },
            RegisteredTest { name: "ZTMAINT_UPDATE_LIVE", run: tests::ztmaint::run_ztmaint_update_live_test },
            RegisteredTest { name: "ZTMAINT_UPDATE_GOALS_LIVE", run: tests::ztmaint::run_ztmaint_update_goals_live_test },
            RegisteredTest { name: "ZTMAINT_INIT_STATUS_VARS_LIVE", run: tests::ztmaint::run_ztmaint_init_status_vars_live_test },
            RegisteredTest { name: "ZTMAINT_TASK_AVAILABLE_LIVE", run: tests::ztmaint::run_ztmaint_task_available_live_test },
            RegisteredTest { name: "ZTMAINT_POOL_LISTEN_LIVE", run: tests::ztmaint::run_ztmaint_pool_listen_live_test },
            RegisteredTest { name: "ZTMAINT_TASKS_LIVE_POOL", run: tests::ztmaint::run_ztmaint_tasks_live_pool_test },
            RegisteredTest { name: "ZTMAINT_TASKS_LIVE", run: tests::ztmaint::run_ztmaint_tasks_live_test },
            RegisteredTest { name: "ZTMAINT_IS_TARGETED_LIVE", run: tests::ztmaint::run_ztmaint_is_targeted_live_test },
            RegisteredTest { name: "ZTMAINT_SAVE_LOAD_LIVE", run: tests::ztmaint::run_ztmaint_save_load_live_test },
            RegisteredTest { name: "ZTMAINT_FIND_FENCE_LIVE", run: tests::ztmaint::run_ztmaint_find_fence_live_test },
            RegisteredTest { name: "ZTMAINT_FIND_FENCE_LOWERED_LIVE", run: tests::ztmaint::run_ztmaint_find_fence_lowered_live_test },
            RegisteredTest { name: "ZTMAINT_TASK_POOL_LIVE", run: tests::ztmaint::run_ztmaint_task_pool_live_test },
            RegisteredTest {
                name: "ZTMAINT_FIND_CLOSEST_ENTITY_CANDIDATES_LIVE",
                run: tests::ztmaint::run_ztmaint_find_closest_entity_candidates_live_test,
            },
            RegisteredTest {
                name: "ZTMAINT_FIND_CLOSEST_ENTITY_LIVE",
                run: tests::ztmaint::run_ztmaint_find_closest_entity_live_test,
            },
            RegisteredTest { name: "ZTGUEST_LEAF_LIVE", run: tests::ztguest_leaf::run_ztguest_leaf_live_test },
            RegisteredTest { name: "ZTGUEST_LEAF_SETTERS_LIVE", run: tests::ztguest_leaf::run_ztguest_leaf_setters_live_test },
            RegisteredTest { name: "ZTGUEST_CREATE_NAME_LIVE", run: tests::ztguest_leaf::run_ztguest_create_name_live_test },
            RegisteredTest { name: "ZTGUEST_SAVE_LIVE", run: tests::ztguest_lifecycle::run_ztguest_save_live_test },
            RegisteredTest { name: "ZTGUEST_LOAD_LIVE", run: tests::ztguest_lifecycle::run_ztguest_load_live_test },
            RegisteredTest { name: "ZTGUEST_LOAD_LEGACY_LIVE", run: tests::ztguest_lifecycle::run_ztguest_load_legacy_live_test },
            RegisteredTest { name: "ZTGUEST_INIT_STATUS_VARS_LIVE", run: tests::ztguest_status::run_ztguest_init_status_vars_live_test },
            RegisteredTest { name: "ZTGUEST_CLEAR_GOAL_LIVE", run: tests::ztguest_lifecycle::run_ztguest_clear_goal_live_test },
            RegisteredTest { name: "ZTGUEST_INIT_LIVE", run: tests::ztguest_lifecycle::run_ztguest_init_live_test },
            RegisteredTest { name: "ZTGUEST_RESET_AI_LIVE", run: tests::ztguest_lifecycle::run_ztguest_reset_ai_live_test },
            RegisteredTest { name: "ZTGUEST_ABORT_GOAL_LIVE", run: tests::ztguest_lifecycle::run_ztguest_abort_goal_live_test },
            RegisteredTest { name: "ZTENTITY_LIVE_ROUNDTRIP", run: tests::ztentity_live_roundtrip::run_ztentity_live_roundtrip_test },
            RegisteredTest { name: "ZTGUEST_CLONED_TICK_LIVE", run: tests::ztguest_clone_tick::run_ztguest_cloned_tick_live_test },
            RegisteredTest { name: "ZTGUEST_CHECKS_LIVE", run: tests::ztguest_checks::run_ztguest_checks_live_test },
            RegisteredTest { name: "ZTGUEST_SEARCH_LIVE", run: tests::ztguest_checks::run_ztguest_search_live_test },
            RegisteredTest { name: "ZTGUEST_GOALS_LIVE", run: tests::ztguest_checks::run_ztguest_goals_live_test },
            RegisteredTest { name: "ZTGUEST_GUEST_THOUGHT_LIVE", run: tests::ztguest_checks::run_ztguest_guest_thought_live_test },
            RegisteredTest { name: "ZTGUEST_UPDATE_LIVE", run: tests::ztguest_checks::run_ztguest_update_live_test },
            RegisteredTest { name: "ZTGUEST_LISTEN_LIVE", run: tests::ztguest_checks::run_ztguest_listen_live_test },
            RegisteredTest { name: "ZTGUEST_SITES_LIVE", run: tests::ztguest_checks::run_ztguest_sites_live_test },
            RegisteredTest { name: "ZTGUEST_ITEMS_LIVE", run: tests::ztguest_checks::run_ztguest_items_live_test },
            RegisteredTest { name: "ZTGUEST_VIEWING_AREA_CHECK_LIVE", run: tests::ztguest_checks::run_ztguest_viewing_area_check_live_test },
            RegisteredTest { name: "ZTGUEST_VIEWING_LIVE", run: tests::ztguest_checks::run_ztguest_viewing_live_test },
            RegisteredTest { name: "ZTUNIT_UPDATE_BUILDING_TILES_LIVE", run: tests::ztunit::run_ztunit_update_building_tiles_live_test },
            RegisteredTest { name: "ZTUNIT_SHOWS_LIVE", run: tests::ztunit::run_ztunit_shows_live_test },
            RegisteredTest { name: "ZTUNIT_MESSAGES_LIVE", run: tests::ztunit::run_ztunit_messages_live_test },
            RegisteredTest { name: "ZTBUILDING_LAYOUT_LIVE", run: tests::ztbuilding::run_ztbuilding_layout_live_test },
            RegisteredTest { name: "ZTBUILDING_UPGRADES_LIVE", run: tests::ztbuilding::run_ztbuilding_upgrades_live_test },
            RegisteredTest { name: "ZTBUILDING_MONTHLY_LIVE", run: tests::ztbuilding::run_ztbuilding_monthly_live_test },
            RegisteredTest { name: "ZTBUILDING_MEMBERS_LIVE", run: tests::ztbuilding::run_ztbuilding_members_live_test },
            RegisteredTest { name: "ZTBUILDING_EVENTS_LIVE", run: tests::ztbuilding::run_ztbuilding_events_live_test },
            RegisteredTest { name: "ZTBUILDING_SLOT_HELPERS_LIVE", run: tests::ztbuilding_users::run_ztbuilding_slot_helpers_live_test },
            RegisteredTest { name: "ZTBUILDING_TRASH_LIVE", run: tests::ztbuilding_users::run_ztbuilding_trash_live_test },
            RegisteredTest { name: "ZTBUILDING_ITEMS_LIVE", run: tests::ztbuilding_users::run_ztbuilding_items_live_test },
            RegisteredTest { name: "ZTBUILDING_USERS_LIVE", run: tests::ztbuilding_users::run_ztbuilding_users_live_test },
            RegisteredTest { name: "ZTBUILDING_GEOMETRY_LIVE", run: tests::ztbuilding_geometry::run_ztbuilding_geometry_live_test },
            RegisteredTest { name: "ZTBUILDING_EXITS_LIVE", run: tests::ztbuilding_geometry::run_ztbuilding_exits_live_test },
            RegisteredTest { name: "ZTBUILDING_EXIT_VIA_LIVE", run: tests::ztbuilding_geometry::run_ztbuilding_exit_via_live_test },
            RegisteredTest { name: "ZTBUILDING_FIND_SLOT_LIVE", run: tests::ztbuilding_geometry::run_ztbuilding_find_slot_live_test },
            RegisteredTest { name: "ZTBUILDING_CTOR_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_ctor_live_test },
            RegisteredTest { name: "ZTBUILDING_STATUS_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_status_live_test },
            RegisteredTest { name: "ZTBUILDING_SAVE_LOAD_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_save_load_live_test },
            RegisteredTest { name: "ZTBUILDING_MAP_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_map_live_test },
            RegisteredTest { name: "ZTBUILDING_AFTER_LOAD_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_after_load_live_test },
            RegisteredTest { name: "ZTBUILDING_BIRTH_NAME_LIVE", run: tests::ztbuilding_lifecycle::run_ztbuilding_birth_name_live_test },
            RegisteredTest { name: "ZTBUILDING_TIMER_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_timer_live_test },
            RegisteredTest { name: "ZTBUILDING_ANIM_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_anim_live_test },
            RegisteredTest { name: "ZTBUILDING_SOUND_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_sound_live_test },
            RegisteredTest { name: "ZTBUILDING_UPDATE_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_update_live_test },
            RegisteredTest { name: "ZTBUILDING_WATER_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_water_live_test },
            RegisteredTest { name: "ZTBUILDING_SHOW_EVENTS_LIVE", run: tests::ztbuilding_tick::run_ztbuilding_show_events_live_test },
            RegisteredTest { name: "ZTBUILDING_RUBBLE_LIVE", run: tests::ztbuilding_rubble::run_ztbuilding_rubble_live_test },
            RegisteredTest { name: "ZTSCENERY_RUBBLE_LIVE", run: tests::ztbuilding_rubble::run_ztscenery_rubble_live_test },
            RegisteredTest { name: "ZTGUEST_PICK_RANDOM_BUILDING_LIVE", run: tests::ztguest_viewing::run_ztguest_pick_random_building_live_test },
            RegisteredTest { name: "ZTGUEST_DO_AMBIENT_ANIMS_LIVE", run: tests::ztguest_viewing::run_ztguest_do_ambient_anims_live_test },
            RegisteredTest { name: "ZTGUEST_VIEWING_STATS_LIVE", run: tests::ztguest_viewing::run_ztguest_viewing_stats_live_test },
            RegisteredTest { name: "ZTGUEST_VIEWING_AREA_LIVE", run: tests::ztguest_viewing::run_ztguest_viewing_area_live_test },
            RegisteredTest { name: "ZTGUEST_START_PUKING_LIVE", run: tests::ztguest_viewing::run_ztguest_start_puking_live_test },
            RegisteredTest { name: "ZTGUEST_TERRAIN_COST_LIVE", run: tests::ztguest_movement::run_ztguest_terrain_cost_live_test },
            RegisteredTest { name: "ZTGUEST_FENCES_FILTER_LIVE", run: tests::ztguest_movement::run_ztguest_fences_filter_live_test },
            RegisteredTest { name: "ZTGUEST_NEED_PREDICATES_LIVE", run: tests::ztguest_movement::run_ztguest_need_predicates_live_test },
            RegisteredTest { name: "ZTGUEST_NEARBY_NEED_LIVE", run: tests::ztguest_movement::run_ztguest_nearby_need_live_test },
            RegisteredTest { name: "ZTGUEST_GRANDSTAND_LIVE", run: tests::ztguest_movement::run_ztguest_grandstand_live_test },
            RegisteredTest { name: "ZTGUEST_INVENTORY_LIVE", run: tests::ztguest_inventory::run_ztguest_inventory_live_test },
            RegisteredTest { name: "ZTGUEST_REMOVE_FROM_MAP_LIVE", run: tests::ztguest_lifecycle::run_ztguest_remove_from_map_live_test },
            RegisteredTest { name: "ZTGUEST_ADD_TO_MAP_LIVE", run: tests::ztguest_lifecycle::run_ztguest_add_to_map_live_test },
            RegisteredTest { name: "ZTGUIDE_FIXTURE_LAYOUT_LIVE", run: tests::ztguide::run_ztguide_fixture_layout_live_test },
            RegisteredTest { name: "ZTGUIDE_CONSTRUCT_LIVE", run: tests::ztguide::run_ztguide_construct_live_test },
            RegisteredTest { name: "ZTGUIDE_F_ROUTINE_LIVE", run: tests::ztguide::run_ztguide_f_routine_live_test },
            RegisteredTest { name: "ZTGUIDE_TERRAIN_COST_LIVE", run: tests::ztguide::run_ztguide_terrain_cost_live_test },
            RegisteredTest { name: "ZTGUIDE_FENCES_OK_LIVE", run: tests::ztguide::run_ztguide_fences_ok_live_test },
            RegisteredTest { name: "ZTGUIDE_IS_SPEAKING_LIVE", run: tests::ztguide::run_ztguide_is_speaking_live_test },
            RegisteredTest { name: "ZTGUIDE_TILE_FILTER_LIVE", run: tests::ztguide::run_ztguide_tile_filter_live_test },
            RegisteredTest { name: "ZTGUIDE_DO_CONDITIONALS_LIVE", run: tests::ztguide::run_ztguide_do_conditionals_live_test },
            RegisteredTest { name: "ZTGUIDE_ADD_GUEST_LIVE", run: tests::ztguide_lifecycle::run_ztguide_add_guest_live_test },
            RegisteredTest { name: "ZTGUIDE_REMOVE_GUEST_LIVE", run: tests::ztguide_lifecycle::run_ztguide_remove_guest_live_test },
            RegisteredTest { name: "ZTGUIDE_RELEASE_GUESTS_LIVE", run: tests::ztguide_lifecycle::run_ztguide_release_guests_live_test },
            RegisteredTest { name: "ZTGUIDE_CLEAR_GOAL_LIVE", run: tests::ztguide_lifecycle::run_ztguide_clear_goal_live_test },
            RegisteredTest { name: "ZTGUIDE_INIT_STATUS_VARS_LIVE", run: tests::ztguide_lifecycle::run_ztguide_init_status_vars_live_test },
            RegisteredTest { name: "ZTGUIDE_SAVE_LOAD_LIVE", run: tests::ztguide_lifecycle::run_ztguide_save_load_live_test },
            RegisteredTest { name: "ZTGUIDE_GET_HAB_FROM_VA_LIVE", run: tests::ztguide_habitats::run_ztguide_get_hab_from_va_live_test },
            RegisteredTest { name: "ZTGUIDE_GET_RANDOM_ASSIGNED_HABITAT_LIVE", run: tests::ztguide_habitats::run_ztguide_get_random_assigned_habitat_live_test },
            RegisteredTest { name: "ZTGUIDE_GET_NEEDIEST_VA_LIVE", run: tests::ztguide_habitats::run_ztguide_get_neediest_va_live_test },
            RegisteredTest { name: "ZTGUIDE_TRIGGER_NEARBY_GUESTS_LIVE", run: tests::ztguide_trigger::run_ztguide_trigger_nearby_guests_live_test },
            RegisteredTest { name: "ZTGUIDE_TRIGGER_REAL_FOLLOW_LIVE", run: tests::ztguide_trigger::run_ztguide_trigger_real_follow_live_test },
            RegisteredTest { name: "ZTGUIDE_UPDATE_GOALS_LIVE", run: tests::ztguide_goals::run_ztguide_update_goals_live_test },
            RegisteredTest { name: "ZTSOUNDSCAPE_DESTRUCT", run: tests::ztsoundscape::run_ztsoundscape_destruct_test },
            // Run last (see this test's own doc comment): a one-shot wiring smoke test for start()/stop(),
            // which read the live GLOBAL_ZTScenarioMgr/GLOBAL_ZTApp singletons, run the Rust
            // soundscape ctor/init + vanilla destructor end to end, and call through to real vanilla
            // unpauseGame.
            // Fails on any vanilla call on the port's move objects made before it, so it follows the unit tests.
            RegisteredTest { name: "BFMOVE_TRAP_LIVE", run: tests::bfmove::run_bfmove_trap_test },
            RegisteredTest { name: "ZTGAMEMGR_START_STOP_SMOKE", run: tests::ztgamemgr::run_gamemgr_start_stop_smoke_test },
            // ZTGameMgr destructor live test: calls start() itself, on the same live singletons the smoke test reads.
            RegisteredTest { name: "ZTGAMEMGR_DESTRUCT", run: tests::ztgamemgr::run_gamemgr_destruct_test },
            RegisteredTest { name: "ZTHABITAT_DESTRUCTOR_REACHED", run: tests::zthabitatmgr::run_habitat_destructor_reached_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_CONSTRUCTOR_REACHED", run: tests::zttankexhibit::run_tankexhibit_constructor_reached_test },
            // ZTGameMgr real-zoo save/load round trip: mutates the live
            // singleton's cash/date/elapsed_sim_ticks in place (there's no cheap standalone copy of a
            // fully-populated real ZTGameMgr to load into instead) - run genuinely last so nothing above
            // depends on those fields being untouched afterward.
            RegisteredTest { name: "ZTGAMEMGR_REAL_ZOO_SAVE_LOAD_ROUNDTRIP_LIVE", run: tests::ztgamemgr::run_ztgamemgr_real_zoo_save_load_roundtrip_live_test },
            // Restores staff assignments after each pole; kept at the end because it frees and re-allocates
            // vanilla freelist nodes and temporarily empties every staff member's assigned-habitat list.
            RegisteredTest { name: "ZTHABITATMGR_CLEAR_ALL_STAFF_HABITATS_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_clear_all_staff_habitats_live_test },
            // Destroys every habitat in the live zoo and reloads the test save between poles and at the end, so it
            // must run after every other live test.
            RegisteredTest { name: "LOAD_EQUIVALENCE_LIVE", run: tests::load_equivalence::run_load_equivalence_live_test },
            RegisteredTest { name: "ZTSHOWINFO_SAVE_IGNORES_STALE_COUNTS_LIVE", run: tests::zthabitatmgr::run_ztshowinfo_save_ignores_stale_counts_live_test },
            RegisteredTest { name: "ZTWORLDMGR_SAVE_FILE_ROUNDTRIP_LIVE", run: tests::zthabitatmgr::run_ztworldmgr_save_file_roundtrip_live_test },
            RegisteredTest { name: "ZTWORLDMGR_SIMULATED_PLAY_THEN_SAVE_LIVE", run: tests::zthabitatmgr::run_ztworldmgr_simulated_play_then_save_live_test },
            RegisteredTest { name: "STRING_ID_FIELDS_SAVE_LIVE", run: tests::string_ids::run_string_id_fields_save_test },
            RegisteredTest { name: "SAVE_TRAILER_LIVE", run: tests::string_ids::run_save_trailer_test },
            RegisteredTest { name: "SAVE_TRAILER_REMAP_LIVE", run: tests::string_ids::run_save_trailer_remap_test },
            RegisteredTest { name: "SAVE_ALIASES_LIVE", run: tests::string_ids::run_save_aliases_test },
            RegisteredTest { name: "MISSING_CONTENT_LIVE", run: tests::missing_content::run_missing_content_test },
            RegisteredTest { name: "SECTIONED_TRAILER_LIVE", run: tests::missing_content::run_sectioned_trailer_test },
            RegisteredTest { name: "DAMAGED_SAVE_LIVE", run: tests::missing_content::run_damaged_save_test },
            RegisteredTest { name: "KEEP_NAMES_ACROSS_LANGUAGES_LIVE", run: tests::missing_content::run_keep_names_across_languages_test },
            RegisteredTest { name: "ATOMIC_SAVE_LIVE", run: tests::atomic_save::run_atomic_save_test },
            RegisteredTest { name: "ZTWORLDMGR_PERSISTENCE_LIVE", run: tests::bfworldmgr::run_ztworldmgr_persistence_live_test },
            RegisteredTest { name: "ZTAIMGR_ENTITY_HANDLERS_REAL_UNIT_LIVE", run: tests::real_unit::run_entity_handlers_real_unit_test },
            RegisteredTest { name: "ZTAIMGR_HUNTER_PREY_REAL_UNIT_LIVE", run: tests::real_unit::run_hunter_prey_real_unit_test },
            RegisteredTest { name: "ZTGOAL_ENGINE_SAVE_LIVE", run: tests::ztgoal_engine::run_ztgoal_engine_save_live_test },
            // Reloads the live zoo.
            RegisteredTest { name: "ZTGOAL_ENGINE_TICK_LIVE", run: tests::ztgoal_engine::run_ztgoal_engine_tick_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_FOOD_LIVE", run: tests::ztgoal_world::run_ztgoal_world_food_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_LITTER_LIVE", run: tests::ztgoal_world::run_ztgoal_world_litter_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_HEAL_LIVE", run: tests::ztgoal_world::run_ztgoal_world_heal_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_DONATION_LIVE", run: tests::ztgoal_world::run_ztgoal_world_donation_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_TANK_LIVE", run: tests::ztgoal_world::run_ztgoal_world_tank_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_MOVES_LIVE", run: tests::ztgoal_world::run_ztgoal_world_moves_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_LEAVING_LIVE", run: tests::ztgoal_world::run_ztgoal_world_leaving_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_CAPTURE_LIVE", run: tests::ztgoal_world::run_ztgoal_world_capture_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_MATING_LIVE", run: tests::ztgoal_world::run_ztgoal_world_mating_live_test },
            RegisteredTest { name: "ZTGOAL_WORLD_TANK_DRAIN_LIVE", run: tests::ztgoal_world::run_ztgoal_world_tank_drain_live_test },
            RegisteredTest { name: "OWNED_STRINGS_OWNERSHIP_LIVE", run: tests::owned_strings::run_owned_strings_ownership_live_test },
            // Reloads the test zoo, so what follows starts from it as saved.
            RegisteredTest { name: "SCRIPTING_EVENTS_LIVE", run: tests::scripting::run_scripting_events_live_test },
            RegisteredTest { name: "SCRIPTING_ZOO_LIVE", run: tests::scripting::run_scripting_zoo_live_test },
            RegisteredTest { name: "SCRIPTING_UNITS_LIVE", run: tests::scripting::run_scripting_units_live_test },
            RegisteredTest { name: "SCRIPTING_EXHIBITS_LIVE", run: tests::scripting::run_scripting_exhibits_live_test },
            RegisteredTest { name: "SCRIPTING_CHANGES_LIVE", run: tests::scripting_changes::run_scripting_changes_live_test },
            RegisteredTest { name: "SCRIPTING_HELD_LIVE", run: tests::scripting_changes::run_scripting_held_live_test },
            RegisteredTest { name: "SCRIPTING_ACTIONS_LIVE", run: tests::scripting_actions::run_scripting_actions_live_test },
            RegisteredTest { name: "SCRIPTING_GAMEPLAY_EVENTS_LIVE", run: tests::scripting_events::run_scripting_gameplay_events_live_test },
            RegisteredTest { name: "SCRIPTING_SAVED_LIVE", run: tests::scripting_saved::run_scripting_saved_live_test },
            RegisteredTest { name: "SCRIPTING_TYPES_LIVE", run: tests::scripting_types::run_scripting_types_live_test },
            RegisteredTest { name: "SCRIPTING_SAMPLE_LIVE", run: tests::scripting_sample::run_scripting_sample_live_test },
            RegisteredTest { name: "SCRIPTING_BEHAVIOR_LIVE", run: tests::scripting_behaviors::run_scripting_behavior_live_test },
            RegisteredTest { name: "SCRIPTING_BEHAVIOR_SAVE_LIVE", run: tests::scripting_behaviors::run_scripting_behavior_save_live_test },
            RegisteredTest { name: "SCRIPTING_BEHAVIOR_REMOVAL_LIVE", run: tests::scripting_behaviors::run_scripting_behavior_removal_live_test },
            RegisteredTest { name: "ZTMAPVIEW_REMOVE_ENTITY_REAL_VS_PORT", run: tests::ztmapview::run_ztmapview_remove_entity_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE2_SELECTION_AND_REMOVAL_LIVE", run: tests::ztmapview::run_ztmapview_stage2_selection_and_removal_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE6_MAP_CLICKS_LIVE", run: tests::ztmapview::run_ztmapview_stage6_map_clicks_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE7_TERRAFORM_LIVE", run: tests::ztmapview::run_ztmapview_stage7_terraform_test },
            RegisteredTest { name: "ZTMAPVIEW_STAGE8_BULLDOZER_LIVE", run: tests::ztmapview::run_ztmapview_stage8_bulldozer_test },
            RegisteredTest {
                name: "ZTMAPVIEW_STAGE9_HABITAT_ASSIGN_AND_TANK_LIVE",
                run: tests::ztmapview::run_ztmapview_stage9_habitat_assign_and_tank_test,
            },
            RegisteredTest {
                name: "ZTMAPVIEW_STAGE18_PLACE_ENTITY_LIVE",
                run: tests::ztmapview::run_ztmapview_stage18_place_entity_test,
            },
            RegisteredTest {
                name: "ZTMAPVIEW_STAGE19_UNDO_LAST_ACTION_LIVE",
                run: tests::ztmapview::run_ztmapview_stage19_undo_last_action_test,
            },
            RegisteredTest {
                name: "PANEL_COMMANDS_STAGE10_LIVE",
                run: tests::ui_panels::run_stage10_panel_commands_live_test,
            },
            RegisteredTest {
                name: "UI_STATE_SYNC_STAGE11_LIVE",
                run: tests::ui_panels::run_stage11_ui_state_sync_live_test,
            },
            RegisteredTest { name: "SCRIPTING_STARTUP_LIVE", run: tests::scripting::run_scripting_startup_live_test },
            RegisteredTest { name: "ZTHABITATMGR_RUST_ALLOCATION_LIFECYCLE", run: tests::zthabitatmgr::run_zthabitatmgr_rust_allocation_lifecycle_test },
            RegisteredTest { name: "ZTHABITATMGR_REMOVE_ALL_HABITATS_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_remove_all_habitats_live_test },
            RegisteredTest { name: "ZTHABITATMGR_CLEAR_LIVE", run: tests::zthabitatmgr::run_zthabitatmgr_clear_live_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_DESTRUCTOR_REACHED", run: tests::zttankexhibit::run_tankexhibit_destructor_reached_test },
            RegisteredTest { name: "ZTTANKEXHIBIT_DESTRUCTOR_VTABLE_LIVE", run: tests::zttankexhibit::run_tankexhibit_destructor_vtable_live_test },
            // Runs both poles (all `::ztscenario::` detours off vs all on) for a fixed set of scenarios
            // (`scn36`, `scn32`, `freeform/beach.scn`), diffs the dumps in memory, and reloads the test zoo afterwards.
            RegisteredTest {
                name: "ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT",
                run: tests::ztscenariomgr_dump::run_ztscenario_load_dump_real_vs_port_test,
            },
            // Replaces the live world with each requested scenario's own save, so it stays last. Does nothing unless
            // `OPENZT_TEST_SCENARIO` names scenarios (see the test file's doc comment).
            RegisteredTest { name: "ZTSCENARIO_LOAD_DUMP", run: tests::ztscenariomgr_dump::run_ztscenario_load_dump_test },
        ]
    }

    /// `run_load_live_zoo` always logs exactly one `LOAD_LIVE_ZOO` line (success or failure) but isn't
    /// itself a `RegisteredTest` - its bool return value is what gates `live_zoo_tests`, so it's called
    /// directly rather than through `run_registered_tests`. Counted here so it isn't silently dropped
    /// from the expected total.
    const LOAD_LIVE_ZOO_COUNT: usize = 1;

    /// Total number of `Test Passed`/`Test Failed`/skip lines the battery is expected to produce if it
    /// runs to completion: `LOAD_LIVE_ZOO_COUNT` plus every `RegisteredTest` entry across the three
    /// lists - the single source of truth, with no separate hand-maintained count.
    fn expected_test_count() -> usize {
        LOAD_LIVE_ZOO_COUNT + early_tests().len() + always_late_tests().len() + live_zoo_tests().len()
    }

    // TODO: Fix this so it works with a crate/mod prefix
    #[detour(LOAD_LANG_DLLS)]
    unsafe extern "thiscall" fn detour_target(this: *const u32) -> u32 {
        info!("Detour success");
        record_timing("PHASE battery_start", Default::default());
        if crate::reimplementation_tests::sim_trace::requested() || crate::reimplementation_tests::command_line_report::requested() {
            return unsafe { LOAD_LANG_DLLS_DETOUR.call(this) };
        }

        // Read filepath from environment variable with default
        let failure_log_path =
            std::env::var("OPENZT_TEST_LOG").unwrap_or_else(|_| "C:\\Program Files (x86)\\Microsoft Games\\Zoo Tycoon\\openzt_test.log".to_string());

        // Create or truncate the file
        let mut failure_log = match OpenOptions::new().create(true).write(true).truncate(true).open(&failure_log_path) {
            Ok(file) => Some(file),
            Err(e) => {
                error!("Failed to create failure log file '{}': {}", failure_log_path, e);
                None
            }
        };

        // Written before anything else runs, so a battery that crashes or hangs partway through still
        // leaves behind how many result lines to expect - compare that count against how many
        // `Test Passed`/`Test Failed`/skip lines actually made it into the log to see how far it got.
        write_battery_marker(&mut failure_log, &format!("OpenZT reimplementation-test battery started: {} tests expected", expected_test_count()));

        let fail_flag = run_registered_tests(&early_tests(), &mut failure_log);

        // `GLOBAL_ZTWorldMgr` isn't initialized yet at this injection point (this early,
        // `LOAD_LANG_DLLS` hasn't even loaded language DLLs yet) - confirmed live via the Lua
        // console's `get_zt_world_mgr()` - but *is* true by the time `ZTApp::updateSim` starts
        // ticking (entity types load during app init, before the main loop starts). So: stash this
        // battery's `fail_flag` and hand off to the real `LOAD_LANG_DLLS` instead of exiting here,
        // so the game actually continues init through to the main loop; `detour_update_sim` below
        // runs `always_late_tests()`/`live_zoo_tests()` on the first tick and does the final exit
        // for the whole combined battery.
        EARLY_TESTS_FAILED.store(fail_flag, Ordering::SeqCst);
        record_timing("PHASE early_tests_done", Default::default());
        unsafe { LOAD_LANG_DLLS_DETOUR.call(this) }
    }

    static EARLY_TESTS_FAILED: AtomicBool = AtomicBool::new(false);
    static RAN_UPDATE_SIM_TESTS: Once = Once::new();

    #[detour(UPDATE_SIM)]
    unsafe extern "thiscall" fn detour_update_sim(this_ptr: *const u32, param_2: u32) {
        if crate::reimplementation_tests::sim_trace::requested() {
            crate::reimplementation_tests::sim_trace::run_and_exit(this_ptr as u32, |delta| unsafe {
                UPDATE_SIM_DETOUR.call(this_ptr, delta)
            });
        }
        if crate::reimplementation_tests::command_line_report::requested() {
            crate::reimplementation_tests::command_line_report::report_and_exit();
        }
        RAN_UPDATE_SIM_TESTS.call_once(run_on_completion_reset_test_and_exit);
        unsafe { UPDATE_SIM_DETOUR.call(this_ptr, param_2) }
    }

    /// Runs on `ZTApp::updateSim`'s first tick (see `detour_update_sim`), once `GLOBAL_ZTWorldMgr` is
    /// actually initialized - `always_late_tests()`'s first entry,
    /// `ZTRESEARCHPROGRAM_ON_COMPLETION_RESET`, is what actually needs that (see its own doc comment
    /// in `tests/ztresearch.rs`). Appends to the same log file `detour_target` started, then performs
    /// the final exit for the whole combined battery.
    fn run_on_completion_reset_test_and_exit() {
        let failure_log_path =
            std::env::var("OPENZT_TEST_LOG").unwrap_or_else(|_| "C:\\Program Files (x86)\\Microsoft Games\\Zoo Tycoon\\openzt_test.log".to_string());
        let mut failure_log = match OpenOptions::new().create(true).append(true).open(&failure_log_path) {
            Ok(file) => Some(file),
            Err(e) => {
                error!("Failed to open failure log file '{}': {}", failure_log_path, e);
                None
            }
        };

        record_timing("PHASE first_update_sim_tick", Default::default());
        tests::scripting::note_startup();
        let mut fail_flag = EARLY_TESTS_FAILED.load(Ordering::SeqCst);

        fail_flag |= run_registered_tests(&always_late_tests(), &mut failure_log);

        // Loads a real save file directly, so GLOBAL_ZTWorldMgr/GLOBAL_ZTHabitatMgr go from
        // empty/synthetic to real, populated state. Everything in `live_zoo_tests` runs against that
        // real zoo instead of a standalone/synthetic struct.
        let live_zoo = live_zoo_tests();
        let load_started = std::time::Instant::now();
        let loaded = run_load_live_zoo(&mut failure_log);
        record_timing("LOAD_LIVE_ZOO", load_started.elapsed());
        if loaded {
            fail_flag |= run_registered_tests(&live_zoo, &mut failure_log);
        } else {
            // Explicit per-test skip line (mirroring every other graceful skip in this file) instead of
            // silently producing no line at all - this is exactly the ambiguity this registry-driven
            // battery was built to remove: previously, a failed live-zoo load meant these 21 tests just
            // never appeared in the log, indistinguishable from a mid-battery crash.
            for test in &live_zoo {
                info!("Skipping {}: live zoo not loaded", test.name);
                write_success_line(&mut failure_log, &format!("{} (skipped: live zoo not loaded)", test.name));
            }
        }

        // `BFMOVE_TRAP_LIVE` only sees the calls made before it in its own process, so every process checks at its end.
        let stray_trap_hits = tests::bfmove::stray_trap_hits();
        if stray_trap_hits != 0 {
            fail_flag = true;
            if let Some(log_file) = &mut failure_log {
                let _ = log_file.write_all(format!("Test Failed move object traps: vanilla made {stray_trap_hits} virtual call(s)\n").as_bytes());
            }
        }

        // A skip nobody expected means a test ran against nothing. Skipping must be loud, not a silent pass.
        let (unexpected_skips, zoo_gaps) = crate::reimplementation_tests::harness::classify_skips();
        for skip in &unexpected_skips {
            error!("Unexpected skip: {}", skip);
            if let Some(log_file) = &mut failure_log {
                let _ = log_file.write_all(format!("Test Failed unexpected skip: {}
", skip).as_bytes());
            }
        }
        for gap in &zoo_gaps {
            write_battery_marker(&mut failure_log, &format!("known test-zoo gap: {gap}"));
        }
        fail_flag |= !unexpected_skips.is_empty();
        write_battery_marker(
            &mut failure_log,
            &format!("skips: {} unexpected, {} known test-zoo gaps", unexpected_skips.len(), zoo_gaps.len()),
        );

        write_battery_marker(
            &mut failure_log,
            &format!(
                "OpenZT reimplementation-test battery finished: {} tests expected, overall {}",
                expected_test_count(),
                if fail_flag { "FAILED" } else { "PASSED" }
            ),
        );

        record_timing("PHASE battery_finished", Default::default());

        if fail_flag {
            error!("Proptest failed for some cases, check the failure log at: {}", failure_log_path);
            std::process::exit(1);
        }
        std::process::exit(0);
    }

    /// Reloads the test zoo as a registered test, so a stretch of tests that leaves it changed can be followed by a clean one.
    pub(in crate::reimplementation_tests) fn run_reload_test_zoo_test(failure_log: &mut Option<std::fs::File>) -> bool {
        let test_name = "RELOAD_TEST_ZOO_AFTER_TANK_TESTS";
        if run_load_live_zoo(&mut None) {
            write_success_line(failure_log, test_name);
            false
        } else {
            crate::reimplementation_tests::harness::finish_test(test_name, vec!["the test zoo did not reload".to_string()], failure_log)
        }
    }

    /// Default path for `run_load_live_zoo`'s save file - a real save (not embedded/synthetic) placed
    /// in the actual Zoo Tycoon "Saved Games" directory, overridable via `OPENZT_TEST_ZOO` for anyone
    /// whose install lives elsewhere.
    const DEFAULT_TEST_ZOO_PATH: &str = r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\Saved Games\reimplementation-test-zoo.zoo";

    /// Loads `OPENZT_TEST_ZOO` (or `DEFAULT_TEST_ZOO_PATH`) into the running game, bringing up a real,
    /// fully-populated `GLOBAL_ZTWorldMgr`/`GLOBAL_ZTHabitatMgr`/etc. - unlike every test above this
    /// point in the battery, which only ever build standalone/synthetic structs.
    ///
    /// Calls `FOPEN`/`ZTUI_GAMEOPTS_LOAD_FILE`/`FCLOSE` directly - the same primitives
    /// `ZTUI::gameopts::loadGame`/`ZTUI::clickContinue` use, minus the file-picker dialog and UI click
    /// handlers, neither of which touches `GLOBAL_ZTWorldMgr`/`GLOBAL_ZTHabitatMgr`.
    ///
    /// Returns `true` only on a real load success (`LOAD_FILE`'s low byte non-zero).
    pub(in crate::reimplementation_tests) fn run_load_live_zoo(failure_log: &mut Option<std::fs::File>) -> bool {
        let test_name = "LOAD_LIVE_ZOO";
        let path = std::env::var("OPENZT_TEST_ZOO").unwrap_or_else(|_| DEFAULT_TEST_ZOO_PATH.to_string());

        let path_cstring = match CString::new(path.clone()) {
            Ok(c) => c,
            Err(e) => {
                error!("{}: path {:?} contains a NUL byte: {}", test_name, path, e);
                if let Some(log_file) = failure_log {
                    let _ = log_file.write_all(format!("Test Failed {}: path {:?} contains a NUL byte: {}\n", test_name, path, e).as_bytes());
                }
                return false;
            }
        };
        let mode_cstring = c"rb";

        let file_ptr = unsafe { standalone::FOPEN.original()(path_cstring.as_ptr() as u32, mode_cstring.as_ptr()) };
        if file_ptr.is_null() {
            error!("{}: fopen failed for {:?} (file missing? see OPENZT_TEST_ZOO)", test_name, path);
            if let Some(log_file) = failure_log {
                let _ = log_file.write_all(format!("Test Failed {}: fopen failed for {:?}\n", test_name, path).as_bytes());
            }
            return false;
        }

        let load_started = std::time::Instant::now();
        let load_result = unsafe { ZTUI_GAMEOPTS_LOAD_FILE.hooked()(file_ptr as *const u8) };
        crate::reimplementation_tests::harness::LOAD_COUNT.fetch_add(1, Ordering::Relaxed);
        crate::reimplementation_tests::harness::LOAD_NANOS.fetch_add(load_started.elapsed().as_nanos() as u64, Ordering::Relaxed);
        unsafe { standalone::FCLOSE.original()(file_ptr) };

        let success = (load_result & 0xff) != 0;
        if success {
            crate::reimplementation_tests::state_diff::LIVE_ZOO_LOADED.store(true, Ordering::SeqCst);
            info!("{}: loaded {:?}", test_name, path);
            write_success_line(failure_log, test_name);
        } else {
            error!("{}: LOAD_FILE reported failure (raw result {:#010x}) for {:?}", test_name, load_result, path);
            if let Some(log_file) = failure_log {
                let _ = log_file.write_all(format!("Test Failed {}: LOAD_FILE reported failure (raw result {:#010x}) for {:?}\n", test_name, load_result, path).as_bytes());
            }
        }
        success
    }

}
