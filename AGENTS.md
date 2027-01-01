# AGENTS.md

Guidance for coding agents working in this repository.

## ⚠️ CRITICAL: use `./openzt.bat`, never `cargo` directly (Windows)

`openzt.bat` selects the project's toolchain and target. Running `cargo` directly uses the wrong ones. This covers every
cargo action (build, check, clippy, test, run, docs). If `openzt.bat` lacks a command you need, add it to `openzt.bat`.

- ❌ `cargo check` → ✅ `./openzt.bat check`; likewise `build`, `clippy`, `test`.

**On Linux** batch files do not work. Call cargo directly and **always pass `--target=i686-pc-windows-gnu`** (the `thiscall`
and `stdcall` ABIs are Windows-specific; without the target you get ABI errors). The Lua runtime (Luau) is C++17, so a
MinGW-w64 **C++** compiler is needed (`g++-mingw-w64-i686` on Debian/Ubuntu); `.cargo/config.toml` links `libstdc++`
statically so the DLL does not need the MinGW runtime.

```bash
cargo build  --manifest-path openzt/Cargo.toml --lib --target=i686-pc-windows-gnu   # likewise check, clippy, test
```

## Project Overview

OpenZT is a DLL injection framework for Zoo Tycoon (2001) written in Rust. It provides mod support, bug fixes, and feature
enhancements through function detouring and memory manipulation.

**Target**: 32-bit Windows (`i686-pc-windows-msvc`). **Output**: `openzt.dll`, copied to the Zoo Tycoon directory and loaded
automatically.

## Critical Rules

1. **NEVER commit Zoo Tycoon assets, code, configs, or decompiled content** - this is a clean-room reimplementation.
2. **Use `./openzt.bat` for anything that would normally be a `cargo` command** (see above).
3. **New features start behind the `experimental` feature flag** in `openzt/Cargo.toml`.
4. **All structs mirroring game memory use `#[repr(C)]`.**

## Where the detailed docs are

Read these when the task needs them; they are not repeated here.

- `docs/reimplementation-tests.md` - live real-vs-port comparison tests, how to add one, running the battery (`test-shards`), fake objects, order-dependence tools.
- `docs/test-state-leaks.md` - known state the battery leaves behind (open investigations).
- `docs/integration-tests.md` - mod/patch integration tests (`integration-tests` command, embedded test mods).
- `docs/debugging.md` - cdb, symbolized crash dumps from a live game, page-heap testing.
- `docs/save-field-inventory.md` - every field a zoo save holds: offset, size, name and the save versions that carry it.
- `docs/localisation.md` - translating a mod with Fluent `.ftl` files (for mod authors).
- `docs/console.md` - the Lua console (`./openzt.bat console`) and adding commands with `lua_fn!`.
- `docs/orchestrator.md` - finalizing an orchestrator stage by hand (humans only).
- `docs/vanilla-quirks.md`, `docs/crt-small-block-heap-region-table.md` - vanilla behaviour notes.

## Development Commands

```bash
./openzt.bat build [--release] [--test]      # build only; --test builds the test DLL
./openzt.bat run [--release] [--test] [--wait]   # build and launch the game; --wait blocks until it exits
./openzt.bat check [--test]                  # cargo check; plain `check` skips the reimplementation-tests files, use `check --test`
./openzt.bat clippy                          # cargo clippy
./openzt.bat test                            # cargo test (plain logic unit tests)
./openzt.bat docs                            # cargo doc
./openzt.bat integration-tests               # mod/patch integration tests in the live game (docs/integration-tests.md)
./openzt.bat test-shards [--release] [--shards N] [--no-build]   # the live battery in parallel, about 2 minutes (docs/reimplementation-tests.md)
./openzt.bat crash-capture [--out <file>]    # builds the test DLL, runs the battery under cdb, dumps registers/stack on a crash
./openzt.bat debug-play [--release] [--out <file>]   # real DLL under cdb with symbols, play by hand; dump on the first crash
```

`run` refuses to launch while Zoo Tycoon is already running (it would lock the DLL); close the existing instance first.
`crash-capture` and `debug-play` details are in `docs/debugging.md`.

## Architecture Patterns

- **Entry point**: `lib.rs` calls each module's `init()` behind feature flags. New features go behind `experimental`.
- **Global state**: `static X: Lazy<Mutex<State>> = Lazy::new(...)` (`once_cell::sync::Lazy`).
- **Detours** use the `#[detour_mod]`/`#[detour(NAME)]` macros over `generated.rs` entries (see "Reimplementation Pattern").
- **Resource handlers** are registered in `init()`: `resource_manager::add_handler("bfb", Box::new(BfbHandler));`

