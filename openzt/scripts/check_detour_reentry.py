#!/usr/bin/env python3
"""Detour-reentry audit: fails if a production `NAME.original()` call targets an address that some
`#[detour(NAME)]` anywhere in the crate hooks.

`.original()` on a hooked address silently re-enters that detour in release builds (no debug-only hook
registry there), while debug builds and the live battery can't see the bug at all - see
check-detour-reentry.sh's header for the history.

Names are resolved to real addresses through openzt-detour/src/generated.rs, so a detour in one file and an
`.original()` call in another are compared by address, not by bare name. A bare name like CONSTRUCTOR is
shared by hundreds of unrelated addresses, so each reference is resolved through the file's own `use`
imports (`use openzt_detour::generated::{mod::NAME, mod as alias, ...}`) or a `mod::NAME` qualifier.

A reference that cannot be resolved (glob import, name brought in through another module's re-export) falls
back to the older same-file bare-name comparison, so the audit is never weaker than the per-file grep it
replaced. Confirmed false positives go in ALLOWLIST (never add one without confirming the two sides are
different addresses).

reimplementation_tests/ and integration_tests/ are excluded: that harness deliberately calls .original() on
names its production counterpart detours (comparing real vanilla against the port is the point). So are
`#[cfg(feature = "reimplementation-tests")]` items (live_support modules), for the same reason.
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit_cache  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
GENERATED = ROOT / "openzt-detour" / "src" / "generated.rs"
SRC = ROOT / "openzt" / "src"

# (file relative to repo root, NAME) pairs confirmed to be two different real addresses sharing a name and
# not resolvable through imports.
ALLOWLIST = {
    ("openzt/src/ztresearch.rs", "FORCE_RESEARCH"),  # standalone (0x0047ebd4) vs ztresearchmgr (0x0047e657)
}

EXCLUDED_DIRS = ("reimplementation_tests", "integration_tests")

MOD_RE = re.compile(r"^pub mod (\w+)\s*\{")
CONST_RE = re.compile(r"^\s*pub const (\w+):.*address:\s*(0x[0-9a-fA-F]+)")


def load_generated():
    """module -> {NAME: address}"""
    mods = {}
    current = None
    for line in GENERATED.read_text(encoding="utf-8").splitlines():
        m = MOD_RE.match(line)
        if m:
            current = mods.setdefault(m.group(1), {})
            continue
        c = CONST_RE.match(line)
        if c and current is not None:
            current[c.group(1)] = int(c.group(2), 16)
    return mods


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return "\n".join(l for l in text.splitlines() if not l.lstrip().startswith("//"))


def strip_test_only_items(text):
    """Drops `#[cfg(feature = "reimplementation-tests")]` / `#[cfg(test)]` items (brace-matched)."""
    out = []
    i = 0
    marker = re.compile(r'#\[cfg\((?:feature\s*=\s*"reimplementation-tests"|test)\)\]')
    while True:
        m = marker.search(text, i)
        if not m:
            out.append(text[i:])
            break
        out.append(text[i : m.start()])
        j = m.end()
        # Skip further attributes, then the item header up to its first `{` or `;`.
        k = j
        while k < len(text) and text[k] not in "{;":
            k += 1
        if k >= len(text):
            break
        if text[k] == ";":
            i = k + 1
            continue
        depth = 0
        while k < len(text):
            if text[k] == "{":
                depth += 1
            elif text[k] == "}":
                depth -= 1
                if depth == 0:
                    k += 1
                    break
            k += 1
        i = k
    return "".join(out)


def expand_use(tree, prefix=()):
    """Expands a use-tree string into (path tuple, alias-or-None, is_glob) entries."""
    tree = tree.strip()
    # Split the top-level `a::b::{...}` form.
    brace = tree.find("{")
    if brace == -1:
        parts = [p.strip() for p in tree.split("::")]
        last = parts[-1]
        alias = None
        if " as " in last:
            last, alias = [s.strip() for s in last.split(" as ")]
            parts[-1] = last
        if last == "*":
            return [(prefix + tuple(parts[:-1]), None, True)]
        return [(prefix + tuple(parts), alias, False)]
    head = tuple(p for p in tree[:brace].split("::") if p.strip())
    head = tuple(p.strip() for p in head)
    inner = tree[brace + 1 : tree.rindex("}")]
    entries = []
    depth = 0
    buf = ""
    for ch in inner:
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
        if ch == "," and depth == 0:
            if buf.strip():
                entries += expand_use(buf, prefix + head)
            buf = ""
        else:
            buf += ch
    if buf.strip():
        entries += expand_use(buf, prefix + head)
    return entries


USE_RE = re.compile(r"\buse\s+([^;]+);", re.S)


# A locally declared `const NAME: FunctionDef<..> = FunctionDef::new(..);`, the argument being an address, a local
# `u32` constant or another definition's `.address`.
LOCAL_DEF_RE = re.compile(
    r"\bconst\s+(\w+)\s*:\s*(?:\w+::)*FunctionDef<[^=]*=\s*(?:\w+::)*FunctionDef::new\(\s*([\w.:]+)\s*\)"
)
U32_CONST_RE = re.compile(r"\bconst\s+(\w+)\s*:\s*u32\s*=\s*(0x[0-9a-fA-F_]+)\s*;")
_SHARED_DEFS = None


def shared_defs(gen):
    """NAME -> address of every local definition other files can import, where the crate has only one of that name."""
    global _SHARED_DEFS
    if _SHARED_DEFS is None:
        _SHARED_DEFS = {}
        found = {}
        for path in sorted(SRC.rglob("*.rs")):
            if not any(d in path.relative_to(SRC).parts for d in EXCLUDED_DIRS):
                text = strip_test_only_items(strip_comments(path.read_text(encoding="utf-8")))
                for name, addr in FileRefs(text, gen).local.items():
                    found.setdefault(name, set()).add(addr)
        _SHARED_DEFS.update({name: addrs.pop() for name, addrs in found.items() if len(addrs) == 1})
    return _SHARED_DEFS


class FileRefs:
    def __init__(self, text, gen):
        self.gen = gen
        self.names = {}  # local name -> (module, CONST)
        self.mod_alias = {}  # local name -> generated module
        self.globs = []  # generated modules glob-imported
        self.local = {}
        self.crate_names = set()  # names imported from this crate
        for m in USE_RE.finditer(text):
            body = m.group(1)
            if body.startswith("crate::"):
                for path, alias, is_glob in expand_use(re.sub(r"\s+", " ", body)):
                    if not is_glob:
                        self.crate_names.add(alias or path[-1])
            if "generated" not in body:
                continue
            for path, alias, is_glob in expand_use(re.sub(r"\s+", " ", body)):
                if "generated" not in path:
                    continue
                rest = path[path.index("generated") + 1 :]
                if is_glob:
                    if rest and rest[0] in gen:
                        self.globs.append(rest[0])
                elif len(rest) == 1 and rest[0] in gen:
                    self.mod_alias[alias or rest[0]] = rest[0]
                elif len(rest) == 2 and rest[0] in gen and rest[1] in gen[rest[0]]:
                    self.names[alias or rest[1]] = (rest[0], rest[1])
        # `use openzt_detour::generated;` then `generated::mod::NAME`
        self.mod_alias.update({mod: mod for mod in gen})
        constants = {m.group(1): int(m.group(2), 16) for m in U32_CONST_RE.finditer(text)}
        for m in LOCAL_DEF_RE.finditer(text):
            name, arg = m.group(1), m.group(2)
            if arg.startswith("0x"):
                addr = int(arg, 16)
            elif arg.endswith(".address"):
                *qualifiers, target = arg[: -len(".address")].split("::")
                addr = self.resolve(qualifiers[-1] if qualifiers else None, target)
            else:
                addr = constants.get(arg)
            if addr is not None:
                self.local[name] = addr

    def resolve(self, qualifier, name):
        """Returns an address, or None if this reference can't be resolved."""
        if qualifier:
            mod = self.mod_alias.get(qualifier)
            if mod and name in self.gen[mod]:
                return self.gen[mod][name]
            return None
        if name in self.local:
            return self.local[name]
        if name in self.names:
            mod, const = self.names[name]
            return self.gen[mod][const]
        hits = {self.gen[g][name] for g in self.globs if name in self.gen[g]}
        if len(hits) == 1:
            return hits.pop()
        if name in self.crate_names:
            return shared_defs(self.gen).get(name)
        return None


