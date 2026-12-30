#!/usr/bin/env python3
"""Runs the determinism runner (`reimplementation_tests/sim_trace.rs`) twice and compares the traces.

    py openzt/scripts/sim_trace.py                      # vanilla against vanilla
    py openzt/scripts/sim_trace.py --b port             # vanilla against port
    py openzt/scripts/sim_trace.py --no-build --ticks 50
    py openzt/scripts/sim_trace.py --record             # which vanilla functions a ported run enters
    py openzt/scripts/sim_trace.py --suite              # run every script in sim_scripts/ (vanilla vs vanilla)
    py openzt/scripts/sim_trace.py --suite --b port     # run every script in sim_scripts/ (vanilla vs port)
    py openzt/scripts/sim_trace.py --suite --save-golden # save verified vanilla golden traces outside git
    py openzt/scripts/sim_trace.py --suite --golden      # compare port against saved golden traces (no vanilla launch)
    py openzt/scripts/sim_trace.py --suite --record vanilla  # record functions entered across the suite
    py openzt/scripts/sim_trace.py --saves --timeout 3600    # every save in Saved Games, vanilla twice and the port
    py openzt/scripts/sim_trace.py --saves --record vanilla --timeout 3600  # record functions entered across the saves

`--record` runs one side (`port`, or `vanilla`) twice, the second time with the run recorder
(`reimplementation_tests/run_recorder.rs`) over every function in `private/resources/call_graph.tsv` that is not
detoured, checks the two traces are the same and writes `target/sim/executed_<zoo>_<side>.tsv`, then merges every such
file into `target/sim/executed.tsv`. A port run leaves out every function behind a port's detour. The boot is recorded
too. With `--saves` the label is `save_<save>`, and `detour_coverage.py` groups what never ran.

Each side is `vanilla` (every port switched off) or `port`. Traces go to `target/sim/<n>_<side>/`. On a divergence
both sides are rerun dumping the first differing tick, and the differing bytes are listed with the vanilla function
that wrote them. `openzt/scripts/` is git-ignored: add with `git add -f`.

Up to `--jobs` games run at once. Each has its own trace folder and its own copy of `zoo.ini`, and shares nothing else
that a run reads back.
"""
import argparse
import bisect
import contextlib
import datetime
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, ROOT, build, install, zoo_running  # noqa: E402

VANILLA_OFF = "*,!resource_manager,!reimplementation_tests"
CALL_GRAPH = ROOT / "private" / "resources" / "call_graph.tsv"
SCRIPTS_DIR = ROOT / "openzt" / "resources" / "test" / "sim_scripts"
SCRIPT_NOISE_ALLOWLIST = SCRIPTS_DIR / "noise_sites.txt"
DEFAULT_GOLDEN_DIR = Path(os.environ.get("OPENZT_GOLDEN_DIR") or (ROOT / "target" / "sim" / "golden"))
GOLDEN_SCHEMA_VERSION = 1


DEFAULT_JOBS = 4
_jobs = DEFAULT_JOBS
_game_slots = threading.BoundedSemaphore(_jobs)
# `executed.tsv` is rebuilt from every record, so one writer at a time.
_record_lock = threading.Lock()
_mask_locks = {}
_mask_locks_guard = threading.Lock()


def set_jobs(jobs):
    """How many games `run` lets exist at once, across all threads."""
    global _jobs, _game_slots
    _jobs = jobs
    _game_slots = threading.BoundedSemaphore(jobs)


@contextlib.contextmanager
def preserved_ini():
    """Puts `zoo.ini` back afterwards. Runs write to their own copy, so this only matters for a DLL without the
    redirect."""
    ini = GAME / "zoo.ini"
    settings = ini.read_bytes()
    try:
        yield
    finally:
        if ini.read_bytes() != settings:
            print("warning: a run wrote to the game's zoo.ini; restored it")
            ini.write_bytes(settings)


class _ThreadOutput(io.TextIOBase):
    """Stands in for stdout while jobs run, so each job's lines come out together when it finishes."""

    def __init__(self, stream):
        self.stream, self.local = stream, threading.local()

    def write(self, text):
        buffer = getattr(self.local, "buffer", None)
        return (buffer or self.stream).write(text)

    def flush(self):
        self.stream.flush()


def parallel(tasks):
    """Runs the zero-argument `tasks` on up to `--jobs` threads and returns their results in task order. A task's output
    is printed in one block when it ends."""
    if _jobs == 1 or len(tasks) < 2:
        return [task() for task in tasks]
    outer = sys.stdout
    router = outer if isinstance(outer, _ThreadOutput) else _ThreadOutput(outer)

    def captured(task):
        previous = getattr(router.local, "buffer", None)
        router.local.buffer = io.StringIO()
        try:
            return task(), router.local.buffer.getvalue()
        except BaseException:
            router.stream.write(router.local.buffer.getvalue())
            raise
        finally:
            router.local.buffer = previous

    sys.stdout = router
    try:
        results = [None] * len(tasks)
        with ThreadPoolExecutor(max_workers=_jobs) as pool:
            futures = {pool.submit(captured, task): i for i, task in enumerate(tasks)}
            for future in as_completed(futures):
                results[futures[future]], text = future.result()
                router.write(text)
                router.flush()
        return results
    finally:
        sys.stdout = outer


