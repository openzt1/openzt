# Reimplementation-comparison tests and the battery

Live real-vs-port comparison tests, how to add one, and running the battery. Linked from `AGENTS.md`.

## Live Reimplementation-Comparison Tests

Separate from integration tests: the `reimplementation-tests` feature (`openzt/src/reimplementation_tests/`, always enabled by `openzt-test-dll`) builds standalone instances of a reimplemented struct, calls the real vanilla function via `.vanilla()()` on one and the Rust reimplementation on the other, and compares results/state field-by-field. Same `./openzt.bat build --test` / `run --test --wait` workflow as above; results append to `openzt_test.log` (`OPENZT_TEST_LOG` env var overrides the path).

**⚠️ Never free real vanilla output through Rust's allocator, or vice versa.** See "Cross-allocator memory safety" in `AGENTS.md`. When a real, undetoured mutator is called live in a test and might allocate or link nodes of its own, build a leak-only teardown for that side (see `ztthoughtmgr.rs`'s `live_support::destroy_standalone_mgr_leaking_nodes`). A cross-allocator free can crash with no dialog and an empty `openzt.log`, so a test run that "just exits" is worth rerunning before concluding anything.

**⚠️ A `generated.rs` destructor-shaped entry may not take the class's own pointer.** More than once (`ztgamemgr_menumusichandler`'s `MENU_MUSIC_HANDLER_0`; `ztshowstate`'s original `ZTSHOW_STATE`, since corrected) a destructor address the generator pass clustered into one class's module turned out to actually be a *different* class's own destructor (typically the derived class that embeds the named one), which tears the named class down only as an inlined tail - after first adjusting `this` by some base-class offset and restoring *its own* vtable. Calling such an entry directly with the named class's bare pointer (e.g. to build a standalone live-test fixture) reads/writes past that allocation and can crash the live battery outright, with no exception logged (it can look like the game just exited). Before calling any destructor-shaped `generated.rs` entry against a standalone fixture, read its `.asm`'s first few instructions: an unexpected `ADD ECX, N`/similar `this`-adjustment, or a vtable restore for a class other than the one you're testing, means it belongs to that other (usually enclosing) class and needs a `this` pointer embedded inside a real instance of *it*, not a bare pointer to the class under test. If you find one, this is exactly the kind of generator-pass mislabeling the section above says to surface rather than hand-edit.

**⚠️ A module's live-test detours must be wired into `reimplementation_tests::init()`, separately from `lib.rs`.** `openzt-test-dll`'s `DllMain` calls `openztlib::reimplementation_tests::init()` directly - it never runs `lib.rs`'s own `LOAD_LANG_DLLS_DETOUR`-gated boot cascade at all. `reimplementation_tests::init()` (in `openzt/src/reimplementation_tests/mod.rs`) keeps its own separate, explicit list of which modules' `::init()` to call for the live battery. A module wired only into `lib.rs`'s cascade (see "Wire a new module into `lib.rs`" in the Reimplementation Pattern section below) never gets its detours installed under `run --test`/`build --test` - and this fails **silently**: `init_detours()` for the missing module is simply never called, there is no error to see, and every `.hooked()` call in that module's own live tests quietly falls through to real, un-detoured vanilla code. A comparison test can still *pass* this way, by coincidence (real and ported behavior happen to agree on the cases exercised), giving zero actual coverage while looking green. **Always add both**: the module's `::init()` call to `reimplementation_tests::init()`'s list, and a `<CLASS>_DETOURS_ENABLED` test alongside its other live tests (`ztgamemgr_menumusichandler`/`ztsoundscape`/`zoostatus`/`ztshowstate` all follow the same `live_support::detour_status()` → per-detour `.is_enabled()` pattern) - the enabled-check is the only thing in the battery that catches a missing-wiring gap directly, rather than it hiding behind a false-positive comparison test.

### How to add a new live test

