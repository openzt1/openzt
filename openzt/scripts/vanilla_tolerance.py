#!/usr/bin/env python3
"""Checks that vanilla loads and keeps running saves holding IDs and types it does not know, and that OpenZT does the
same with stand-ins for content that is missing.

    py openzt/scripts/vanilla_tolerance.py                          # every case
    py openzt/scripts/vanilla_tolerance.py --cases thought,junk --no-build

A case passes when the game survives it and its show tank ends up as `SHOWS` says. The show cases listed there as
`stuck` or `stopped` with every species present are controls: states no real save holds (a unit on a trick its script
does not have, a scheduled species with no script), kept to show what a remap must not produce.

A `standin_` case is the case of the same name with the IDs listed in the save's trailer (`save_trailer.rs`) under keys
nothing has, and every port on in step 2: the load gives each a stand-in, and the saves made from then on must still name
the keys.

Each case runs three games through the determinism runner (`reimplementation_tests/sim_trace.rs`, with the `tolerance`
actions of `reimplementation_tests/tolerance.rs`):

1. ports on: load the base zoo, inject the case's IDs or absent types, save;
2. vanilla (every port off): load that save and save it straight back, run it with the guest, thought and show panels
   read, save and reload half way through, bulldoze any rubble, save;
3. ports on: load the save from 1 and both from 2 and count the injected IDs left in each field.

The base zoo is made from `--zoo` with a show tank set to run continuously. Everything is written under
`target/tolerance/`; results are printed and written to `target/tolerance/results.md`.
"""
import argparse
import concurrent.futures
import os
import shutil
import struct
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, ROOT, build, install, zoo_running  # noqa: E402
from sim_trace import VANILLA_OFF, noise_sites  # noqa: E402

from save_trailer_file import trailer  # noqa: E402

OUT = ROOT / "target" / "tolerance"
DT = 500

# Stage 10's show setup, plus a trainer assigned to the show tank and a keeper.
BASE_SCRIPT = """\
auto_dialog accept
0 cash 500000
2 place gstand rot 0 near entity dolphin 0 radius 15 expect ok
3 place gstand rot 1 near entity trainer 0 radius 15 expect ok
4 show_frequency continuous at 16,92 expect ok
5 show_admission 6.00 dolphin at 16,92 expect ok
6 place dolball near entity dolphin 0 radius 10 expect ok
7 place showhoop near entity dolphin 0 radius 10 expect ok
8 show_trick add 1 dolphin at 16,92 expect ok
9 show_trick add 2 dolphin at 16,92 expect ok
10 show_trick add 3 dolphin at 16,92 expect ok
11 assign_habitat entity trainer 0 at 22,92 expect ok
12 place keeper near 16,92 radius 20 expect ok
{end} tolerance save base.zoo
"""

CASES = [
    "control", "junk",
    "guest_favourite", "guest_return_building", "guest_item", "guest_seen", "unit_trick", "unit_trick_known", "rubble_source", "thought",
    "show_schedule", "show_schedule_added", "show_schedule_known", "show_map_key", "show_map_added", "show_current_species",
    "show_keeper_type", "script_species", "script_trick", "script_item_species", "script_item_building",
    "script_item_help", "script_trick_mid", "script_trick_upcoming",
    "script_trick_upcoming_closed", "research_branch", "research_category", "research_program", "expansion", "all",
    "absent_show_species", "absent_animal", "absent_staff", "absent_scenery", "absent_fence", "absent_all",
]
STAND_IN = "standin_"
CASES += [STAND_IN + case for case in CASES if case not in ("control", "junk")]
MISSING_KEY = "openzt:missing/"


class Failed(Exception):
    pass


