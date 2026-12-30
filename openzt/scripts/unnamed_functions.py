#!/usr/bin/env python3
"""Target list for the unnamed function identification plan.

Joins `private/resources/call_graph.tsv`, the port-side run records (`target/sim/executed_*_port.tsv`, written by
`sim_trace.py --suite --record port`) and the detoured addresses, and keeps the unported functions that run and still
have a placeholder name. Names are checked against a dump of the live Ghidra program: the saved output of the MCP
`list_functions` call with no pattern and a limit above the function count.

Usage:
  py openzt/scripts/unnamed_functions.py --live <dump>                  # counts, by stage
  py openzt/scripts/unnamed_functions.py --live <dump> --write          # also create docs/function-identification.md

`--write` refuses to replace an existing file: its rows are filled in by hand.
"""
import argparse
import csv
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CALL_GRAPH = ROOT / "private" / "resources" / "call_graph.tsv"
DETOURED = ROOT / "private" / "resources" / "detoured_addresses.txt"
RECORDS = ROOT / "target" / "sim"
DOC = ROOT / "docs" / "function-identification.md"

PLACEHOLDER = re.compile(r"(FUN_|meth_|virt_meth_|cls_|caseD|switchD|thunk|SUB_|LAB_)")

# (stage, title, ran during ticks, first address, last address), as in the plan.
STAGES = [
    (2, "Ticks and actions, part 1", True, 0x4017A2, 0x4741DE),
    (3, "Ticks and actions, part 2", True, 0x474BD9, 0x4E9311),
    (4, "Ticks and actions, part 3", True, 0x4E9332, 0x622CAD),
    (5, "Boot and load, part 1", False, 0x4024D3, 0x4D2E3A),
    (6, "Boot and load, part 2", False, 0x4D2FDB, 0x516FAA),
    (7, "Boot and load, part 3", False, 0x51706C, 0x5278E5),
    (8, "Boot and load, part 4", False, 0x527A6F, 0x5FC552),
]


def is_placeholder(name):
    return bool(PLACEHOLDER.match(name.split("::")[-1]))


def call_graph():
    out = {}
    for line in CALL_GRAPH.read_text(encoding="utf-8").splitlines():
        parts = line.split("\t")
        if parts[0].startswith("0x"):
            out[int(parts[0], 16)] = (int(parts[1]), parts[-1])
    return out


def recorded():
    """Address -> ran during a tick, over every port-side record."""
    ran = {}
    files = sorted(RECORDS.glob("executed_*_port.tsv"))
    if not files:
        sys.exit("no port-side records: run `py openzt/scripts/sim_trace.py --suite --record port`")
    for path in files:
        with path.open(encoding="utf-8") as f:
            rows = csv.reader(f, delimiter="\t")
            first_tick = next(rows).index("first_tick")
            for row in rows:
                address = int(row[0], 16)
                ran[address] = ran.get(address, False) or row[first_tick].isdigit()
    return ran, len(files)


def live_names(path):
    out = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        m = re.match(r"- (.+) @ ([0-9a-fA-F]+) \(", line)
        if m:
            out[int(m.group(2), 16)] = m.group(1)
    if not out:
        sys.exit(f"no functions in {path}")
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--live", required=True, help="saved output of the Ghidra MCP list_functions call")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()

    subprocess.run([sys.executable, str(Path(__file__).with_name("dump_detoured_addresses.py"))], check=True)
    detoured = {int(line.split()[0], 16) for line in DETOURED.read_text(encoding="utf-8").splitlines()}
    graph, (ran, records), live = call_graph(), recorded(), live_names(args.live)

    candidates = [a for a in sorted(ran) if a in graph and is_placeholder(graph[a][1])]
    ported = [a for a in candidates if a in detoured]
    missing = [a for a in candidates if a not in detoured and a not in live]
    named = [a for a in candidates if a not in detoured and a in live and not is_placeholder(live[a])]
    targets = [a for a in candidates if a not in detoured and a in live and is_placeholder(live[a])]

    staged = {}
    for number, _, tick, first, last in STAGES:
        staged[number] = [a for a in targets if ran[a] == tick and first <= a <= last]
    unstaged = [a for a in targets if not any(a in rows for rows in staged.values())]

    summary = [
        f"Port-side records read: {records}. Placeholder names in the call graph that run: {len(candidates)}.",
        f"Removed: {len(ported)} ported, {len(named)} named since the export, {len(missing)} no longer a function.",
        f"Targets: {len(targets)} ({sum(ran[a] for a in targets)} during ticks and actions).",
    ]
    print("\n".join(summary))
    for number, title, *_ in STAGES:
        print(f"  stage {number} {title}: {len(staged[number])} fns, {sum(graph[a][0] for a in staged[number])} instr")
    if unstaged:
        print("  outside every stage range: " + ", ".join(f"0x{a:08x}" for a in unstaged))

    if not args.write:
        return
    if DOC.exists():
        sys.exit(f"{DOC} exists; not replacing it")
    out = [
        "# Function identification",
        "",
        "Unported functions with placeholder names that run with every port on. Built by",
        "`openzt/scripts/unnamed_functions.py`; names, categories and evidence are filled in by hand.",
        "Categories: simulation logic, loading, interface, drawing, sound, library or compiler code, stub.",
        "Confidence: confirmed, likely, unknown.",
        "",
        *[f"- {line}" for line in summary],
    ]
    groups = [(f"Stage {n}: {title}", staged[n]) for n, title, *_ in STAGES]
    if unstaged:
        groups.append(("Outside every stage range (Stage 9)", unstaged))
    for title, rows in groups:
        out += ["", f"## {title}", "", "| Address | Old name | Instr | New name | Category | Confidence | Evidence |",
                "| --- | --- | --- | --- | --- | --- | --- |"]
        out += [f"| `0x{a:08x}` | `{live[a]}` | {graph[a][0]} | | | | |" for a in rows]
    if named:
        out += ["", "## Named since the call graph export", "", "| Address | Export name | Current name |",
                "| --- | --- | --- |"]
        out += [f"| `0x{a:08x}` | `{graph[a][1]}` | `{live[a]}` |" for a in named]
    DOC.write_bytes(("\n".join(out) + "\n").encode("utf-8"))
    print(f"wrote {DOC}")


if __name__ == "__main__":
    main()
