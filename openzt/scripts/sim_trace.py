#!/usr/bin/env python3
"""Runs the determinism runner (`reimplementation_tests/sim_trace.rs`) twice and compares the traces.

    py openzt/scripts/sim_trace.py                      # vanilla against vanilla
    py openzt/scripts/sim_trace.py --b port             # vanilla against port
    py openzt/scripts/sim_trace.py --no-build --ticks 50
    py openzt/scripts/sim_trace.py --record             # which vanilla functions a ported run enters

`--record` runs one side (`port`, or `vanilla`) twice, the second time with the run recorder
(`reimplementation_tests/run_recorder.rs`) over every function in `private/resources/call_graph.tsv` that is not
detoured, checks the two traces are the same and writes `target/sim/executed_<zoo>_<side>.tsv`, then merges every such
file into `target/sim/executed.tsv`. A port run leaves out every function behind a port's detour.

Each side is `vanilla` (every port switched off) or `port`. Traces go to `target/sim/<n>_<side>/`. On a divergence
both sides are rerun dumping the first differing tick, and the differing bytes are listed with the vanilla function
that wrote them. `openzt/scripts/` is git-ignored: add with `git add -f`.
"""
import argparse
import bisect
import os
import shutil
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, ROOT, build, install, zoo_running  # noqa: E402

VANILLA_OFF = "*,!resource_manager,!reimplementation_tests"
CALL_GRAPH = ROOT / "private" / "resources" / "call_graph.tsv"


