#!/usr/bin/env python3
"""Runs the reimplementation-test battery as several game processes at once.

The game is single-threaded, so the serial battery uses one core. This builds the test DLL, then starts one `zoo.exe` per
shard (test builds only: `OPENZT_TEST_SHARDED` makes the game accept a second instance) and merges the results.

Partitioning
  * Tests in PINNED stay on shard 0.
  * Every other test is placed on the lightest shard, longest first, using the durations of the previous run
    (`target/shards/weights-<profile>.json`).
  * The placement is saved (`target/shards/assignment-<profile>.json`) and reused, so a failure reproduces on the next run.
    Only new tests are placed and removed tests dropped; `--rebalance` computes it again from scratch.
  * A test with no duration yet runs on shard 0, which skips only what the other shards run.
  Each shard runs its tests in the order battery.rs registers them.

A test runs in exactly one shard: shard 0 skips what the others run, by exact name (`=NAME`), and every other shard runs
only the exact names it is given, both lists passed as files. The run fails unless every shard passed and the number of
tests that ran across all shards equals what the battery expects (read from each shard's timings file, which lists every
registered test once). The zoo load and the zoo reload after the tank tests (FIXTURES) run in every shard.

Usage: run_test_shards.py [--release] [--shards N] [--no-build] [--rebalance] [--timeout SECONDS]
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

# Tests that stay together on shard 0, in battery order, because one checks less without another (found by
# `isolation_audit.py` or by comparing a sharded run's logged results with the serial ones).
PINNED = {
    "ZTHABITAT_ADD_HABITAT_TILES_ROUNDTRIP_LIVE": "needed by ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE",
    "ZTHABITATMGR_ENTITY_ABOUT_TO_BE_REMOVED_SMOKE_LIVE": "needed by ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE",
    "ZTHABITAT_AFTER_ENTITY_CHANGE_MATCHES_REAL_LIVE": "requests fewer faces without ZTHABITATMGR_ENTITY_ABOUT_TO_BE_REMOVED_SMOKE_LIVE",
    "ZTHABITAT_SCENARIO_GOAL_EVAL06_MATCHES_REAL_LIVE": "evaluates fewer ratings without ZTHABITAT_ADD_HABITAT_TILES_ROUNDTRIP_LIVE",
}
# Timed like tests but run by every shard: the zoo load, and the entries in harness.rs's `EVERY_PROCESS`.
FIXTURES = ("LOAD_LIVE_ZOO", "RELOAD_TEST_ZOO_AFTER_TANK_TESTS")
SHARD_OVERHEAD = 5.0  # game boot and the zoo load every shard pays


def zoo_running():
    result = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "Get-Process -Name zoo -ErrorAction SilentlyContinue"], capture_output=True, text=True
    )
    return bool(result.stdout.strip())


def profile_file(kind, release):
    return OUT / f"{kind}-{'release' if release else 'debug'}.json"


def load_json(path):
    if path.exists():
        try:
            return json.loads(path.read_text(encoding="utf-8"))
        except ValueError:
            pass
    return {}


def save_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=1), encoding="utf-8")


def assign(shard_count, weights, saved):
    """{test name: shard}: PINNED on shard 0, `saved` placements kept, the other weighted tests longest first on the
    lightest shard."""
    assignment = {name: shard for name, shard in saved.items() if shard < shard_count}
    assignment.update({name: 0 for name in PINNED})
    loads = [SHARD_OVERHEAD] * shard_count
    for name, shard in assignment.items():
        loads[shard] += weights.get(name, 0.0)
    for name in sorted((name for name in weights if name not in assignment), key=lambda name: (-weights[name], name)):
        target = min(range(shard_count), key=loads.__getitem__)
        assignment[name] = target
        loads[target] += weights[name]
    return assignment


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


def write_filter(path, names):
    """Writes `names` as an exact-match list and returns the environment value that reads it."""
    path.write_text("\n".join(f"={name}" for name in names), encoding="utf-8")
    return f"@{path}"


def read_timings(path):
    """[(label, seconds)] for every registered test the shard ran, excluding the fixtures and the phase markers."""
    tests = []
    if not path.exists():
        return tests
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        columns = line.split("\t")
        if len(columns) < 3 or columns[2].startswith(("PHASE", "PERF")) or columns[2] in FIXTURES:
            continue
        tests.append((columns[2], float(columns[1]) / 1000.0))
    return tests


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--release", action="store_true", help="build and run the release test DLL")
    parser.add_argument("--shards", type=int, default=4, help="processes to run at once (default 4)")
    parser.add_argument("--no-build", action="store_true", help="use the DLL already built")
    parser.add_argument("--rebalance", action="store_true", help="place every test again instead of reusing the saved assignment")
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

    weights_path, assignment_path = profile_file("weights", args.release), profile_file("assignment", args.release)
    weights = load_json(weights_path)
    stored = load_json(assignment_path)
    saved = stored.get("tests", {}) if stored.get("shards") == args.shards and not args.rebalance else {}
    assignment = assign(args.shards, weights, saved)
    if args.shards > 1:
        save_json(assignment_path, {"shards": args.shards, "tests": assignment})
        print("reusing the saved assignment" if saved else "placing every test afresh", flush=True)

    shutil.rmtree(OUT / "run", ignore_errors=True)
    run_dir = OUT / "run"
    run_dir.mkdir(parents=True)
    started, processes = time.time(), []
    for index in range(args.shards):
        names = sorted(name for name, shard in assignment.items() if shard == index)
        # An empty list of names to run would run everything.
        if index and not names:
            continue
        folder = run_dir / f"shard{index}"
        (folder / "tmp").mkdir(parents=True)
        env = {**os.environ, "OPENZT_TEST_SHARDED": "1", "OPENZT_TEST_NO_DRAW": "1", "OPENZT_TEST_LOG": str(folder / "test.log"),
               "OPENZT_TEST_TIMINGS": str(folder / "timings.tsv"), "TEMP": str(folder / "tmp"), "TMP": str(folder / "tmp")}
        env.pop("OPENZT_TEST_ONLY", None)
        env.pop("OPENZT_TEST_SKIP", None)
        only = names if index else []
        skip = [] if index else sorted(name for name, shard in assignment.items() if shard)
        if only:
            env["OPENZT_TEST_ONLY"] = write_filter(folder / "only.txt", only)
        if skip:
            env["OPENZT_TEST_SKIP"] = write_filter(folder / "skip.txt", skip)
        label = f"{len(only)} test(s)" if only else f"everything else (skips {len(skip)})"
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
    expected, unfinished, failed_shards = None, False, set()
    for p in processes:
        log = p["folder"] / "test.log"
        text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
        marker = re.search(r"battery finished: (\d+) tests expected, overall (PASSED|FAILED)", text)
        start = re.search(r"(\d+) tests expected", text)
        if start:
            expected = int(start.group(1))
        failed = [line for line in text.splitlines() if line.startswith("Test Failed")]
        tests = read_timings(p["folder"] / "timings.tsv")
        if p["process"].returncode != 0 or not marker or marker.group(2) != "PASSED":
            failed_shards.add(p["index"])
        if p["process"].returncode != 0:
            problems.append(f"shard {p['index']} exited with {p['process'].returncode}")
        if not marker:
            unfinished = True
            last = tests[-1][0] if tests else "none"
            problems.append(f"shard {p['index']} never wrote its finish marker (crash or hang?); last test finished: {last}")
        elif marker.group(2) != "PASSED":
            problems.append(f"shard {p['index']} reported FAILED")
        for line in failed[:10]:
            problems.append(f"shard {p['index']}: {line[:300]}")
        all_tests.extend((name, seconds, p["index"]) for name, seconds in tests)
        ran.extend(name for name, _ in tests)
        for name in p["only"]:
            if name not in {n for n, _ in tests}:
                print(f"note: shard {p['index']} was asked to run {name}, which did not run")

    # A name the battery registers twice runs twice in one shard, as it does serially; only a second shard is a mistake.
    shards_of = {}
    for name, _, index in all_tests:
        shards_of.setdefault(name, set()).add(index)
    duplicates = sorted(name for name, indices in shards_of.items() if len(indices) > 1)
    if duplicates:
        problems.append(f"tests that ran in more than one shard: {duplicates}")
    if expected is not None and len(ran) != expected - len(FIXTURES):
        problems.append(f"{len(ran)} tests ran across the shards, the battery expects {expected - len(FIXTURES)} (plus {', '.join(FIXTURES)})")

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

    measured = {}
    for name, seconds, _ in all_tests:
        measured[name] = measured.get(name, 0.0) + seconds
    # Only a complete run shows which tests no longer exist.
    complete = not unfinished and expected is not None and len(ran) == expected - len(FIXTURES)
    save_json(weights_path, measured if complete else {**weights, **measured})
    if args.shards > 1:
        if complete:
            assignment = {name: shard for name, shard in assignment.items() if name in measured}
        # A new test that may be part of a failure stays where it ran, so the failure reproduces.
        # Without weights every test ran on shard 0, which must not become the placement.
        if weights:
            assignment.update({name: index for name, _, index in all_tests if index in failed_shards and name not in assignment})
        save_json(assignment_path, {"shards": args.shards, "tests": assignment})

    if problems:
        print("\nFAILED")
        for problem in problems:
            print("  " + problem)
        return 1
    print("ALL SHARDS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
