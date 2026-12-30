#!/usr/bin/env python3
"""Live-test self-comparison audit: finds tests whose "real vanilla" side can run our own port.

Companion to check_detour_reentry.py, which covers production code and deliberately skips the test harness.
This one covers the harness (reimplementation_tests/) and the `#[cfg(feature = "reimplementation-tests")]`
items in production files (the `live_support` modules).

Findings, by how the vanilla side is reached:

  release  `.original()` on a detoured address. Debug builds route it through the trampoline registry; release
           builds (`crash-capture`) run the detour. Includes FunctionDefs passed to a helper as a parameter.
  both     A raw address call (`function_at`/`transmute` of a literal) on a detoured address, `.hooked()` bound
           to a real/vanilla name, or `.hooked()` inside a `real_*` helper. Runs the port in every build.
  uninstalled  `.hooked()` on an address that has a `#[detour]` the test DLL never installs, so the "port" call
           is vanilla in every build. With `.original()` in the same function both sides are vanilla.
  late     `.original()` on a detour some test installs, so it depends on test order in release.
  stub     `GenericDetour::new(X.original(), ..)` on a detoured address. Debug hooks the trampoline, so the
           stub never intercepts.

Every `release` finding is also labelled with why it looks like a comparison:
  paired   the same function also reaches that address's port (`.hooked()` or a `real`/`port` branch)
  helper   it sits in a `real*` function or module, whose purpose is to be the vanilla side
  other    neither; may be fixture setup, so read it before changing it

A hook counts only if `reimplementation_tests::init()` reaches its `init_detours()`: a module the test DLL never
installs leaves `.original()` pointing at vanilla in both builds.

This is a textual audit. It cannot see a vanilla body calling a detoured callee, or a vtable call that lands
on a detour. Unresolved references are counted and listed, never dropped silently.

Findings that have been read and are not self-comparisons go in ALLOWLIST with the reason.

Usage: check_test_self_compare.py [--verbose] [--unresolved]
Exit status is 1 if there is any finding that is not allowlisted.
"""
import argparse
import re
import sys
from bisect import bisect_right
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit_cache  # noqa: E402
import check_detour_reentry as base  # noqa: E402

# (file, kind, FunctionDef name) -> why it is not a self-comparison. Line numbers are left out so edits do not
# invalidate an entry; an entry that matches nothing is reported and fails the run.
ALLOWLIST = {
    # Installed by `install_remaining_ports` in a trace process; a vanilla trace is meant to reach vanilla.
    ("openzt/src/reimplementation_tests/sim_trace.rs", "uninstalled", "START"): "the trace starts the game on either side",
    ("openzt/src/reimplementation_tests/sim_script.rs", "uninstalled", "TILE_TO_WORLD"):
        "a script action, not a comparison; vanilla on both sides is what is wanted",
    ("openzt/src/reimplementation_tests/tests/ztfence.rs", "uninstalled", "TILE_TO_WORLD"):
        "computes a fixture's position, shared by both poles; vanilla is what is wanted",
    ("openzt/src/reimplementation_tests/tests/ztgoalgawk.rs", "uninstalled", "ZTGAMEMGR_GET_DATE"):
        "reads the current date to build the enter times both poles are given",
    ("openzt/src/reimplementation_tests/tests/zttankfilter.rs", "uninstalled", "GET_DATE"):
        "reads the current date to build a fixture's purchase date",
}