## Workspace Structure

- **`openzt/`**: main DLL crate with game hooks and features
- **`openzt-console/`**: socket-based runtime console (`docs/console.md`)
- **`openzt-configparser/`**: custom INI parser for Zoo Tycoon configs
- **`field_accessor_as_string*/`**: derive macro crates
- **`openzt-detour/`**, **`openzt-detour-macro/`**: `generated.rs` function table and the detour macros

## Key Features and flags

- Resource management (`resource_mgr/`), string registry (`string_registry.rs`), Lua scripting on the game thread over TCP,
  enhanced INI settings, custom expansion packs.
- Feature flags (`openzt/Cargo.toml`): `default = ["experimental", "command-console", "tui"]`; others include `release`,
  `reimplementation-tests`, `integration-tests`, `perf-stats`. Most features sit behind flags for testing.

## Testing

- **Plain unit tests**: `./openzt.bat test`.
- **Live reimplementation battery** (real vanilla vs Rust port, in the running game): `./openzt.bat build --test`, then
  `./openzt.bat test-shards` (about 2 minutes) or `./openzt.bat run --test --wait` (serial, much slower). Results append to
  `openzt_test.log` in the game directory. Details, and how to add a test, in `docs/reimplementation-tests.md`.
- **Two test hazards that fail silently** (details in `docs/reimplementation-tests.md`): a test function must be pushed onto
  a list in `reimplementation_tests/battery.rs` or it never runs; and a module's `::init()` must be wired into
  `reimplementation_tests::init()` *as well as* `lib.rs`, plus a `<CLASS>_DETOURS_ENABLED` test, or its `.hooked()` calls
  quietly fall through to un-detoured vanilla and comparisons pass vacuously. Fake game objects with `FakeObject`, never a
  hand-sized array.
- **Integration tests** (mods/patches): `./openzt.bat integration-tests`. See `docs/integration-tests.md`.
- **Manual testing**: build and `run --release`, verify in game, try console commands, watch for crashes.

## Reimplementation Pattern

This section documents how a vanilla `ZT*Mgr`/`BF*Mgr` class gets fully reimplemented in Rust (see
`orchestrator/plans/zt-mgr-classes-reimplementation-roadmap.md` for which classes are done/candidates). Established
by `ztmarketing.rs`/`ztresearch.rs`/`ztthoughtmgr.rs`/`ztmegatilemgr.rs`.

### `openzt-detour/src/generated.rs`

- Auto-generated from a Ghidra analysis pass run **outside this repo** - there is no generator script checked
  in. **Never hand-edit this file** - not existing entries (e.g. a wrong signature/ABI), not entries the pass
  missed, not even comment-only annotations: a regeneration silently discards every hand-edit, and an entry
  that regenerates back to a wrong signature builds detours that corrupt the stack in every un-ported caller.
  When the pass's output is wrong or incomplete, **surface it to the user instead** - the address, the
  `.asm`/caller evidence, and what the entry should say - so the fix can go into the generator itself, and
  wait for the next regeneration to correct the file.
- One `pub mod <lowercase_classname> { ... }` block per C++ class (free functions live under `standalone` or a
  UI-area module like `ztui`). Each function is `pub const <SCREAMING_NAME>: FunctionDef<unsafe extern
  "<abi>" fn(...) -> R> = FunctionDef{address: 0x..., function_type: PhantomData};`.
- `address` is always the **raw Ghidra virtual address, untouched** - Zoo Tycoon's `.exe` has no ASLR and
  always loads at its preferred base `0x00400000`, so a Ghidra VA already equals the runtime VA for *code*.
  This is different from **data** addresses (globals/statics), which get resolved at runtime as
  `get_module_base("zoo.exe") + RVA` (RVA = Ghidra address minus `0x400000`) - see `globals.rs`'s
  `CachedGlobalInstance` entries for the pattern. Don't confuse the two: function-table entries in
  `generated.rs` need no base-address math; ad-hoc global/struct-field addresses computed in `openzt/src` do.
- Every entry carries a `#[cfg_attr(feature = "detour-validation", validate_detour("class/method"))]`
  attribute. This is currently inert scaffolding - no `detour-validation` feature or `validate_detour` macro
  exists in the repo - just copy the attribute verbatim on any new entry for consistency, don't try to wire it
  up.
