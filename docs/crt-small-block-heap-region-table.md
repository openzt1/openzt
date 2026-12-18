# C runtime small-block heap: stale region pointers after the region table moves

A latent bug in the C runtime that is statically linked into `zoo.exe`. OpenZT does not patch it. This page records what
it is, how it was found, what is and is not known, and how to fix it if it ever shows up outside the test harness.

## Summary

The runtime's small-block heap keeps a table of regions. When the table fills it is grown with `HeapReAlloc`, which may
move it. The runtime stores the new table address but not the two cached pointers into the old table. If the 1 MB
region that triggered the growth then fails to allocate, the scan pointer is left aimed at freed memory and the next
allocation faults.

**Status:** observed only under full page heap in the live test battery, where address space runs out. Not observed in
normal play. Not patched.

## The structure

Allocations of about 1 KB and under (`malloc`, and so `operator new`) come from the small-block heap. It reserves 1 MB
regions with `VirtualAlloc`, each split into 32 groups of 32 KB. The bookkeeping lives in the runtime's own private heap,
created with `HeapCreate`.

| Global (VA) | Meaning |
|---|---|
| `0x638070` | regions in use |
| `0x638074` | region table: `0x14`-byte entries, `+0x10` points at the region's `0x41c4`-byte header |
| `0x638078` | private heap handle |
| `0x638080` | the entry the next allocation scan starts from (a pointer into the table) |
| `0x6380dc` | the entry holding the one deferred (empty) group, or `0` (a pointer into the table) |
| `0x639154` | table capacity in entries; starts at 16, grows by 16 |

Functions (Ghidra names): `msvc_crt::sbh_alloc_new_region` at `0x4ab8c9` adds a region and grows the table; the block
allocator around `0x402a5a`..`0x403555` and the group free path at `0x402644` read the cached pointers.

## The bug

`sbh_alloc_new_region` grows the table when the region count equals the capacity, that is when the 17th, 33rd, ...
region is needed. It calls `HeapReAlloc` without asking for an in-place resize, stores the returned address in `0x638074`,
and goes on to reserve the new region. Neither `0x638080` nor `0x6380dc` is rebased.

Two consequences, only the first of which has been observed:

1. **Scan pointer (`0x638080`) after a failed region allocation.** On success the allocator sets the scan pointer to the
   new region's entry, so it is fresh again. If the region's `VirtualAlloc` fails, the function returns null with the
   table already moved, and the scan pointer still points into the freed old table. The next allocation reads
   `[0x638080 + 0x10]` from it. Under page heap the freed block is filled with `0xf0` and the read yields `0xf0f0f0f0`
   (an access violation at about `zoo+0x2adc`; other captures faulted at `zoo+0x2b9d` and `zoo+0x2fdf`, all inside the
   allocator).
2. **Deferred-region pointer (`0x6380dc`) when a group has just been emptied.** If the pointer is non-zero when the table
   moves, the next free reads and updates the old entry instead of the live one, so the live entry never sees a group
   that was decommitted. A later allocation from that group would touch decommitted memory. This is read from the code
   only; `0x6380dc` was `0` at every move logged.

## How often the table moves

A normal zoo load takes the heap to about 18 regions (more than 16 MB of small blocks), so the first move happens during
ordinary use, with no page heap and no fault. The second needs 33 regions, past 32 MB. A move is harmless unless one of
the two cases above also happens.

## Evidence

Found by running the live test battery under full page heap (`gflags /p /enable zoo.exe /full /size 1 8192`) on
`ZTGUEST_SITES_LIVE`, which faulted about one run in three.

- Captures under `cdb` with the test DLL's symbols showed the fault in the allocator, called from a `ZTGuest`
  constructor, with `ebx` equal to the old scan pointer and `[ebx+0x10] == 0xf0f0f0f0`.
- A breakpoint after the `HeapReAlloc` showed two table moves in the faulting runs. At the fault the table address was
  the new one, the scan pointer was still inside the old one, and the region count was 32 although the table had grown
  twice: the second growth had been requested for the 33rd region and the region was never added.
- Without page heap the same test passes; a plain zoo load logs one table move and 18 regions and does not fault.

**Inferred, not measured:** that the failed region allocation was address-space exhaustion. `!address` and `!heap -p`
did not finish under `cdb` in this environment, so it was not read directly.

## Why it is not patched

A wrapper on `sbh_alloc_new_region` that rebased both pointers when the table address changed was written and removed.
The scan-pointer case needs a failed 1 MB `VirtualAlloc`, which is already an out-of-memory condition in a 32-bit
process, and the new live test passed with the wrapper switched off, so it could not show the fix working. The
deferred-pointer case was never reproduced.

## If this becomes prominent

Signs: an access violation inside the small-block allocator (`0x402a5a`..`0x403555`) in a game that is near its 2 GB
address-space limit, or crashes right after a save load in a very large zoo, with a region count of 32 or more.

The fix is a detour on `0x4ab8c9`:

- Signature: no arguments, returns the new region entry in `EAX` or null. One caller (`0x4ab89a`), no register inputs.
  The first instruction is 5 bytes with an absolute operand, so it relocates cleanly.
- Read the table address and capacity (`0x639154 * 0x14` bytes) before the call. After it, if `0x638074` changed, move
  `0x638080` and `0x6380dc` to the same offset in the new table when they are non-zero and lie in the old table
  (one-past-the-end included).
- Do not allocate or lock inside the wrapper. Install it before the first growth (the zoo load makes it).

A test that proves the fix needs to force the case that actually fails: the table moves and the region allocation then
fails. Forcing a growth alone passes without the wrapper, because a successful allocation refreshes the scan pointer.
Exercising the deferred pointer needs a group emptied just before a growth. Failing that, run a test that exhausts address
space under page heap and count the faults before and after.

## Reproducing

Page heap needs an elevated prompt; always disable it afterwards.

```powershell
$g = "C:\Program Files (x86)\Windows Kits\10\Debuggers\x86\gflags.exe"
& $g /p /enable zoo.exe /full /size 1 8192
& $g /p /disable zoo.exe
```

Run `ZTGUEST_SITES_LIVE` alone under `cdb`, with a breakpoint after the `HeapReAlloc` (`0x48fdac`) and one on the
access violation that prints `0x638070`, `0x638074`, `0x638080` and `0x6380dc`. Breakpoints on rare events are cheap;
a condition on every `RtlAllocateHeap`/`RtlFreeHeap`, `!heap -p -a` and `/traces` are not usable here (the game stops
making progress, the memory map never finishes, address space runs out first). `PageHeapFlags` should read `0x83`.

## The test-side change

`ZTGUEST_SITES_LIVE` used to leak every guest it built, about 15,000 of them and 20 MB of small-block heap, which took
the heap from 18 to 38 regions and across the second table move. `compare_check` now destroys each round's guests while
the sites test runs (`RECYCLE_GUESTS` in `ztguest_checks.rs`): it restores the guest's constructor-time bytes and then runs
the real destructor, so only what the constructor allocated is freed. The test then adds no regions. This keeps the
battery clear of the second move; it does not change the runtime.