def run(label, zoo, script, ticks, vanilla, save_every, timeout, mask=None, dump=None, shuffle=False, extra_env=None):
    """One game. Returns its folder, holding `trace.tsv` and `actions.tsv`."""
    folder = OUT / label
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "temp").mkdir(parents=True)
    (folder / "script.txt").write_text(script)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_SIM_TRACE=str(folder), OPENZT_SIM_TICKS=str(ticks), OPENZT_SIM_DT=str(DT),
               OPENZT_SIM_SAVE_EVERY=str(save_every), OPENZT_SIM_SCRIPT=str(folder / "script.txt"),
               OPENZT_TEST_ZOO=str(zoo), OPENZT_TEST_LOG=str(folder / "test.log"),
               OPENZT_TEST_TIMINGS=str(folder / "timings.tsv"), OPENZT_TEST_SHARDED="1", OPENZT_TEST_NO_DRAW="1",
               OPENZT_TYPE_SNAPSHOT_POISON="1", TEMP=str(folder / "temp"), TMP=str(folder / "temp"))
    if vanilla:
        env["OPENZT_DETOURS_OFF"] = VANILLA_OFF
    if shuffle:
        env["OPENZT_SHUFFLE_IDS"] = "1"
    if mask is not None:
        env["OPENZT_SIM_MASK"] = str(mask)
    if dump is not None:
        env["OPENZT_SIM_DUMP"] = str(dump)
    env.update(extra_env or {})
    process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
    try:
        code = process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        raise Failed(f"{label}: hung (no result after {timeout}s); {last_tick(folder)}")
    status = folder / "status.txt"
    text = status.read_text() if status.exists() else "no status file: the game exited before finishing"
    if code != 0 or text != "ok":
        raise Failed(f"{label}: exit {code & 0xffffffff:#x}: {text}; {last_tick(folder)}")
    return folder


def last_tick(folder):
    trace = folder / "trace.tsv"
    lines = trace.read_text().split() if trace.exists() else []
    return f"last traced tick {lines[-4]}" if len(lines) >= 4 else "no tick traced"


def actions(folder, command):
    """[(tick, {key: value})] for each `tolerance <command>` action, from `actions.tsv`."""
    out = []
    for line in (folder / "actions.tsv").read_text().splitlines()[1:]:
        columns = line.split("\t")
        words = columns[1].split()
        if words[1:3] == ["tolerance", command]:
            out.append((int(columns[0]), dict(item.split("=", 1) for item in columns[8].split(",") if "=" in item)))
    return out


def check_script(ticks, show_panel=True, rubble=False):
    panels = "tolerance panels" if show_panel else "tolerance panels no_show_panel"
    lines = ["auto_dialog accept", "0 tolerance save loaded.zoo"]
    for tick in range(0, ticks + 1, 100):
        lines.append(f"{tick} {panels}")
        lines.append(f"{tick} tolerance shows")
        if tick == ticks // 2:
            lines.append(f"{tick} reload expect ok")
            lines.append(f"{tick} {panels}")
    if rubble:
        lines.append(f"{ticks} bulldoze entity brubls1 0 expect ok")
    lines.append(f"{ticks} tolerance save after.zoo")
    return "\n".join(lines) + "\n"


def occurrences(path, value):
    data = path.read_bytes()
    return data.count(struct.pack("<I", value))


# How the show tank ends up, for the cases where its shows do not keep starting and finishing.
SHOWS = {
    # A unit's current trick matches none of its script's items, so it never finishes. A known ID does the same.
    "unit_trick": "stuck",
    "unit_trick_known": "stuck",
    # A scheduled species with no script is never skipped. A known species does the same.
    "show_schedule": "stopped",
    "show_schedule_added": "stopped",
    "show_schedule_known": "stopped",
    # The performers or the trainer are absent, or the tank has no walls.
    "absent_animal": "stopped",
    "absent_staff": "stopped",
    "absent_fence": "stopped",
    "absent_all": "stopped",
}

# Cases that change the base zoo before injecting: the actions, and the tick to inject at.
SETUP = {
    # One performer is on a visible trick by now; at the base zoo's tick both are on a hidden item.
    "script_trick_mid": ("", 24),
    # A sea lion joins the dolphins' show tank, and its schedule, before sea lions are made absent. (Not an orca: it
    # hunts the dolphins.)
    "absent_show_species": ("1 place sealion/m near entity dolphin 0 radius 8 expect ok\n", 360),
}


def header_expansion(path):
    return struct.unpack_from("<I", path.read_bytes(), 12)[0]


def prepare(case, base, args):
    """Step 1. Returns the case's save and what was injected."""
    name = case.removeprefix(STAND_IN)
    source = "control" if name == "junk" else name.removesuffix("_closed").removesuffix("_mid")
    setup, tick = SETUP.get(name, ("", 0))
    inject = "inject_missing" if case.startswith(STAND_IN) else "inject"
    script = f"auto_dialog accept\n{setup}{tick} tolerance {inject} {source}\n{tick} tolerance save case.zoo\n"
    folder = run(f"{case}/inject", base, script, tick, False, 100, args.timeout)
    save = folder / "case.zoo"
    (_, injected), = actions(folder, inject) or [(0, {})]
    if case == "junk":
        junk = bytes((i * 131 + 7) & 0xff for i in range(0x10000))
        with save.open("ab") as file:
            file.write(junk + struct.pack("<I", len(junk)) + b"OZTTRAIL")
    return save, injected