- **Live tests reach vanilla with `.vanilla()`; production code never does** (production code uses the calls listed below). `FunctionDef::vanilla()` returns the real
  vanilla function in every build that has it: the trampoline from a process-global hook registry in
  `openzt-detour/src/lib.rs`, or the raw address when nothing hooked it. It exists under `debug_assertions` or
  `openzt-detour`'s `vanilla-registry` feature, which `openzt`'s `reimplementation-tests` enables, so it does not compile
  into a shipped build. A test that used `.original()` on a hooked address would run our detour on both sides in
  `crash-capture` (release) and pass vacuously; `openzt/scripts/check_test_self_compare.py` fails the build on that, and
  the battery's `HOOK_REGISTRY_ROUTES_VANILLA` fails if the registry overflows.
- **Calling vanilla from production code** - which API to use:
  - `<NAME>_DETOUR.call(...)` when calling the real body of the function your own code is a detour for. It is correct in
    every profile (see "Detouring a function" below).
  - `NAME.original()(...)` for a vanilla function you have **not** detoured. In debug builds it routes through the hook
    registry, so it stays correct even on a hooked address; in release (test builds included) it is a raw address cast, so
    on a hooked address it re-enters your detour. `openzt/scripts/check_detour_reentry.py` fails the build on that.
  - `NAME.hooked()(...)` only for a deliberate re-entry: it is the raw address cast in every build, so it runs our detour
    if one is installed (e.g. `ztshowui.rs`'s `load_display_string` wanting the string-registry-aware `BFApp::loadString`).
  The battery's `MENUMUSICHANDLER_ORIGINAL_ROUTES_TO_TRAMPOLINE` test pins the debug routing.

### Reading a string or table constant from the decompile

- **A string constant is the decompile's begin pointer, never the end pointer.** Ghidra renders a `std::string` built from a
  literal as `(begin, ~strlen + K)`: the first address is the begin and the second is an end pointer written as
  arithmetic. `ZTScenery::load` read `~uVar3 + 0x638843` as the begin and compared against the NUL byte before `"food"`,
  so every food pile loaded as empty. Take the address from the `&DAT_...` operand of the call, and check that the
  end expression equals begin + the string's length.
- Run `py openzt/scripts/audit_data_constants.py` after adding or changing any `*_RVA` data constant. It decodes each one
  from `zoo.exe` on disk (u32, f32, f64, C string, or the string a stored pointer points at), so a constant that should
  hold `"food"` and decodes to `""`, or a float threshold that decodes to nonsense, shows up at once. Values in `.data`
  are only the defaults on disk; settings-driven values can differ at runtime.

### Consuming a vanilla return value as a bool - check for undefined upper bytes

Before comparing any `.original()(...)`/`.hooked()(...)` return value against `0` or otherwise treating it
as a bool, open that function's own decompile and look at its literal `return` statements. Ghidra frequently
decompiles a function that really only sets `AL` as `return CONCAT31((int3)(garbage >> 8), local_flag)` -
explicitly packing an undefined/garbage upper 3 bytes around the one real byte - or the sibling shape
`some_reg & 0xffffff00` (forcing the low byte to a fixed value while leaving the upper bytes as whatever was
already in the register). Real vanilla callers always match this with `TEST AL, AL` (low byte only, never
the full register). A full-width comparison against `0` is a genuine bug that happens to work whenever the
garbage bytes are zero (e.g. an isolated call with a clean stack) and silently breaks once they aren't (e.g.
a dense burst of repeated calls each leaving different register garbage behind) - so a narrow test passing
is not strong evidence this class of bug is absent. Found twice so far in this codebase purely via live
crashes/corruption (`ZooStatus::fChance`, and `ZTHabitatMgr::createHabitat`'s `doTankCheck`/
`ZTTankExhibit::removeIllegalEntities` reads) - check for it proactively during any signature audit rather
than waiting for a report. Use `util.rs`'s `low_byte_bool(value: u32) -> bool` at the call site instead of a
raw `!= 0`/`== 0` comparison whenever a decompile shows this shape.

**When you have live Ghidra access, prefer fixing the root cause over masking at every call site.** If the
function's real C++ return type is genuinely `bool` (a membership/comparison test used as a yes/no gate at
every caller, not a wider value callers happen to truncate), retype its return in Ghidra directly
(`set_function_prototype`, e.g. `bool isAmphibiousNeighbor(void * this, uint param_1)`) rather than
leaving it `uint`/`undefined4` and masking with `low_byte_bool` on the Rust side. Ghidra then emits clean
`return a != b;`-shaped code instead of the `CONCAT31` packing, for every caller at once. Reach for
`low_byte_bool` only when you're not sure the real return type is `bool`, or when it's confirmed wider and
callers are just reinterpreting it.

