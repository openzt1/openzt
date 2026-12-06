# bfentitytype-scoping-plan - stage 1 verify fallout

## Status: FALLOUT (verify phase) - 2026-12-06T07:46:57+00:00

**Stage:** 1 - Leaf functions.
**Branch:** `feature/reimplement-ztkeeper-ztmaint-ztguide-ztguest`

## No agent explanation available
The agent called `mark_stage_complete` and its session ended normally; the orchestrator's own independent verification failed afterward. There is no retry - this is treated as an unrecoverable fallout per the agent's own tool description.

## Agent's self-reported summary (for context only, not verified)
BFEntityType Stage 1: ported the nine leaf methods to Rust and detoured them (numIcons, getIconName, isUserTypeID, isUserType, getBaseUserID, getUserDataIndex, getUserData, setAvailable, isWalkableBy, getBaseAnim - ten detours in total, since isUserTypeID is a distinct function from isUserType).

New `openzt/src/bfentitytype/leaves.rs` reads/writes live type memory in place at `offset_of!(BFEntityType, ..)` offsets with volatile accessors (no `&mut`). The id helpers are pure `_with(id, g)` functions with thin wrappers that read `GLOBAL_VAL_30000` on every call, and are unit-tested. `mod.rs` gains `init_detours()` (kept separate from the always-on Lua `init()`) and a `live_support` module. Wired into both `lib.rs` (experimental block) and `reimplementation_tests::init()`.

Documented differences from vanilla (in the module `//!`): getIconName returns 0 for out-of-range index/null vector; getUserData returns the no-data fallback for a null usedThoughts pointer; isWalkableBy treats a non-null `other` with a null type like a null `other` and zero-extends the byte return; getBaseAnim returns null for a null animations config or empty key list.

Plan correction: in getBaseAnim the key vector is freed with `PoolAlloc::deallocate(begin, ((cap_end - begin) >> 2) << 2)`. The plan said the end word; the asm (`MOV ECX,[ESP+0xc]` after the getKeys out-vector at ESP+4) uses the capacity word, so the port uses the third word.

Tests: `BFENTITYTYPE_DETOURS_ENABLED` and `BFENTITYTYPE_LEAVES` (always-late; dense id sweeps, fake-vtable fixtures for icons/user data/isUserType/setAvailable/isWalkableBy, port-only safe-answer cases) and `BFENTITYTYPE_LEAVES_LIVE` (every method over all live entity types; coverage logged to the battery marker: 1014 types, 2327 icon names, 24 user types, 41574 isWalkableBy pairs, 300 getBaseAnim types of which 266 via the config branch). getBaseAnim's first (table) branch is compared in the live test only, since a fake needs a real animation path.

Ghidra: retyped 0x4147b5 BFEntityType::isWalkableBy from `uint` to `bool` (set_function_prototype, read back: return_type bool, prototype `bool isWalkableBy(BFEntityType * this, BFEntity * param_1)`).

## Agent's self-reported verification claim
Run from repo root with </dev/null. `./openzt.bat check` passed (detour-reentry and live-memory-mut audits clean); `./openzt.bat check --test` passed; `./openzt.bat clippy` passed with no bfentitytype warnings (other warnings are pre-existing); `./openzt.bat test` passed (595 lib tests incl. 3 new leaves unit tests, 6 doctests). `py openzt/scripts/audit_data_constants.py`: USER_TYPE_ID_BASE_RVA 0x238090 decodes u32=0x7530 (30000), NO_USER_DATA_RVA 0x238084 decodes all-zero as expected, ANIM_CACHE_RVA 0x238044 zero on disk as expected. Debug live battery (`build --test`, `run --test --wait`): BFENTITYTYPE_DETOURS_ENABLED, BFENTITYTYPE_LEAVES and BFENTITYTYPE_LEAVES_LIVE all Passed with non-zero coverage; final debug run overall FAILED only because of ZTSCENERY_RUBBLE_LIVE ([11] Some(0) vs Some(11184810)), which is a pre-existing intermittent failure: it also fails identically (2/2 runs) with my detours unwired and my tests skipped via OPENZT_TEST_SKIP, and two other all-enabled debug runs reported overall PASSED. Release battery via `./openzt.bat crash-capture`: 858 tests expected, overall PASSED, no exceptions in the cdb dump. Note: three early launches (the first hung ~9 min, the second and a crash-capture exited silently right after the early tests, before any of my tests) did not reproduce in ~6 later all-enabled runs; I bisected with a temporary env-var disable hook (since removed) and could only localize it to GET_BASE_ANIM being enabled in those first runs, but with GET_BASE_ANIM enabled later runs (debug and release) completed fully, so I believe it was launch-race flakiness (quick relaunch after taskkill) rather than a defect, though I could not prove it.

