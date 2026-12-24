#!/usr/bin/env python3
"""How many vanilla functions ported code still calls: call sites (total) and distinct addresses (unique).

Static count over `openzt/src`, with `reimplementation_tests/`, `integration_tests/` and test-only items excluded.
A call site is counted once however often it runs. Each site is one of:

  vanilla    a call to a known address that nothing in the crate detours: `NAME.original()` / `NAME.hooked()`, or
             `function_at`/`transmute` of a known address. This is the remaining dependency on vanilla.
  ported     the same forms on a detoured address. `.hooked()` there runs our own code, so it is not a vanilla call.
  own body   `<NAME>_DETOUR.call(...)`: a detour running the vanilla body of the function it hooks (partial override,
             fallback or wrapper). That function is detoured but still needs vanilla.
  dynamic    a call through a vtable slot or function pointer (`virtual_method`, `virtual_call!`, `function_at` of a
             runtime value). The target depends on the object, so only sites are counted; it may be ported or vanilla.

Usage:
  py openzt/scripts/vanilla_call_stats.py               # totals + the 15 most called vanilla functions
  py openzt/scripts/vanilla_call_stats.py --top 40
  py openzt/scripts/vanilla_call_stats.py --files       # vanilla sites per source file
  py openzt/scripts/vanilla_call_stats.py --unresolved  # sites that could not be tied to an address
  py openzt/scripts/vanilla_call_stats.py --json
"""
import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_detour_reentry as audit  # noqa: E402
import coverage_audit  # noqa: E402

CALL_RE = re.compile(r"(?:(\w+)::)?\b([A-Za-z_]\w*)\.(original|hooked)\(\)")
DETOUR_CALL_RE = re.compile(r"\b(\w+)_DETOUR\s*\.\s*call\s*\(")
# `const X: u32 = 0x..;`, `= path::NAME.address;` and locally declared `FunctionDef::new(0x..)`.
CONST_HEX_RE = re.compile(r"\b(?:const|static)\s+(\w+)\s*:\s*u32\s*=\s*(0x[0-9a-fA-F_]+)\s*;")
CONST_REF_RE = re.compile(r"\b(?:const|static)\s+(\w+)\s*:\s*u32\s*=\s*(?:\w+::)*?(?:(\w+)::)?(\w+)\.address\s*;")
LOCAL_DEF_RE = re.compile(r"\bconst\s+(\w+)\s*:\s*FunctionDef<.*?=\s*FunctionDef::new\(\s*(\w+)\s*\)", re.S)
RAW_RE = re.compile(r"\b(function_at|transmute|virtual_method|virtual_call!)\b")
# `strip_test_only_items` knows only the plain attribute; `all(feature = "reimplementation-tests", ..)` is as test-only.
ALL_TEST_CFG_RE = re.compile(r'#\[cfg\(all\(\s*feature\s*=\s*"reimplementation-tests"\s*,[^\]]*\)\)\]')
# The off-by-default `vanilla-*` features run vanilla on purpose, so their items are not ported code's calls either.
VANILLA_OPT_OUT_CFG_RE = re.compile(r'#\[cfg\(feature\s*=\s*"vanilla-[\w-]+"\)\]')


def skip_balanced(text, i, open_ch, close_ch):
    """Index just past the group opening at text[i]."""
    depth = 0
    while i < len(text):
        if text[i] == open_ch:
            depth += 1
        elif text[i] == close_ch and text[i - 1] != "-":  # `->` does not close a generic list
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return i


def arguments(text, i):
    """For a helper name ending at `i`: its top-level call arguments, or None if this isn't a call."""
    while i < len(text) and text[i].isspace():
        i += 1
    if text.startswith("::<", i):
        i = skip_balanced(text, i + 2, "<", ">")
    if i >= len(text) or text[i] != "(":
        return None
    end = skip_balanced(text, i, "(", ")")
    args, depth, buf = [], 0, ""
    for ch in text[i + 1 : end - 1]:
        depth += (ch in "([{") - (ch in ")]}")
        if ch == "," and depth == 0:
            args.append(buf.strip())
            buf = ""
        else:
            buf += ch
    args.append(buf.strip())
    return [a for a in args if a]