def blank(text):
    """Blanks comments, strings and char literals, keeping offsets and newlines."""
    pattern = re.compile(r'//[^\n]*|/\*.*?\*/|r(#*)".*?"\1|"(?:\\.|[^"\\])*"|\'(?:\\[^\']+|[^\\\'\n])\'', re.S)
    return pattern.sub(lambda m: re.sub(r"[^\n]", " ", m.group(0)), text)


INLINE_MOD_RE = re.compile(r"\bmod\s+\w+\s*\{")


def module_blocks(text):
    """(start, end) of every inline `mod name { .. }` block, outermost first."""
    blanked = blank(text)
    close, stack = {}, []
    for m in re.finditer(r"[{}]", blanked):
        if m.group() == "{":
            stack.append(m.start())
        elif stack:
            close[stack.pop()] = m.end()
    return [(m.start(), close.get(m.end() - 1, len(text))) for m in INLINE_MOD_RE.finditer(blanked)]


SUPER_GLOB_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+super::\*\s*;", re.M)
_PARENTS = {}


def parent_refs(path, gen):
    """`ScopedRefs` of the file declaring the module `path` holds, or None."""
    directory = path.parent.parent if path.name == "mod.rs" else path.parent
    for candidate in (directory / "mod.rs", directory.with_suffix(".rs"), directory / "lib.rs"):
        if candidate != path and candidate.exists():
            if candidate not in _PARENTS:
                text = strip_test_only_items(strip_comments(candidate.read_text(encoding="utf-8")))
                _PARENTS[candidate] = ScopedRefs(text, gen, candidate)
            return _PARENTS[candidate]
    return None


