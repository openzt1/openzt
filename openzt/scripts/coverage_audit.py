#!/usr/bin/env python3
"""Detoured vs total `generated.rs` entries, per module (the roadmap's "Coverage audit").

Resolution reuses `check_detour_reentry.py` (a detour name -> an address through the enclosing module's
`use ...::generated::...` imports). That resolver stops at the file, so a detour module that says only
`use super::*;` (every `ztaimgr/*` file, for one) resolves to nothing and its class reads 0. This script
adds a fallback: an unresolved name is looked up through the file's parent module files and then its
siblings in the same directory, and is accepted only when exactly one generated address matches, so a
shared bare name such as CONSTRUCTOR is never credited by guesswork. What still cannot be resolved is
listed by `--unresolved`, never silently dropped.

Usage:
  py openzt/scripts/coverage_audit.py                         # one line per module with open entries
  py openzt/scripts/coverage_audit.py --all                   # include fully ported modules
  py openzt/scripts/coverage_audit.py --open ztguest,ztunit   # list the undetoured entries of those modules
  py openzt/scripts/coverage_audit.py --markdown              # roadmap-ready table
  py openzt/scripts/coverage_audit.py --unresolved            # detours that could not be tied to an address
"""
import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_detour_reentry as audit  # noqa: E402


def candidate_refs(path, parse):
    """FileRefs of the files `path` may inherit names from: parent module roots, then siblings."""
    out = []
    d = path.parent
    for base in (d, d.parent):
        for root in (base / "mod.rs", base.with_suffix(".rs")):
            if root.exists() and root != path:
                out.append(parse(root))
    for sib in sorted(d.glob("*.rs")):
        if sib != path and sib.name != "mod.rs":
            out.append(parse(sib))
    return out


# Vanilla functions replaced by a higher-level Rust loader whose detours prevent any vanilla caller
# from reaching them in a default build (deleted in sim-closure stage 30 to avoid cross-allocator hazards).
REPLACED_BY_LOADER = {
    0x00590832: "ZTResearchMgr::loadBranches (Rust loader)",
    0x00590b76: "ZTResearchMgr::loadBranches (Rust loader)",
    0x00590e00: "ZTResearchMgr::loadBranches (Rust loader)",
    0x00590d52: "ZTResearchMgr::loadBranches (Rust loader)",
    0x0059109b: "ZTResearchMgr::loadBranches (Rust loader)",
    0x00591978: "ZTMarketingMgr::loadConfigurations (Rust loader)",
    0x005b0d0c: "ZTMarketingMgr::loadConfigurations/clearConfigurations (Rust loader)",
    0x005916ff: "ZTMarketingMgr::loadConfigurations (Rust loader)",
    0x00594f4f: "ZTMarketingMgr::loadConfigurations (Rust loader)",
}


def collect():
    gen = audit.load_generated()
    cache = {}

    def parse(path):
        if path not in cache:
            text = audit.strip_test_only_items(audit.strip_comments(path.read_text(encoding="utf-8")))
            cache[path] = (audit.FileRefs(text, gen), text)
        return cache[path][0]

    detoured = defaultdict(set)  # address -> files
    unresolved = []
    for path in sorted(audit.SRC.rglob("*.rs")):
        rel = path.relative_to(audit.ROOT).as_posix()
        if any(f"/{d}/" in rel for d in audit.EXCLUDED_DIRS):
            continue
        parse(path)
        text = cache[path][1]
        refs = audit.ScopedRefs(text, gen, path)
        fallback = None
        for m in audit.DETOUR_Q_RE.finditer(text):
            q, name = m.group(1), m.group(2)
            addr = refs.resolve(q, name, m.start())
            if addr is None:
                if fallback is None:
                    fallback = candidate_refs(path, parse)
                hits = {a for r in fallback if (a := r.resolve(q, name)) is not None}
                if len(hits) == 1:
                    addr = hits.pop()
            if addr is None:
                unresolved.append(f"{rel}:{name}")
            else:
                detoured[addr].add(rel)
    for addr, reason in REPLACED_BY_LOADER.items():
        detoured[addr].add(f"<replaced: {reason}>")
    return gen, detoured, unresolved


LIFECYCLE_RE = re.compile(r"^(CONSTRUCTOR|DESTRUCTOR|CREATE|INSTANTIATE|CREATE_ENTITY|CREATE_[A-Z0-9_]+|INSTANTIATE_[A-Z0-9_]+)(_\d+)?$")
EXCLUDED_MODULE_PREFIXES = ("ztui", "ui", "snd", "gxmixer", "bfapp", "bfuimgr", "ztmapview", "bfresourcemgr", "bflog",
                            "bffunctioncall", "standalone")
GROUPS = [
    ("A: manager singletons", ("mgr",)),
    ("D: entity types", ("type",)),
]


def classify(mod):
    if mod.endswith("type"):
        return "D: entity types"
    if mod.endswith("mgr") or mod in ("ztsoundscape",):
        return "A: manager singletons"
    if mod.startswith("ztshow"):
        return "B: show family"
    return "C: entity / other objects"


def report_ctors(gen, detoured):
    """Open lifecycle entries (ctor, dtor, create, instantiate) for classes that have at least one detour."""
    grouped = defaultdict(list)
    for mod, consts in gen.items():
        if mod.startswith(EXCLUDED_MODULE_PREFIXES):
            continue
        if not any(a in detoured for a in consts.values()):
            continue
        open_entries = [f"{n} ({a:#x})" for n, a in consts.items() if LIFECYCLE_RE.match(n) and a not in detoured]
        if open_entries:
            grouped[classify(mod)].append((mod, open_entries))
    total = 0
    for group in sorted(grouped):
        print(f"## {group}")
        for mod, entries in sorted(grouped[group]):
            total += len(entries)
            print(f"- {mod}: {', '.join(entries)}")
        print()
    print(f"{total} open lifecycle entries", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--open", default="")
    ap.add_argument("--markdown", action="store_true")
    ap.add_argument("--unresolved", action="store_true")
    ap.add_argument("--ctors", action="store_true",
                    help="open constructor/destructor/create entries of ported classes, grouped for the ctor-dtor sweep")
    args = ap.parse_args()

    gen, detoured, unresolved = collect()
    if args.ctors:
        report_ctors(gen, detoured)
        return
    rows = []
    for mod, consts in gen.items():
        total = len(consts)
        done = sum(1 for a in consts.values() if a in detoured)
        rows.append((mod, done, total))
    rows.sort(key=lambda r: (-(r[2] - r[1]), r[0]))

    if args.open:
        for mod in args.open.split(","):
            consts = gen.get(mod.strip(), {})
            missing = [f"{n} ({a:#x})" for n, a in consts.items() if a not in detoured]
            print(f"{mod}: {len(consts) - len(missing)}/{len(consts)} detoured; open: {', '.join(missing) or 'none'}")
        return
    if args.unresolved:
        print("\n".join(unresolved) or "none")
        return
    if args.markdown:
        print("| Module | Detoured / total |\n|---|---|")
    for mod, done, total in rows:
        if done == total and not args.all:
            continue
        print(f"| `{mod}` | {done} / {total} |" if args.markdown else f"{mod} {done}/{total} open={total - done}")
    print(f"\n{len(detoured)} detoured addresses; {len(unresolved)} detours unresolved (see --unresolved)", file=sys.stderr)


if __name__ == "__main__":
    main()
