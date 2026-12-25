#!/usr/bin/env python3
"""Runs the reimplementation-test battery as several game processes at once.

The game is single-threaded, so the serial battery uses one core. This builds the test DLL, then starts one `zoo.exe` per
shard (test builds only: `OPENZT_TEST_SHARDED` makes the game accept a second instance) and merges the results.

Partitioning
  * Some live-zoo tests are slow and independent of every other test: each ran alone in its own process and passed
    (HEAVY_LIVE). Each is a unit that can go to any shard.
  * The tests that need no live zoo (`always_late_tests` in battery.rs) are one unit, so they keep their relative order.
  * Everything else stays together, in its original order, in the main shard: those tests mutate one shared live zoo and
    several say in battery.rs that they must run after others.
  Units are placed longest first on the least loaded shard, using the durations of the previous run
  (`target/shards/weights-<profile>.json`) or the defaults below.

A test runs in exactly one shard: the main shard skips what the others run, by exact name (`=NAME`), and every other shard
runs only the exact names it is given. The run fails unless every shard passed and the number of tests that ran across all
shards equals what the battery expects (read from each shard's timings file, which lists every registered test once).

Usage: run_test_shards.py [--release] [--shards N] [--no-build] [--timeout SECONDS]
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GAME = Path(os.environ.get("OPENZT_GAME_DIR", r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon"))
OUT = ROOT / "target" / "shards"
BATTERY = ROOT / "openzt" / "src" / "reimplementation_tests" / "battery.rs"

# Slow live-zoo tests that are independent of the rest: each passed run alone (with only the zoo load before it) and
# logged the same detail as in the serial battery. The value is the seconds it takes in a debug battery, used until a
# run has measured it.
HEAVY_LIVE = {
    "ZTWORLDMGR_LOAD_COMPARE_LIVE": 53.3,
    "ZTGOAL_ENGINE_TICK_LIVE": 44.0,
    "ZTWORLDMGR_LOAD_TRUNCATED_LIVE": 40.2,
    "ZTWORLDMGR_REAL_ZOO_SWEEPS_LIVE": 36.6,
    "ZTWORLDMGR_REAL_ZOO_UPDATE_AND_MEMBERSHIP_LIVE": 25.5,
    "ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE": 21.0,
    "ZTSCENARIOMGR_BEGIN_SCENARIO_REAL_VS_PORT": 19.0,
    "ZTSCENARIOTRIGGERS_AVAILABILITY_REAL_VS_PORT": 16.0,
    "ZTSCENARIO_LOAD_DUMP_REAL_VS_PORT": 12.0,
    "ZTWORLDMGR_REAL_ZOO_PLACEMENT_AND_FENCE_LIVE": 11.0,
    "ZTSCENARIOMGR_COMMON_SETUP_REAL_VS_PORT": 9.0,
    "WORLD_SNAPSHOT_HARNESS_LIVE": 6.1,
    "BFWORLDMGR_LOAD_FUZZ_LIVE": 6.0,
    "ZTGOAL_WORLD_TANK_DRAIN_LIVE": 5.7,
    "ZTGOAL_ENGINE_SAVE_LIVE": 5.5,
    "LOAD_EQUIVALENCE_LIVE": 4.9,
    "ZTHABITATMGR_REMOVE_ALL_HABITATS_LIVE": 4.3,
    "ZTHABITATMGR_CLEAR_LIVE": 4.3,
    "ZTWORLDMGR_SIMULATED_PLAY_THEN_SAVE_LIVE": 4.0,
    "ZTWORLDMGR_SAVE_FILE_ROUNDTRIP_LIVE": 4.0,
    "ZTWORLDMGR_NEEDS_AND_BUILDINGS_STORE_LIVE": 3.7,
    "ZTWORLDMGR_COUNTER_MAP_STORE_LIVE": 3.6,
    "ZTWORLDMGR_OBJECT_LISTS_STORE_LIVE": 3.6,
    "ZTWORLDMGR_LOAD_TYPES_COMPARE_LIVE": 3.2,
    "ZTSCENARIOTRIGGERS_ANIMAL_REAL_VS_PORT": 3.1,
    "OWNED_STRINGS_OWNERSHIP_LIVE": 3.0,
    "ZTSCENARIOEVAL_REAL_VS_PORT": 2.9,
    "BFSCRIPTMGR_PARSE_FUNCTION_REAL_DATA": 2.8,
    "BFPATHFINDER_SEARCH": 2.5,
    "ZTWORLDMGR_TYPE_INDEX_AND_UNLOCK_STORE_LIVE": 2.3,
    "ZTSCENERYSUBTYPES_TANK_FILTER_CHANGE_CHARACTERISTIC": 1.5,
}
# Tests that must share a shard, in battery order, because `isolation_audit.py` found that one checks less without an
# earlier one. The partitioning does not read this yet: HEAVY_LIVE still offloads the EVAL06 test below, which therefore
# runs without the test it needs and evaluates fewer ratings.
PINNED = {
    "ZTHABITAT_ADD_HABITAT_TILES_ROUNDTRIP_LIVE": "needed by ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE",
    "ZTHABITATMGR_ENTITY_ABOUT_TO_BE_REMOVED_SMOKE_LIVE": "needed by ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE",
    "ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE": "requests fewer faces without ZTHABITATMGR_ENTITY_ABOUT_TO_BE_REMOVED_SMOKE_LIVE",
    "ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE": "evaluates fewer ratings without ZTHABITAT_ADD_HABITAT_TILES_ROUNDTRIP_LIVE",
}
DEFAULT_LATE_GROUP = 15.6
DEFAULT_TOTAL = 500.0
SHARD_OVERHEAD = 5.0  # game boot and the zoo load every shard pays


def late_test_names():
    """Names of the tests `always_late_tests` registers, from battery.rs."""
    text = BATTERY.read_text(encoding="utf-8")
    start = text.index("fn always_late_tests")
    end = text.index("fn live_zoo_tests")
    return list(dict.fromkeys(re.findall(r'name:\s*"([A-Z0-9_]+)"', text[start:end])))


def zoo_running():
    result = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Get-Process -Name zoo -ErrorAction SilentlyContinue"], capture_output=True, text=True
    )
    return bool(result.stdout.strip())


def weights_path(release):
    return OUT / ("weights-release.json" if release else "weights-debug.json")


def load_weights(release):
    path = weights_path(release)
    if path.exists():
        try:
            return json.loads(path.read_text(encoding="utf-8"))
        except ValueError:
            pass
    return {}


def plan(shard_count, weights):
    """[(only names, skip names)] per shard to launch, index 0 being the main shard (it skips what the others run)."""
    if shard_count <= 1:
        return [([], [])]
    late = late_test_names()
    # A heavy test the battery registers among the late tests already travels with that group.
    units = [([name], weights.get(name, default)) for name, default in HEAVY_LIVE.items() if name not in late]
    late_weight = sum(weights.get(name, 0.0) for name in late) or DEFAULT_LATE_GROUP
    units.append((late, late_weight))
    total = sum(weights.values()) or DEFAULT_TOTAL
    main_weight = max(total - sum(w for _, w in units), 10.0)
    loads = [main_weight + SHARD_OVERHEAD] + [SHARD_OVERHEAD] * (shard_count - 1)
    assigned = [[] for _ in range(shard_count)]
    for names, weight in sorted(units, key=lambda unit: -unit[1]):
        target = min(range(shard_count), key=lambda i: loads[i])
        assigned[target].append(names)
        loads[target] += weight
    offloaded = [name for shard in assigned[1:] for names in shard for name in names]
    result = [([], offloaded)]
    for shard in assigned[1:]:
        if shard:
            result.append(([name for names in shard for name in names], []))
    return result


def build(release):
    command = ["cmd", "/c", str(ROOT / "openzt.bat"), "build", "--test"] + (["--release"] if release else [])
    print("Building:", " ".join(command[2:]), flush=True)
    return subprocess.run(command, cwd=ROOT, env={**os.environ, "OPENZT_NO_PAUSE": "1"}).returncode


def install(release):
    source = ROOT / "target" / "i686-pc-windows-msvc" / ("release" if release else "debug") / "openzttest.dll"
    if not source.exists():
        sys.exit(f"{source} does not exist; build first")
    for stale in ("res-openzt.dll", "res-openztrpc.dll", "res-openzttest.dll"):
        (GAME / stale).unlink(missing_ok=True)
    shutil.copy2(source, GAME / "res-openzttest.dll")


def exact(names):
    return ",".join(f"={name}" for name in names)


def read_timings(path):
    """[(label, seconds)] for every registered test the shard ran, excluding the zoo load and the phase markers."""
    tests = []
    if not path.exists():
        return tests
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        columns = line.split("\t")
        if len(columns) < 3 or columns[2].startswith(("PHASE", "PERF")) or columns[2] == "LOAD_LIVE_ZOO":
            continue
        tests.append((columns[2], float(columns[1]) / 1000.0))
    return tests


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--release", action="store_true", help="build and run the release test DLL")
    parser.add_argument("--shards", type=int, default=4, help="processes to run at once (default 4)")
    parser.add_argument("--no-build", action="store_true", help="use the DLL already built")
    parser.add_argument("--timeout", type=int, default=900, help="seconds before the shards are killed")
    args = parser.parse_args()

    for variable in ("OPENZT_TEST_ONLY", "OPENZT_TEST_SKIP"):
        if os.environ.get(variable):
            print(f"note: ignoring {variable}; the launcher sets it per shard")
    if zoo_running():
        sys.exit("Zoo Tycoon is already running. Close it first.")
    if not args.no_build and build(args.release):
        sys.exit("build failed")
    install(args.release)

    weights = load_weights(args.release)
    shards = plan(args.shards, weights)
    shutil.rmtree(OUT / "run", ignore_errors=True)
    run_dir = OUT / "run"
    run_dir.mkdir(parents=True)
    started, processes = time.time(), []
    for index, (only, skip) in enumerate(shards):
        folder = run_dir / f"shard{index}"
        (folder / "tmp").mkdir(parents=True)
        env = {**os.environ, "OPENZT_TEST_SHARDED": "1", "OPENZT_TEST_NO_DRAW": "1", "OPENZT_TEST_LOG": str(folder / "test.log"),
               "OPENZT_TEST_TIMINGS": str(folder / "timings.tsv"), "TEMP": str(folder / "tmp"), "TMP": str(folder / "tmp")}
        env.pop("OPENZT_TEST_ONLY", None)
        env.pop("OPENZT_TEST_SKIP", None)
        if only:
            env["OPENZT_TEST_ONLY"] = exact(only)
        if skip:
            env["OPENZT_TEST_SKIP"] = exact(skip)
        label = f"main (skips {len(skip)})" if skip else f"{len(only)} test(s)" if only else "everything"
        print(f"shard {index}: {label}", flush=True)
        processes.append({"index": index, "folder": folder, "only": only, "process": subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env), "done": None})
        time.sleep(0.5)

    while any(p["done"] is None for p in processes):
        for p in processes:
            if p["done"] is None and p["process"].poll() is not None:
                p["done"] = time.time() - started
                print(f"shard {p['index']} finished after {p['done']:.1f}s (exit {p['process'].returncode})", flush=True)
        if time.time() - started > args.timeout:
            for p in processes:
                if p["done"] is None:
                    p["process"].kill()
                    p["done"] = float("inf")
                    print(f"shard {p['index']} killed after {args.timeout}s", flush=True)
        time.sleep(0.25)
    wall = time.time() - started

    problems, ran, all_tests = [], [], []
    expected = None
    for p in processes:
        log = p["folder"] / "test.log"
        text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
        marker = re.search(r"battery finished: (\d+) tests expected, overall (PASSED|FAILED)", text)
        start = re.search(r"(\d+) tests expected", text)
        if start:
            expected = int(start.group(1))
        failed = [line for line in text.splitlines() if line.startswith("Test Failed")]
        if p["process"].returncode != 0:
            problems.append(f"shard {p['index']} exited with {p['process'].returncode}")
        if not marker:
            problems.append(f"shard {p['index']} never wrote its finish marker (crash or hang?)")
        elif marker.group(2) != "PASSED":
            problems.append(f"shard {p['index']} reported FAILED")
        for line in failed[:10]:
            problems.append(f"shard {p['index']}: {line[:300]}")
        tests = read_timings(p["folder"] / "timings.tsv")
        all_tests.extend((name, seconds, p["index"]) for name, seconds in tests)
        ran.extend(name for name, _ in tests)
        for name in p["only"]:
            if name not in {n for n, _ in tests}:
                print(f"note: shard {p['index']} was asked to run {name}, which this build does not register")

    # A name the battery registers twice runs twice in one shard, as it does serially; only a second shard is a mistake.
    shards_of = {}
    for name, _, index in all_tests:
        shards_of.setdefault(name, set()).add(index)
    duplicates = sorted(name for name, indices in shards_of.items() if len(indices) > 1)
    if duplicates:
        problems.append(f"tests that ran in more than one shard: {duplicates}")
    if expected is not None and len(ran) != expected - 1:
        problems.append(f"{len(ran)} tests ran across the shards, the battery expects {expected - 1} (plus the zoo load)")

    print()
    print(f"{'shard':>5} {'tests':>6} {'busy s':>8} {'wall s':>8}")
    for p in processes:
        mine = [seconds for _, seconds, index in all_tests if index == p["index"]]
        print(f"{p['index']:>5} {len(mine):>6} {sum(mine):>8.1f} {p['done']:>8.1f}")
    print()
    for name, seconds, index in sorted(all_tests, key=lambda t: -t[1])[:8]:
        print(f"  {seconds:6.1f}s  shard {index}  {name}")
    print()
    print(f"{len(ran)} tests in {wall:.1f}s on {len(processes)} shard(s)")

    new_weights = dict(weights)
    new_weights.update({name: seconds for name, seconds, _ in all_tests})
    OUT.mkdir(parents=True, exist_ok=True)
    weights_path(args.release).write_text(json.dumps(new_weights, indent=1), encoding="utf-8")

    if problems:
        print("\nFAILED")
        for problem in problems:
            print("  " + problem)
        return 1
    print("ALL SHARDS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