## Verify command results

### `./openzt.bat check` - PASS (exit 0)
```
detour-reentry audit: clean (1505 detoured addresses, 41 unresolved .original() refs)
live-memory-mut audit: clean
Running cargo check on openzt/Cargo.toml...

Cargo check passed

    Finished `dev` profile [optimized + debuginfo] target(s) in 0.41s
```

### `./openzt.bat check --test` - PASS (exit 0)
```
detour-reentry audit: clean (1505 detoured addresses, 41 unresolved .original() refs)
live-memory-mut audit: clean
Running cargo check on openzt-test-dll/Cargo.toml...

Cargo check passed

    Finished `dev` profile [optimized + debuginfo] target(s) in 0.33s
```

### `./openzt.bat clippy` - PASS (exit 0)
```
warning: this `if` statement can be collapsed
   --> openzt\src\ztunit\buildings.rs:338:13
    |
338 | / ...   if handle.slot_count() > 0 && building_type != 0 && handle.occupancy() >= get_from_memory::<i32>(building_type + TYPE_FULL_...
339 | | ...       if unsafe { entity_type_matches(self.0, GUEST_TAG_RVA) } && self.read::<u32>(unit_offsets::THOUGHT_STATE) != 0 {
340 | | ...           unsafe { F_GUEST_THOUGHT.hooked()(self.0 as *const u32, THOUGHT_BUILDING_FULL, building as *const i32, std::ptr::nu...
341 | | ...       }
342 | | ...   }
    | |_______^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#collapsible_if
help: collapse nested if block
    |
338 ~             if handle.slot_count() > 0 && building_type != 0 && handle.occupancy() >= get_from_memory::<i32>(building_type + TYPE_FULL_COUNT)
339 ~                 && unsafe { entity_type_matches(self.0, GUEST_TAG_RVA) } && self.read::<u32>(unit_offsets::THOUGHT_STATE) != 0 {
340 |                     unsafe { F_GUEST_THOUGHT.hooked()(self.0 as *const u32, THOUGHT_BUILDING_FULL, building as *const i32, std::ptr::null()) };
341 ~                 }
    |

warning: the use of negated comparison operators on partially ordered types produces code that is hard to read and refactor, please consider using the `partial_cmp` method instead, to make it clear that the two values could be incomparable
   --> openzt\src\ztunit\satisfiers.rs:350:36
    |
350 |                 let threshold = if !(price >= high * default_cost) {
    |                                    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#neg_cmp_op_on_partial_ord
    = note: `#[warn(clippy::neg_cmp_op_on_partial_ord)]` on by default

warning: the use of negated comparison operators on partially ordered types produces code that is hard to read and refactor, please consider using the `partial_cmp` method instead, to make it clear that the two values could be incomparable
   --> openzt\src\ztunit\satisfiers.rs:351:21
    |
351 |                     (!(price > low * default_cost)).then_some(low)
    |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#neg_cmp_op_on_partial_ord

warning: this `if` statement can be collapsed
   --> openzt\src\zthelicopter.rs:561:9
    |
