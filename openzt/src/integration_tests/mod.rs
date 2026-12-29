#![allow(dead_code)]

use std::io::Write;
use tracing::{error, info};

#[cfg(target_os = "windows")]
use crate::detour_mod;

pub mod dependency_resolution;
pub mod disabled_ztd;
pub mod extensions;
pub mod legacy_attributes;
pub mod loading_order;
pub mod localisation;
pub mod mod_scripts;
pub mod patch_conditions;
pub mod patch_rollback;
pub mod patch_source_resolution;
pub mod permitted_archive_patterns;
pub mod shortcuts;
pub mod unified_loading_order;

/// Result of a single test
#[derive(Debug)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub error: Option<String>,
}

impl TestResult {
    pub fn pass(name: &str) -> Self {
        TestResult {
            name: name.to_string(),
            passed: true,
            error: None,
        }
    }

    pub fn fail(name: &str, error: String) -> Self {
        TestResult {
            name: name.to_string(),
            passed: false,
            error: Some(error),
        }
    }

    pub fn skip(name: &str, reason: &str) -> Self {
        TestResult {
            name: format!("{} (skipped: {})", name, reason),
            passed: true,
            error: None,
        }
    }
}

/// Run a single test with panic catching
pub fn catch_test_panic(test_name: &str, test_fn: fn() -> TestResult) -> TestResult {
    use std::panic::{self, AssertUnwindSafe};

    match panic::catch_unwind(AssertUnwindSafe(test_fn)) {
        Ok(result) => result,
        Err(panic_info) => {
            let panic_msg = if let Some(msg) = panic_info.downcast_ref::<String>() {
                msg.clone()
            } else if let Some(msg) = panic_info.downcast_ref::<&str>() {
                msg.to_string()
            } else {
                "Unknown panic".to_string()
            };
            TestResult::fail(test_name, format!("PANIC: {}", panic_msg))
        }
    }
}

/// Macro to generate the run_all_tests() function for integration test modules
///
/// Usage:
/// ```rust
/// integration_tests![
///     test_simple_dependency_chain,
///     test_circular_dependency_handling,
///     test_optional_dependency_warning,
/// ];
/// ```
#[macro_export]
macro_rules! integration_tests {
    ( $( $test_fn:ident ),* $(,)? ) => {
        pub fn run_all_tests() -> Vec<super::TestResult> {
            vec![
                $( super::catch_test_panic(stringify!($test_fn), $test_fn), )*
            ]
        }
    };
}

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

        unsafe { detour_zoo_main::init_detours() }.is_err().then(|| {
            error!("Error initialising zoo_main detours");
        });
    }
}

/// Setup test target files for loading order tests
fn setup_test_files() -> anyhow::Result<()> {
    use crate::resource_manager::{
        lazyresourcemap::add_ztfile,
        ztfile::{ZTFile, ZTFileType},
    };
    use std::ffi::CString;
    use std::path::Path;

    // Create animals/test.ai for habitat reference tests
    let test_ai_content = "[Habitat]\n";
    let test_ai_cstring = CString::new(test_ai_content)?;
    let test_ai_file = ZTFile::Text(test_ai_cstring, ZTFileType::Ai, test_ai_content.len() as u32);
    add_ztfile(Path::new(""), "animals/test.ai".to_string(), test_ai_file)?;

    // Create animals/test_order.ai for patch order tests
    let test_order_content = "[Test]\n";
    let test_order_cstring = CString::new(test_order_content)?;
    let test_order_file = ZTFile::Text(test_order_cstring, ZTFileType::Ai, test_order_content.len() as u32);
    add_ztfile(Path::new(""), "animals/test_order.ai".to_string(), test_order_file)?;

    // Create animals/test_message_ids.ai for the localisation mod's patches
    let message_ids_content = "[Test]
";
    let message_ids_cstring = CString::new(message_ids_content)?;
    let message_ids_file = ZTFile::Text(message_ids_cstring, ZTFileType::Ai, message_ids_content.len() as u32);
    add_ztfile(Path::new(""), "animals/test_message_ids.ai".to_string(), message_ids_file)?;

    Ok(())
}

/// Load the embedded test mod into the game
#[cfg(feature = "integration-tests")]
fn load_test_mod() -> anyhow::Result<()> {
    use crate::resource_manager::openzt_mods::load_open_zt_mod_from_memory;
    use std::path::Path;

    // `localisation::game::text` reads strings through `BFApp::loadString`, which this detours. The first finds the
    // language DLLs whose strings the second caches.
    crate::dll_dependencies::init();
    crate::string_registry::init();

    info!("Loading embedded test mod: loading-order-test");

    let file_map = loading_order::create_test_mod_file_map();
    load_open_zt_mod_from_memory(file_map, "loading-order-test", Path::new(""))?;

    info!("Loading embedded test mod: localisation-test");
    crate::localisation::game::set_locale_for_tests(localisation::LOCALE);
    load_open_zt_mod_from_memory(localisation::create_test_mod_file_map(), "localisation-test", Path::new(""))?;

    info!("Test mod loaded successfully");
    Ok(())
}

#[cfg(target_os = "windows")]
#[detour_mod]
mod detour_zoo_main {
    #[cfg(target_os = "windows")]
    use openzt_detour::generated::bfapp::LOAD_LANG_DLLS;
    use tracing::{error, info};

