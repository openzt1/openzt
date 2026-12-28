#!/usr/bin/env python3
"""Which vanilla calls counted by `vanilla_call_stats.py` could be removed without porting anything that drags in more.

For every vanilla function ported code calls (directly, or as a detour's own body), walks its call tree. The walk
stops at detoured functions and at the permanent boundary (the allocator, and the C runtime's memory, fatal-error and
file-stream functions), so what is left is the set of functions that would have to be ported. Calls to the boundary
are counted apart from the kinds. Effects come from each function's own instructions:

  pure      nothing in the tree stores outside its stack frame, and no tree member calls a detoured function
  reads     as pure, but loads writable globals
  ported    every branch of the tree ends in a detoured function or the boundary; whatever else it writes, porting
            the listed functions adds no new vanilla dependency
  dispatch  the tree makes virtual/function-pointer calls but none into another module; a port dispatches the same
            way, through the object's vtable
  blocked   the tree contains a call into another module, or reaches an address missing from the export

`pure` and `reads` allow no import or indirect call either. A leaf that writes memory is `ported` (it has no callees).
Static analysis only: check a candidate's decompile before porting it.

Needs `private/resources/call_graph.tsv` from `ghidra/ExportCallGraph.java`; regenerate it after a Ghidra pass.

Usage:
  py openzt/scripts/vanilla_call_opportunities.py                 # summary + best candidates of each kind
  py openzt/scripts/vanilla_call_opportunities.py --top 50
  py openzt/scripts/vanilla_call_opportunities.py --kind pure     # one kind, all of it
  py openzt/scripts/vanilla_call_opportunities.py --show 0x411654 # one function's tree and the files calling it
  py openzt/scripts/vanilla_call_opportunities.py --max-instr 100 # only trees this small
  py openzt/scripts/vanilla_call_opportunities.py --json
"""
import argparse
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_detour_reentry as audit  # noqa: E402
import coverage_audit  # noqa: E402
import vanilla_call_stats  # noqa: E402

DEFAULT_GRAPH = audit.ROOT / "private" / "resources" / "call_graph.tsv"
# Vanilla's heap: ported code has to keep calling it for objects vanilla also allocates or frees.
ALLOCATOR = ("standalone::OPERATOR_NEW", "standalone::OPERATOR_DELETE", "poolalloc::")
# The C runtime: its heap, its `FILE*` streams and its fatal-error and exit paths stay vanilla's.
# A `memmove` inside a ported function becomes `core::ptr::copy`.
RUNTIME_PREFIXES = ("standalone::CRT_", "msvc_crt::", "crt_")
# By address, so a rename in Ghidra cannot drop an entry.
RUNTIME_ADDRESSES = {
    # memory
    0x00401118,  # memmove
    0x0040DCA2,  # malloc
    0x004025D7,  # free
    0x0040D2AB,  # realloc
    0x0040D212,  # _msize
    # file streams
    0x004C641B,  # fopen
    0x00453334,  # fclose
    0x00403E06,  # fread
    0x0047772E,  # fwrite
    0x00404102,  # fseek
    0x00404449,  # ftell
    0x00403FFE,  # _flush
    0x00402D32,  # _filbuf
    0x0047764E,  # _flsbuf
    # fatal error and exit
    0x00629B1C,  # abort
    0x0057E4B7,  # exit
    0x005FCF40,  # _exit
    0x005FCEF7,  # _amsg_exit
    0x0040D299,  # atexit
    0x0040D262,  # _onexit
    0x0057E3F7,  # doexit
    0x005FD2BD,  # __crtMessageBoxA
    0x005FD346,  # _callnewh
}
KINDS = ("pure", "reads", "ported", "dispatch", "blocked")
FLAGS = ("indirect", "imports", "gwrite", "gread", "pwrite")


def load_graph(path):
    funcs = {}
    with open(path, encoding="utf-8") as fh:
        next(fh)
        for line in fh:
            entry, instr, *flags, callees, name = line.rstrip("\n").split("\t")
            funcs[int(entry, 16)] = {
                "instr": int(instr), "name": name,
                "callees": [int(c, 16) for c in callees.split(",") if c],
                **dict(zip(FLAGS, map(int, flags))),
            }
    return funcs


def walk(root, funcs, detoured, permanent):
    """(functions to port, boundary functions reached, addresses missing from the export)"""
    tree, boundary, missing = {root}, set(), set()
    todo = [root]
    while todo:
        for callee in funcs[todo.pop()]["callees"]:
            if callee in tree:
                continue
            if callee in detoured or callee in permanent:
                boundary.add(callee)
            elif callee not in funcs:
                missing.add(callee)
            else:
                tree.add(callee)
                todo.append(callee)
    return tree, boundary, missing


def classify(tree, boundary, missing, funcs):
    total = {f: sum(funcs[a][f] for a in tree) for f in FLAGS}
    if total["imports"] or missing:
        return "blocked", total
    if total["indirect"]:
        return "dispatch", total
    if not boundary and not total["gwrite"] and not total["pwrite"]:
        return ("reads" if total["gread"] else "pure"), total
    return "ported", total


