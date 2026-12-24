#!/usr/bin/env bash
# Fails if production code calls `mut_from_memory::<T>` for a LiveMemory-marked T. The check itself, with its full
# explanation, is check_live_memory_mut.py; this wrapper only locates a Python interpreter (`py` first, because on
# Windows `python3` can resolve to the Microsoft Store stub).
set -euo pipefail
here="$(dirname "${BASH_SOURCE[0]}")"

for py in py python3 python; do
    if command -v "$py" >/dev/null 2>&1 && "$py" -c 'import sys' >/dev/null 2>&1; then
        exec "$py" "$here/check_live_memory_mut.py"
    fi
done

echo "Warning: no working Python interpreter found - skipping live-memory-mut audit" >&2
exit 0