The mechanics are spread across the `RegisteredTest` type (`reimplementation_tests/harness.rs`), the ordered list builders
(`reimplementation_tests/battery.rs`), the per-class test files (`reimplementation_tests/tests/<class>.rs`, mirroring the
production `openzt/src/<class>.rs` layout) and the `io_redirect` submodule. Read an existing test close to what you're adding (e.g. `ZTSHOWMGR_SAVE_LOAD`
for a save/load round trip, `ZTSHOW_GET_SHOW_SCRIPT_STATE` for a pure fixture comparison) before writing a new
one from scratch.

1. **Write the test function**: a private `fn run_<name>_test(failure_log: &mut Option<std::fs::File>) -> bool`
   in the class's file under `reimplementation_tests/tests/` (for a new class, create `tests/<class>.rs` and add
   `pub(crate) mod <class>;` to `tests/mod.rs`). Import what it needs at the top of that file, e.g.
   `use crate::reimplementation_tests::harness::{finish_test, write_success_line};`.
   The bool's polarity is "did it fail" (`true` = failed), not "did it pass" - easy to get backwards. Standard
   shape: accumulate `let mut failures: Vec<String> = Vec::new();` as you go, then end with
   ```rust
   if failures.is_empty() {
       write_success_line(failure_log, test_name);
       false
   } else {
       for msg in &failures { error!("{}: {}", test_name, msg); }
       if let Some(log_file) = failure_log {
           let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
       }
       true
   }
   ```
2. **Register it**, don't just define it - a test function that's never pushed onto a list silently never runs
   (no error, just absent from the log). Add `tests.push(RegisteredTest { name: "YOUR_NAME", run: tests::<class>::run_your_name_test });`
   to exactly one of the three ordered-list builder functions in `battery.rs`, chosen by what the test needs:
   - `early_tests()` - no live zoo needed, runs first.
   - `always_late_tests()` - no live zoo needed, runs after `early_tests()` but before the live-zoo gate; where
     most standalone-fixture comparison tests belong (matches `ztshowstate`'s own `_DETOURS_ENABLED`/`_INIT`/
     `_SAVE_LOAD_ROUNDTRIP` entries).
   - `live_zoo_tests()` - needs `run_load_live_zoo` to have already succeeded (real `GLOBAL_*` globals
     populated from an actual loaded save); auto-skipped with an explicit `(skipped: live zoo not loaded)` log
     line otherwise, so a gap in the log is never silent.
   These three lists are the single source of truth for the battery's total expected-test count (the
   start/finish markers) - no separate counter to update anywhere.
3. **For a save/load-style test**, use the `io_redirect` submodule to capture/replay bytes without a real file:
   `io_redirect::begin_capture()` / `end_capture() -> Vec<u8>` redirect the vanilla `WRITE_BYTES_TO_FILE` calls
   made inside whatever you call next into an in-memory buffer; `io_redirect::begin_replay(bytes: Vec<u8>)` /
   `end_replay()` do the same for reads (`DEALLOCATE`). Wrap exactly the `.hooked()`/`.vanilla()` call whose
   I/O you want captured - not more, not less - between the matching begin/end pair.
