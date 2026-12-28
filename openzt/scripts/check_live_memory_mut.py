#!/usr/bin/env python3
"""Fails if production code calls `mut_from_memory::<T>` for any T that carries a `LiveMemory` marker (see
util.rs's own doc comment on the marker, and AGENTS.md's "Live-memory structs" section) - i.e. it hands
out a `&mut` over live vanilla game memory, which is unsound the moment vanilla code can reach the same
object through a global while that `&mut` is still live (see
openzt/plans/live-memory-mut-self-removal-plan.md for the full miscompile story and the Stage 0-6 pass
that converted every such type to `&self` plus `write_live!`/`write_live_ptr`). `mut_from_memory` itself
stays available for genuinely Rust-owned test fixtures (a `#[cfg(test)] mod tests` block building a
stack/Box-owned instance the test itself owns) and the `reimplementation_tests`/`live_support` harness
(which intentionally builds standalone instances on real vanilla or Rust allocations that harness owns) -
this check only flags production call sites.

Per-file, text-based heuristic (matching check_detour_reentry.py's own style) - not a full parser:
- `reimplementation_tests/`/`integration_tests/` directories, and any `live_support.rs` file (a whole
  file dedicated to live_support content, referenced via `mod live_support;` rather than an inline
  `mod live_support { ... }` block), are excluded outright.
- Within every other file, only the "production prefix" is scanned: content up to (not including) the
  first `#[cfg(test)]` or `mod live_support` line, matching this codebase's own established file shape
  (AGENTS.md's "File/module shape for a class reimplementation": impls/detours/init, THEN live_support,
  THEN `#[cfg(test)] mod tests`, always in that order, always near the end of the file) - a test/fixture
  module after that boundary is exactly the exempted case above, never scanned.
- Comment-only lines are stripped first, same reasoning as check_detour_reentry.py: doc comments often
  narrate this exact pattern in prose while explaining why not to do it.
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit_cache  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "openzt" / "src"

# Every struct carrying a trailing `_live: crate::util::LiveMemory` (or bare `LiveMemory`) marker field,
# as of this check. Regenerate with the command in git history (awk over `struct` names preceding a
# `_live: ...LiveMemory` field). A newly-marked struct this list hasn't caught up to yet just isn't checked - not a
# false negative that silently corrupts anything, since the marker didn't exist until someone added it. Add the new
# name here when adding a marker to a new type.
MARKED_TYPES = [
    "Ambients", "AmbientsGroup", "BFEntity", "BFEntityType", "BFResourcePtr", "MenuMusicHandler",
    "ZTAdvTerrainMgr_raw", "ZTBoundedString", "ZTBufferString", "ZTGameMgr", "ZTHabitat", "ZTHabitatMgr",
    "ZTMarketing", "ZTMarketingMgr", "ZTMegatile", "ZTMegatileMgr", "ZTResearchBranch", "ZTResearchCategory",
    "ZTResearchMgr", "ZTResearchProgram", "ZTShowMgr", "ZTShowScriptState", "ZTSoundscape", "ZTTankExhibit",
    "ZTThoughtMgr", "ZTWorldMgr", "ZooStatus",
]

# file:TYPE pairs confirmed as genuine, deliberate production uses - not this bug class. Each is a
# construction/destruction path that reallocates or frees the object itself (Box vs. vanilla ownership),
# not merely a live-field write; converting these to `&self` would need to also resolve which allocator
# owns the object, deferred by Stage 4 of live-memory-mut-self-removal-plan.md rather than guessed. Never
# add to this list without confirming (as these were) that the `&mut` is genuinely about allocation, not
# aliasing.
ALLOWLIST = {
    ("openzt/src/ztresearch/config.rs", "ZTResearchMgr"),      # load_branches -> apply_all (Box-allocates new branches), clear_branches
    ("openzt/src/ztresearch/config.rs", "ZTResearchBranch"),   # clear_branch -> reset_branch_contents (reallocates in place)
    ("openzt/src/ztresearch/config.rs", "ZTResearchCategory"), # clear_category -> reset_category_contents (reallocates in place)
}

CALL_RE = re.compile(r"mut_from_memory::<(" + "|".join(MARKED_TYPES) + r")>")
BOUNDARY_RE = re.compile(r"^[ \t]*(?:#\[cfg\(test\)\][ \t]*|(?:pub(?:\(crate\))?[ \t]+)?mod[ \t]+live_support\b.*)$", re.M)
COMMENT_LINE_RE = re.compile(r"^\s*//")


def production_prefix(text):
    boundary = BOUNDARY_RE.search(text)
    return text[: boundary.start()] if boundary else text


def main():
    found = False
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(ROOT).as_posix()
        if "/reimplementation_tests/" in rel or "/integration_tests/" in rel or path.name == "live_support.rs":
            continue
        prefix = production_prefix(path.read_text(encoding="utf-8", errors="replace"))
        if "mut_from_memory" not in prefix:
            continue
        code = "\n".join(line for line in prefix.splitlines() if not COMMENT_LINE_RE.match(line))
        offenders = sorted({m.group(1) for m in CALL_RE.finditer(code)} - {t for f, t in ALLOWLIST if f == rel})
        if offenders:
            print(f"ERROR in {rel}: mut_from_memory::<T> used in production code for a LiveMemory-marked T:")
            for name in offenders:
                print(f"  - {name}")
            found = True
    if found:
        print()
        print("A &mut over live vanilla game memory is unsound: a vanilla call reachable through a global can")
        print("rewrite the same object while the &mut is still live, and LLVM is free to sink/hoist stores and")
        print("loads around it on that assumption (see openzt/plans/live-memory-mut-self-removal-plan.md). Use")
        print("ref_from_memory + write_live!/write_live_ptr instead (see AGENTS.md's Live-memory structs")
        print("section), or move this call into a #[cfg(test)] mod / live_support module if it's a genuine")
        print("Rust-owned test fixture.")
        return 1
    print("live-memory-mut audit: clean")
    return 0


if __name__ == "__main__":
    sys.exit(audit_cache.run_cached("live-memory-mut", main))