def run(side, label, args, dump=None, mask=None, record=False):
    folder = ROOT / "target" / "sim" / label
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_SIM_TRACE=str(folder), OPENZT_SIM_TICKS=str(args.ticks), OPENZT_SIM_SAVE_EVERY=str(args.save_every),
               OPENZT_TEST_LOG=str(folder / "test.log"), OPENZT_TEST_TIMINGS=str(folder / "timings.tsv"))
    if args.zoo:
        env["OPENZT_TEST_ZOO"] = args.zoo
    if side == "vanilla":
        env["OPENZT_DETOURS_OFF"] = VANILLA_OFF
    if args.poison:
        env["OPENZT_TYPE_SNAPSHOT_POISON"] = "1"
    if args.real_clock:
        env["OPENZT_SIM_REAL_CLOCK"] = "1"
    if args.spike:
        env["OPENZT_SIM_SPIKE"] = "1"
    if args.draws:
        env["OPENZT_SIM_DRAWS"] = "1"
    if dump is not None:
        env["OPENZT_SIM_DUMP"] = str(dump)
    if mask is not None:
        env["OPENZT_SIM_MASK"] = str(mask)
    if record:
        env["OPENZT_SIM_RECORD"] = str(CALL_GRAPH)
    process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
    try:
        code = process.wait(timeout=args.timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        sys.exit(f"{label}: no result after {args.timeout}s (killed)")
    status = folder / "status.txt"
    text = status.read_text() if status.exists() else "no status file: the game exited before finishing"
    if code != 0 or text != "ok":
        sys.exit(f"{label}: exit {code:#x}: {text}")
    rows = {}
    for line in (folder / "trace.tsv").read_text().splitlines():
        tick, rng, length, digest = line.split("\t")
        rows[int(tick)] = (rng, int(length), digest)
    return folder, rows


def functions():
    path = ROOT / "private" / "resources" / "function_stats.tsv"
    if not path.exists():
        return [], []
    rows = sorted((int(c[0], 16), int(c[1]), c[5]) for c in (l.split("\t", 5) for l in path.read_text(encoding="utf-8").splitlines()[1:]))
    return [r[0] for r in rows], rows


def name_of(address, starts, rows):
    if address & 0x8000_0000:
        return f"openzt+{address & 0x7fff_ffff:#x}"
    i = bisect.bisect_right(starts, address) - 1
    if i >= 0 and address < rows[i][0] + rows[i][1] + 16:
        return f"{rows[i][2]}+{address - rows[i][0]:#x}"
    return f"{address:#x}"


def records(folder, tick):
    """[(write site, bytes)] in write order, read back from the final stream so seek-back patches are included."""
    data = (folder / f"tick{tick}.bin").read_bytes()
    out = []
    for line in (folder / f"tick{tick}.writes.tsv").read_text().splitlines():
        offset, length, *callers = line.split("\t")
        out.append((tuple(int(c, 16) for c in callers), data[int(offset):int(offset) + int(length)]))
    return out


def noise_sites(a, b):
    """Write sites whose bytes differ between two loads of the same file by the same side."""
    one, two = records(a, 0), records(b, 0)
    # Frames past the immediate caller can be stack garbage.
    if [(c[0], len(d)) for c, d in one] != [(c[0], len(d)) for c, d in two]:
        sys.exit("two loads by one side do not write the same sequence at tick 0; no mask can be learnt")
    return sorted({c[0] for (c, d), (_, e) in zip(one, two) if d != e})


def writer_at(folder, tick, offset, starts, rows):
    for line in (folder / f"tick{tick}.writes.tsv").read_text().splitlines():
        first, length, *callers = line.split("\t")
        if int(first) <= offset < int(first) + int(length):
            return " < ".join(name_of(int(c, 16), starts, rows) for c in callers if int(c, 16))
    return "?"


def compare_dumps(a, b, tick, limit=6):
    """Lists the first places the two streams differ. After a length change everything later is noise."""
    one, two = (a / f"tick{tick}.bin").read_bytes(), (b / f"tick{tick}.bin").read_bytes()
    runs = []
    for i, (x, y) in enumerate(zip(one, two)):
        if x == y:
            continue
        if runs and i <= runs[-1][1] + 4:
            runs[-1][1] = i
        elif len(runs) < limit:
            runs.append([i, i])
        else:
            break
    print(f"tick {tick}: {len(one)} against {len(two)} bytes")
    starts, rows = functions()
    for first, last in runs:
        end = min(last + 1, first + 12)
        print(f"  offset {first}: {one[first:end].hex()} / {two[first:end].hex()}")
        print(f"    A {writer_at(a, tick, first, starts, rows)}")
        if a.name != b.name:
            print(f"    B {writer_at(b, tick, first, starts, rows)}")


def merge_records(sim):
    """Rebuilds `executed.tsv` from every `executed_<zoo>_<side>.tsv`, one column per run: the first tick that entered
    the function, `load` if only the zoo load did, `-` if neither did."""
    runs, names = {}, {}
    for path in sorted([*sim.glob("executed_*_port.tsv"), *sim.glob("executed_*_vanilla.tsv")]):
        run_name = path.stem.removeprefix("executed_")
        runs[run_name] = {}
        for line in path.read_text().splitlines()[1:]:
            address, name, _, tick = line.split("\t")
            names[address] = name
            runs[run_name][address] = "load" if tick == "-" else tick
    # Older records keep the names Ghidra had then.
    if CALL_GRAPH.exists():
        for line in CALL_GRAPH.read_text(encoding="utf-8").splitlines()[1:]:
            columns = line.split("\t")
            if columns[0] in names:
                names[columns[0]] = columns[-1]
    lines = ["\t".join(["address", "name", *runs])]
    lines += ["\t".join([a, names[a], *(run.get(a, "-") for run in runs.values())]) for a in sorted(names)]
    (sim / "executed.tsv").write_text("\n".join(lines) + "\n")


def save_record(folder, side, zoo):
    """Keeps a recorded run's `executed.tsv` as `target/sim/executed_<zoo>_<side>.tsv` and merges the runs."""
    sim = ROOT / "target" / "sim"
    record = sim / f"executed_{Path(zoo).stem.replace(' ', '_') if zoo else 'default'}_{side}.tsv"
    shutil.copyfile(folder / "executed.tsv", record)
    rows = [line.split("\t") for line in record.read_text().splitlines()[1:]]
    ticks = sum(1 for row in rows if row[3] != "-")
    print(f"{record}: {len(rows)} functions entered, {ticks} during ticks, {len(rows) - ticks} only during the load")
    merge_records(sim)


def vtable_names():
    path = ROOT / "private" / "resources" / "windows_vtables.csv"
    lines = path.read_text(encoding="utf-8").splitlines()[1:] if path.exists() else []
    return {int(c[1], 16): c[0].split("::")[0] for c in (line.split(",") for line in lines)}


def compare_draws(args):
    """Vanilla against vanilla, RNG writes only: repeats until a pair draws differently, then shows where."""
    for attempt in range(1, args.attempts + 1):
        # Every tick is dumped, so the saved state can be compared up to the tick whose draws part.
        dumps = ",".join(map(str, range(args.ticks + 1)))
        mask = ROOT / "target" / "sim" / "mask_vanilla.txt"
        mask = mask if mask.exists() else None
        a, rows_a = run("vanilla", "a_draws", args, dump=dumps, mask=mask)
        b, rows_b = run("vanilla", "b_draws", args, dump=dumps, mask=mask)
        saved = next((t for t in sorted(rows_a) if rows_a[t] [1:] != rows_b[t][1:]), None)
        one, two = ([line.split("\t") for line in (f / "draws.tsv").read_text().splitlines()] for f in (a, b))
        first = next((i for i, (x, y) in enumerate(zip(one, two)) if x[:3] != y[:3]), None)
        if first is None and len(one) != len(two):
            first = min(len(one), len(two))
        if first is None:
            print(f"pair {attempt}: {len(one)} draws, identical; saved state first differs at tick {saved}")
            continue
        starts, rows = functions()
        classes = vtable_names()
        def show(label, draw):
            tick, state, eip, *rest = draw
            objects = " ".join(f"{r}={classes.get(int(v, 16), v)}" for r, v in zip(("ecx", "esi", "edi", "ebx"), rest) if int(v, 16))
            print(f"  {label} tick {tick} state {state} at {name_of(int(eip, 16), starts, rows)}  {objects}")
            for address in rest[4:]:
                if int(address, 16):
                    print(f"        from {name_of(int(address, 16), starts, rows)}")
        print(f"pair {attempt}: draw {first} of {len(one)}/{len(two)} differs")
        for index in range(max(0, first - 2), first):
            show(f"same {index}", one[index])
        for label, draws in (("A", one), ("B", two)):
            if first < len(draws):
                show(label, draws[first])
        print(f"saved state first differs at tick {saved}")
        if saved is not None:
            compare_dumps(a, b, saved)
        return 1
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--a", choices=["vanilla", "port"], default="vanilla")
    parser.add_argument("--b", choices=["vanilla", "port"], default="vanilla")
    parser.add_argument("--ticks", type=int, default=200)
    parser.add_argument("--save-every", type=int, default=1)
    parser.add_argument("--zoo")
    parser.add_argument("--no-poison", dest="poison", action="store_false",
                        help="do not fill fresh operator_new blocks with a fixed byte (uninitialised fields then differ per run)")
    parser.add_argument("--draws", action="store_true", help="vanilla pairs: find the first RNG draw that differs")
    parser.add_argument("--attempts", type=int, default=6)
    parser.add_argument("--record", nargs="?", const="port", choices=["vanilla", "port"],
                        help="compare a recorded run of this side (default port) with an unrecorded one; ignores --a/--b")
    parser.add_argument("--real-clock", action="store_true")
    parser.add_argument("--spike", action="store_true", help="run Stage 1 purchase spike between ticks")
    parser.add_argument("--dump", type=int, help="compare this tick instead of the first differing one")
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()
    if args.record:
        if args.draws:
            parser.error("--record and --draws are separate tools")
        if not CALL_GRAPH.exists():
            parser.error(f"{CALL_GRAPH} is missing (ghidra/ExportCallGraph.java writes it)")
        args.a = args.b = args.record

    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(args.release):
        sys.exit("build failed")
    install(args.release)
    if args.draws:
        return compare_draws(args)

    # Both sides load the same file, so whatever differs between two loads by one side is noise.
    learn = argparse.Namespace(**{**vars(args), "ticks": 0})
    starts, rows = functions()
    masks = {}
    for side in {args.a, args.b}:
        first, _ = run(side, f"{side}_load_1", learn, dump=0)
        second, _ = run(side, f"{side}_load_2", learn, dump=0)
        sites = noise_sites(first, second)
        masks[side] = ROOT / "target" / "sim" / f"mask_{side}.txt"
        masks[side].write_text("".join(f"{site:#x}\n" for site in sites))
        print(f"{side} noise mask: {len(sites)} write sites: {', '.join(name_of(s, starts, rows) for s in sites)}")

    record = bool(args.record)
    a, rows_a = run(args.a, f"a_{args.a}", args, mask=masks[args.a])
    b, rows_b = run(args.b, f"b_{args.b}", args, mask=masks[args.b], record=record)
    if record:
        save_record(b, args.b, args.zoo)
    shared = sorted(rows_a.keys() & rows_b.keys())
    bad = [t for t in shared if rows_a[t] != rows_b[t]]
    rng_bad = [t for t in shared if rows_a[t][0] != rows_b[t][0]]
    size_bad = [t for t in shared if rows_a[t][1] != rows_b[t][1]]
    print(f"{len(shared)} ticks compared: {len(bad)} differ; first RNG difference {rng_bad[:1] or 'none'}, "
          f"first length difference {size_bad[:1] or 'none'}; save {rows_a[shared[-1]][1]} bytes")
    print(f"distinct states seen in run A: {len({r[2] for r in rows_a.values()})} streams, {len({r[0] for r in rows_a.values()})} RNG values")
    if not bad:
        return 0
    tick = bad[0] if args.dump is None else args.dump
    a, again_a = run(args.a, f"a_{args.a}_dump", args, dump=tick, mask=masks[args.a])
    b, again_b = run(args.b, f"b_{args.b}_dump", args, dump=tick, mask=masks[args.b], record=record)
    print(f"rerun reproduces side A at tick {tick}: {again_a[tick] == rows_a[tick]}, side B: {again_b[tick] == rows_b[tick]}; "
          f"RNG in the reruns {again_a[tick][0]} / {again_b[tick][0]}")
    compare_dumps(a, b, tick)
    return 1


if __name__ == "__main__":
    sys.exit(main())
