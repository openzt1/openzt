"""Writes every address the crate detours (one `0xADDRESS NAME file:NAME ...` line each) for the Ghidra-side
sweep in `ghidra/FindHabitatContainerReaders.py`, which excludes already-ported functions from its report.

Resolution is the same as `check_detour_reentry.py` (names -> addresses via `generated.rs` and each file's `use`
imports), so the two always agree on what counts as detoured. Test-only items are excluded.

Usage: py openzt/scripts/dump_detoured_addresses.py [output-path]
Default output: private/resources/detoured_addresses.txt (under the repo root; `private/` is not committed).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_detour_reentry as audit  # noqa: E402


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else audit.ROOT / "private" / "resources" / "detoured_addresses.txt"
    gen = audit.load_generated()
    detoured = {}
    for path in sorted(audit.SRC.rglob("*.rs")):
        rel = path.relative_to(audit.ROOT).as_posix()
        if any(f"/{d}/" in rel for d in audit.EXCLUDED_DIRS):
            continue
        text = audit.strip_test_only_items(audit.strip_comments(path.read_text(encoding="utf-8")))
        refs = audit.ScopedRefs(text, gen, path)
        for m in audit.DETOUR_Q_RE.finditer(text):
            addr = refs.resolve(m.group(1), m.group(2), m.start())
            if addr is not None:
                detoured.setdefault(addr, []).append(f"{rel}:{m.group(2)}")
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("w", encoding="utf-8", newline="\n") as f:
        for addr in sorted(detoured):
            f.write(f"0x{addr:08x} {' '.join(sorted(set(detoured[addr])))}\n")
    print(f"wrote {len(detoured)} detoured addresses to {out}")


if __name__ == "__main__":
    main()