DEBUG_CFG_RE = re.compile(r"#\[cfg\(debug_assertions\)\]")
TEST_CFG_RE = re.compile(r'#\[cfg\((?:feature\s*=\s*"reimplementation-tests"|test)\)\]')
LOCAL_DEF_RE = re.compile(r"\b(?:const|static)\s+([A-Z][A-Z0-9_]*)\s*:[^;=]*?FunctionDef[^;]*?::new\(\s*(0x[0-9a-fA-F_]+|[A-Z][A-Z0-9_]*)\s*\)", re.S)
ADDR_CONST_RE = re.compile(r"\bconst\s+([A-Z][A-Z0-9_]*)\s*:\s*(?:u32|usize)\s*=\s*(0x[0-9a-fA-F_]+)\s*;")
ORIG_RE = re.compile(r"(?:\b(\w+)::)?\b([A-Za-z_]\w*)\s*\.\s*original\(\)")
HOOKED_RE = re.compile(r"(?:\b(\w+)::)?\b([A-Z]\w*)\s*\.\s*hooked\(\)")
RAW_RE = re.compile(r"\b(?:function_at|transmute)\s*(?:::<[^()]*(?:\([^()]*\)[^()]*)*>)?\(\s*(0x[0-9a-fA-F_]+|[A-Z][A-Z0-9_]*)\b")
# `let real... =`, including tuple patterns; the right-hand side is inspected separately.
REAL_BIND_RE = re.compile(r"\blet\s+(?:mut\s+)?\(?\s*(?:real\w*|vanilla\w*|orig(?:inal)?(?:_\w+)?\b)[^=;]*=([^;]*);", re.S)
FN_RE = re.compile(r"\bfn\s+(\w+)")
MOD_RE = re.compile(r"\bmod\s+(\w+)\s*(?=\{)")


BRACE_RE = re.compile(r"[{}]")
SIGNATURE_RE = re.compile(r"[\[\](){;]")


def brace_map(text):
    """Offset of every `{` -> offset just past its matching `}` (the end of the text if it never closes)."""
    close, stack = {}, []
    for m in BRACE_RE.finditer(text):
        if m.group() == "{":
            stack.append(m.start())
        elif stack:
            close[stack.pop()] = m.end()
    for opening in stack:
        close[opening] = len(text)
    return close


def block_end(text, start, close):
    """Offset just past the brace block opening at or after `start`, or None if a `;` comes first."""
    k = start
    nesting = 0  # `;` inside a signature's `[u32; 3]` does not end the item
    while True:
        m = SIGNATURE_RE.search(text, k)
        if not m:
            return None
        char, k = m.group(), m.end()
        if char in "[(":
            nesting += 1
        elif char in "])":
            nesting -= 1
        elif not nesting:
            return None if char == ";" else close.get(m.start(), len(text))


class Source:
    def __init__(self, rel, raw, gen):
        self.rel = rel
        self.text = base.blank(raw)
        self.is_harness = any(f"/{d}/" in rel for d in base.EXCLUDED_DIRS)
        # `cfg(feature = "...")` loses its string to blank(), so spans are found in the raw text.
        self.close = brace_map(self.text)
        self.test_spans = []
        for m in TEST_CFG_RE.finditer(raw):
            end = block_end(self.text, m.end(), self.close)
            if end:
                self.test_spans.append((m.start(), end))
        # Debug-only items never run in release; the routing tests call `.original()` on hooks on purpose.
        self.debug_spans = [(m.start(), end) for m in DEBUG_CFG_RE.finditer(self.text) if (end := block_end(self.text, m.end(), self.close))]
        self.refs = base.ScopedRefs(self.text, gen, base.ROOT / rel)
        self.local = {}
        self.addr_consts = {n: int(v.replace("_", ""), 16) for n, v in ADDR_CONST_RE.findall(self.text)}
        self.fns = self._blocks(FN_RE)
        self.mods = self._blocks(MOD_RE)
        self.scan_spans = []
        for a, b in sorted(self.test_spans):
            if self.scan_spans and a <= self.scan_spans[-1][1]:
                self.scan_spans[-1] = (self.scan_spans[-1][0], max(b, self.scan_spans[-1][1]))
            else:
                self.scan_spans.append((a, b))
        self._scans = {}
        self.fn_starts = [b[0] for b in self.fns]
        self.mod_starts = [b[0] for b in self.mods]

    def _blocks(self, regex):
        out = []
        for m in regex.finditer(self.text):
            end = block_end(self.text, m.end(), self.close)
            if end:
                out.append((m.start(), end, m.group(1)))
        return out

    def scan(self, regex):
        """The matches of `regex` that can lie in test code: all of a harness file, the test spans of any other. Cached."""
        found = self._scans.get(regex)
        if found is None:
            if self.is_harness:
                found = list(regex.finditer(self.text))
            else:
                found = [m for a, b in self.scan_spans for m in regex.finditer(self.text, a, b)]
            self._scans[regex] = found
        return found

    def in_test_code(self, pos):
        return self.is_harness or any(a <= pos < b for a, b in self.test_spans)

    def in_debug_only(self, pos):
        return any(a <= pos < b for a, b in self.debug_spans)

    def enclosing(self, blocks, pos):
        """The innermost block containing `pos`: blocks nest, so it is the latest-starting one that has not ended."""
        starts = self.fn_starts if blocks is self.fns else self.mod_starts
        i = bisect_right(starts, pos) - 1
        while i >= 0:
            if blocks[i][1] > pos:
                return blocks[i]
            i -= 1
        return None

    def line(self, pos):
        return self.text.count("\n", 0, pos) + 1