def run(side, label, args, dump=None, mask=None, record=False):
    folder = ROOT / "target" / "sim" / label
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_SIM_TRACE=str(folder), OPENZT_SIM_TICKS=str(args.ticks), OPENZT_SIM_DT=str(args.dt),
               OPENZT_SIM_SAVE_EVERY=str(args.save_every),
               OPENZT_TEST_LOG=str(folder / "test.log"), OPENZT_TEST_TIMINGS=str(folder / "timings.tsv"))
    if args.zoo:
        env["OPENZT_TEST_ZOO"] = args.zoo
    if side == "vanilla":
        env["OPENZT_DETOURS_OFF"] = VANILLA_OFF
    elif getattr(args, "off", None):
        env["OPENZT_DETOURS_OFF"] = args.off
    if args.poison:
        env["OPENZT_TYPE_SNAPSHOT_POISON"] = "1"
    if args.real_clock:
        env["OPENZT_SIM_REAL_CLOCK"] = "1"
    if args.script:
        env["OPENZT_SIM_SCRIPT"] = str(Path(args.script).resolve())
    if args.draws:
        env["OPENZT_SIM_DRAWS"] = "1"
        if "OPENZT_SIM_DRAWS_FROM" in os.environ:
            env["OPENZT_SIM_DRAWS_FROM"] = os.environ["OPENZT_SIM_DRAWS_FROM"]
    if dump is not None:
        env["OPENZT_SIM_DUMP"] = str(dump)
    if mask is not None:
        env["OPENZT_SIM_MASK"] = str(mask)
    if record:
        env["OPENZT_SIM_RECORD"] = str(CALL_GRAPH)
    # A load writes to the user's settings (vanilla appends a scenario's unlocks every time, and crashes at the
    # thousandth), so each run gets its own copy of the same file.
    shutil.copyfile(GAME / "zoo.ini", folder / "zoo.ini")
    env.update(OPENZT_SIM_INI=str(folder / "zoo.ini"), OPENZT_TEST_SHARDED="1")
    with _game_slots:
        process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
        try:
            code = process.wait(timeout=args.timeout)
        except subprocess.TimeoutExpired:
            sys.exit(f"{label}: no result after {args.timeout}s (killed)")
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
    status = folder / "status.txt"
    text = status.read_text() if status.exists() else "no status file: the game exited before finishing"
    if code != 0 or text != "ok":
        sys.exit(f"{label}: exit {code:#x}: {text}")
    rows = parse_trace_file(folder / "trace.tsv")
    return folder, rows


def parse_trace_file(path):
    """Reads `trace.tsv` into `{tick: (rng, length, digest)}`."""
    rows = {}
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        tick, rng, length, digest = line.split("\t")
        rows[int(tick)] = (rng, int(length), digest)
    return rows