### Detouring a function (`#[detour_mod]` / `#[detour(NAME)]`)

Provided by `openzt-detour-macro`. Shape (see `ztthoughtmgr.rs`'s `thought_save_detours` module or
`ztmegatilemgr.rs`'s `megatilemgr_detours` module for full worked examples):

```rust
use openzt_detour::generated::<classname>::{SAVE, LOAD};

#[detour_mod]
mod detours {
    use super::*;
    #[detour(SAVE)]
    unsafe extern "thiscall" fn save(this: *const u32, file: *const u32) -> bool {
        unsafe { ref_from_memory::<MyMgr>(this) }.save(file)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise <classname> detours: {e:?}");
    }
}
```

- `#[detour_mod]` generates one `static <NAME>_DETOUR: LazyLock<GenericDetour<...>> = ...` per `#[detour(NAME)]`
  function in the block, plus an `init_detours()` that `.enable()`s each. The detour function's own
  `extern "<abi>"` annotation is read directly by the macro and must match the `FunctionDef`'s ABI/signature
  exactly - there's no separate thiscall-specific wrapper, just Rust's native `extern "thiscall"` support with
  `this: *const u32` as the first parameter.
- Use the macro-generated `<NAME>_DETOUR.call(...)` whenever calling the real body **of the function your
  current code is itself a detour for** (its address has been patched to jump into your detour, so in release
  `.original()` there would recurse into yourself). This is the only correct call-through in every profile -
  live-test "real vanilla" poles built on it (e.g. `ztgamemgr_menumusichandler::live_support::real_*`,
  ztawardmgr's `call_real`) stay release-safe because of it. See `resource_manager/hooks.rs`'s `CONSTRUCTOR`
  detour for the pattern (run `CONSTRUCTOR_DETOUR.call(this_ptr)` first, then layer additional Rust logic on top).
- A **partial-override** detour (replace behavior for one input/condition, delegate to the real function for
  everything else) uses the same `<NAME>_DETOUR.call(...)` mechanism inside a `match`/`if` - see
  `resource_manager/hooks.rs`'s `zoo_ui_general_get_info_image_name` for the shape. There's no dedicated
  "partial override" macro - it's a plain conditional around the call-through.

### File/module shape for a class reimplementation

One file per class in `openzt/src/` (e.g. `ztthoughtmgr.rs`): module doc comment explaining the vanilla class
and any allocator/memory-safety caveats -> `#[repr(C)]` struct(s) mirroring vanilla layout with a
`size_of` assertion, **only if the reimplementation needs to read/write vanilla's own memory in place**
(see "Two reimplementation styles" below) -> `impl` blocks with the real logic as plain Rust methods, kept
separate from the detour glue -> one or more `#[detour_mod] mod ... { }` blocks (split into
purpose-grouped submodules for a large class, e.g. `ztthoughtmgr.rs`'s `thought_accessor_detours`/
`thought_mutator_detours`/`thought_save_detours`/`thought_dtor_detour`) -> a top-level `pub fn init()`
aggregating each submodule's `init()` -> `#[cfg(feature = "reimplementation-tests")] pub(crate) mod
live_support { ... }` with test-only helpers -> `#[cfg(test)] mod tests { ... }` for plain logic unit tests.

Wire a new module into `lib.rs`: add `mod <name>;` near the other `mod zt*mgr;` declarations, and
`<name>::init();` inside the `if cfg!(feature = "experimental") { ... }` block. **If the module has live
tests, it also needs a separate `<name>::init();` call in `reimplementation_tests::init()`** - see the
Testing section's "Live Reimplementation-Comparison Tests" warning above on why this is a second,
independent wiring step, not implied by the `lib.rs` one.

### Two reimplementation styles - pick based on whether other vanilla code reads the class's raw memory

1. **Vanilla-layout-compatible** (`ZTThoughtMgr`, `ZTMegatileMgr`): the global is a pointer to a
   heap-allocated instance; a `#[repr(C)]` struct mirrors vanilla's fields exactly, and Rust methods read/write
   that memory in place (sometimes alongside a side `HashMap` keyed by pointer for data that doesn't fit
   vanilla's layout). Necessary when other, un-decompiled/un-detoured vanilla code might still read the
   struct's raw fields directly (can't fully rule this out), or when the global is heap-allocated via a
   constructor that can also be run against a fresh allocation for standalone side-by-side testing.
2. **Fully independent Rust store** (no vanilla-layout struct at all): only viable when every vanilla code
   path that reads/writes the class's fields has been enumerated (grep the whole decompile corpus for the
   class name *and* the raw field addresses directly, not just method names - a caller can read a field
   inline without going through any method call) and every one of them is being detoured/reimplemented too.
   Vanilla's own copy of the data is then left completely alone (never read or written by Rust) and becomes
   inert dead weight. This sidesteps the cross-allocator hazard below entirely, at the cost of losing the
   ability to do standalone/side-by-side memory-diff testing if the class's constructor hardcodes a fixed
   global address (can't be run against a second instance) - live tests then have to compare `.vanilla()`
   *behavior/return values* against the Rust store's outputs instead of diffing shared memory.

### Live-memory structs (style 1 only)

Vanilla code can rewrite any field of a live game struct while Rust holds a reference to it, either
directly or by re-entering one of our detours on the same object. Rust's default reference rules don't
allow for that, and `[profile.dev]` is `opt-level = 3`, so both batteries run code the optimizer is
allowed to break.

- Every new vanilla-layout `#[repr(C)]` struct reached through `ref_from_memory`/`globals()` ends with
  `pub _live: crate::util::LiveMemory` (a trailing ZST, so `size_of` asserts are unchanged). This makes the
  struct `!Freeze`, so `&T` is no longer emitted as noalias+readonly. A struct that embeds a marked base
  (e.g. `ZTTankExhibit` embeds `ZTHabitat`) inherits it. Add `#[getset(skip)]`/`#[skip_field]` when the
  struct derives `Getters`/`FieldAccessorAsString`. Plain value snapshots that are only ever copied out
  with `get_from_memory` (e.g. `BFTile`) don't need it.
- A method that recurses into neighbours, or calls vanilla code that can re-enter a detour on the same
  object, takes `&self` and writes fields volatilely through the `write_live!(self, field, value)` macro
  (`util.rs`) - it type-checks `value` against `field`'s real type via `addr_of!`, so there's no `T` for a
  caller to get wrong the way a generic `write_field::<T>` helper once allowed. Use `write_live_ptr` for an
  indexed/array-element write, or an out-pointer a vanilla call writes through, that `write_live!`'s
  `$field:ident` can't express directly. Never create a `&mut` to an object that may already be borrowed up
  the stack. This includes a sub-object embedded in a borrowed parent, such as `ZooStatus` inside
  `ZTGameMgr`. No production code takes
  `&mut self` over live game memory or calls `mut_from_memory` on a `LiveMemory`-marked type - only
  `#[cfg(test)]` fixtures and the `reimplementation_tests`/`live_support` harness still do, and
  `openzt/scripts/check-live-memory-mut.sh` (wired into `openzt.bat build`/`check`/`crash-capture`/
  `debug-play`, alongside the detour-reentry audit) fails the build if that regresses.
- When recursing, write the flag before the recursive call (see `ZTHabitat::set_dirty_characteristics`),
  so the store can't be sunk past it.

### Cross-allocator memory safety (style 1 only)

**Never free real vanilla-allocated output through Rust's allocator, or vice versa.** If a class manages its
own heap objects reachable through a still-live, undetoured vanilla code path (e.g. a linked list node
allocated through vanilla's own small-object freelist when reached via `.vanilla()`, vs. a `Box` when built
by test/reimplementation code), calling `Box::from_raw`/`drop` on a vanilla-allocated node - or letting
vanilla's own free path touch a `Box`-allocated node - is genuine heap corruption, not just a leak. It can
crash, or corrupt silently so the failure shows up in an unrelated later test.
Build a leak-only teardown path for the side that might hold vanilla-allocated nodes (free only what your own
code definitely allocated, deliberately leak the rest) rather than reusing a normal Box-walking cleanup - see
`ztthoughtmgr.rs`'s `live_support::destroy_standalone_mgr_leaking_nodes` for a worked example.

## Ghidra MCP (live identification work)

When a Ghidra MCP server is connected (`mcp__ghidra__*`), prefer it over manual decompile copy-paste for identification
work (naming unnamed `FUN_`/`cls_`/`meth_` helpers, resolving ICF-folded shared-label functions, fixing missed
parameters). Pass `program_name` `/zoo.exe`; `list_open_programs` shows the exact project path.

Tools in regular use: `get_pseudocode`, `get_disassembly`, `get_hexdump`, `get_xrefs_to`/`get_xrefs_from`,
`get_callers`/`get_callees`, `search_functions`, `get_function_info`, `rename_function`, `set_function_prototype`,
`create_function`. Slow calls return a `task_id`; poll `get_task_status` until it completes rather than treating the first
response as the result.

- `rename_function` takes the current name, a qualified name, or an address in `function`; `new_name` may be qualified
  (`msvc_std::list<uint>::erase`).
- `set_function_prototype` takes the entry `address` and a C prototype. Leave the calling-convention keyword
  (`__thiscall` etc.) out of the string; Ghidra keeps the function's existing convention. (Including it failed with
  "Can't resolve return type" on the earlier tool set - re-check if a call errors.)
- Before applying a proposed name, `search_functions` for it. A name that already exists at a *different* address means
  the helper is one of this codebase's ICF-folded/shared-label functions with several real instantiations (like
  `cls_0x4012a6`/`meth_0x40a01d`). Disambiguate with an address suffix or a size tag (`tree24`/`tree36`) instead of
  guessing which is "real".