class Resolver:
    def __init__(self, sources):
        self.global_local = defaultdict(set)
        self.global_addr = defaultdict(set)
        for s in sources:
            for n, v in s.addr_consts.items():
                self.global_addr[n].add(v)
        for s in sources:
            for name, value in LOCAL_DEF_RE.findall(s.text):
                addr = int(value.replace("_", ""), 16) if value.startswith("0x") else self.address_const(s, value)
                if addr is not None:
                    s.local[name] = addr
                    self.global_local[name].add(addr)

    def address_const(self, source, name):
        if name in source.addr_consts:
            return source.addr_consts[name]
        hits = self.global_addr.get(name, set())
        return next(iter(hits)) if len(hits) == 1 else None

    def resolve(self, source, qualifier, name, pos):
        if not qualifier and name in source.local:
            return source.local[name]
        addr = source.refs.resolve(qualifier, name, pos)
        if addr is None and len(self.global_local.get(name, ())) == 1:
            addr = next(iter(self.global_local[name]))
        return addr


USE_STMT_RE = re.compile(r"\buse\s+([^;]+);", re.S)
CALL_RE = re.compile(r"(?<![\w.])((?:\w+\s*::\s*)*)((?:init|install|setup|register)\w*)\s*\(")
HARNESS_ENTRY = ("reimplementation_tests",)
# Installs only in an `OPENZT_SIM_TRACE` process, which runs no tests, so the battery never has these hooks.
NOT_IN_BATTERY = {"install_remaining_ports"}


