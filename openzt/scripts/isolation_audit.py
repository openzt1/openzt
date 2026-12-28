#!/usr/bin/env python3
"""Isolation audit: runs every registered test alone in its own game process and compares it with the serial battery.

A test that passes only because an earlier test left the zoo in some state fails, skips or checks less on its own. This finds
those tests, so the battery can be split across processes (run_test_shards.py) with known risk, and so state that tests leak
can be fixed at the source.

1. Runs the whole battery serially once as the reference (log and per-test timings).
2. Runs each registered test alone (`OPENZT_TEST_ONLY==NAME`: boot, zoo load, that test) in a pool of game processes.
3. Reports, per test, how the isolated run differs from the reference:
     DEPENDS   failed, skipped, crashed or hung alone, but passed in the serial run: it needs state an earlier test leaves
     DETAIL    passed both ways but logged different detail (counts, branches reached): it may check less alone, or more in
               the serial run because of leftover state. Hex numbers and numbers of five digits or more are masked first
               (addresses, ticks), so what remains is usually a real difference
     COST      took at least 3x as long (and 1s more) one way: work that depends on leftover state, like ENTITY_PLACED after
               the tank tests

Usage: isolation_audit.py [--release] [--workers N] [--no-build] [--only SUBSTRING] [--timeout SECONDS]
Results: target/isolation/report.txt and results.json.
"""
import argparse
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run_test_shards as shards  # noqa: E402

ROOT, GAME = shards.ROOT, shards.GAME
OUT = ROOT / "target" / "isolation"
RESULT_RE = re.compile(r"^Test (Passed|Failed) (\S+)(.*)$")
MASK_RE = re.compile(r"0x[0-9a-fA-F]+|\b\d{5,}\b|took [0-9.]+\w*")


def run_game(env_extra, folder, timeout):
    """Runs one game process to completion. Returns (exit code or None if killed, log text, [(label, seconds)])."""
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "tmp").mkdir(exist_ok=True)
    log, tsv = folder / "test.log", folder / "timings.tsv"
    for stale in (log, tsv):
        stale.unlink(missing_ok=True)
    env = {**os.environ, "OPENZT_TEST_SHARDED": "1", "OPENZT_TEST_NO_DRAW": "1", "OPENZT_TEST_LOG": str(log), "OPENZT_TEST_TIMINGS": str(tsv),
           "TEMP": str(folder / "tmp"), "TMP": str(folder / "tmp")}
    env.pop("OPENZT_TEST_ONLY", None)
    env.pop("OPENZT_TEST_SKIP", None)
    env.update(env_extra)
    process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
    try:
        code = process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        code = None
    text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
    return code, text, shards.read_timings(tsv)


def results_by_name(text):
    """{test name: [normalised result lines]} plus the lines of every failure, from a battery log."""
    by_name, failures = {}, []
    for line in text.splitlines():
        match = RESULT_RE.match(line)
        if not match:
            continue
        status, name, detail = match.groups()
        name = name.rstrip(":")  # "Test Failed NAME: reason"
        by_name.setdefault(name, []).append((status, MASK_RE.sub("#", detail).strip()))
        if status == "Failed":
            failures.append(line[:300])
    return by_name, failures