def check(case, save, args):
    """Step 2."""
    name = case.removeprefix(STAND_IN)
    script = check_script(args.ticks, not name.endswith("_closed"), name in ("rubble_source", "all"))
    return run(f"{case}/check", save, script, args.ticks, not case.startswith(STAND_IN), 100, args.timeout)


def verify(case, save, check_folder, args):
    """Step 3."""
    script = "0 tolerance report\n"
    for name in ("loaded.zoo", "after.zoo"):
        script += f"0 tolerance load {check_folder / name}\n0 tolerance report\n"
    folder = run(f"{case}/verify", save, script, 0, False, 1, args.timeout)
    return [values for _, values in actions(folder, "report")]


def stand_in_problems(name, save, folder, after):
    """The port's saves must go on naming the missing keys: as many as there are injected IDs left."""
    saved, last = trailer(save), trailer(folder / "after.zoo")
    keys = lambda found: {key for key in (found or ({}, {}))[0].values() if key.startswith(MISSING_KEY)}
    if name == "expansion":
        headers = [header_expansion(path) for path in (save, folder / "loaded.zoo", folder / "after.zoo")]
        return [] if headers == [0, 0, 0] else [f"the header holds expansions {headers}"]
    problems = []
    if keys(last) - keys(saved):
        problems.append(f"the last save names keys the first didn't: {keys(last) - keys(saved)}")
    if len(keys(last)) != int(after["distinct_injected"]):
        problems.append(f"the last save names {len(keys(last))} missing keys for {after['distinct_injected']} injected IDs")
    return problems


def run_case(case, base, args):
    name = case.removeprefix(STAND_IN)
    stand_in = name != case
    result = {"case": case, "status": "PASS", "injected": {}, "panels": [], "before": {}, "loaded": {}, "after": {}, "problems": []}
    try:
        save, result["injected"] = prepare(case, base, args)
        folder = check(case, save, args)
        result["panels"] = actions(folder, "panels")
        for line in (folder / "actions.tsv").read_text().splitlines()[1:]:
            columns = line.split("\t")
            if " bulldoze " in columns[1]:
                result["rubble"] = f"{columns[3]}, refund {columns[4]}"
                if columns[3] != "ok":
                    result["problems"].append("the rubble could not be bulldozed")
        result["before"], result["loaded"], result["after"] = verify(case, save, folder, args)
        result["shows"] = show_outcome(result["panels"])
        if result["shows"] != SHOWS.get(name, "running"):
            result["problems"].append(f"shows {result['shows']}, expected {SHOWS.get(name, 'running')}")
        if stand_in:
            result["problems"] += stand_in_problems(name, save, folder, result["after"])
        if name == "expansion" and not stand_in:
            headers = [header_expansion(path) for path in (save, folder / "loaded.zoo", folder / "after.zoo")]
            result["header"] = " -> ".join(map(str, headers))
            if headers[0] != int(next(iter(result["injected"].values())).split(":")[0]):
                result["problems"].append("the injected ID is not in the save header")
        if name in ("guest_favourite", "guest_item", "research_branch", "research_category", "research_program"):
            # Vanilla and the port both drop these on load, so only the bytes show that the injection reached the save.
            value = int(next(iter(result["injected"].values())).split(":")[0])
            result["bytes_in_save"] = occurrences(save, value)
            if not result["bytes_in_save"]:
                result["problems"].append("the injected ID is not in the save")
        last = result["panels"][-1][1]
        if int(last["entities"]) < int(result["panels"][0][1]["entities"]) // 2:
            result["problems"].append("more than half the entities are gone")
        if int(last["guests"]) == 0:
            result["problems"].append("no guests left to read")
        if result["problems"]:
            result["status"] = "FAIL"
    except (Failed, KeyError, ValueError, FileNotFoundError) as error:
        result["status"] = "FAIL"
        result["problems"].append(str(error))
    print(f"{result['status']} {case}: {summary(result)}", flush=True)
    return result


def show_outcome(panels):
    running = [int(values["shows_running"]) for tick, values in panels if tick >= 200]
    if not any(running):
        return "stopped"
    return "stuck" if all(running) else "running"