class Modules:
    """The crate's module tree, enough to follow `init()` calls to the `#[detour_mod]` blocks they install."""

    def __init__(self, sources):
        self.mods = {(): None}
        self.detour_mods = set()
        self.fns = defaultdict(list)
        self.uses = defaultdict(dict)
        self.globs = defaultdict(list)
        self.detour_owner = {}
        for s in sources:
            parts = s.rel.removeprefix("openzt/src/").removesuffix(".rs").split("/")
            if parts[-1] in ("mod", "lib"):
                parts.pop()
            s.module = tuple(parts)
            for k in range(len(parts) + 1):
                self.mods.setdefault(tuple(parts[:k]), None)
            for start, end, name in sorted(s.mods):
                path = self.module_at(s, start) + (name,)
                self.mods[path] = None
                if "#[detour_mod" in s.text[max(0, start - 200) : start]:
                    self.detour_mods.add(path)
        for s in sources:
            for start, end, name in s.fns:
                self.fns[(self.module_at(s, start), name)].append(s.text[s.text.find("{", start) : end])
            for m in USE_STMT_RE.finditer(s.text):
                here = self.module_at(s, m.start())
                for path, alias, is_glob in base.expand_use(re.sub(r"\s+", " ", m.group(1))):
                    if is_glob:
                        self.globs[here].append(path)
                    elif path and path[-1] != "self":
                        self.uses[here][alias or path[-1]] = path
                    elif len(path) > 1:
                        self.uses[here][alias or path[-2]] = path[:-1]
            for m in base.DETOUR_Q_RE.finditer(s.text):
                chain = self.module_at(s, m.start())
                for k in range(len(chain), 0, -1):
                    if chain[:k] in self.detour_mods:
                        self.detour_owner[(s.rel, m.start())] = chain[:k]
                        break

    def module_at(self, source, pos):
        chain = [name for start, end, name in source.mods if start < pos < end]
        return source.module + tuple(chain)

    def resolve(self, segs, here, seen=()):
        """Module path named by `segs` as written inside module `here`, or None."""
        if not segs:
            return here
        head, rest = segs[0], segs[1:]
        if head in ("crate", "openztlib"):
            cur = ()
        elif head == "self":
            cur = here
        elif head == "super":
            cur = here[:-1]
        else:
            cur = self.child(here, head, seen)
            if cur is None:
                cur = self.child((), head, seen)
        for seg in rest:
            if cur is None:
                return None
            cur = cur[:-1] if seg == "super" else self.child(cur, seg, seen)
        return cur

    def child(self, parent, name, seen):
        if parent + (name,) in self.mods:
            return parent + (name,)
        key = (parent, name)
        if key in seen:
            return None
        if name in self.uses.get(parent, {}):
            return self.resolve(self.uses[parent][name], parent, seen + (key,))
        for glob in self.globs.get(parent, ()):
            target = self.resolve(glob, parent, seen + (key,))
            if target is not None and target != parent and target + (name,) in self.mods:
                return target + (name,)
        return None

    def installed(self, roots):
        """`#[detour_mod]` blocks installed by following init calls from `roots`, a list of (module, body)."""
        out, done, todo = set(), set(), list(roots)
        while todo:
            here, body = todo.pop()
            for m in CALL_RE.finditer(body):
                if body[max(0, m.start() - 3) : m.start()] == "fn ":
                    continue
                segs = tuple(x for x in re.split(r"\s*::\s*", m.group(1)) if x)
                name = m.group(2)
                if name in NOT_IN_BATTERY:
                    continue
                target = self.resolve(segs, here)
                if target is None:
                    continue
                if name == "init_detours" and target in self.detour_mods:
                    out.add(target)
                    continue
                if not segs and (target, name) not in self.fns and name in self.uses.get(here, {}):
                    imported = self.uses[here][name]
                    target, name = self.resolve(imported[:-1], here), imported[-1]
                if (target, name) not in done and (target, name) in self.fns:
                    done.add((target, name))
                    todo.extend((target, b) for b in self.fns[(target, name)])
        return out


def split_detours(sources, resolver, modules):
    """Hooked addresses split by whether the test DLL installs them at startup, later from a test, or never."""
    boot = modules.installed([(HARNESS_ENTRY, b) for b in modules.fns[(HARNESS_ENTRY, "init")]])
    test_roots = [
        (modules.module_at(s, start), s.text[s.text.find("{", start) : end])
        for s in sources
        if s.is_harness
        for start, end, name in s.fns
        if name.startswith("run_")
    ]
    late = modules.installed(test_roots) - boot
    out = ({}, {}, {})
    for s in sources:
        if s.is_harness:
            continue
        for m in base.DETOUR_Q_RE.finditer(s.text):
            addr = resolver.resolve(s, m.group(1), m.group(2), m.start())
            if addr is None:
                continue
            owner = modules.detour_owner.get((s.rel, m.start()))
            out[0 if owner in boot else 1 if owner in late else 2].setdefault(addr, s.rel)
    installed, later, never = out
    return installed, later, {a: f for a, f in never.items() if a not in installed and a not in later}


