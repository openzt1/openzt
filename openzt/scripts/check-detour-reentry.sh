#!/usr/bin/env bash
# Fails if a production NAME.original() call targets an address that any #[detour(NAME)] in the crate hooks -
# .original() on a hooked address silently re-enters that detour in release builds (no debug-only registry
# there), while debug builds and the live test battery can't see the bug at all. See
# check_detour_reentry.py's own header for how names are resolved to real addresses (via generated.rs and each
# file's `use` imports), what is excluded, and the allowlist policy.
#
# The live-test harness is covered by check_test_self_compare.py, run here so openzt.bat runs both.
#
# This wrapper only locates a Python interpreter; `py` is tried first because on Windows `python3` can
# resolve to the Microsoft Store stub.
set -euo pipefail
here="$(dirname "${BASH_SOURCE[0]}")"

for py in py python3 python; do
    if command -v "$py" >/dev/null 2>&1 && "$py" -c 'import sys' >/dev/null 2>&1; then
        "$py" "$here/check_detour_reentry.py"
        exec "$py" "$here/check_test_self_compare.py"
    fi
done

echo "Warning: no working Python interpreter found - skipping detour-reentry audit" >&2
exit 0