def summary(result):
    if not result["panels"]:
        return "; ".join(result["problems"])
    panels = [values for _, values in result["panels"]]
    most = {key: max(int(values[key]) for values in panels) for key in panels[0]}
    changed = []
    for key, before in result["before"].items():
        reports = [before, result["loaded"].get(key, "-"), result["after"].get(key, "-")]
        if "/" in before and any(not value.startswith("0/") for value in reports):
            changed.append(f"{key} {' -> '.join(reports)}")
    if "header" in result:
        changed.append(f"save header expansion {result['header']}")
    if "bytes_in_save" in result:
        changed.append(f"injected ID written {result['bytes_in_save']} times in the save")
    ran = sum(1 for values in panels if int(values["shows_running"]))
    text = (f"shows {result.get('shows')} ({ran}/{len(panels)} reads mid-show); escaped {most['escaped']}; "
            f"most listed: guest thoughts {most['guest_thoughts']}, habitat "
            f"{most['habitat_thoughts']}, object {most['object_thoughts']}, tricks {most['available_tricks']}/{most['show_tricks']}; "
            f"guests {panels[0]['guests']}->{panels[-1]['guests']}, entities {panels[0]['entities']}->{panels[-1]['entities']}")
    if result["injected"] and result["case"].removeprefix(STAND_IN).startswith("absent"):
        text += "; " + " ".join(f"{key}={value}" for key, value in result["injected"].items())
    if "rubble" in result:
        text += f"; rubble bulldozed: {result['rubble']}"
    if changed:
        text += "; " + ", ".join(changed)
    if result["problems"]:
        text += "; PROBLEMS: " + "; ".join(result["problems"])
    return text


def compare_junk(base, args):
    """A save with junk appended must run exactly as the same save without it, masking what differs between two loads."""
    save, _ = prepare("junk", base, args)
    plain = OUT / "junk" / "inject" / "plain.zoo"
    data = save.read_bytes()
    plain.write_bytes(data[:len(data) - (0x10000 + 12)])
    learn = [run(f"junk/learn{n}", plain, "0 tolerance panels\n", 0, True, 1, args.timeout, dump=0) for n in (1, 2)]
    mask = OUT / "junk" / "mask.txt"
    mask.write_text("".join(f"{site:#x}\n" for site in noise_sites(learn[0], learn[1])))
    traces = []
    for label, zoo in (("junk/plain_run", plain), ("junk/junk_run", save)):
        folder = run(label, zoo, check_script(args.ticks), args.ticks, True, 100, args.timeout, mask=mask)
        traces.append((folder / "trace.tsv").read_text().splitlines())
    differ = sum(1 for a, b in zip(*traces) if a != b)
    return f"{len(traces[0])} traced ticks, {differ} differ from the same save without the junk (lengths {len(traces[1])})"


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cases", help="comma-separated case names (default: all)")
    parser.add_argument("--zoo", default="Saved Games/baseline-show-simple.zoo", help="zoo with a dolphin show tank at 16,92")
    parser.add_argument("--ticks", type=int, default=2200, help="ticks each vanilla run lasts, a multiple of 200")
    parser.add_argument("--base-ticks", type=int, default=220, help="ticks before the base zoo is saved, mid-show")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--no-build", action="store_true")
    args = parser.parse_args()
    cases = args.cases.split(",") if args.cases else CASES
    if unknown := set(cases) - set(CASES):
        parser.error(f"unknown cases: {sorted(unknown)}")
    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(False):
        sys.exit("build failed")
    install(False)

    base_folder = run("base", args.zoo, BASE_SCRIPT.format(end=args.base_ticks), args.base_ticks, False, args.base_ticks, args.timeout)
    unmet = [line for line in (base_folder / "actions.tsv").read_text().splitlines()[1:]
             if (c := line.split("\t"))[2] != "any" and c[2] != c[3]]
    if unmet:
        sys.exit("the base zoo's setup failed:\n" + "\n".join(unmet))
    base = base_folder / "base.zoo"

    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        results = list(pool.map(lambda case: run_case(case, base, args), cases))
    lines = [f"| {r['case']} | {r['status']} | {summary(r)} |" for r in results]
    if "junk" in cases:
        try:
            comparison = compare_junk(base, args)
        except Failed as error:
            comparison = str(error)
        print(f"junk comparison: {comparison}")
        lines.append(f"| junk comparison | | {comparison} |")
    (OUT / "results.md").write_text("Injected IDs left in each field: in the save, after vanilla loads and saves it, and after "
                                    "the run.\n\n| Case | Result | Detail |\n|---|---|---|\n" + "\n".join(lines) + "\n")
    failed = [r["case"] for r in results if r["status"] != "PASS"]
    print(f"{len(results) - len(failed)}/{len(results)} cases passed" + (f"; failed: {', '.join(failed)}" if failed else ""))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