def indirect_targets(source, resolver, fn_block):
    """FunctionDef constants passed to a helper that calls `.original()` on a parameter."""
    name = fn_block[2]
    targets = []
    for m in re.finditer(r"\b%s\s*(?:::<[^>]*>)?\(" % re.escape(name), source.text):
        if fn_block[0] <= m.start() < fn_block[1] or source.text[max(0, m.start() - 3) : m.start()] == "fn ":
            continue
        depth, k = 1, m.end()
        while k < len(source.text) and depth:
            depth += {"(": 1, ")": -1}.get(source.text[k], 0)
            k += 1
        for a in re.finditer(r"(?:\b(\w+)::)?\b([A-Z][A-Z0-9_]+)\b", source.text[m.end() : k]):
            addr = resolver.resolve(source, a.group(1), a.group(2), m.end() + a.start())
            if addr is not None:
                targets.append((addr, a.group(2), m.start()))
    return targets


def label(source, resolver, pos, addr):
    fn = source.enclosing(source.fns, pos)
    mod = source.enclosing(source.mods, pos)
    if fn:
        body = source.text[fn[0] : fn[1]]
        if any(resolver.resolve(source, m.group(1), m.group(2), pos) == addr for m in HOOKED_RE.finditer(body)):
            return "paired"
        if fn[2].startswith("real") or re.search(r"\bif\s+(real|hooked|port|use_real|vanilla)\b", body):
            return "helper" if fn[2].startswith("real") else "paired"
    if mod and mod[2].startswith("real"):
        return "helper"
    return "other"


