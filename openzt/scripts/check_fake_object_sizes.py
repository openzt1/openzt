#!/usr/bin/env python3
"""Fails on a hand-sized fake of a game object in the live tests (`openzt/src/reimplementation_tests/`).

Vanilla and ported code assume they own the whole object, so a `Box::new([0u32; 0x180])` standing in for a `0x11b0`-byte
`ZTGameMgr` turns a normal field write into a write into someone else's heap block, and the test still passes. The fix is
`FakeObject::<class::...>::new()` (`reimplementation_tests/fake_object.rs`), whose size comes from the class. See
`orchestrator/plans/test-fake-object-sizes-plan.md`.

Two rules, per file, text based (not a parser):

1. SIZE: a zeroed buffer (`Box::new([0uN; EXPR])`, `vec![0uN; EXPR]`, `[0uN; EXPR]`) bound to a name that is one of the known
   manager names below (`game_mgr`, `world_mgr`, ...) whose evaluated size is smaller than that class. `EXPR` may use file-local
   `const`s and the constants of `vanilla_sizes.rs`. An expression that cannot be evaluated is not flagged.
2. INSTALL: a hand-sized buffer installed into a known game global: `GlobalOverride::install(_addr)(global::X, ARG)` where ARG
   is, or is bound by a `let` in the same file to, a zeroed array/`vec!` and not a `FakeObject`; and any raw write of a known
   global's address outside `fake_object.rs`.

Opt out with a comment on the same line or the line above: `// fake-size-ok: <reason>`. The reason is required.

What this cannot see (names the table does not list, aliased names, sizes computed at runtime, buffers built in helpers or
passed in as parameters) is listed in the plan's "Stage 2 results".
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TESTS = ROOT / "openzt" / "src" / "reimplementation_tests"
SIZES = TESTS / "vanilla_sizes.rs"

HELPER = "Use `FakeObject::<class::...>::new()` from reimplementation_tests/fake_object.rs (see AGENTS.md, live tests)."

# Variable or field name -> the vanilla_sizes constant for the class it must hold.
NAME_TO_CLASS = {
    "game": "ZT_GAME_MGR", "game_mgr": "ZT_GAME_MGR", "game_buf": "ZT_GAME_MGR", "gamemgr": "ZT_GAME_MGR",
    "world_mgr": "ZT_WORLD_MGR", "worldmgr": "ZT_WORLD_MGR", "fake_world_mgr": "ZT_WORLD_MGR",
    "ai_mgr": "ZT_AI_MGR", "ai_manager": "ZT_AI_MGR", "aimgr": "ZT_AI_MGR",
    "habitat_mgr": "ZT_HABITAT_MGR", "habitatmgr": "ZT_HABITAT_MGR",
    "show_mgr": "ZT_SHOW_MGR", "showmgr": "ZT_SHOW_MGR",
    "snd_mgr": "DX_SND_MGR", "sound_mgr": "DX_SND_MGR", "sound_manager": "DX_SND_MGR",
    "scenario_mgr": "ZT_SCENARIO_MGR",
}

# RVAs of the game globals tests install fakes into (the `global` module in fake_object.rs). A raw write of one is a bypass.
GLOBAL_RVAS = ["0x0023_8040", "0x0023_8048", "0x0023_805c", "0x0023_8098", "0x0023_9008"]

ELEM = {"u8": 1, "i8": 1, "u16": 2, "i16": 2, "u32": 4, "i32": 4, "f32": 4, "u64": 8, "i64": 8, "usize": 4}
ARRAY = r"\[\s*0(?:\.0)?(?:_?(u8|i8|u16|i16|u32|i32|f32|u64|i64|usize))?\s*;\s*([^\]]+?)\s*\]"
ARRAY_RE = re.compile(ARRAY)
VEC_RE = re.compile(r"vec!\s*\[\s*0(?:_?(u8|i8|u16|i16|u32|i32|u64|i64|usize))?\s*;\s*([^\]]+?)\s*\]")
LET_RE = re.compile(r"\blet\s+(?:mut\s+)?([a-z_][a-z0-9_]*)\s*(?::[^=;]+)?=\s*(.*)")
FIELD_RE = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?([a-z_][a-z0-9_]*)\s*:\s*(?:Box<)?\[\s*u\d+\s*;\s*([^\]]+)\]")
INSTALL_RE = re.compile(r"GlobalOverride::install(?:_addr)?\(\s*[^,]+,\s*(.+?)\)\s*[;,)]?\s*$")
CONST_RE = re.compile(r"\bconst\s+([A-Z][A-Z0-9_]*)\s*:\s*(?:usize|u32)\s*=\s*([^;]+);")
OPT_OUT_RE = re.compile(r"//\s*fake-size-ok:(.*)$")


def load_consts(text, into):
    for m in CONST_RE.finditer(text):
        into.setdefault(m.group(1), m.group(2).strip())


def evaluate(expr, consts, depth=0):
    """Evaluate a size expression made of integers, file consts and + - * / ( ). None if it cannot."""
    if depth > 6:
        return None
    expr = re.sub(r"\bas\s+(?:usize|u32|u8)\b", "", expr)
    expr = re.sub(r"\b[a-z_][a-z0-9_]*::(?=[A-Z])", "", expr)  # vanilla::ZT_X, vanilla_sizes::ZT_X
    expr = expr.replace("_", "") if re.fullmatch(r"[0-9a-fx_()+\-*/ ]+", expr) else expr

    def sub(m):
        name = m.group(0)
        if name in consts:
            v = evaluate(consts[name], consts, depth + 1)
            return str(v) if v is not None else "None"
        return "None"

    expr = re.sub(r"\b[A-Z][A-Z0-9_]*\b", sub, expr)
    if not re.fullmatch(r"[0-9a-fx()+\-*/ ]+", expr):
        return None
    try:
        return int(eval(expr.replace("/", "//"), {"__builtins__": {}}, {}))  # noqa: S307 - charset checked above
    except Exception:
        return None


def opted_out(lines, idx, errors, rel):
    for i in (idx, idx - 1):
        if i < 0:
            continue
        m = OPT_OUT_RE.search(lines[i])
        if m:
            if not m.group(1).strip():
                errors.append(f"{rel}:{idx + 1}: `fake-size-ok:` needs a reason")
                return False
            return True
    return False


def check_text(rel, text, vanilla):
    errors = []
    consts = dict(vanilla)
    load_consts(text, consts)
    lines = text.splitlines()
    code = [re.sub(r"//.*$", "", ln) if "fake-size-ok" not in ln else ln.split("//")[0] for ln in lines]
    hand_sized = {}  # let-bound name -> line index, for names bound to a zeroed array / vec

    def buffer_bytes(s):
        """(bytes, matched) for the first zeroed-array expression in s."""
        for rx in (VEC_RE, ARRAY_RE):
            m = rx.search(s)
            if m:
                width = ELEM.get(m.group(1) or "u32", 4)
                n = evaluate(m.group(2), consts)
                return (None if n is None else n * width), True
        return None, False

    for idx, line in enumerate(code):
        m = LET_RE.match(line.strip()) if re.match(r"\s*let\b", line) else None
        name = None
        size, matched = None, False
        if m:
            name = m.group(1)
            rhs = m.group(2)
            if "FakeObject" not in rhs:
                size, matched = buffer_bytes(rhs)
            if matched:
                hand_sized[name] = idx
        else:
            f = FIELD_RE.match(line)
            if f:
                name = f.group(1)
                n = evaluate(f.group(2), consts)
                size, matched = (None if n is None else n * 4), True
        if matched and name in NAME_TO_CLASS and size is not None:
            cls = NAME_TO_CLASS[name]
            want = vanilla.get(cls)
            if isinstance(want, str):
                want = evaluate(want, vanilla)
            if want is not None and size < want and not opted_out(lines, idx, errors, rel):
                errors.append(
                    f"{rel}:{idx + 1}: `{name}` is a hand-sized buffer of {size:#x} bytes; the class ({cls}) is {want:#x}. {HELPER}"
                )

    for idx, line in enumerate(code):
        m = INSTALL_RE.search(line)
        if m and "fn install" not in line:
            arg = m.group(1)
            root = re.match(r"\s*&?\s*\(?\s*([a-z_][a-z0-9_]*)", arg)
            bad = bool(ARRAY_RE.search(arg) or VEC_RE.search(arg))
            if root and root.group(1) in hand_sized and "FakeObject" not in arg:
                bad = True
            if bad and not opted_out(lines, idx, errors, rel):
                errors.append(f"{rel}:{idx + 1}: a hand-sized buffer is installed into a game global. {HELPER}")
        if "save_to_memory" in line or "write_volatile" in line:
            if any(rva.replace("_", "").lower() in line.replace("_", "").lower() for rva in GLOBAL_RVAS) and not opted_out(lines, idx, errors, rel):
                errors.append(f"{rel}:{idx + 1}: raw write of a game global; use `GlobalOverride`. {HELPER}")
    return errors


def main():
    vanilla = {}
    load_consts(SIZES.read_text(encoding="utf-8"), vanilla)
    errors = []
    for path in sorted(TESTS.rglob("*.rs")):
        if path.name in ("fake_object.rs", "vanilla_sizes.rs"):
            continue
        rel = path.relative_to(ROOT).as_posix()
        errors += check_text(rel, path.read_text(encoding="utf-8", errors="replace"), vanilla)
    if errors:
        print("check_fake_object_sizes: hand-sized fake game objects (opt out with `// fake-size-ok: <reason>`):", file=sys.stderr)
        for e in errors:
            print("  " + e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
