#!/usr/bin/env bash
# Fails if production code calls `mut_from_memory::<T>` for any T that carries a `LiveMemory` marker (see
# util.rs's own doc comment on the marker, and AGENTS.md's "Live-memory structs" section) - i.e. it hands
# out a `&mut` over live vanilla game memory, which is unsound the moment vanilla code can reach the same
# object through a global while that `&mut` is still live (see
# openzt/plans/live-memory-mut-self-removal-plan.md for the full miscompile story and the Stage 0-6 pass
# that converted every such type to `&self` plus `write_live!`/`write_live_ptr`). `mut_from_memory` itself
# stays available for genuinely Rust-owned test fixtures (a `#[cfg(test)] mod tests` block building a
# stack/Box-owned instance the test itself owns) and the `reimplementation_tests`/`live_support` harness
# (which intentionally builds standalone instances on real vanilla or Rust allocations that harness owns) -
# this check only flags production call sites.
#
# Per-file, text-based heuristic (matching check-detour-reentry.sh's own style) - not a full parser:
# - `reimplementation_tests/`/`integration_tests/` directories, and any `live_support.rs` file (a whole
#   file dedicated to live_support content, referenced via `mod live_support;` rather than an inline
#   `mod live_support { ... }` block), are excluded outright.
# - Within every other file, only the "production prefix" is scanned: content up to (not including) the
#   first `#[cfg(test)]` or `mod live_support` line, matching this codebase's own established file shape
#   (AGENTS.md's "File/module shape for a class reimplementation": impls/detours/init, THEN live_support,
#   THEN `#[cfg(test)] mod tests`, always in that order, always near the end of the file) - a test/fixture
#   module after that boundary is exactly the exempted case above, never scanned.
# - Comment-only lines are stripped first, same reasoning as check-detour-reentry.sh: doc comments often
#   narrate this exact pattern in prose while explaining why not to do it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

# Every struct carrying a trailing `_live: crate::util::LiveMemory` (or bare `LiveMemory`) marker field,
# as of this check. Regenerate with (from repo root):
#   awk '/^[[:space:]]*(pub[[:space:]]+)?struct[[:space:]]+([A-Za-z_][A-Za-z0-9_]*)/{match($0,/struct[[:space:]]+([A-Za-z_][A-Za-z0-9_]*)/,m);if(m[1]!="")c=m[1]} /_live[[:space:]]*:.*LiveMemory/{if(c!="")print c}' $(find openzt/src -name "*.rs") | sort -u
# A newly-marked struct this list hasn't caught up to yet just isn't checked - not a false negative that
# silently corrupts anything, since the marker didn't exist until someone added it. Re-run the command
# above and add the new name here when adding a marker to a new type.
MARKED_TYPES=(
    Ambients AmbientsGroup BFEntity BFEntityType BFResourcePtr MenuMusicHandler
    ZTAdvTerrainMgr_raw ZTBoundedString ZTBufferString ZTGameMgr ZTHabitat ZTHabitatMgr
    ZTMarketing ZTMarketingMgr ZTMegatile ZTMegatileMgr ZTResearchBranch ZTResearchCategory
    ZTResearchMgr ZTResearchProgram ZTShowMgr ZTShowScriptState ZTSoundscape ZTTankExhibit
    ZTThoughtMgr ZTWorldMgr ZooStatus
)

# file:TYPE pairs confirmed as genuine, deliberate production uses - not this bug class. Each is a
# construction/destruction path that reallocates or frees the object itself (Box vs. vanilla ownership),
# not merely a live-field write; converting these to `&self` would need to also resolve which allocator
# owns the object, deferred by Stage 4 of live-memory-mut-self-removal-plan.md rather than guessed. Never
# add to this list without confirming (as these were) that the `&mut` is genuinely about allocation, not
# aliasing.
ALLOWLIST=(
    "openzt/src/ztresearch/config.rs:ZTResearchMgr"      # load_branches -> apply_all (Box-allocates new branches), clear_branches
    "openzt/src/ztresearch/config.rs:ZTResearchBranch"    # clear_branch -> reset_branch_contents (reallocates in place)
    "openzt/src/ztresearch/config.rs:ZTResearchCategory"  # clear_category -> reset_category_contents (reallocates in place)
)
is_allowlisted() {
    local needle="$1:$2"
    for entry in "${ALLOWLIST[@]}"; do
        [ "$entry" == "$needle" ] && return 0
    done
    return 1
}

TYPE_PATTERN=$(IFS='|'; echo "${MARKED_TYPES[*]}")

FOUND=0
while IFS= read -r file; do
    # Truncate at the first test/fixture module boundary - see header comment for why this is safe.
    PROD_PREFIX=$(awk '
        /^[[:space:]]*#\[cfg\(test\)\][[:space:]]*$/ { exit }
        /^[[:space:]]*(pub([(]crate[)])?[[:space:]]+)?mod[[:space:]]+live_support\b/ { exit }
        { print }
    ' "$file")
    CODE_ONLY=$(grep -vE '^\s*//' <<<"$PROD_PREFIX" || true)

    HITS=$(grep -oE "mut_from_memory::<($TYPE_PATTERN)>" <<<"$CODE_ONLY" | sed -E 's/mut_from_memory::<(.*)>/\1/' | sort -u || true)

    FILE_OFFENDERS=()
    while IFS= read -r type_name; do
        [ -z "$type_name" ] && continue
        is_allowlisted "$file" "$type_name" || FILE_OFFENDERS+=("$type_name")
    done <<<"$HITS"

    if [ "${#FILE_OFFENDERS[@]}" -gt 0 ]; then
        echo "ERROR in $file: mut_from_memory::<T> used in production code for a LiveMemory-marked T:"
        printf '  - %s\n' "${FILE_OFFENDERS[@]}"
        FOUND=1
    fi
done < <(find openzt/src -name '*.rs' -not -path '*/reimplementation_tests/*' -not -path '*/integration_tests/*' -not -name 'live_support.rs')

if [ "$FOUND" -eq 1 ]; then
    echo
    echo "A &mut over live vanilla game memory is unsound: a vanilla call reachable through a global can"
    echo "rewrite the same object while the &mut is still live, and LLVM is free to sink/hoist stores and"
    echo "loads around it on that assumption (see openzt/plans/live-memory-mut-self-removal-plan.md). Use"
    echo "ref_from_memory + write_live!/write_live_ptr instead (see AGENTS.md's Live-memory structs"
    echo "section), or move this call into a #[cfg(test)] mod / live_support module if it's a genuine"
    echo "Rust-owned test fixture."
    exit 1
fi
echo "live-memory-mut audit: clean"