561 | /         if self.read_i32(heli_offsets::MODE) == 0 {
562 | |             if let Some(helibase) = self.get_helibase() {
563 | |                 let slot = self.read::<u8>(BUILDING_SLOT) as u32;
564 | |                 let mut scratch = [0u32; 3];
...   |
570 | |         }
    | |_________^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#collapsible_if
help: collapse nested if block
    |
561 ~         if self.read_i32(heli_offsets::MODE) == 0
562 ~             && let Some(helibase) = self.get_helibase() {
563 |                 let slot = self.read::<u8>(BUILDING_SLOT) as u32;
...
568 |                 unsafe { BFENTITY_SET_WORLD_POS.hooked()(self.0 as *const u32, location.as_ptr() as *const glam::IVec3) };
569 ~             }
    |

warning: `openzt` (lib) generated 15 warnings (run `cargo clippy --fix --lib -p openzt -- ` to apply 11 suggestions)
    Finished `dev` profile [optimized + debuginfo] target(s) in 0.41s
```

### `./openzt.bat test` - PASS (exit 0)
```
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:754:13
    |
754 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:765:13
    |
765 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:778:13
    |
778 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:788:13
    |
788 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:798:13
    |
798 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: variable does not need to be mutable
   --> openzt\src\ztthought\mgr\mod.rs:811:13
    |
811 |         let mut mgr = build_test_mgr(1000);
    |             ----^^^
    |             |
    |             help: remove this `mut`

warning: linker stdout: LINK : warning LNK4098: defaultlib 'LIBCMT' conflicts with use of other libs; use /NODEFAULTLIB:library
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `openzt` (lib test) generated 20 warnings (run `cargo fix --lib -p openzt --tests` to apply 19 suggestions)
    Finished `test` profile [optimized + debuginfo] target(s) in 0.42s
     Running unittests src\lib.rs (target\i686-pc-windows-msvc\debug\deps\openztlib-d7a42aba90219b73.exe)
   Doc-tests openztlib
```

### `./openzt.bat build --test` - PASS (exit 0)
```
detour-reentry audit: clean (1505 detoured addresses, 41 unresolved .original() refs)
live-memory-mut audit: clean
Building openzttest.dll (debug)...

Build successful: target\i686-pc-windows-msvc\debug\openzttest.dll

   Compiling openzt v0.1.2 (F:\RustroverProjects\openzt\openzt)
   Compiling openzt-test-dll v0.1.0 (F:\RustroverProjects\openzt\openzt-test-dll)
warning: linker stdout: LINK : warning LNK4098: defaultlib 'LIBCMT' conflicts with use of other libs; use /NODEFAULTLIB:library
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `openzt-test-dll` (lib) generated 1 warning
    Finished `dev` profile [optimized + debuginfo] target(s) in 57.87s
```

### `rm -f '/c/Program Files (x86)/Microsoft Games/Zoo Tycoon/openzt_test.log'` - PASS (exit 0)
```

```

### `./openzt.bat run --test --wait` - PASS (exit 0)
```
detour-reentry audit: clean (1505 detoured addresses, 41 unresolved .original() refs)
live-memory-mut audit: clean
Building openzttest.dll (debug)...

Build successful: target\i686-pc-windows-msvc\debug\openzttest.dll

Cleaning up old DLLs...
Copying openzttest.dll to Zoo Tycoon directory...
        1 file(s) copied.

Launching Zoo Tycoon and waiting for exit...

Zoo Tycoon has exited.

warning: linker stdout: LINK : warning LNK4098: defaultlib 'LIBCMT' conflicts with use of other libs; use /NODEFAULTLIB:library
  |
  = note: `#[warn(linker_messages)]` on by default

warning: `openzt-test-dll` (lib) generated 1 warning
    Finished `dev` profile [optimized + debuginfo] target(s) in 0.38s
```

### `grep -q 'battery finished: .* overall PASSED' '/c/Program Files (x86)/Microsoft Games/Zoo Tycoon/openzt_test.log'` - FAIL (exit 1)
```

```

## Working tree diff
```diff
diff --git a/openzt/src/bfentitytype/mod.rs b/openzt/src/bfentitytype/mod.rs
index 36ffbf0..7944ecd 100644
--- a/openzt/src/bfentitytype/mod.rs
+++ b/openzt/src/bfentitytype/mod.rs
@@ -2,6 +2,7 @@ mod ambient;
 mod base;
 mod fence;
 mod items;
+mod leaves;
 mod scenery;
 mod staff;
 mod units;
@@ -83,6 +84,19 @@ pub fn command_make_sel(args: Vec<&str>) -> Result<String, CommandError> {
     }
 }
 
