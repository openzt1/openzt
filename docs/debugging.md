# Debugging a live game

cdb, symbolized crash dumps and page-heap testing. Linked from `AGENTS.md`.

## Manual cdb Debugging

For live investigation beyond `crash-capture`'s single "run to crash, dump, quit" shape (e.g. tracing a
sequence of calls while a human plays normally, or checking whether a particular code path is even
reached) - launch `zoo.exe` under `cdb.exe` directly rather than through `openzt.bat`:

```bash
CDB="C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\cdb.exe"   # x86 build matches zoo.exe's 32-bit target
ZOO='C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\zoo.exe'
"$CDB" -G -c "bp <addr1> \".echo LABEL1;g\";bp <addr2> \".echo LABEL2;g\";g" "$ZOO" > trace.log 2>&1
```

Run this as a genuinely backgrounded process (not `&`/`nohup`/`disown` tacked onto a shell command - that
combination has caused spurious early exits in this environment; let the tool's own background-run
mechanism handle it) so the game stays interactive for a human to actually play while cdb watches
silently in the background, then read the log afterward.

**Gotchas, in order of how often they bite:**

- **Only one instance can be starting/running at a time.** Relaunching (even after a `taskkill`) while a
  previous instance is still up or still tearing down gets rejected near-instantly, with no exception and
  no dialog - this looks exactly like a crash from the log alone, but isn't one. Confirm the previous
  instance is genuinely gone before relaunching (see next point for how), and don't assume it was a crash: the game is single-instance (Fault Tolerant Heap is disabled for `zoo.exe` in the
  user's environment, so it is not the explanation).
- **`tasklist` does not reliably see `zoo.exe`/`cdb.exe` in this environment**, even while they are
  genuinely running and visible on the user's desktop (a session boundary, most likely) - it can report
  "no tasks running" for a process the user is actively using. Use `wmic process where "name='zoo.exe'"
  get ProcessId,ExecutablePath` (or equivalent) instead; treat a `tasklist` "not found" result as
  inconclusive, not proof the process exited.
- **Never `bp` a raw address that this crate's own `#[detour(...)]` already hooks.** At runtime that
  address holds a jump into our own Rust code, not the original vanilla bytes; cdb's `int3` patch collides
  with it, and continuing past the breakpoint can land execution in garbage (observed: an "Access
  violation" at `hooked_address+1`, decoding into a nonsense instruction) - a pure debugging artifact, not
  a real bug. Only breakpoint addresses you've confirmed are genuinely un-hooked (check for a matching
  `#[detour(NAME)]`/`generated.rs` entry first), or verify a suspicious crash isn't this artifact by
  reproducing the same scenario with that specific breakpoint removed before trusting it.
- Quote each `bp <addr> "<action>;g"` breakpoint action so cdb treats it as one multi-command string, and
  pass the *entire* breakpoint set as a **single** `-c` argument (`bp ...;bp ...;g`) - cdb does not chain
  multiple `-c` flags into a sequence, it only keeps the last one.

## Getting Real Symbols From a Live Crash

`./openzt.bat run`/`run --release` show a crashing frame as a bare `zoo+0xNNNNN`/`res-openzt.dll+0xNNNNN`
offset with no function name, because nothing tells cdb where our own `.pdb` lives. For a bug that needs a
human to actually play to reproduce (as opposed to `crash-capture`'s own non-interactive "run the test DLL's
battery to completion or crash" shape, which never reaches a real playable state at all - it runs the
`reimplementation-tests` battery and calls `std::process::exit()` immediately after), use:

```bash
./openzt.bat debug-play               # debug build
./openzt.bat debug-play --release     # release build, matches a --release repro
./openzt.bat debug-play --out x.txt   # custom output path (default debug_play_output.txt)
```

This builds the real (non-test) `openzt.dll`, launches `zoo.exe` under cdb with the matching `.pdb`'s
directory on the symbol path, lets the game run fully interactively (play normally - cdb only watches), and
on the first unhandled exception writes a properly symbolized `kv`/`r` dump before quitting. Reproduce the
bug, then read the output file.