def analyse(graph_path):
    funcs = load_graph(graph_path)
    _, detoured, _ = coverage_audit.collect()
    sites, names = vanilla_call_stats.collect()
    direct = Counter(s[2] for s in sites if s[0] == "vanilla")
    own_body = Counter(s[2] for s in sites if s[0] == "own body" and s[2] is not None)
    callers = {}
    for kind, rel, addr, _ in sites:
        if kind in ("vanilla", "own body"):
            callers.setdefault(addr, Counter())[rel] += 1

    def label(addr):
        return names.get(addr) or (funcs[addr]["name"] if addr in funcs else "?")

    allocator = {a for a, n in names.items() if n.startswith(ALLOCATOR)}
    runtime = set(RUNTIME_ADDRESSES)
    runtime |= {a for a, n in names.items() if n.startswith(RUNTIME_PREFIXES)}
    runtime |= {a for a, f in funcs.items() if f["name"].startswith(RUNTIME_PREFIXES)}
    permanent = allocator | runtime
    results, absent = [], []
    for addr in sorted(set(direct) | set(own_body)):
        if addr in permanent:
            continue
        if addr not in funcs:
            absent.append(addr)
            continue
        tree, boundary, missing = walk(addr, funcs, detoured, permanent)
        kind, flags = classify(tree, boundary, missing, funcs)
        results.append({
            "address": addr, "name": label(addr), "kind": kind,
            "own_body": addr not in direct,
            "sites": direct[addr] + own_body[addr],
            # Sites on other tree members go away too once the whole tree is ported.
            "tree_sites": sum(direct[a] + own_body[a] for a in tree),
            "functions": len(tree),
            "instr": sum(funcs[a]["instr"] for a in tree),
            "tree": sorted(tree),
            "boundary": sorted(boundary),
            "flags": flags,
        })
    results.sort(key=lambda r: (-r["tree_sites"] / max(r["instr"], 1), r["instr"], r["address"]))
    left_out = {
        "allocator": Counter({a: direct[a] + own_body[a] for a in allocator if direct[a] + own_body[a]}),
        "runtime": Counter({a: direct[a] + own_body[a] for a in runtime if direct[a] + own_body[a]}),
    }
    return results, absent, funcs, label, callers, left_out


def print_rows(rows):
    print(f"  {'address':<10} {'sites':>5} {'funcs':>5} {'instr':>6}  name")
    for r in rows:
        sites = f"{r['tree_sites']}"
        note = "  [detour's own body]" if r["own_body"] else ""
        print(f"  {r['address']:#010x} {sites:>5} {r['functions']:>5} {r['instr']:>6}  {r['name']}{note}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--graph", type=Path, default=DEFAULT_GRAPH)
    ap.add_argument("--top", type=int, default=15)
    ap.add_argument("--kind", choices=KINDS)
    ap.add_argument("--max-instr", type=int, default=0)
    ap.add_argument("--show", type=lambda s: int(s, 16), metavar="ADDRESS")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if not args.graph.exists():
        sys.exit(f"{args.graph} not found. Generate it with openzt/scripts/ghidra/ExportCallGraph.java.")
    results, absent, funcs, label, callers, left_out = analyse(args.graph)
    if args.max_instr:
        results = [r for r in results if r["instr"] <= args.max_instr]

    if args.show is not None:
        hit = next((r for r in results if r["address"] == args.show), None)
        if hit is None:
            sys.exit(f"{args.show:#x} is not a vanilla function called from ported code")
        print(f"{hit['name']} ({args.show:#010x}): {hit['kind']}")
        print(f"\nto port: {hit['functions']} function(s), {hit['instr']} instr")
        for a in hit["tree"]:
            f = funcs[a]
            effects = ", ".join(f"{k}={f[k]}" for k in FLAGS if f[k]) or "no side effects"
            print(f"  {a:#010x} {f['instr']:>5} instr  {label(a)}  ({effects})")
        if hit["boundary"]:
            print("\nreaches (already ported, or the boundary):")
            for a in hit["boundary"]:
                print(f"  {a:#010x}  {label(a)}")
        print("\ncalled from:")
        for rel, n in callers[args.show].most_common():
            print(f"  {n:>3}  {rel}")
        return
    if args.json:
        print(json.dumps(results, indent=1))
        return

    by_kind = {k: [r for r in results if r["kind"] == k] for k in KINDS}
    print("vanilla functions called from ported code, by what porting their call tree involves")
    print(f"  {'kind':<9}{'functions':>10}{'call sites':>12}{'leaves':>8}")
    for k in KINDS:
        rows = by_kind[k]
        print(f"  {k:<9}{len(rows):>10}{sum(r['sites'] for r in rows):>12}{sum(r['functions'] == 1 for r in rows):>8}")
    print(f"  {'total':<9}{len(results):>10}{sum(r['sites'] for r in results):>12}")
    print(f"  allocator calls left out: {sum(left_out['allocator'].values())} sites")
    print(f"  C runtime calls left out: {sum(left_out['runtime'].values())} sites, "
          f"{len(left_out['runtime'])} functions")
    for addr, n in left_out["runtime"].most_common():
        print(f"    {addr:#010x} {n:>4}  {label(addr)}")
    if absent:
        print(f"warning: {len(absent)} called addresses are not functions in the export: "
              + ", ".join(f"{a:#x}" for a in absent[:6]) + (" ..." if len(absent) > 6 else ""))

    for k in (args.kind,) if args.kind else KINDS[:-1]:
        rows = by_kind[k] if args.kind else by_kind[k][: args.top]
        print(f"\n{k}: {len(rows)} of {len(by_kind[k])}, most call sites per instruction first")
        print_rows(rows)


if __name__ == "__main__":
    main()