def git_commit_info():
    """Returns `(commit_sha, dirty)` for the repo, or `('unknown', None)` if git is unavailable."""
    try:
        head = subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True, timeout=10, check=False
        )
        commit = head.stdout.strip() if head.returncode == 0 and head.stdout.strip() else "unknown"
    except OSError:
        return "unknown", None
    try:
        status = subprocess.run(
            ["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True, timeout=10, check=False
        )
        dirty = bool(status.stdout.strip()) if status.returncode == 0 else None
    except OSError:
        dirty = None
    return commit, dirty


def resource_manager_enabled(detours_off):
    """Whether `resource_manager` detours stay on under an `OPENZT_DETOURS_OFF` spec."""
    if not detours_off:
        return True
    tokens = [tok.strip() for tok in detours_off.split(",") if tok.strip()]
    if "*" in tokens:
        return "!resource_manager" in tokens
    return "resource_manager" not in tokens


def file_sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def golden_entry_dir(golden_dir, args, script_path=None):
    """Directory holding one saved golden trace (`meta.json`, `trace.tsv`, optional `actions.tsv`, `mask.txt`)."""
    base = Path(golden_dir)
    if script_path is not None:
        return base / Path(script_path).stem
    safe_zoo = Path(args.zoo).stem.replace(" ", "_") if args.zoo else "default"
    return base / f"{safe_zoo}_t{args.ticks}_dt{args.dt}_se{args.save_every}"


def save_golden_trace(entry_dir, folder, mask_path, args, script_path, commit_info):
    """Writes a verified vanilla trace and its metadata into `entry_dir`."""
    entry_dir = Path(entry_dir)
    entry_dir.parent.mkdir(parents=True, exist_ok=True)
    tmp_dir = entry_dir.parent / f".{entry_dir.name}.tmp.{os.getpid()}.{threading.get_ident()}"
    shutil.rmtree(tmp_dir, ignore_errors=True)
    tmp_dir.mkdir(parents=True)
    try:
        shutil.copyfile(folder / "trace.tsv", tmp_dir / "trace.tsv")
        actions_src = folder / "actions.tsv"
        if actions_src.exists():
            shutil.copyfile(actions_src, tmp_dir / "actions.tsv")
        shutil.copyfile(mask_path, tmp_dir / "mask.txt")
        noise_mask = [line.strip() for line in Path(mask_path).read_text(encoding="utf-8").splitlines() if line.strip()]
        commit, dirty = commit_info
        meta = {
            "schema_version": GOLDEN_SCHEMA_VERSION,
            "commit": commit,
            "commit_dirty": dirty,
            "created_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "side": "vanilla",
            "arena": True,
            "resource_manager": resource_manager_enabled(VANILLA_OFF),
            "detours_off": VANILLA_OFF,
            "poison": bool(args.poison),
            "real_clock": bool(args.real_clock),
            "zoo": args.zoo,
            "ticks": args.ticks,
            "dt": args.dt,
            "save_every": args.save_every,
            "script": Path(script_path).name if script_path else None,
            "script_sha256": file_sha256(script_path) if script_path else None,
            "noise_mask": noise_mask,
        }
        (tmp_dir / "meta.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
        shutil.rmtree(entry_dir, ignore_errors=True)
        tmp_dir.rename(entry_dir)
    except BaseException:
        shutil.rmtree(tmp_dir, ignore_errors=True)
        raise
    return meta


def load_golden_trace(entry_dir, args, script_path=None):
    """Loads a saved golden trace from `entry_dir` and checks it matches the requested run settings."""
    entry_dir = Path(entry_dir)
    meta_path = entry_dir / "meta.json"
    trace_path = entry_dir / "trace.tsv"
    if not meta_path.exists() or not trace_path.exists():
        sys.exit(f"missing golden trace in {entry_dir} (run with --save-golden first)")
    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    if meta.get("schema_version") != GOLDEN_SCHEMA_VERSION:
        sys.exit(f"{meta_path}: unsupported schema_version {meta.get('schema_version')!r}")
    if script_path is not None:
        if not (entry_dir / "actions.tsv").exists():
            sys.exit(f"{entry_dir}: missing actions.tsv for scripted golden trace")
        expected_sha = file_sha256(script_path)
        if meta.get("script_sha256") != expected_sha:
            sys.exit(f"{entry_dir}: script {Path(script_path).name} changed since golden trace was saved; rerun --save-golden")
    checks = [
        ("arena", True),
        ("zoo", args.zoo),
        ("ticks", args.ticks),
        ("dt", args.dt),
        ("save_every", args.save_every),
        ("poison", bool(args.poison)),
        ("real_clock", bool(args.real_clock)),
    ]
    for field, current in checks:
        if meta.get(field) != current:
            sys.exit(f"{entry_dir}: golden trace {field}={meta.get(field)!r} does not match current run {current!r}")
    return meta, parse_trace_file(trace_path)


def diff_traces(rows_a, rows_b):
    """Returns `(compared_ticks, bad_ticks)` comparing every tick in either trace."""
    all_ticks = sorted(rows_a.keys() | rows_b.keys())
    bad = [t for t in all_ticks if rows_a.get(t) != rows_b.get(t)]
    return all_ticks, bad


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


def noise_sites(a, b, tick=0):
    """Write sites whose bytes differ between two runs of the same side at `tick`."""
    one, two = records(a, tick), records(b, tick)
    # Frames past the immediate caller can be stack garbage.
    if [(c[0], len(d)) for c, d in one] != [(c[0], len(d)) for c, d in two]:
        sys.exit(f"two runs by one side do not write the same sequence at tick {tick}; no mask can be learnt")
    return sorted({c[0] for (c, d), (_, e) in zip(one, two) if d != e})


def parse_script_meta(path):
    """Parses header directives (zoo, ticks, dt, save_every) and body tick numbers from a script file."""
    header = {}
    ticks = []
    seen_body = False
    for line_no, raw in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split(None, 1)
        key = parts[0].lower()
        if key in ("zoo", "ticks", "dt", "save_every", "save-every", "auto_dialog", "auto-dialog"):
            if seen_body:
                sys.exit(f"{path}:{line_no}: header directive '{key}' must appear before any action lines")
            if len(parts) < 2 or not parts[1].strip():
                sys.exit(f"{path}:{line_no}: missing value for header directive '{key}'")
            canon = key.replace("-", "_")
            if canon in header:
                sys.exit(f"{path}:{line_no}: duplicate header directive '{canon}'")
            val = parts[1].strip()
            if canon == "zoo":
                header[canon] = val
            elif canon == "auto_dialog":
                low = val.lower()
                if low not in ("accept", "decline"):
                    sys.exit(f"{path}:{line_no}: invalid auto_dialog policy '{val}' (expected accept/decline)")
                header[canon] = low
            else:
                try:
                    num = int(val)
                except ValueError:
                    sys.exit(f"{path}:{line_no}: invalid integer for '{canon}': {val}")
                if canon in ("dt", "save_every") and num <= 0:
                    sys.exit(f"{path}:{line_no}: '{canon}' must be > 0, got {num}")
                if num < 0:
                    sys.exit(f"{path}:{line_no}: '{canon}' must be >= 0, got {num}")
                header[canon] = num
            continue
        seen_body = True
        try:
            ticks.append((line_no, int(parts[0])))
        except ValueError:
            sys.exit(f"{path}:{line_no}: invalid tick '{parts[0]}'")
    return header, ticks


def load_script_noise_allowlist():
    """Loads explicit script-only noise write sites from `noise_sites.txt`; each entry must carry a `# reason`."""
    if not SCRIPT_NOISE_ALLOWLIST.exists():
        return []
    sites = []
    for line_no, raw in enumerate(SCRIPT_NOISE_ALLOWLIST.read_text(encoding="utf-8").splitlines(), start=1):
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if "#" not in stripped:
            sys.exit(f"{SCRIPT_NOISE_ALLOWLIST}:{line_no}: noise site must include a '# <reason>' comment")
        addr_part, reason_part = stripped.split("#", 1)
        addr_part = addr_part.strip()
        if not reason_part.strip():
            sys.exit(f"{SCRIPT_NOISE_ALLOWLIST}:{line_no}: noise site reason comment cannot be empty")
        try:
            sites.append(int(addr_part, 16))
        except ValueError:
            sys.exit(f"{SCRIPT_NOISE_ALLOWLIST}:{line_no}: invalid hex address '{addr_part}'")
    return sorted(set(sites))


def compare_actions(a, b):
    """Checks expectations and compares `actions.tsv` between two runs. Returns True if they match."""
    rows_a = (a / "actions.tsv").read_text(encoding="utf-8").splitlines()
    rows_b = (b / "actions.tsv").read_text(encoding="utf-8").splitlines()
    ok = True
    for side_name, rows in (("A", rows_a), ("B", rows_b)):
        for line in rows[1:]:
            cols = line.split("\t")
            if len(cols) >= 4:
                expect, result = cols[2], cols[3]
                matched = (
                    result in ("ok", "refused", "unresolved")
                    if expect == "any"
                    else result == expect
                )
                if not matched:
                    print(f"actions.tsv ({side_name}) unmet expectation: {line}")
                    ok = False
    if rows_a == rows_b:
        print(f"actions.tsv: {max(0, len(rows_a) - 1)} actions compared, 0 differ")
        return ok
    print(f"actions.tsv DIFFERS: {len(rows_a) - 1} against {len(rows_b) - 1} actions")
    for idx in range(1, max(len(rows_a), len(rows_b))):
        la = rows_a[idx] if idx < len(rows_a) else "<missing>"
        lb = rows_b[idx] if idx < len(rows_b) else "<missing>"
        if la != lb:
            print(f"  action {idx}:")
            print(f"    A: {la}")
            print(f"    B: {lb}")
    return False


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
    the function, `load` if only the zoo load (and maybe the boot) did, `boot` if only the boot did, `-` if none did."""
    runs, names = {}, {}
    for path in sorted([*sim.glob("executed_*_port.tsv"), *sim.glob("executed_*_vanilla.tsv")]):
        run_name = path.stem.removeprefix("executed_")
        runs[run_name] = {}
        for line in path.read_text().splitlines()[1:]:
            address, name, load, tick, boot = (line.split("\t") + ["0"])[:5]
            names[address] = name
            runs[run_name][address] = tick if tick != "-" else "load" if load == "1" else "boot"
    # Older records keep the names Ghidra had then.
    if CALL_GRAPH.exists():
        for line in CALL_GRAPH.read_text(encoding="utf-8").splitlines()[1:]:
            columns = line.split("\t")
            if columns[0] in names:
                names[columns[0]] = columns[-1]
    lines = ["\t".join(["address", "name", *runs])]
    lines += ["\t".join([a, names[a], *(run.get(a, "-") for run in runs.values())]) for a in sorted(names)]
    (sim / "executed.tsv").write_text("\n".join(lines) + "\n")


def save_record(folder, side, zoo, label=None):
    """Keeps a recorded run's `executed.tsv` as `target/sim/executed_<label_or_zoo>_<side>.tsv` and merges the runs."""
    sim = ROOT / "target" / "sim"
    tag = label if label else (Path(zoo).stem.replace(" ", "_") if zoo else "default")
    record = sim / f"executed_{tag}_{side}.tsv"
    with _record_lock:
        shutil.copyfile(folder / "executed.tsv", record)
        shutil.copyfile(folder / "watched.txt", sim / f"watched_{side}.txt")
        rows = [line.split("\t") for line in record.read_text().splitlines()[1:]]
        ticks = sum(1 for row in rows if row[3] != "-")
        print(f"{record}: {len(rows)} functions entered, {ticks} during ticks, {len(rows) - ticks} only during boot or load")
        merge_records(sim)
    return len(rows), ticks


def natural_sort_key(path):
    """Sorts stage2 before stage10 while keeping alphabetical tie-breaks."""
    return [int(tok) if tok.isdigit() else tok.lower() for tok in re.split(r"(\d+)", path.name)]


def discover_suite_scripts():
    """Returns all scripted-action files in `sim_scripts/` (excluding `noise_sites.txt`), sorted naturally."""
    if not SCRIPTS_DIR.exists():
        return []
    return sorted(
        (p for p in SCRIPTS_DIR.glob("*.txt") if p.name != SCRIPT_NOISE_ALLOWLIST.name),
        key=natural_sort_key,
    )


def learn_mask_cached(side, zoo, base_args, allowlist_sites, cache, starts, rows):
    """Learns and caches a two-load tick-0 noise mask per `(zoo, side)`."""
    key = (zoo or "", side)
    with _mask_locks_guard:
        lock = _mask_locks.setdefault(key, threading.Lock())
    with lock:
        if key not in cache:
            cache[key] = learn_mask(side, zoo, base_args, allowlist_sites, starts, rows)
        return cache[key]


def learn_mask(side, zoo, base_args, allowlist_sites, starts, rows):
    safe_zoo = Path(zoo).stem.replace(" ", "_") if zoo else "default"
    learn = argparse.Namespace(**{**vars(base_args), "zoo": zoo, "ticks": 0, "dt": 55, "save_every": 1, "script": None})
    first, _ = run(side, f"suite_mask_{safe_zoo}_{side}_1", learn, dump=0)
    second, _ = run(side, f"suite_mask_{safe_zoo}_{side}_2", learn, dump=0)
    load_sites = noise_sites(first, second, tick=0)
    sites = sorted(set(load_sites) | set(allowlist_sites))
    mask_path = ROOT / "target" / "sim" / f"mask_{safe_zoo}_{side}.txt"
    mask_path.write_text("".join(f"{site:#x}\n" for site in sites))
    extra = f" (+{len(allowlist_sites)} allowlisted)" if allowlist_sites else ""
    print(f"{side} noise mask ({safe_zoo}): {len(load_sites)} load write sites{extra}: "
          f"{', '.join(name_of(s, starts, rows) for s in sites)}")
    return mask_path


def run_suite(args):
    """Runs every script in `sim_scripts/` with its header settings and prints one summary table."""
    scripts = discover_suite_scripts()
    if not scripts:
        sys.exit(f"no scripts found in {SCRIPTS_DIR}")
    starts, rows = functions()
    allowlist_sites = load_script_noise_allowlist()
    mask_cache = {}
    record = bool(args.record)
    save_golden = bool(args.save_golden)
    use_golden = bool(args.golden)
    golden_root = Path(args.golden_dir)
    commit_info = git_commit_info() if save_golden else None
    suite_t0 = time.monotonic()

    def run_script(idx, script_path):
        t0 = time.monotonic()
        header, script_ticks = parse_script_meta(script_path)
        s_args = argparse.Namespace(**vars(args))
        s_args.script = str(script_path)
        s_args.ticks = args.ticks if args.ticks is not None else header.get("ticks", 200)
        s_args.dt = args.dt if args.dt is not None else header.get("dt", 55)
        s_args.save_every = args.save_every if args.save_every is not None else header.get("save_every", 1)
        s_args.zoo = args.zoo if args.zoo is not None else header.get("zoo")
        zoo_stem = Path(s_args.zoo).stem if s_args.zoo else "default"

        pair_desc = f"golden vs {s_args.b}" if use_golden else f"{s_args.a} vs {s_args.b}"
        extra_desc = ""
        if record:
            extra_desc = f", record={args.record}"
        elif save_golden:
            extra_desc = ", save-golden"
        print(f"\n[{idx}/{len(scripts)}] {script_path.name} ({zoo_stem}, ticks={s_args.ticks}, dt={s_args.dt}, "
              f"save_every={s_args.save_every}, {pair_desc}{extra_desc})")

        if s_args.zoo and not (GAME / s_args.zoo).exists():
            print(f"SKIPPED: {s_args.zoo} is not on this machine")
            return {
                "script": script_path.name, "zoo": zoo_stem, "ticks": s_args.ticks, "dt": s_args.dt,
                "actions": "-", "compared": 0, "diffs": 0, "first_diff": "-",
                "funcs": "-", "status": "SKIPPED", "elapsed": time.monotonic() - t0, "ok": None, "meta": None,
            }

        bad_tick = next(((ln, tk) for ln, tk in script_ticks if tk > s_args.ticks), None)
        if bad_tick is not None:
            return {
                "script": script_path.name, "zoo": zoo_stem, "ticks": s_args.ticks, "dt": s_args.dt,
                "actions": f"0/{len(script_ticks)}", "compared": 0, "diffs": 0, "first_diff": "-",
                "funcs": "-", "status": f"ERR(tick {bad_tick[1]}>{s_args.ticks})", "elapsed": time.monotonic() - t0,
                "ok": False, "meta": None,
            }

        try:
            slug = script_path.stem
            meta = None
            if use_golden:
                entry_dir = golden_entry_dir(golden_root, s_args, script_path)
                meta, rows_a = load_golden_trace(entry_dir, s_args, script_path)
                folder_a = entry_dir
                mask_b = learn_mask_cached(s_args.b, s_args.zoo, s_args, allowlist_sites, mask_cache, starts, rows)
                folder_b, rows_b = run(s_args.b, f"suite_{slug}_b_{s_args.b}", s_args, mask=mask_b)
            else:
                mask_a = learn_mask_cached(s_args.a, s_args.zoo, s_args, allowlist_sites, mask_cache, starts, rows)
                mask_b = learn_mask_cached(s_args.b, s_args.zoo, s_args, allowlist_sites, mask_cache, starts, rows)
                folder_a, rows_a = run(s_args.a, f"suite_{slug}_a_{s_args.a}", s_args, mask=mask_a)
                folder_b, rows_b = run(s_args.b, f"suite_{slug}_b_{s_args.b}", s_args, mask=mask_b, record=record)
            funcs_str = "-"
            if record:
                total_f, tick_f = save_record(folder_b, s_args.b, s_args.zoo, label=slug)
                funcs_str = f"{total_f}/{tick_f}"
            actions_ok = compare_actions(folder_a, folder_b)
            actions_rows = (folder_a / "actions.tsv").read_text(encoding="utf-8").splitlines()
            n_actions = max(0, len(actions_rows) - 1)
            shared, bad = diff_traces(rows_a, rows_b)
            ok = actions_ok and not bad
            if save_golden and ok:
                entry_dir = golden_entry_dir(golden_root, s_args, script_path)
                meta = save_golden_trace(entry_dir, folder_a, mask_a, s_args, script_path, commit_info)
                print(f"saved golden trace: {entry_dir} (commit={meta['commit'][:12]}, "
                      f"arena={meta['arena']}, resource_manager={meta['resource_manager']})")
            if not bad and actions_ok:
                status = "SAVED" if save_golden else "PASS"
            elif bad and not actions_ok:
                status = f"FAIL(act,@{bad[0]})"
            elif bad:
                status = f"FAIL(@{bad[0]})"
            else:
                status = "FAIL(actions)"
            return {
                "script": script_path.name, "zoo": zoo_stem, "ticks": s_args.ticks, "dt": s_args.dt,
                "actions": f"{n_actions}" + ("" if actions_ok else "!"),
                "compared": len(shared), "diffs": len(bad),
                "first_diff": str(bad[0]) if bad else "-",
                "funcs": funcs_str, "status": status, "elapsed": time.monotonic() - t0, "ok": ok, "meta": meta,
            }
        except SystemExit as exc:
            print(f"ERROR: {exc}")
            return {
                "script": script_path.name, "zoo": zoo_stem, "ticks": s_args.ticks, "dt": s_args.dt,
                "actions": "-", "compared": 0, "diffs": 0, "first_diff": "-",
                "funcs": "-", "status": "ERROR", "elapsed": time.monotonic() - t0, "ok": False, "meta": None,
            }

    def cost(item):
        header, _ = parse_script_meta(item[1])
        zoo = GAME / (args.zoo or header.get("zoo") or "")
        return (zoo.stat().st_size if zoo.is_file() else 1) * header.get("ticks", 200)

    # Longest first, so the last job to start is a short one; the table keeps suite order.
    order = sorted(enumerate(scripts, start=1), key=cost, reverse=True) if _jobs > 1 else list(enumerate(scripts, start=1))
    done = dict(zip((idx for idx, _ in order), parallel([lambda item=item: run_script(*item) for item in order])))
    results = [done[idx] for idx in sorted(done)]

    total_elapsed = time.monotonic() - suite_t0
    passed = sum(1 for r in results if r["ok"])
    skipped = sum(1 for r in results if r["ok"] is None)
    failed = len(results) - passed - skipped

    print("\n" + "=" * 108)
    if record:
        mode_desc = f"record={args.record}"
    elif save_golden:
        mode_desc = f"save-golden -> {golden_root}"
    elif use_golden:
        mode_desc = f"golden({golden_root}) vs {args.b}"
    else:
        mode_desc = f"{args.a} vs {args.b}"
    print(f"SIM SCRIPT SUITE SUMMARY ({mode_desc})")
    print("=" * 108)
    hdr_cols = ["Script", "Zoo", "Ticks", "dt", "Acts", "Cmp", "Diff", "First", "Time", "Status"]
    if record:
        hdr_cols.insert(8, "Funcs(tot/tick)")
    table_rows = []
    for r in results:
        row = [
            r["script"], r["zoo"], str(r["ticks"]), str(r["dt"]), r["actions"],
            str(r["compared"]), str(r["diffs"]), r["first_diff"], f"{r['elapsed']:.1f}s", r["status"],
        ]
        if record:
            row.insert(8, r["funcs"])
        table_rows.append(row)
    widths = [max(len(hdr_cols[i]), *(len(row[i]) for row in table_rows)) for i in range(len(hdr_cols))]
    right_align = {2, 3, 4, 5, 6, 7, 8} if not record else {2, 3, 4, 5, 6, 7, 8, 9}
    def fmt_row(cols):
        return "  ".join(
            cols[i].rjust(widths[i]) if i in right_align else cols[i].ljust(widths[i])
            for i in range(len(cols))
        )
    print(fmt_row(hdr_cols))
    print("  ".join("-" * w for w in widths))
    for row in table_rows:
        print(fmt_row(row))
    print("-" * 108)
    print(f"Total: {len(results)} scripts, {passed} passed, {failed} failed, {skipped} skipped, {total_elapsed:.1f}s")
    if save_golden or use_golden:
        metas = [r["meta"] for r in results if r.get("meta")]
        if metas:
            commits = sorted({m["commit"] for m in metas})
            arenas = sorted({m["arena"] for m in metas})
            rms = sorted({m["resource_manager"] for m in metas})
            print(f"Golden dir: {golden_root} (commit={','.join(commits)}, arena={arenas}, resource_manager={rms})")
    if record:
        sim = ROOT / "target" / "sim"
        merged = sim / "executed.tsv"
        if merged.exists():
            lines = merged.read_text(encoding="utf-8").splitlines()
            suite_stems = {f"{p.stem}_{args.record}" for p in scripts}
            cols = lines[0].split("\t")
            col_idxs = [i for i, c in enumerate(cols) if c in suite_stems]
            union_any = 0
            union_tick = 0
            for line in lines[1:]:
                parts = line.split("\t")
                vals = [parts[i] for i in col_idxs if i < len(parts)]
                if any(v != "-" for v in vals):
                    union_any += 1
                if any(v not in ("-", "load", "boot") for v in vals):
                    union_tick += 1
            print(f"Suite --record {args.record} union: {union_any} functions entered ({union_tick} during ticks), "
                  f"merged into {merged}")
    return 0 if failed == 0 else 1


def run_saves(args):
    """Runs every save in `Saved Games` without player input, vanilla twice and then the port. Each save's row goes to
    `target/sim/saves_results.tsv` as it finishes, and saves already there are skipped unless `--rerun`. With `--record`
    the pair is one side twice, the second run recorded; rows go to `saves_record_results.tsv`, and saves an earlier
    sweep found unusable are left out."""
    sim = ROOT / "target" / "sim"
    sim.mkdir(parents=True, exist_ok=True)
    # No actions: the script only answers dialogs the ticks raise, and pins the cursor and keys.
    script = sim / "saves_script.txt"
    script.write_text("auto_dialog accept\n")
    results = sim / ("saves_record_results.tsv" if args.record else "saves_results.tsv")
    unusable = set()
    if args.record and (sweep := sim / "saves_results.tsv").exists():
        lines = [line.split("\t") for line in sweep.read_text(encoding="utf-8").splitlines()]
        unusable = {line[0] for line in lines if line[1].startswith("UNUSABLE")}
    first_side = args.record or "vanilla"
    done = {}
    if results.exists() and not args.rerun:
        done = {line.split("\t")[0]: line for line in results.read_text(encoding="utf-8").splitlines()}
    saves = sorted((GAME / "Saved Games").glob("*.zoo"), key=natural_sort_key)
    if args.only:
        saves = [s for s in saves if s.name in args.only]
    starts, rows = functions()
    allowlist_sites = load_script_noise_allowlist()
    cache = {}
    results_lock = threading.Lock()

    def run_save(index, save):
        t0 = time.monotonic()
        print(f"\n[{index}/{len(saves)}] {save.name}", flush=True)
        zoo = f"Saved Games/{save.name}"
        slug = re.sub(r"\W+", "_", save.stem)
        s_args = argparse.Namespace(**{**vars(args), "zoo": zoo, "script": str(script)})
        # A save the game cannot load can end in a modal error box, which only the timeout gets past.
        load_args = argparse.Namespace(**{**vars(s_args), "timeout": min(args.timeout, 180)})
        size = 0
        try:
            if save.stat().st_size == 0:
                sys.exit("the file is empty")
            mask_v = learn_mask_cached(first_side, zoo, load_args, allowlist_sites, cache, starts, rows)
            one, rows_one = run(first_side, f"saves_{slug}_a", s_args, mask=mask_v)
            two, rows_two = run(first_side, f"saves_{slug}_b", s_args, mask=mask_v, record=bool(args.record))
            if args.record:
                save_record(two, args.record, zoo, label=f"save_{slug}")
            size = rows_one[0][1]
            bad = [t for t in sorted(rows_one) if rows_one[t] != rows_two.get(t)]
            if bad or not compare_actions(one, two):
                status = f"{first_side.upper()}-DIFFERS@{bad[0] if bad else 'actions'}"
            elif args.record:
                status = "PASS"
            else:
                mask_p = learn_mask_cached("port", zoo, load_args, allowlist_sites, cache, starts, rows)
                port, rows_port = run("port", f"saves_{slug}_port", s_args, mask=mask_p)
                bad = [t for t in sorted(rows_one) if rows_one[t] != rows_port.get(t)]
                actions_ok = compare_actions(one, port)
                status = f"PORT-DIFFERS@{bad[0] if bad else 'actions'}" if bad or not actions_ok else "PASS"
            rng = len({r[0] for r in rows_one.values()})
            dialogs = len((one / "actions.tsv").read_text(encoding="utf-8").splitlines()) - 1
        except SystemExit as exc:
            status, rng, dialogs = f"UNUSABLE: {exc}", 0, 0
        row = "\t".join([save.name, status, str(size), str(rng), str(dialogs), f"{time.monotonic() - t0:.0f}s"])
        print(row, flush=True)
        with results_lock:
            done[save.name] = row
            results.write_text("".join(f"{line}\n" for line in done.values()), encoding="utf-8")
        return status != "PASS"

    todo = [(i, s) for i, s in enumerate(saves, start=1) if s.name not in done and s.name not in unusable]
    if _jobs > 1:
        todo.sort(key=lambda item: item[1].stat().st_size, reverse=True)
    failed = sum(parallel([lambda item=item: run_save(*item) for item in todo]))
    print(f"\n{results}: save, status, bytes, distinct RNG samples, dialogs, time")
    print("\n".join(done.values()))
    return 1 if failed else 0


def vtable_names():
    path = ROOT / "private" / "resources" / "windows_vtables.csv"
    lines = path.read_text(encoding="utf-8").splitlines()[1:] if path.exists() else []
    return {int(c[1], 16): c[0].split("::")[0] for c in (line.split(",") for line in lines)}


def align_states(one, two, window=64):
    """Where two RNG state sequences part. Either side may skip states: a port that draws several times in a row only
    stores the last."""
    i = j = 0
    while i < len(one) and j < len(two):
        if one[i] == two[j]:
            i, j = i + 1, j + 1
        elif two[j] in one[i:i + window]:
            i = one.index(two[j], i)
        elif one[i] in two[j:j + window]:
            j = two.index(one[i], j)
        else:
            break
    return i, j


def compare_draws(args):
    """RNG writes only: repeats until a pair draws differently, then shows where. Between two sides the draw sites
    never match, so the first tick with a different number of draws is listed in full."""
    for attempt in range(1, args.attempts + 1):
        # Every tick from draws_from onward is dumped, so the saved state can be compared up to the tick whose draws part.
        draws_from = int(os.environ.get("OPENZT_SIM_DRAWS_FROM", "0"))
        dumps = ",".join(map(str, range(draws_from, args.ticks + 1)))
        masks = [ROOT / "target" / "sim" / f"mask_{side}.txt" for side in (args.a, args.b)]
        masks = [mask if mask.exists() else None for mask in masks]
        a, rows_a = run(args.a, "a_draws", args, dump=dumps, mask=masks[0])
        b, rows_b = run(args.b, "b_draws", args, dump=dumps, mask=masks[1])
        saved = next((t for t in sorted(rows_a) if rows_a[t] [1:] != rows_b[t][1:]), None)
        one, two = ([line.split("\t") for line in (f / "draws.tsv").read_text().splitlines()] for f in (a, b))
        width = 3 if args.a == args.b else 2
        first = next((i for i, (x, y) in enumerate(zip(one, two)) if x[:width] != y[:width]), None)
        if first is None and len(one) != len(two):
            first = min(len(one), len(two))
        if args.a != args.b:
            i, j = align_states([d[1] for d in one], [d[1] for d in two])
            first = None if (i, j) == (len(one), len(two)) else i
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
        if args.a != args.b:
            i, j = align_states([d[1] for d in one], [d[1] for d in two])
            for label, draws, at in (("A", one, i), ("B", two, j)):
                print(f"{label}: states last agree before draw {at}")
                for index, draw in enumerate(draws[max(0, at - 4):at + args.draw_limit], start=max(0, at - 4)):
                    show(f"{label} {index}", draw)
            print(f"saved state first differs at tick {saved}")
            return 1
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
    parser.add_argument("--b", choices=["vanilla", "port"], default=None)
    parser.add_argument("--ticks", type=int, default=None, help="number of ticks to run (default: script header or 200)")
    parser.add_argument("--dt", type=int, default=None, help="milliseconds per tick (default: script header or 55)")
    parser.add_argument("--save-every", type=int, default=None, help="capture save every N ticks (default: script header or 1)")
    parser.add_argument("--zoo", default=None, help="zoo save path (default: script header or default test zoo)")
    parser.add_argument("--no-poison", dest="poison", action="store_false",
                        help="do not fill fresh operator_new blocks with a fixed byte (uninitialised fields then differ per run)")
    parser.add_argument("--draws", action="store_true", help="find the first RNG draw that differs between --a and --b")
    parser.add_argument("--attempts", type=int, default=6)
    parser.add_argument("--draw-limit", type=int, default=60, help="draws listed per side when the sides differ")
    parser.add_argument("--record", nargs="?", const="port", choices=["vanilla", "port"],
                        help="compare a recorded run of this side (default port) with an unrecorded one; ignores --a/--b")
    parser.add_argument("--save-golden", action="store_true",
                        help="run vanilla twice to verify determinism and save golden trace(s) outside git")
    parser.add_argument("--golden", action="store_true",
                        help="compare against saved golden trace(s) without launching vanilla (defaults --b to port)")
    parser.add_argument("--golden-dir", default=str(DEFAULT_GOLDEN_DIR),
                        help=f"directory for golden traces (default: {DEFAULT_GOLDEN_DIR} or OPENZT_GOLDEN_DIR)")
    parser.add_argument("--real-clock", action="store_true")
    parser.add_argument("--off", help="switch these port detours off on the port side (an OPENZT_DETOURS_OFF spec)")
    parser.add_argument("--script", help="run scripted player actions from this file (OPENZT_SIM_SCRIPT)")
    parser.add_argument("--suite", action="store_true",
                        help="run every script in openzt/resources/test/sim_scripts/ with its header settings")
    parser.add_argument("--saves", action="store_true",
                        help="run every save in Saved Games without player input (default 10000 ticks, every 100th)")
    parser.add_argument("--only", nargs="+", help="with --saves, run just these file names")
    parser.add_argument("--rerun", action="store_true", help="with --saves, forget earlier results")
    parser.add_argument("--dump", type=int, help="compare this tick instead of the first differing one")
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--jobs", type=int, default=DEFAULT_JOBS, help=f"games run at once (default {DEFAULT_JOBS})")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be at least 1")
    set_jobs(args.jobs)
    with preserved_ini():
        return dispatch(parser, args)


def dispatch(parser, args):
    if args.save_golden and args.golden:
        parser.error("--save-golden and --golden are mutually exclusive")
    if (args.save_golden or args.golden) and (args.record or args.draws or args.saves):
        parser.error("--save-golden/--golden cannot be combined with --record, --draws or --saves")
    if args.b is None:
        args.b = "port" if args.golden else "vanilla"
    if args.save_golden:
        args.a = args.b = "vanilla"
    if args.saves:
        if args.script or args.suite or args.draws:
            parser.error("--saves runs on its own")
        args.ticks = args.ticks if args.ticks is not None else 10000
        args.dt = args.dt if args.dt is not None else 55
        args.save_every = args.save_every if args.save_every is not None else 100
        if zoo_running():
            sys.exit("Zoo Tycoon is already running")
        if not args.no_build and build(args.release):
            sys.exit("build failed")
        install(args.release)
        return run_saves(args)
    if args.suite:
        if args.script:
            parser.error("--suite and --script are mutually exclusive")
        if args.draws:
            parser.error("--suite and --draws are mutually exclusive")
        if args.record:
            if not CALL_GRAPH.exists():
                parser.error(f"{CALL_GRAPH} is missing (ghidra/ExportCallGraph.java writes it)")
            args.a = args.b = args.record
        if zoo_running():
            sys.exit("Zoo Tycoon is already running")
        if not args.no_build and build(args.release):
            sys.exit("build failed")
        install(args.release)
        return run_suite(args)
    script_header = {}
    script_ticks = []
    if args.script:
        if not Path(args.script).exists():
            parser.error(f"script file not found: {args.script}")
        script_header, script_ticks = parse_script_meta(args.script)
    args.ticks = args.ticks if args.ticks is not None else script_header.get("ticks", 200)
    args.dt = args.dt if args.dt is not None else script_header.get("dt", 55)
    args.save_every = args.save_every if args.save_every is not None else script_header.get("save_every", 1)
    if args.zoo is None:
        args.zoo = script_header.get("zoo")
    if args.dt <= 0:
        parser.error(f"--dt must be > 0, got {args.dt}")
    if args.save_every <= 0:
        parser.error(f"--save-every must be > 0, got {args.save_every}")
    for line_no, tick in script_ticks:
        if tick > args.ticks:
            sys.exit(f"{args.script}:{line_no}: action at tick {tick} is past run tick count ({args.ticks})")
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

    starts, rows = functions()
    allowlist_sites = load_script_noise_allowlist() if args.script else []
    script_path = Path(args.script) if args.script else None
    entry_dir = golden_entry_dir(Path(args.golden_dir), args, script_path) if (args.golden or args.save_golden) else None

    if args.golden:
        meta, rows_a = load_golden_trace(entry_dir, args, script_path)
        print(f"loaded golden trace: {entry_dir} (commit={meta['commit']}, "
              f"arena={meta['arena']}, resource_manager={meta['resource_manager']})")
        # Learn noise mask ONLY for side B (port); never launch vanilla.
        learn = argparse.Namespace(**{**vars(args), "ticks": 0, "save_every": 1, "script": None})
        first, second = parallel([
            lambda: run(args.b, f"{args.b}_load_1", learn, dump=0)[0],
            lambda: run(args.b, f"{args.b}_load_2", learn, dump=0)[0],
        ])
        load_sites = noise_sites(first, second, tick=0)
        sites = sorted(set(load_sites) | set(allowlist_sites))
        mask_b = ROOT / "target" / "sim" / f"mask_{args.b}.txt"
        mask_b.write_text("".join(f"{site:#x}\n" for site in sites))
        extra = f" (+{len(allowlist_sites)} allowlisted)" if allowlist_sites else ""
        print(f"{args.b} noise mask: {len(load_sites)} load write sites{extra}: "
              f"{', '.join(name_of(s, starts, rows) for s in sites)}")
        b, rows_b = run(args.b, f"b_{args.b}", args, mask=mask_b)
        actions_ok = compare_actions(entry_dir, b) if args.script else True
        shared, bad = diff_traces(rows_a, rows_b)
        both = [t for t in shared if t in rows_a and t in rows_b]
        rng_bad = [t for t in both if rows_a[t][0] != rows_b[t][0]]
        size_bad = [t for t in both if rows_a[t][1] != rows_b[t][1]]
        last_size = rows_a[both[-1]][1] if both else 0
        print(f"{len(shared)} ticks compared: {len(bad)} differ; first RNG difference {rng_bad[:1] or 'none'}, "
              f"first length difference {size_bad[:1] or 'none'}; save {last_size} bytes")
        if not bad:
            return 0 if actions_ok else 1
        print(f"golden trace mismatch (commit={meta['commit']}, arena={meta['arena']}, "
              f"resource_manager={meta['resource_manager']}); rerun without --golden to dump both sides at tick {bad[0]}")
        return 1

    masks = {}
    # Learn noise masks strictly from two tick-0 loads (no script running). Any noise site that only
    # scripted runs show must be explicitly listed with its reason in `noise_sites.txt`.
    learn = argparse.Namespace(**{**vars(args), "ticks": 0, "save_every": 1, "script": None})
    sides = sorted({args.a, args.b})
    loads = parallel([lambda side=side, n=n: run(side, f"{side}_load_{n}", learn, dump=0)[0] for side in sides for n in (1, 2)])
    for index, side in enumerate(sides):
        first, second = loads[2 * index:2 * index + 2]
        load_sites = noise_sites(first, second, tick=0)
        sites = sorted(set(load_sites) | set(allowlist_sites))
        masks[side] = ROOT / "target" / "sim" / f"mask_{side}.txt"
        masks[side].write_text("".join(f"{site:#x}\n" for site in sites))
        extra = f" (+{len(allowlist_sites)} allowlisted)" if allowlist_sites else ""
        print(f"{side} noise mask: {len(load_sites)} load write sites{extra}: "
              f"{', '.join(name_of(s, starts, rows) for s in sites)}")

    record = bool(args.record)
    (a, rows_a), (b, rows_b) = parallel([
        lambda: run(args.a, f"a_{args.a}", args, mask=masks[args.a]),
        lambda: run(args.b, f"b_{args.b}", args, mask=masks[args.b], record=record),
    ])
    if record:
        label = Path(args.script).stem if args.script else None
        save_record(b, args.b, args.zoo, label=label)
    actions_ok = compare_actions(a, b) if args.script else True
    shared, bad = diff_traces(rows_a, rows_b)
    both = [t for t in shared if t in rows_a and t in rows_b]
    rng_bad = [t for t in both if rows_a[t][0] != rows_b[t][0]]
    size_bad = [t for t in both if rows_a[t][1] != rows_b[t][1]]
    print(f"{len(shared)} ticks compared: {len(bad)} differ; first RNG difference {rng_bad[:1] or 'none'}, "
          f"first length difference {size_bad[:1] or 'none'}; save {rows_a[both[-1]][1]} bytes")
    print(f"distinct states seen in run A: {len({r[2] for r in rows_a.values()})} streams, {len({r[0] for r in rows_a.values()})} RNG values")
    if not bad:
        if args.save_golden and actions_ok:
            meta = save_golden_trace(entry_dir, a, masks[args.a], args, script_path, git_commit_info())
            print(f"saved golden trace: {entry_dir} (commit={meta['commit']}, "
                  f"arena={meta['arena']}, resource_manager={meta['resource_manager']})")
        return 0 if actions_ok else 1
    tick = bad[0] if args.dump is None else args.dump
    (a, again_a), (b, again_b) = parallel([
        lambda: run(args.a, f"a_{args.a}_dump", args, dump=tick, mask=masks[args.a]),
        lambda: run(args.b, f"b_{args.b}_dump", args, dump=tick, mask=masks[args.b], record=record),
    ])
    print(f"rerun reproduces side A at tick {tick}: {again_a[tick] == rows_a[tick]}, side B: {again_b[tick] == rows_b[tick]}; "
          f"RNG in the reruns {again_a[tick][0]} / {again_b[tick][0]}")
    compare_dumps(a, b, tick)
    return 1


if __name__ == "__main__":
    sys.exit(main())