**If doing this by hand instead** (e.g. to add custom breakpoints), the pieces `debug-play` automates:

- Pass `-y "srv*;<path-to-target-profile-dir>"` (the directory containing `openzt.pdb`, e.g.
  `target\i686-pc-windows-msvc\release`) - `srv*` alone only fetches Microsoft's own OS symbols, never our
  own. The `.pdb` must be the one produced by the exact build currently deployed as `res-openzt.dll`;
  rebuilding without redeploying (or vice versa) silently desyncs addresses from symbols.
- `res-openzt` (with the hyphen, matching the actual filename) works for the module-*load* event filter
  (`sxe ld:res-openzt`), but cdb sanitizes the module name to `res_openzt` (underscore) for its own
  expression/symbol namespace - an expression like `ln res-openzt+0xNNNNN` fails outright ("Couldn't resolve
  error"; the hyphen is parsed as subtraction) and must be written `ln res_openzt+0xNNNNN`.
- Run `.reload /f res-openzt.dll` right after the module-load stop to force cdb to actually pick up the
  symbol path for it - it doesn't always resolve automatically at load time.
- Prefer letting the crash happen and reading cdb's own `kv`/`r` output over manually probing
  `ln <module>+<offset>` ahead of time. `ln`'s "nearest symbol" search can land somewhere wildly unrelated
  across a large gap with nothing symbolized in between - observed once resolving an address that was
  actually inside `zthabitatmgr`'s own habitat code as "~19KB into a zip/crc32 decompression reader",
  because nothing between the two had a distinct symbol cdb could see.
- A **small, non-`pub` function has no distinct linkable symbol of its own** - this bites hardest inside a
  `#[detour_mod] mod { ... }` block, where every detour trampoline (`#[detour(NAME)] unsafe extern
  "<abi>" fn ...`) is private. A `kv` frame landing inside one shows up as the nearest `pub` symbol in that
  same module instead (e.g. every private trampoline in `hooks_zthabitatmgr` prints as
  `hooks_zthabitatmgr::init_detours+0xNNNN`) - don't read that as "the crash is inside `init_detours`" just
  because that's the name in the trace. The actual crashing frame (if it's a `pub fn`, e.g. a class's own
  ported method) usually still resolves correctly; it's specifically the *callers* one or two frames up,
  landing inside another detour's own trampoline, that get this misattribution.
- Only one debugger can attach to a process at a time. Attaching a second `cdb -p <pid>` session to a
  process already running under a first cdb instance fails immediately (`Cannot debug pid ..., Win32 error
  87`) - stop the first session (`Stop-Process` on the `zoo.exe` pid, not just closing the cdb window) before
  attaching a second.
- The Windows Event Log's own Application Error record for the crash (`Get-WinEvent -FilterHashtable
  @{LogName='Application'; ProviderName='Application Error'}`) reports a bare "Fault offset" that's already
  a plain module RVA, with no debugger needed at all - a fast first triage, and a good sanity check that a
  live cdb capture's own `eip - <module ModLoad base>` lines up with what Windows independently recorded.

## Page-Heap Testing (finding heap overreads and foreign frees)

Full page heap puts every heap allocation on its own pages with an inaccessible guard page directly after
it, and fills fresh allocations with `0xE0` bytes. A read or write one byte past a block, or a free through
the wrong allocator, faults at the offending instruction instead of corrupting silently. Neither batteries
nor normal play catch these: an overread of a few bytes only faults when the block happens to end at a page
boundary. Run this pass after any change that reads or writes vanilla memory through a hand-written
`#[repr(C)]` struct, wraps a vanilla buffer, or changes who owns an allocation.

Found this way so far: a `#[repr(C)]` `BFTile` whose padding made it `0x90` bytes against vanilla's `0x8c`
(every `get_from_memory::<BFTile>` over-read 4 bytes, faulting on the last tile of the map array);
`CString::from_raw` over a vanilla file buffer that is not NUL-terminated at `content_size`; and a
float-to-int conversion that depended on an uninitialised field (see below).