def audit(sources, resolver, detoured, later, never):
    findings, unresolved = [], []

    def add(s, pos, kind, name, addr, why=""):
        findings.append((s.rel, s.line(pos), kind, why, name, addr))

    for s in sources:
        stubbed = set()
        for m in re.finditer(r"GenericDetour::new\(\s*(?:(\w+)::)?([A-Z]\w*)\s*\.\s*original\(\)", s.text):
            addr = resolver.resolve(s, m.group(1), m.group(2), m.start())
            stubbed.add(s.text.find(".", m.start(2)))
            if addr in detoured and s.in_test_code(m.start()):
                add(s, m.start(), "stub", m.group(2), addr)

        for m in s.scan(ORIG_RE):
            q, name = m.group(1), m.group(2)
            pos = m.start(2)
            if not s.in_test_code(pos) or s.in_debug_only(pos) or s.text.find(".", pos) in stubbed:
                continue
            addr = resolver.resolve(s, q, name, pos)
            if addr is not None:
                if addr in detoured:
                    add(s, pos, "release", name, addr, label(s, resolver, pos, addr))
                continue
            if name[0].isupper():
                unresolved.append((s.rel, s.line(pos), name))
                continue
            fn = s.enclosing(s.fns, pos)
            targets = indirect_targets(s, resolver, fn) if fn else []
            if not targets:
                unresolved.append((s.rel, s.line(pos), name))
            for t_addr, t_name, t_pos in targets:
                if t_addr in detoured:
                    if not s.in_debug_only(t_pos):
                        add(s, t_pos, "release", t_name, t_addr, "helper")

        for m in s.scan(RAW_RE):
            if not s.in_test_code(m.start()):
                continue
            token = m.group(1)
            addr = int(token.replace("_", ""), 16) if token.startswith("0x") else resolver.address_const(s, token)
            if addr in detoured:
                add(s, m.start(), "both", token, addr, "raw address")

        for m in s.scan(REAL_BIND_RE):
            if not s.in_test_code(m.start()):
                continue
            rhs = m.group(1)
            # A tuple or `if` right-hand side holds the port side too, so only a lone leading call counts.
            h = HOOKED_RE.search(rhs)
            if not h or not re.fullmatch(r"\s*(?:unsafe\s*\{\s*)?", rhs[: h.start()]):
                continue
            addr = resolver.resolve(s, h.group(1), h.group(2), m.start())
            if addr in detoured:
                add(s, m.start(), "both", h.group(2), addr, "hooked as real")

        for m in s.scan(HOOKED_RE):
            pos = m.start(2)
            if s.is_harness or not s.in_test_code(pos):
                continue
            fn = s.enclosing(s.fns, pos)
            mod = s.enclosing(s.mods, pos)
            if not ((fn and fn[2].startswith("real_")) or (mod and mod[2] in ("real", "test_real"))):
                continue
            addr = resolver.resolve(s, m.group(1), m.group(2), pos)
            if addr in detoured:
                add(s, pos, "both", m.group(2), addr, "hooked in real helper")

    for s in sources:
        for m in s.scan(HOOKED_RE):
            pos = m.start(2)
            if not s.in_test_code(pos):
                continue
            addr = resolver.resolve(s, m.group(1), m.group(2), pos)
            fn = s.enclosing(s.fns, pos)
            if addr in never and fn:
                body = s.text[fn[0] : fn[1]]
                both = any(resolver.resolve(s, o.group(1), o.group(2), pos) == addr for o in ORIG_RE.finditer(body))
                add(s, pos, "uninstalled", m.group(2), addr, "both poles vanilla" if both else "port side is vanilla")
        for m in s.scan(ORIG_RE):
            pos = m.start(2)
            if s.in_test_code(pos):
                addr = resolver.resolve(s, m.group(1), m.group(2), pos)
                if addr in later:
                    add(s, pos, "late", m.group(2), addr, "hooked by another test")

    return sorted(set(findings)), sorted(set(unresolved))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--verbose", action="store_true", help="list every finding")
    parser.add_argument("--unresolved", action="store_true", help="list .original() references that could not be resolved")
    args = parser.parse_args()

    gen = base.load_generated()
    sources = [
        Source(p.relative_to(base.ROOT).as_posix(), p.read_text(encoding="utf-8", errors="replace"), gen)
        for p in sorted(base.SRC.rglob("*.rs"))
    ]
    resolver = Resolver(sources)
    detoured, later, never = split_detours(sources, resolver, Modules(sources))
    findings, unresolved = audit(sources, resolver, detoured, later, never)
    used = {(f[0], f[2], f[4]) for f in findings} & ALLOWLIST.keys()
    stale = sorted(ALLOWLIST.keys() - used)
    findings = [f for f in findings if (f[0], f[2], f[4]) not in ALLOWLIST]

    by_file = defaultdict(Counter)
    for rel, _line, kind, why, _name, _addr in findings:
        by_file[rel][f"{kind}/{why}" if why else kind] += 1
    for rel in sorted(by_file, key=lambda r: -sum(by_file[r].values())):
        counts = by_file[rel]
        detail = ", ".join(f"{k} {v}" for k, v in sorted(counts.items()))
        print(f"{sum(counts.values()):5}  {rel.removeprefix('openzt/src/')}  ({detail})")

    if args.verbose:
        print()
        for rel, line, kind, why, name, addr in findings:
            owner = detoured.get(addr) or later.get(addr) or never.get(addr)
            target = f" 0x{addr:08x} hooked in {owner.removeprefix('openzt/src/')}" if owner else ""
            print(f"{rel}:{line}: {kind} {why} {name}{target}")
    if args.unresolved:
        print()
        for rel, line, name in unresolved:
            print(f"{rel}:{line}: unresolved {name}.original()")

    print(f"\nhooks: {len(detoured)} installed at test startup, {len(later)} installed by a test, {len(never)} never installed")
    totals = Counter(f[2] for f in findings)
    addrs = {f[5] for f in findings if f[5]}
    print()
    print(
        f"{len(findings)} findings in {len(by_file)} files over {len(addrs)} detoured addresses: "
        + ", ".join(f"{k} {v}" for k, v in sorted(totals.items()))
        + f"; {len(unresolved)} unresolved references, {len(used)} allowlisted"
    )
    for rel, kind, name in stale:
        print(f"stale ALLOWLIST entry: {rel} {kind} {name}")
    return 1 if findings or stale else 0


if __name__ == "__main__":
    sys.exit(audit_cache.run_cached("test-self-compare", main))
