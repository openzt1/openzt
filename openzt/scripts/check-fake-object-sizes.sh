#!/usr/bin/env bash
# Fails on a hand-sized fake game object in the live tests. The check itself, with its full explanation, is
# check_fake_object_sizes.py; this wrapper only locates a Python interpreter (`py` first, because on Windows `python3` can
# resolve to the Microsoft Store stub).
set -euo pipefail
here="$(dirname "${BASH_SOURCE[0]}")"

for py in py python3 python; do
    if command -v "$py" >/dev/null 2>&1 && "$py" -c 'import sys' >/dev/null 2>&1; then
        exec "$py" "$here/check_fake_object_sizes.py"
    fi
done

echo "Warning: no working Python interpreter found - skipping fake-object-sizes audit" >&2
exit 0