def classify(lines):
    if not lines:
        return "none"
    if any(status == "Failed" for status, _ in lines):
        return "failed"
    if any("(skipped:" in detail for _, detail in lines):
        return "skipped"
    return "ok"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--workers", type=int, default=6)
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--only", default="", help="only audit tests whose name contains this")
    parser.add_argument("--timeout", type=int, default=180, help="seconds before one isolated test counts as hung")
    args = parser.parse_args()

    if shards.zoo_running():
        sys.exit("Zoo Tycoon is already running. Close it first.")
    if not args.no_build and shards.build(args.release):
        sys.exit("build failed")
    shards.install(args.release)
    shutil.rmtree(OUT, ignore_errors=True)

    print("Reference: the whole battery, serially...", flush=True)
    began = time.time()
    code, text, timings = run_game({}, OUT / "reference", 1800)
    reference, _ = results_by_name(text)
    ref_seconds = {}
    for name, seconds in timings:
        ref_seconds[name] = ref_seconds.get(name, 0.0) + seconds
    marker = re.search(r"overall (PASSED|FAILED)", text)
    print(f"  {len(timings)} tests in {time.time() - began:.0f}s, exit {code}, {marker.group(1) if marker else 'no finish marker'}", flush=True)
    if code is None or not marker:
        sys.exit("the reference run did not finish; fix that first")

    names = [name for name in dict.fromkeys(name for name, _ in timings) if args.only in name]
    print(f"Isolating {len(names)} tests on {args.workers} workers...", flush=True)
    slots = queue.Queue()
    for slot in range(args.workers):
        slots.put(slot)
    results, lock, finished = {}, threading.Lock(), [0]

    def isolate(name):
        slot = slots.get()
        try:
            code, text, timings = run_game({"OPENZT_TEST_ONLY": f"={name}"}, OUT / "slots" / f"slot{slot}", args.timeout)
        finally:
            slots.put(slot)
        by_name, failures = results_by_name(text)
        finish = re.search(r"overall (PASSED|FAILED)", text)
        lines = by_name.get(name, [])
        status = "hung" if code is None else "crashed" if not finish else classify(lines)
        entry = {"status": status, "lines": lines, "seconds": sum(s for n, s in timings if n == name), "other_failures": failures[:3]}
        with lock:
            results[name] = entry
            finished[0] += 1
            if finished[0] % 50 == 0:
                print(f"  {finished[0]}/{len(names)} done, {time.time() - began:.0f}s", flush=True)

    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        futures = []
        for name in names:
            futures.append(pool.submit(isolate, name))
            time.sleep(0.05)
        for future in futures:
            future.result()

    depends, detail, cost, not_comparable = [], [], [], []
    for name in names:
        alone, serial = results[name], reference.get(name, [])
        if classify(serial) != "ok":
            not_comparable.append(name)  # no serial pass to compare against: it skipped, or logs under another name
            continue
        if alone["status"] != "ok":
            depends.append((name, alone["status"], alone["lines"][:2], alone["other_failures"]))
            continue
        if sorted(alone["lines"]) != sorted(serial):
            detail.append((name, serial[:2], alone["lines"][:2]))
        a, b = alone["seconds"], ref_seconds.get(name, 0.0)
        if abs(a - b) >= 1.0 and max(a, b) >= 3 * max(min(a, b), 0.05):
            cost.append((name, b, a))

    lines = [f"Isolation audit: {len(names)} tests, serial reference vs each alone", f"{len(names) - len(not_comparable)} comparable, {len(not_comparable)} not (skipped serially, or logged under a different name)", ""]
    lines.append(f"DEPENDS ({len(depends)}): not ok alone, ok in the serial run")
    for name, status, alone_lines, other in depends:
        lines.append(f"  {name}: {status} {alone_lines} {other}")
    lines.append("")
    lines.append(f"DETAIL ({len(detail)}): ok both ways, different logged detail (masked)")
    for name, serial, alone_lines in detail:
        lines.append(f"  {name}\n      serial: {serial}\n      alone:  {alone_lines}")
    lines.append("")
    lines.append(f"NOT COMPARABLE ({len(not_comparable)}): " + ", ".join(not_comparable[:40]) + (" ..." if len(not_comparable) > 40 else ""))
    lines.append("")
    lines.append(f"COST ({len(cost)}): at least 3x and 1s apart (serial s -> alone s)")
    for name, serial_s, alone_s in sorted(cost, key=lambda c: -abs(c[1] - c[2])):
        lines.append(f"  {name}: {serial_s:.1f}s -> {alone_s:.1f}s")
    report = "\n".join(lines)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "report.txt").write_text(report, encoding="utf-8")
    (OUT / "results.json").write_text(json.dumps({"alone": results, "serial_seconds": ref_seconds}, indent=1), encoding="utf-8")
    print()
    print(report)
    print(f"\nFull report: {OUT / 'report.txt'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