4. **For a standalone-instance comparison test**, reuse the class module's own `#[cfg(feature =
   "reimplementation-tests")] pub(crate) mod live_support` (see "File/module shape for a class reimplementation"
   below) rather than hand-rolling allocation here - `build_standalone_*`/`destroy_standalone_*` helpers already
   exist for most ported classes. Import it at the top of your test file as `use crate::<module>::{self, live_support as <alias>_live_support};`,
   matching the existing `ztshow_live_support`/`showmgr_live_support`/etc. aliases.
5. If this is the module's first live test, it also needs the two wiring steps from the warnings above: an
   `::init()` call in `reimplementation_tests::init()`, and a `<CLASS>_DETOURS_ENABLED` test.

**⚠️ Fake a game object with `FakeObject`, never with a hand-sized array.** Vanilla and ported code assume they own the whole
object, so a `Box::new([0u32; 0x180])` standing in for a `0x11b0`-byte `ZTGameMgr` turns a normal field write into a write into
someone else's heap block, and the test still passes (it passed for five days while corrupting the heap and surfaced as a 1-in-15
access violation in a later test). `reimplementation_tests/fake_object.rs` gives a zeroed heap object whose size comes from its
class: `FakeObject::<class::ZtWorldMgr>::new()`. A class with a full `#[repr(C)]` struct uses that struct (its `size_of` is tied by a
`const` assertion to the size vanilla passes to `operator new`); one without uses a marker from `fake_object::class`, whose size is
the named constant in `vanilla_sizes.rs`. Add a new class there from its `operator new` call site in Ghidra, not from a guess or from a
constructor's highest written offset. Install a fake into a game global with `GlobalOverride::install(global::ZT_WORLD_MGR, &fake)`,
which puts the previous pointer back on drop even when the test panics; declare it before the fake so it drops first.
`openzt/scripts/check_fake_object_sizes.py` (wired into `openzt.bat` `build`/`check`/`crash-capture`/`debug-play`) fails the build on a
hand-sized buffer named as a manager (`game_mgr`, `world_mgr`, ...) that is smaller than its class, and on a hand-sized buffer installed into a
known global. Opt out of a deliberate partial fake with `// fake-size-ok: <reason>` (the reason is required).

## Running the Battery in Parallel

The game is single-threaded, so `run --test --wait` uses one core for the whole battery (several minutes). `./openzt.bat test-shards`
builds the test DLL and runs the battery as several `zoo.exe` processes at once (about 2 minutes with the default 4 shards, plus the build), then merges
the results:

```bash
./openzt.bat test-shards                 # debug, 4 shards
./openzt.bat test-shards --release       # release test DLL
./openzt.bat test-shards --shards 3 --no-build
./openzt.bat test-shards --rebalance     # place every test again
```

- The launcher sets `OPENZT_TEST_NO_DRAW` (`reimplementation_tests/no_draw.rs`), which refuses DirectDraw surface device
  contexts so the game draws no text. That drawing contends badly between processes (a reload-heavy test took 90s with four
  games running, 19s without it). A test that needs drawn pixels has to run serially.
- It is test builds only: `OPENZT_TEST_SHARDED` (set by the launcher) makes `reimplementation_tests/instance_bypass.rs` hide
  the game's single-instance check. Each shard gets its own `OPENZT_TEST_LOG`, `OPENZT_TEST_TIMINGS` and `TEMP` under
  `target/shards/run/shardN/` (tests that write to the temp dir would otherwise collide).
- Partitioning is in `openzt/scripts/run_test_shards.py`. Tests in `PINNED` stay on shard 0; every other test is placed on the
  lightest shard, longest first, using the durations of the previous run (`target/shards/weights-<profile>.json`). Each shard
  runs its tests in the order `battery.rs` registers them, so a "must run last" comment still holds within a shard.
- The placement is saved in `target/shards/assignment-<profile>.json` and reused, so a failure reproduces on the next run:
  only new tests are placed and removed ones dropped. A test with no duration yet runs on shard 0. `--rebalance` (or a
  different `--shards`) computes the placement again. A shard's list is in `target/shards/run/shardN/only.txt` (`skip.txt`
  for shard 0).
- **A test must not depend on which tests ran before it.** Set up the state it reads: its own fakes, a fixed RNG seed, or a
  discarded first pass for caches the comparison cannot restore. Before each test against the live zoo the harness
  recalculates dirty habitats and puts the RNG back, since the first read of a dirty habitat draws from it
  (`recalculate_dirty_habitats` in `harness.rs`). Add a test to `PINNED` only when it cannot set up what it needs.
- `RELOAD_TEST_ZOO_AFTER_TANK_TESTS` cleans up rather than tests, so every process runs it whatever the lists select
  (`EVERY_PROCESS` in `harness.rs`, `FIXTURES` in the launcher).