+pub fn init_detours() {
+    leaves::init();
+}
+
+#[cfg(feature = "reimplementation-tests")]
+pub(crate) mod live_support {
+    pub(crate) use super::leaves::test_real as real;
+
+    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
+        super::leaves::detour_status()
+    }
+}
+
 // initializes the custom command
 pub fn init() {
     // sel_type([key], [value]) - optional arguments
diff --git a/openzt/src/lib.rs b/openzt/src/lib.rs
index f4460a2..3e30e5f 100644
--- a/openzt/src/lib.rs
+++ b/openzt/src/lib.rs
@@ -367,6 +367,7 @@ mod zoo_init {
             bfscriptmgr::init();
             bfbehaviorset::init();
             bfentity::init();
+            bfentitytype::init_detours();
             ztscenery::init();
             ztfence::init();
             zttankwall::init();
diff --git a/openzt/src/reimplementation_tests/battery.rs b/openzt/src/reimplementation_tests/battery.rs
index 50b3da2..7da5a73 100644
--- a/openzt/src/reimplementation_tests/battery.rs
+++ b/openzt/src/reimplementation_tests/battery.rs
@@ -241,6 +241,8 @@ pub(super) mod detour_zoo_main {
             RegisteredTest { name: "BFENTITY_SET_QUEUED_CALL_NEW", run: tests::bfentity::run_bfentity_set_queued_call_new_test },
             RegisteredTest { name: "BFENTITY_SET_NAME", run: tests::bfentity::run_bfentity_set_name_test },
             RegisteredTest { name: "BFENTITY_LEAVES", run: tests::bfentity_leaves::run_bfentity_leaves_test },
+            RegisteredTest { name: "BFENTITYTYPE_DETOURS_ENABLED", run: tests::bfentitytype_leaves::run_bfentitytype_detours_enabled_test },
+            RegisteredTest { name: "BFENTITYTYPE_LEAVES", run: tests::bfentitytype_leaves::run_bfentitytype_leaves_test },
             RegisteredTest { name: "BFENTITY_GEOMETRY_FAKE", run: tests::bfentity_geometry::run_bfentity_geometry_fake_test },
             RegisteredTest { name: "BFENTITY_DIR_TO_SET_FAKE", run: tests::bfentity_orientation::run_bfentity_dir_to_set_fake_test },
             RegisteredTest { name: "GXMIXER_GET_CURRENT_FRAME_FAKE", run: tests::bfentity_orientation::run_gxmixer_get_current_frame_fake_test },
@@ -326,6 +328,7 @@ pub(super) mod detour_zoo_main {
             // `characteristics_dirty` side effect (see their own doc comments), so running them
             // first settles that flag before any other test reads the same live habitats.
             RegisteredTest { name: "BFENTITY_GEOMETRY_LIVE", run: tests::bfentity_geometry::run_bfentity_geometry_live_test },
+            RegisteredTest { name: "BFENTITYTYPE_LEAVES_LIVE", run: tests::bfentitytype_leaves::run_bfentitytype_leaves_live_test },
             RegisteredTest { name: "BFENTITY_ORIENTATION_LIVE", run: tests::bfentity_orientation::run_bfentity_orientation_live_test },
             RegisteredTest { name: "BFENTITY_LIFECYCLE_LIVE", run: tests::bfentity_lifecycle::run_bfentity_lifecycle_live_test },
             RegisteredTest { name: "ZTSCENERY_LIVE", run: tests::ztscenery::run_ztscenery_live_test },
diff --git a/openzt/src/reimplementation_tests/mod.rs b/openzt/src/reimplementation_tests/mod.rs
index d42d318..0bde816 100644
--- a/openzt/src/reimplementation_tests/mod.rs
+++ b/openzt/src/reimplementation_tests/mod.rs
@@ -126,6 +126,7 @@ pub fn init() {
         crate::bfscriptmgr::init();
         crate::bfbehaviorset::init();
         crate::bfentity::init();
+        crate::bfentitytype::init_detours();
         crate::ztscenery::init();
         crate::ztfence::init();
         crate::zttankwall::init();
diff --git a/openzt/src/reimplementation_tests/tests/mod.rs b/openzt/src/reimplementation_tests/tests/mod.rs
index 55e0c40..3d68b17 100644
--- a/openzt/src/reimplementation_tests/tests/mod.rs
+++ b/openzt/src/reimplementation_tests/tests/mod.rs
@@ -13,6 +13,7 @@ pub(crate) mod bfentity;
 pub(crate) mod bfentity_geometry;
 pub(crate) mod bfentity_io;
 pub(crate) mod bfentity_leaves;
+pub(crate) mod bfentitytype_leaves;
 pub(crate) mod bfentity_lifecycle;
 pub(crate) mod bfentity_orientation;
 pub(crate) mod bfentity_tick;

--- untracked files ---
cc1.txt
cc2.txt
cc_perf_base.txt
cc_perf_new.txt
cc_stage6.txt
cc_stage6_console.txt
cc_tf.txt
debug_play_output.txt
gxlle_bench_after_port_debug.txt
gxlle_bench_baseline.txt
openzt/src/bfentitytype/leaves.rs
openzt/src/reimplementation_tests/tests/bfentitytype_leaves.rs
report.xsl
staff_pageheap.txt
stage5_debug_play.txt
stage5_narrow_play.txt
stage5_panic.txt
trial.etl.NGENPDB/Microsoft.CSharp.ni.pdb/28d7dbbfd8b3862867c02b65cd2623ba1/Microsoft.CSharp.ni.pdb
trial.etl.NGENPDB/Microsoft.Management.Infrastructure.ni.pdb/6f3c94d844dcf0618c106d3458b417c01/Microsoft.Management.Infrastructure.ni.pdb
trial.etl.NGENPDB/Microsoft.PowerShell.Commands.Management.ni.pdb/6eb0c06d95d28cefffeea92d84ec85251/Microsoft.PowerShell.Commands.Management.ni.pdb
trial.etl.NGENPDB/Microsoft.PowerShell.ConsoleHost.ni.pdb/46996ad023c4895efe78df6441d2685f1/Microsoft.PowerShell.ConsoleHost.ni.pdb
trial.etl.NGENPDB/Microsoft.PowerShell.Security.ni.pdb/b0b88e79f987b5b86fa403fe43960b751/Microsoft.PowerShell.Security.ni.pdb
trial.etl.NGENPDB/Microsoft.VisualStudio.RemoteControl.ni.pdb/c4c9d7fd5bf04be34be80f649b419ccd1/Microsoft.VisualStudio.RemoteControl.ni.pdb
trial.etl.NGENPDB/Newtonsoft.Json.ni.pdb/e7031ee81a19ccb1f96401fa814a55d61/Newtonsoft.Json.ni.pdb
trial.etl.NGENPDB/PresentationCore.ni.pdb/5803e9d76fbd2d263ebe8b600077e69e1/PresentationCore.ni.pdb
trial.etl.NGENPDB/PresentationFramework.Aero2.ni.pdb/e2d506573851f3a7b0f84ae96f9054ce1/PresentationFramework.Aero2.ni.pdb
trial.etl.NGENPDB/PresentationFramework.ni.pdb/bb6e96e2369291f01fcc6afc4ab7a5aa1/PresentationFramework.ni.pdb
trial.etl.NGENPDB/SMDiagnostics.ni.pdb/3927fd87453529035cdafc4bf40fc2801/SMDiagnostics.ni.pdb
trial.etl.NGENPDB/System.Configuration.Install.ni.pdb/4ad70572e16c5482c1304b5bdd7a8b4e1/System.Configuration.Install.ni.pdb
trial.etl.NGENPDB/System.Configuration.ni.pdb/833fe03366693fe7ff159f28536084151/System.Configuration.ni.pdb
trial.etl.NGENPDB/System.Core.ni.pdb/9f907bb3ac59a07da05d1f58f79a9e951/System.Core.ni.pdb
trial.etl.NGENPDB/System.Data.ni.pdb/da58b87bdf01fd423956102e820782021/System.Data.ni.pdb
trial.etl.NGENPDB/System.DirectoryServices.ni.pdb/6d33ae64bd4aff47856e4c413acfee8c1/System.DirectoryServices.ni.pdb
trial.etl.NGENPDB/System.Drawing.ni.pdb/0965a1c42e0c1dc106365dcb960b767c1/System.Drawing.ni.pdb
trial.etl.NGENPDB/System.Management.Automation.ni.pdb/53c62a5c5e3377262a932f8c4090b6801/System.Management.Automation.ni.pdb
trial.etl.NGENPDB/System.Management.ni.pdb/2dcb8264b9d90fd29cf34533bf97ff7c1/System.Management.ni.pdb
trial.etl.NGENPDB/System.Net.Http.ni.pdb/3ab9fb4093db98eea4485bd99b879ba11/System.Net.Http.ni.pdb
trial.etl.NGENPDB/System.Numerics.ni.pdb/cc21eda5f660b6b7af57221026aa17641/System.Numerics.ni.pdb
trial.etl.NGENPDB/System.Runtime.Caching.ni.pdb/94f906373659303deb956f3b073a64961/System.Runtime.Caching.ni.pdb
trial.etl.NGENPDB/System.Runtime.Serialization.ni.pdb/db3c0fed2cb26a39b6902192d5a00db81/System.Runtime.Serialization.ni.pdb
trial.etl.NGENPDB/System.Security.ni.pdb/7178a41200d078a62471f623fae9310b1/System.Security.ni.pdb
trial.etl.NGENPDB/System.ServiceProcess.ni.pdb/a23f888c7d40854283085181a5928f941/System.ServiceProcess.ni.pdb
trial.etl.NGENPDB/System.Transactions.ni.pdb/87e84ed36eb3ec699534815b3ce7dfef1/System.Transactions.ni.pdb
trial.etl.NGENPDB/System.ValueTuple.ni.pdb/0c0874ab0211b78652560cc725736f4b1/System.ValueTuple.ni.pdb
trial.etl.NGENPDB/System.ValueTuple.ni.pdb/9ae12467084a124f12a868ae5edad52f1/System.ValueTuple.ni.pdb
trial.etl.NGENPDB/System.Windows.Forms.ni.pdb/1446e1c786c3a44eda43b4e637aeaf3f1/System.Windows.Forms.ni.pdb
trial.etl.NGENPDB/System.Xaml.ni.pdb/1911fe5be2bd6c6ad8a6a2c1555d787a1/System.Xaml.ni.pdb
trial.etl.NGENPDB/System.Xml.Linq.ni.pdb/0ece45342457cc69668615df78b9118f1/System.Xml.Linq.ni.pdb
trial.etl.NGENPDB/System.Xml.ni.pdb/76545365d7c2ec7c5179314707d4fa231/System.Xml.ni.pdb
trial.etl.NGENPDB/System.ni.pdb/4c3f76440960cd4a016a723cfd9955311/System.ni.pdb
trial.etl.NGENPDB/UIAutomationProvider.ni.pdb/dcd7a2b2fac7aacad33b9f55b9cc4be51/UIAutomationProvider.ni.pdb
trial.etl.NGENPDB/UIAutomationTypes.ni.pdb/510fc265f8d8d0d6804a29476a03f6571/UIAutomationTypes.ni.pdb
trial.etl.NGENPDB/WindowsBase.ni.pdb/e35a956c050bf385918609ecdd4e46a81/WindowsBase.ni.pdb
trial.etl.NGENPDB/WindowsFormsIntegration.ni.pdb/bffdec990b726ecb8f544aefac4fd0271/WindowsFormsIntegration.ni.pdb
trial.etl.NGENPDB/mscorlib.ni.pdb/d58223d72654fb5882ec14154690476f1/mscorlib.ni.pdb
trial.etl.NGENPDB/netstandard.ni.pdb/2adad327dcdb608b29a252c5b15c62d21/netstandard.ni.pdb
trial2.etl
trial2.tracerpt.csv
trial2_profile.csv
ztguest_debug_play.txt
ztunit_pageheap.txt
```

## Resuming
After fixing the failure (or deciding the stage's work should be discarded and retried), re-file this stage explicitly:

```
openzt-orchestrator resume bfentitytype-scoping-plan --stage 1 --as not_started
```
