# Integration tests

Live-game mod/patch integration tests. Linked from `AGENTS.md`.

## Integration Tests

OpenZT includes an integration testing framework that runs tests in a live game environment. These tests verify mod loading, patch application, and resource management using the actual game engine.

**Running Integration Tests**:
```bash
# Run all integration tests (builds release, launches game, displays results automatically)
./openzt.bat integration-tests
```

The `integration-tests` command:
- Builds the DLL in release mode with the `integration-tests` feature flag
- Launches Zoo Tycoon and waits for tests to complete
- Displays test results automatically after the game exits
- Shows paths to log files for detailed debugging

**Checking Test Results**:
```bash
# View the integration test log
cat "C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\openzt_integration_tests.log"

# View detailed OpenZT logs (patch application, errors, etc.)
cat "C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\openzt.log"
```

**Test Output**: one `✓ test_name`/`✗ test_name` line per test under a heading per module, then
`Results: N passed, M failed` and `ALL TESTS PASSED` (or the failures). Counts change as tests are added; trust the log.

**Test modules** (`openzt/src/integration_tests/`): `dependency_resolution`, `patch_rollback`, `loading_order`,
`localisation`, `unified_loading_order`, `legacy_attributes`, `patch_conditions`, `patch_source_resolution`,
`permitted_archive_patterns`, `disabled_ztd`, `shortcuts`, `extensions`, `mod_scripts`. Each module's `run_all_tests()` lists its tests; read the module for what it covers. Notable behaviours:
- Loading order is deterministic (category order NoPatch → Mixed → PatchOnly, alphabetical within a category).
- Patch error modes (continue, abort, abort_mod) use a shadow resource system for transactional application.
- Habitat/location registration: always look up by the TOML key identifier (e.g. `test_habitat_a`), not the display name.

**Creating New Tests**:

1. Add a test function to the appropriate module and list it in that module's `integration_tests![...]` invocation (the
   macro generates `run_all_tests()` and wraps each test in `catch_test_panic`):
```rust
integration_tests![
    test_existing_feature,
    test_your_new_feature,  // Add here
];

fn test_your_new_feature() -> TestResult {
    let test_name = "test_your_new_feature";

    // Setup test data, perform the operation, then verify:
    if expected == actual {
        TestResult::pass(test_name)
    } else {
        TestResult::fail(test_name, format!("Expected {}, got {}", expected, actual))
    }
}
```

2. For tests requiring mod resources, use the embedded test mod pattern:
```rust
// In loading_order.rs - embed test TOML files
const DEF_FILE: &str = include_str!("../../resources/test/your-test/defs/test.toml");

// Add to create_test_mod_file_map()
file_map.insert(
    "defs/test.toml".to_string(),
    DEF_FILE.as_bytes().to_vec().into_boxed_slice(),
);
```

3. Create test resource files in `openzt/resources/test/your-test/`:
```
your-test/
├── meta.toml
└── defs/
    └── test.toml
```

**Embedded Test Mod Pattern**:

Integration tests use an embedded mod approach where test resources are compiled directly into the binary:

- Test files are embedded using `include_str!()` and `include_bytes!()`
- No ZIP file creation or installation required
- Changes to test resources take effect on next build
- Zero runtime overhead - resources are in memory at compile time

**Important Notes**:

- Tests run in a live game environment with initialized memory structures
- The game launches and exits automatically when tests complete
- Use the `--wait` flag to wait for the game to exit before returning control (recommended for automated workflows and CI)
- Test log is always written to `C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\openzt_integration_tests.log`
- Load order tracking is only enabled with `integration-tests` feature flag
- Tests create temporary files (e.g., `animals/test.ai`) for verification
- **Habitat/Location Registration**: Always use the TOML key identifier (e.g., "test_habitat_a"), NOT the display name (e.g., "Test Habitat A") when looking up habitats/locations in tests
