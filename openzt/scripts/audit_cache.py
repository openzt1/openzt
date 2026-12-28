"""Skips an audit whose inputs are unchanged since its last clean run.

The fingerprint is every `openzt/src` source file's size and modification time, `generated.rs`, and the scripts
themselves. It is stored under `target/.audit-cache/`, so `cargo clean` clears it. Only runs with no command-line options
are cached, and only a clean run (exit status 0) records a fingerprint, so a failing audit always runs again.
"""
import hashlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target" / ".audit-cache"


def fingerprint():
    digest = hashlib.sha1()
    paths = sorted((ROOT / "openzt" / "src").rglob("*.rs"))
    paths += [ROOT / "openzt-detour" / "src" / "generated.rs"]
    paths += sorted(Path(__file__).resolve().parent.glob("*.py"))
    for path in paths:
        stat = path.stat()
        digest.update(f"{path.relative_to(ROOT).as_posix()}:{stat.st_size}:{stat.st_mtime_ns}\n".encode())
    return digest.hexdigest()


def run_cached(name, main):
    """Runs `main()` and returns its exit status, unless the inputs are unchanged since the last clean run."""
    if len(sys.argv) > 1:
        return main()
    stamp = CACHE / f"{name}.stamp"
    current = fingerprint()
    if stamp.exists() and stamp.read_text(encoding="utf-8").strip() == current:
        print(f"{name}: unchanged since the last clean run, skipped")
        return 0
    status = main()
    if not status:
        CACHE.mkdir(parents=True, exist_ok=True)
        stamp.write_text(current, encoding="utf-8")
    return status
