#!/usr/bin/env python3
"""Checks that allocated string IDs are the same across launches and load orders (dynamic string IDs, stage 4).

Installs two generated OpenZT mods that declare strings and a habitat, reference each other's strings from patches, and
use key names that hash to the same IDs. Launches the test DLL three times (order a, b; the same again; order b, a),
running only `STRING_IDS_ALLOCATED_LIVE`, and compares the allocation tables and the patched values it logs. The mods
are removed and `openzt.toml` restored afterwards.

    py openzt/scripts/string_id_determinism.py [--no-build]
"""
import argparse
import itertools
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, ROOT, build, install, zoo_running  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402

OUT = ROOT / "target" / "string_ids"
ICONS = ROOT / "openzt" / "resources" / "test" / "combined" / "resources" / "swamp"
TEST = "STRING_IDS_ALLOCATED_LIVE"
MODS = ("openzt_sid_a", "openzt_sid_b")
TARGET = "animals/lion.ai"
COLLISIONS = 5


def home(key):
    """The ID a key's hash picks, as `string_ids.rs` computes it."""
    value = 0xCBF29CE484222325
    for byte in key.encode():
        value = ((value ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return 1 + value % 29999


def colliding_names():
    """`COLLISIONS` pairs of string names, one per mod, whose keys pick the same ID."""
    homes = {home(f"{MODS[0]}:clash{index}"): f"clash{index}" for index in range(2000)}
    pairs = []
    for index in itertools.count():
        name = f"other{index}"
        if (first := homes.pop(home(f"{MODS[1]}:{name}"), None)) is not None:
            pairs.append((first, name))
            if len(pairs) == COLLISIONS:
                return pairs


def probes(pairs):
    """{mod: {probe key: (variable, allocation key)}}: what each mod's patch writes into the probe target."""
    a, b = MODS
    probe_a = {
        "greeting": ("{strings.greeting}", f"{a}:greeting"),
        "tree": ("{strings.tree}", f"{a}:tree"),
        "tip": ("{strings.tree.tip}", f"{a}:tree.tip"),
        "habitat": ("{habitats.probe}", f"{a}:habitat/probe"),
        # `b` loads after `a` in the first order, so this resolves only because of the pre-pass.
        "other_mod": ("{%s.strings.thing}" % b, f"{b}:thing"),
    }
    probe_b = {"thing": ("{strings.thing}", f"{b}:thing"), "other_mod": ("{%s.strings.tree}" % a, f"{a}:tree")}
    for first, second in pairs:
        probe_a[first] = ("{strings.%s}" % first, f"{a}:{first}")
        probe_b[second] = ("{strings.%s}" % second, f"{b}:{second}")
    return {a: probe_a, b: probe_b}


def defs(mod, pairs, probe):
    strings = ["[strings]"]
    strings += [f'{pair[MODS.index(mod)]} = "Clash"' for pair in pairs]
    habitat = ""
    if mod == MODS[0]:
        strings.append('greeting = "Hello"')
        strings += ["[strings.tree]", 'value = "Tree"', 'the = "the Tree"', 'long = "A tree."', 'tip = "A tip"']
        habitat = ('[habitats.probe]\nname = "Probe"\nicon_path = "resources/swamp/N"\n'
                   'icon_palette_path = "resources/swamp/swamp.pal"\n')
    else:
        strings.append('thing = "Thing"')
    patch = [f"[patches.probe]", 'operation = "add_section"', f'target = "{TARGET}"',
             f'section = "openzt_string_id_probe_{mod[-1]}"', "[patches.probe.keys]"]
    patch += [f'{key} = "{variable}"' for key, (variable, _) in probe.items()]
    return "\n".join(strings) + "\n" + habitat + "\n".join(patch) + "\n"


def write_mod(path, mod, text):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("meta.toml", f'name = "{mod}"\ndescription = "String ID test"\nauthors = ["openzt"]\n'
                                      f'mod_id = "{mod}"\nversion = "1.0.0"\n')
        archive.writestr("defs/strings.toml", text)
        if mod == MODS[0]:
            for name in ("N", "swamp.pal"):
                archive.write(ICONS / name, f"resources/swamp/{name}")


def with_order(config, order):
    """`openzt.toml` with the test mods at the end of the load order, in `order`."""
    lines = config.split("\n")
    start = next(i for i, line in enumerate(lines) if line.strip() == "order = [")
    end = next(i for i in range(start, len(lines)) if lines[i].strip() == "]")
    kept = [line for line in lines[start + 1:end] if line.strip().strip(',"') not in MODS]
    return "\n".join(lines[:start + 1] + kept + [f'    "{mod}",' for mod in order] + lines[end:])


def launch(label, timeout):
    folder = OUT / label
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_TEST_ONLY=TEST, OPENZT_TEST_LOG=str(folder / "test.log"),
               OPENZT_TEST_TIMINGS=str(folder / "timings.tsv"), OPENZT_TEST_SHARDED="1", OPENZT_TEST_NO_DRAW="1")
    process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
    try:
        process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        sys.exit(f"{label}: hung")
    log = folder / "test.log"
    lines = log.read_text(encoding="utf-8", errors="replace").splitlines() if log.exists() else []
    if f"Test Passed {TEST}" not in lines:
        sys.exit(f"{label}: {TEST} did not pass; see {log}")
    rows = [line.split("\t") for line in lines]
    table = {row[1]: int(row[2]) for row in rows if row[0] == "STRING_ID_ALLOCATION" and not row[1].startswith("openzt:test/")}
    patched = [(row[1], row[2], row[3]) for row in rows if row[0] == "STRING_ID_PROBE"]
    return table, patched


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--timeout", type=int, default=600)
    args = parser.parse_args()
    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(False):
        sys.exit("build failed")
    install(False)

    pairs = colliding_names()
    probe = probes(pairs)
    config_path = GAME / "openzt.toml"
    config = config_path.read_bytes()
    archives = [GAME / "mods" / f"{mod}.ztd" for mod in MODS]
    runs = {}
    try:
        for archive, mod in zip(archives, MODS):
            write_mod(archive, mod, defs(mod, pairs, probe[mod]))
        with preserved_ini():
            for label, order in (("first", MODS), ("again", MODS), ("reversed", MODS[::-1])):
                config_path.write_text(with_order(config.decode("utf-8").replace("\r\n", "\n"), order), encoding="utf-8")
                runs[label] = launch(label, args.timeout)
    finally:
        config_path.write_bytes(config)
        for archive in archives:
            archive.unlink(missing_ok=True)

    failures = []
    table, patched = runs["first"]
    values = {(section, key): value for section, key, value in patched}
    for mod, keys in probe.items():
        for key, (variable, allocation) in keys.items():
            got = values.get((f"openzt_string_id_probe_{mod[-1]}", key))
            if allocation not in table or got != str(table[allocation]):
                failures.append(f"{mod} {variable} was patched as {got}, allocated {table.get(allocation)}")
    for first, second in pairs:
        if table.get(f"{MODS[0]}:{first}") == table.get(f"{MODS[1]}:{second}"):
            failures.append(f"colliding keys {first} and {second} share an ID")
    moved = sum(table[f"{mod}:{pair[i]}"] != home(f"{mod}:{pair[i]}") for pair in pairs for i, mod in enumerate(MODS))
    if moved < COLLISIONS:
        failures.append(f"only {moved} colliding keys probed past their hash")
    for label in ("again", "reversed"):
        other_table, other_patched = runs[label]
        if other_table != table:
            differing = sorted(k for k in table.keys() | other_table.keys() if table.get(k) != other_table.get(k))
            failures.append(f"{label}: allocations differ for {differing[:10]}")
        if sorted(other_patched) != sorted(patched):
            failures.append(f"{label}: patched values differ")
    sections = {label: list(dict.fromkeys(row[0] for row in run[1])) for label, run in runs.items()}
    if sections["first"] != sections["reversed"][::-1]:
        failures.append(f"the load order did not change: {sections}")

    for failure in failures:
        print(failure)
    print(f"{len(table)} keys, {len(patched)} patched values, {moved} keys moved by collisions: "
          f"{'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