class ScopedRefs:
    """`FileRefs` per inline module: two modules of one file may import the same name from different modules.

    A name is looked up in the module holding the reference, then in its parents (including the parent file's, for a
    file at `path` that does `use super::*`), and last in the file's other modules when they agree on one address."""

    def __init__(self, text, gen, path=None):
        blocks = [(0, len(text))] + module_blocks(text)
        self.scopes = []
        for start, end in blocks:
            own, cursor = [], start
            for child_start, child_end in blocks:
                if child_start >= cursor and child_end <= end and (child_start, child_end) != (start, end):
                    own.append(text[cursor:child_start])
                    cursor = child_end
            own.append(text[cursor:end])
            own = "".join(own)
            self.scopes.append((start, end, FileRefs(own, gen)))
            if start == 0 and end == len(text):
                self.parent = parent_refs(path, gen) if path and SUPER_GLOB_RE.search(own) else None

    def resolve(self, qualifier, name, pos):
        """Returns the address of the reference at offset `pos`, or None."""
        for start, end, refs in reversed(self.scopes):
            if start <= pos < end:
                addr = refs.resolve(qualifier, name)
                if addr is not None:
                    return addr
        if self.parent and (addr := self.parent.resolve_at_top(qualifier, name)) is not None:
            return addr
        hits = {addr for _, _, refs in self.scopes if (addr := refs.resolve(qualifier, name)) is not None}
        return hits.pop() if len(hits) == 1 else None

    def resolve_at_top(self, qualifier, name):
        """What a child module's `use super::*` brings in: this file's module-level names and its own parent's."""
        addr = self.scopes[0][2].resolve(qualifier, name)
        if addr is None and self.parent:
            addr = self.parent.resolve_at_top(qualifier, name)
        return addr


DETOUR_RE = re.compile(r"#\[detour\(\s*(?:(\w+)::)*(\w+)\s*\)\]")
DETOUR_Q_RE = re.compile(r"#\[detour\(\s*(?:\w+::)*?(?:(\w+)::)?(\w+)\s*\)\]")
ORIG_RE = re.compile(r"(?:(\w+)::)?\b([A-Za-z_]\w*)\.original\(\)")


def main():
    gen = load_generated()
    addr_names = {}
    for mod, consts in gen.items():
        for name, addr in consts.items():
            addr_names.setdefault(addr, []).append(f"{mod}::{name}")

    files = []
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(ROOT).as_posix()
        if any(f"/{d}/" in rel for d in EXCLUDED_DIRS):
            continue
        text = strip_test_only_items(strip_comments(path.read_text(encoding="utf-8")))
        files.append((rel, text))

    detoured = {}  # address -> list of "file:NAME"
    per_file = {}
    for rel, text in files:
        refs = ScopedRefs(text, gen, ROOT / rel)
        det_names = set()
        for m in DETOUR_Q_RE.finditer(text):
            q, name = m.group(1), m.group(2)
            det_names.add(name)
            addr = refs.resolve(q, name, m.start())
            if addr is not None:
                detoured.setdefault(addr, []).append(f"{rel}:{name}")
        per_file[rel] = (refs, det_names, text)

    errors = []
    unresolved = 0
    for rel, (refs, det_names, text) in per_file.items():
        for m in ORIG_RE.finditer(text):
            q, name = m.group(1), m.group(2)
            if (rel, name) in ALLOWLIST:
                continue
            addr = refs.resolve(q, name, m.start())
            if addr is not None:
                if addr in detoured:
                    where = ", ".join(sorted(set(detoured[addr])))
                    errors.append(f"{rel}: {name}.original() -> 0x{addr:08x} is detoured at {where}")
            else:
                unresolved += 1
                if name in det_names:
                    errors.append(
                        f"{rel}: {name}.original() and #[detour({name})] in the same file "
                        f"(unresolved name, same-file fallback)"
                    )

    if errors:
        for e in sorted(set(errors)):
            print("ERROR", e)
        print()
        print("In release builds .original() on a hooked address silently re-enters that detour instead of")
        print("reaching real vanilla. Call this crate's own reimplementation directly instead, or use")
        print("<NAME>_DETOUR.call(...) inside the function's own detour, or .hooked() for deliberate re-entry.")
        return 1
    print(f"detour-reentry audit: clean ({len(detoured)} detoured addresses, {unresolved} unresolved .original() refs)")
    return 0


if __name__ == "__main__":
    sys.exit(audit_cache.run_cached("detour-reentry", main))