def collect():
    gen, detoured, _ = coverage_audit.collect()
    names = {}
    for mod, consts in gen.items():
        for name, addr in consts.items():
            names.setdefault(addr, f"{mod}::{name}")

    files = {}
    for path in sorted(audit.SRC.rglob("*.rs")):
        rel = path.relative_to(audit.ROOT).as_posix()
        if any(f"/{d}/" in rel for d in audit.EXCLUDED_DIRS):
            continue
        source = ALL_TEST_CFG_RE.sub("#[cfg(test)]", audit.strip_comments(path.read_text(encoding="utf-8")))
        source = VANILLA_OPT_OUT_CFG_RE.sub("#[cfg(test)]", source)
        text = audit.strip_test_only_items(source)
        files[path] = (rel, text, audit.FileRefs(text, gen))

    # Address constants declared in the crate. A name with two different values is dropped as ambiguous.
    const_values = defaultdict(set)
    for _, text, refs in files.values():
        for m in CONST_HEX_RE.finditer(text):
            const_values[m.group(1)].add(int(m.group(2), 16))
        for m in CONST_REF_RE.finditer(text):
            addr = refs.resolve(m.group(2), m.group(3))
            if addr is not None:
                const_values[m.group(1)].add(addr)
    local_defs = defaultdict(set)
    for _, text, _ in files.values():
        for m in LOCAL_DEF_RE.finditer(text):
            name, value = m.group(1), m.group(2)
            if value.startswith("0x"):
                local_defs[name].add(int(value, 16))
            else:
                local_defs[name] |= const_values.get(value, set())
            names.update({a: name for a in local_defs[name] if a not in names})

    parsed = {}

    def resolve(path, qualifier, name):
        """Address of a `[qualifier::]NAME` FunctionDef, looking through parent and sibling modules."""
        if qualifier in ("super", "self", "crate"):
            qualifier = None
        addr = files[path][2].resolve(qualifier, name)
        if addr is not None:
            return addr
        if path not in parsed:
            parsed[path] = coverage_audit.candidate_refs(path, lambda p: files[p][2] if p in files else audit.FileRefs("", gen))
        for hits in ({a for r in parsed[path] if (a := r.resolve(qualifier, name)) is not None},
                     local_defs.get(name, set())):
            if len(hits) == 1:
                return next(iter(hits))
        return None

    sites = []  # (kind, rel file, address or None, detail)
    for path, (rel, text, _) in files.items():
        def add(kind, addr=None, detail=""):
            sites.append((kind, rel, addr, detail))

        def add_address(addr, detail):
            add("ported" if addr in detoured else "vanilla", addr, detail)

        for m in CALL_RE.finditer(text):
            addr = resolve(path, m.group(1), m.group(2))
            if addr is None:
                add("unresolved", detail=m.group(0))
            else:
                add_address(addr, m.group(0))

        for m in DETOUR_CALL_RE.finditer(text):
            name = m.group(1)
            # The static is named after the FunctionDef of this file's `#[detour(NAME)]`.
            add("own body", resolve(path, None, name), name)

        for m in RAW_RE.finditer(text):
            helper = m.group(1)
            if re.search(r"(\bfn|macro_rules!)\s*$", text[max(0, m.start() - 20) : m.start()]):
                continue
            args = arguments(text, m.end())
            if not args:
                continue
            if helper in ("virtual_method", "virtual_call!"):
                if len(args) >= 2 and not args[1].startswith("$"):
                    add("dynamic", detail=args[1])
                continue
            arg = args[0]
            if "$" in text[max(0, m.start() - 200) : m.start()] and arg == "address":
                continue  # the body of `virtual_call!`, counted at its uses
            if "vtable" in arg.lower():
                add("dynamic", detail=arg)
                continue
            literal = re.fullmatch(r"0x[0-9a-fA-F_]+", arg)
            named = re.fullmatch(r"(?:\w+::)*?(?:(\w+)::)?(\w+)\.address", arg)
            const = re.fullmatch(r"(?:\w+::)*(\w+)", arg)
            if literal:
                add_address(int(arg, 16), arg)
            elif named:
                addr = resolve(path, named.group(1), named.group(2))
                if addr is None:
                    add("unresolved", detail=arg)
                else:
                    add_address(addr, arg)
            elif const and len(const_values.get(const.group(1), ())) == 1:
                add_address(next(iter(const_values[const.group(1)])), arg)
            elif re.fullmatch(r"(?:\w+::)*[A-Z][A-Z0-9_]+", arg):
                add("unresolved", detail=arg)
            else:
                add("dynamic", detail=arg)
    return sites, names


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--top", type=int, default=15)
    ap.add_argument("--files", action="store_true")
    ap.add_argument("--unresolved", action="store_true")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    sites, names = collect()
    by_kind = defaultdict(list)
    for s in sites:
        by_kind[s[0]].append(s)

    def unique(kind):
        return {s[2] for s in by_kind[kind] if s[2] is not None}

    vanilla = Counter(s[2] for s in by_kind["vanilla"])
    totals = {
        "vanilla": {"sites": len(by_kind["vanilla"]), "unique": len(vanilla)},
        "own body": {"sites": len(by_kind["own body"]), "unique": len(unique("own body"))},
        "dynamic": {"sites": len(by_kind["dynamic"])},
        "ported": {"sites": len(by_kind["ported"]), "unique": len(unique("ported"))},
        "unresolved": {"sites": len(by_kind["unresolved"])},
    }

    if args.json:
        print(json.dumps({"totals": totals,
                          "vanilla_functions": [{"address": a, "name": names.get(a), "sites": n}
                                                for a, n in vanilla.most_common()]}, indent=1))
        return
    if args.unresolved:
        for _, rel, _, detail in by_kind["unresolved"]:
            print(f"{rel}: {detail}")
        for _, rel, addr, detail in by_kind["own body"]:
            if addr is None:
                print(f"{rel}: {detail}_DETOUR.call")
        return
    if args.files:
        for rel, n in Counter(s[1] for s in by_kind["vanilla"]).most_common():
            print(f"{n:>5}  {len({s[2] for s in by_kind['vanilla'] if s[1] == rel}):>5} unique  {rel}")
        return

    print("vanilla calls from ported code (static call sites)")
    print("--------------------------------------------------")
    print(f"{'':<34}{'total':>7}{'unique':>8}")
    print(f"{'direct calls to vanilla':<34}{totals['vanilla']['sites']:>7}{totals['vanilla']['unique']:>8}")
    print(f"{'detour calls to its own body':<34}{totals['own body']['sites']:>7}{totals['own body']['unique']:>8}")
    print(f"{'vtable / function-pointer calls':<34}{totals['dynamic']['sites']:>7}{'-':>8}")
    print(f"\nnot vanilla: {totals['ported']['sites']} sites call {totals['ported']['unique']} detoured functions")
    if totals["unresolved"]["sites"]:
        print(f"warning: {totals['unresolved']['sites']} sites could not be tied to an address (--unresolved)")
    print(f"\nmost called vanilla functions ({min(args.top, len(vanilla))} of {len(vanilla)}):")
    for addr, n in vanilla.most_common(args.top):
        print(f"  {n:>4}  {addr:#010x}  {names.get(addr, '(not in generated.rs)')}")


if __name__ == "__main__":
    main()