- Rename by **address**, not by short name, when a short name could match more than one function. On the earlier tool set
  an ambiguous short name silently resolved to the lowest address; if a rename lands on the wrong function, rename that
  one to a throwaway placeholder, rename the real target, then rename the placeholder back. Run `search_functions` on the
  exact short name first.
- Never hand-edit `generated.rs` (see above). Use Ghidra to confirm names and fix signatures in the live project, report
  them, and wait for regeneration.
- To pin down an unknown container element size, find which size-classed `PoolAlloc` freelist bucket
  (`DAT_006380XX`) its constructor/destructor pushes/pops. `idx = (byteSize - 1) >> 3`, freelist array at
  `DAT_00638000 + idx*4`; bucket `idx` covers `(idx*8, idx*8+8]`. Two addresses in the same bucket do not share a size
  - invert the formula for the real range.
- `create_function` can fail with "may not contain valid code or may overlap an existing function" even when the
  surrounding boundaries are clean (cause not found). If it keeps failing, define the function in the Ghidra GUI;
  decompile and basic-block queries then work normally.

## Cross-checking real names via the macOS decompile

The Windows OOAnalyzer pass invents placeholder names (`meth_0x...`, `cls_0x...`, `FUN_...`) for everything
it can't identify, but Zoo Tycoon's macOS build kept real, unstripped C++ symbol names. When a placeholder
looks like it's a genuine **game-logic method** (a `ZTHabitat`/`ZTAnimal`/`BF*`-style class method, not a
generic STL/allocator internal), check for a macOS decompile before inventing a name:

- Real names live in `private/resources/macos-decompiles/` as `ClassName_methodName.c`. `Grep` there for the
  class name first (e.g. `ZTHabitat_`) - if the specific method already has a file, read it directly.
- If a Ghidra MCP session is connected, the user can also open the macOS binary as a second program
  (`list_binaries` will show it once loaded; pass `program_name` to target it) and query it live the same way
  as the Windows one - useful when the static export in `private/resources/macos-decompiles/` doesn't cover
  the function you need, or looks stale.
- **Match by structure, not just class name.** Confirm a macOS candidate by comparing the actual call
  sequence/branch shape against the Windows decompile (same helper calls in the same order, same early-outs,
  same loop shape) - don't accept a name just because it's the right class and "sounds right." Example from
  this codebase: `ZTHabitat::getCloseOutsideTile`'s macOS body (walk neighbors, skip via `isAmphibiousNeighbor`,
  collect survivors into a temp list, `rand() % size` to pick one, return a stored field) matched the Windows
  `meth_0x448cb7` step-for-step, including the exact predicate call site that turned out to be
  `isAmphibiousNeighbor` too - that's a real confirmation, not a guess.
- **This technique is for game-logic methods, not compiler-generated internals.** STL/allocator helpers
  (`vector<T>::_Insert_n`, `_Tree::insert`, etc.) get their own compiler- and platform-specific internal
  shapes and mangled names on macOS (e.g. `_insert__Q23std42__list_deleter<PCv,...>`) that don't correspond
  1:1 with the MSVC/Windows internals - don't go looking for a macOS name for those; keep using the
  `msvc_std::*` generic-role naming convention instead.

## Code Quality

- Avoid obvious comments that restate code
- Document complex game memory layouts and reverse engineering discoveries
- Use meaningful variable names for game offsets and structures
- Follow existing patterns for detour setup and global state management