**Enable and disable** (needs an elevated prompt; this session cannot do it, so give the user the command).
In PowerShell the quoted path needs the `&` call operator:

```powershell
& "C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\gflags.exe" /p /enable zoo.exe /full /size 1 8192
& "C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\gflags.exe" /p                          # list: expect "full size traces"
& "C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\gflags.exe" /p /disable zoo.exe         # always turn it off afterwards
```

- **Give the sizes in decimal and check what was stored.** `gflags` stores hex values as `0`, which leaves
  page heap on but guarding next to nothing. `PageHeapSizeRangeStart`/`End` under
  `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\zoo.exe` must read `0x1`
  and `0x2000`; reading them needs no elevation.
- **The test battery does not fit in one process under full page heap.** It dies partway with a Rust
  `rust_oom` abort (`c0000409`) or a write through a null pointer. Run it in batches with
  `OPENZT_TEST_ONLY` (comma-separated name substrings).
- **Resume past aborts with `OPENZT_TEST_TRACE=1` and `OPENZT_TEST_SKIP`.** The first writes `Test Started NAME` to the
  test log before each test, so the last such line names the test that killed the process; `OPENZT_TEST_SKIP`
  (comma-separated substrings) leaves it out of the next run. An abort inside `rust_oom` is address-space exhaustion
  under page heap, not a bug.
- **Always pass `/size 1 8192`.** Plain `/full` makes large allocations fail in a 32-bit process.
  Vanilla does not check `operator_new` for NULL, so loading a save then crashes writing through a null
  `this` (the 125x125 tile array is about 2.2 MB). That crash is an artifact, not a bug. The size filter
  keeps full page heap on small blocks (strings, call objects, list nodes) where overreads live.
- Leave it **off** for normal development, `crash-capture` timing comparisons and any run whose result is
  going into a commit message. It slows the game and uses far more memory. Confirm it is off before the
  final battery runs.

**What to run** (`debug-play`, so the first fault writes a symbolized dump; see "Getting Real Symbols From a
Live Crash"):

1. `./openzt.bat debug-play --out <file>` with page heap on. The user loads a busy save, lets it run, saves,
   reloads, and watches the area under test. Read the dump afterwards: a clean run contains only cdb's
   initial `Break instruction exception - code 80000003`.
2. `./openzt.bat run --test --wait` with page heap on, then read `openzt_test.log`. It must end with the
   `battery finished` line.

**Reading a fault.**
- A faulting address on a page boundary (`...000`) with a register holding `boundary - sizeof(T)` is an
  overread past the last element of an array. Compare `size_of::<T>()` against vanilla's real size; add a
  `const _: () = assert!(size_of::<T>() == 0x..)` next to the struct.
- A fault inside `strlen`/`CString::from_raw` means a vanilla buffer was treated as NUL-terminated or
  Rust-owned. Read `content_size` bytes as a slice and leave vanilla's buffer to vanilla.
- `RtlpFreeHeap`/`RtlFreeHeap` frames mean a free through the wrong allocator.
- A write through a null pointer in vanilla code right after an `operator_new` is a failed large allocation
  (see `/size` above), not a bug in our code.

**Test mismatches that appear only under page heap.** Fresh allocations hold `0xE0E0E0E0` instead of zero
(about -1.3e20 as an `f32`), so a real-vs-port comparison can diverge when vanilla reads a field it never
initialised (e.g. `ZTGameMgr`'s cash before `setNewGameDefaults` runs). Check what the port does with an
out-of-range value before assuming the field needs zeroing: vanilla converts floats with
`(int)(longlong)f` (`_ftol2`, which yields `0` out of range and wraps otherwise), while Rust's `f as i32`
saturates. Use `util::ftol_low32` wherever a decompile shows `(int)(longlong)ROUND(x)`. Confirm by
reverting to the old behaviour and watching the failure reproduce, then log the raw float bits
to a file (the test DLL's `error!` output does not reach `openzt.log`).

Do not conclude anything from a single truncated run (log with a `started` line but no `finished` line):
rerun first. A one-off early exit has been seen without a reproducible cause.