    use std::fs::OpenOptions;
    use std::io::Write as IoWrite;

    #[detour(LOAD_LANG_DLLS)]
    unsafe extern "thiscall" fn detour_target(_this: *const u32) -> u32 {
        info!("Integration tests starting...");

        // Clear load order tracker
        #[cfg(feature = "integration-tests")]
        crate::resource_manager::openzt_mods::loading::clear_load_tracker();

        // Setup test target files for loading order tests
        if let Err(e) = super::setup_test_files() {
            error!("Failed to setup test files: {}", e);
            std::process::exit(1);
        }

        // Load embedded test mod
        if let Err(e) = super::load_test_mod() {
            error!("Failed to load test mod: {}", e);
            std::process::exit(1);
        }

        // Load legacy test files and trigger legacy loading
        #[cfg(feature = "integration-tests")]
        {
            info!("Loading test legacy .cfg and .ai files...");
            // Load test files into resource system
            if let Err(e) = crate::integration_tests::legacy_attributes::load_test_legacy_files() {
                error!("Failed to load test legacy files: {}", e);
                std::process::exit(1);
            }
            // Trigger legacy loading from test files
            if let Err(e) = crate::resource_manager::load_legacy_entities_from_test_files() {
                error!("Failed to load legacy entities from test files: {}", e);
                std::process::exit(1);
            }
        }

        // Read filepath from environment variable with default
        let test_log_path =
            std::env::var("OPENZT_TEST_LOG").unwrap_or_else(|_| "C:\\Program Files (x86)\\Microsoft Games\\Zoo Tycoon\\openzt_integration_tests.log".to_string());

        // Create or truncate the file
        let mut test_log = match OpenOptions::new().create(true).write(true).truncate(true).open(&test_log_path) {
            Ok(mut file) => {
                // Write UTF-8 BOM so Windows terminals correctly display the file
                let _ = file.write_all(&[0xEF, 0xBB, 0xBF]);
                Some(file)
            },
            Err(e) => {
                error!("Failed to create test log file '{}': {}", test_log_path, e);
                None
            }
        };

        let mut write_log = |msg: &str| {
            info!("{}", msg);
            if let Some(ref mut log_file) = test_log {
                let _ = writeln!(log_file, "{}", msg);
            }
        };

        write_log("=== OpenZT Integration Tests ===");
        write_log("");

        // Run dependency resolution tests
        write_log("Running dependency resolution tests...");
        let dependency_results = super::dependency_resolution::run_all_tests();

        let mut total_passed = 0;
        let mut total_failed = 0;

        for result in &dependency_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run patch rollback tests
        write_log("Running patch rollback tests...");
        let patch_results = super::patch_rollback::run_all_tests();

        for result in &patch_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run loading order tests
        write_log("Running loading order tests...");
        let loading_results = super::loading_order::run_all_tests();

        for result in &loading_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run localisation tests
        write_log("Running localisation tests...");
        let localisation_results = super::localisation::run_all_tests();

        for result in &localisation_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run mod script tests
        write_log("Running mod script tests...");
        let mod_scripts_results = super::mod_scripts::run_all_tests();

        for result in &mod_scripts_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run unified loading order tests
        write_log("Running unified loading order tests...");
        let unified_loading_results = super::unified_loading_order::run_all_tests();

        for result in &unified_loading_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run legacy attributes tests
        write_log("Running legacy attributes tests...");
        let legacy_attributes_results = super::legacy_attributes::run_all_tests();

        for result in &legacy_attributes_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run disabled ZTD tests
        write_log("Running disabled ZTD tests...");
        let disabled_ztd_results = super::disabled_ztd::run_all_tests();

        for result in &disabled_ztd_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run permitted archive patterns tests
        write_log("Running permitted archive pattern tests...");
        let permitted_archive_patterns_results = super::permitted_archive_patterns::run_all_tests();

        for result in &permitted_archive_patterns_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run shortcut tests
        write_log("Running shortcut tests...");
        let shortcuts_results = super::shortcuts::run_all_tests();

        for result in &shortcuts_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run extension tests
        write_log("Running extension tests...");
        let extensions_results = super::extensions::run_all_tests();

        for result in &extensions_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run patch source resolution tests
        write_log("Running patch source resolution tests...");
        let patch_source_results = super::patch_source_resolution::run_all_tests();

        for result in &patch_source_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");

        // Run patch conditions tests
        write_log("Running patch conditions tests...");
        let patch_conditions_results = super::patch_conditions::run_all_tests();

        for result in &patch_conditions_results {
            if result.passed {
                write_log(&format!("  ✓ {}", result.name));
                total_passed += 1;
            } else {
                write_log(&format!("  ✗ {} - {}", result.name, result.error.as_ref().unwrap_or(&"Unknown error".to_string())));
                total_failed += 1;
            }
        }

        write_log("");
        write_log(&format!("Results: {} passed, {} failed", total_passed, total_failed));

        if total_failed > 0 {
            write_log("");
            write_log(&format!("FAILED - Check log at: {}", test_log_path));
            std::process::exit(1);
        } else {
            write_log("");
            write_log("ALL TESTS PASSED");
            std::process::exit(0);
        }
    }
}