- It passes only if every shard exits 0 and writes its `PASSED` marker, no test ran in two shards, and the number of tests that ran
  equals the battery's expected count. A shard that crashes or hangs fails the run (and is killed after `--timeout` seconds).
- `OPENZT_TEST_ONLY`/`OPENZT_TEST_SKIP` take substrings, or the whole name when a part starts with `=` (`=ZTGOAL_ENGINE_TICK_LIVE`).
  `@<path>` reads the list from a file (newlines also separate names); a missing, unreadable or empty file fails the run.
- Every battery run writes per-test timings (seconds, detours toggled, zoo reloads) to `openzt_test_timings.tsv` in the game
  directory (`OPENZT_TEST_TIMINGS` overrides). With `--perf-stats`, tests over a second also log their busiest detours as `PERF` lines;
  that build fails `ZTSCENERYTYPE_LIVE_TYPES` (the wrapper changes a `-> ()` detour's leftover `EAX`), so use it for attribution only.
- `openzt/scripts/` is git-ignored except for files added with `git add -f`; `run_test_shards.py`, `audit_cache.py` and
  `check_live_memory_mut.py` and `check_fake_object_sizes.py` (with its `check-fake-object-sizes.sh` wrapper) must be added that way.

## Finding Order Dependence Between Tests

Tests share one game process, one live zoo and the game's globals, so a test can pass only because an earlier one left state
behind, or run slower or check less because of it. Three tools find this:

- **`py openzt/scripts/isolation_audit.py`** runs the battery serially once as a reference, then runs every registered test alone
  in its own process (6 workers, about 30 minutes) and reports, per test, `DEPENDS` (not ok alone), `DETAIL` (ok both ways but
  logged different detail, so it checks different things) and `COST` (3x and 1s apart in run time). Output:
  `target/isolation/report.txt`. `--only SUBSTRING` limits it; each run still does the serial reference first.
- **`OPENZT_TEST_STATE_DIFF=1`** makes the harness snapshot every tile and habitat object (and the world's entity set) around each
  test that runs against the live zoo, and write a `STATE <test>: ...` line to the timings file for each one that changed
  something (`reimplementation_tests/state_diff.rs`). New entities are grouped by type. Raw memory only, so a reload shows as many
  pointer differences.
- **A prefix bisect** finds what slows one test: run `OPENZT_TEST_ONLY=` its name plus the first half of the tests that precede
  it (names from the log, each as `=NAME`), halve again on whichever side is slow. This is how `ENTITY_PLACED` was traced.

Fixes found this way: `BFUNITTYPE_CONSTRUCTOR`/`ZTUNITTYPE_CONSTRUCTOR` pay vanilla's one-time pool allocation for a missing config
file before measuring; `ZTHABITAT_POPULATION_METRICS_MULTI_REIMPL_LIVE` runs vanilla's census once per habitat so the cached
average happiness it reads is filled; `RELOAD_TEST_ZOO_AFTER_TANK_TESTS` reloads the zoo after the tank tests (below);
habitat tests whose coverage depends on species lists or characteristics settle every habitat themselves
(`settle_habitats`); `ZTTANKEXHIBIT_DESTRUCTOR_REACHED` reloads the zoo when no earlier test has destroyed a tank; and
`freelist_change` (`tests/map_writers.rs`) walks only the head of each `PoolAlloc` freelist, since the serial battery
leaves lists hundreds of thousands of nodes long. Tests that still check less without an earlier one are listed, with the
test they need, in `PINNED` in `run_test_shards.py`. The smile and frown counts `ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE`
logs differ between identical serial runs, so they are not a sign of order dependence.

The audit only sees dependence on what a test logs, run alone. A test can also pass alone yet fail after some other subset of
tests, so after changing shared state run `./openzt.bat test-shards --rebalance` as well. To find the earlier test behind
such a failure, halve the failing shard's preceding tests (its `timings.tsv`) as in the prefix bisect above.
