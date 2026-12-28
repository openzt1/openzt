#!/usr/bin/env python3
"""Checks loading a save named on the command line (`initInstance`), with a custom expansion and mod content.

Installs a generated OpenZT mod that adds a scenery type, and a custom expansion holding it, then:

1. loads the zoo, places the type, selects the expansion and saves, through the determinism runner;
2. starts the game with that save on its command line: the zoo and the expansion must be restored and no dialog shown;
3. removes the mod and starts it the same way: the load must be refused with a dialog naming the mod.

Games 2 and 3 report what the game holds at its first `updateSim` (`reimplementation_tests/command_line_report.rs`).
The mod is removed and `openzt.toml` restored afterwards. Output goes to `target/tolerance/command_line/`.

    py openzt/scripts/command_line_load.py [--no-build] [--zoo "Saved Games/x.zoo"]
"""
import argparse
import os
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, build, install, zoo_running  # noqa: E402
from save_trailer_file import trailer  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402
from string_id_determinism import with_order  # noqa: E402
from vanilla_tolerance import OUT, Failed, run  # noqa: E402

MOD = "openzt_cmdline"
ENTITY = "oztcmdfern"
TYPE_KEY = f"objects/foliage/{ENTITY}"
EXPANSION = "openzt_cmdline_expansion"
SCRIPT = f"""\
auto_dialog accept
0 cash 500000
0 place {ENTITY} near 20,20 radius 40 expect ok
0 tolerance expansion {EXPANSION} expect ok
0 tolerance save cmdline.zoo expect ok
"""


def write_mod(path):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as mod:
        mod.writestr("meta.toml", f'name = "{MOD}"\ndescription = "Command line load test"\nauthors = ["openzt"]\n'
                                  f'mod_id = "{MOD}"\nversion = "1.0.0"\n')
        mod.writestr(f"scener_{MOD}.cfg", "[objects]\nfoliage = scenery/foliage/foliage.ai\n"
                                          f"[foliage]\n{ENTITY} = scenery/foliage/acacia.ai\n")


def with_expansion(config):
    lines = config.split("\n")
    header = next(i for i, line in enumerate(lines) if line.strip() == "[expansions]")
    return "\n".join(lines[:header + 1] + [f'{EXPANSION} = ["{ENTITY}"]'] + lines[header + 1:])


def start_with_save(label, save, timeout):
    """{line kind: [the rest of each line]} of the report of a game started with `save` on its command line."""
    report = OUT / "command_line" / f"{label}.tsv"
    report.unlink(missing_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_COMMAND_LINE_REPORT=str(report), OPENZT_TEST_EXPANSIONS="1", OPENZT_TEST_SHARDED="1",
               OPENZT_TEST_NO_DRAW="1", OPENZT_TEST_LOG=str(OUT / "command_line" / f"{label}.log"))
    # `initInstance` takes an unquoted path only if a space follows it.
    process = subprocess.Popen(f'"{GAME / "zoo.exe"}" "{save}"', cwd=GAME, env=env)
    try:
        code = process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        raise Failed(f"{label}: hung (no report after {timeout}s)")
    if code != 0 or not report.exists():
        raise Failed(f"{label}: exit {code & 0xffffffff:#x} without a report")
    lines = {}
    for line in report.read_text(encoding="utf-8", errors="replace").splitlines():
        kind, *rest = line.split("\t")
        lines.setdefault(kind, []).append(rest)
    print(f"{label}: started {lines['started'][0][0]}, expansion {lines['expansion'][0][0]}, "
          f"{len(lines.get('type', []))} types, dialogs {lines.get('dialog', [])}")
    return lines


def check_restored(lines):
    failures = []
    if lines.get("dialog"):
        failures.append(f"the load showed {lines['dialog']}")
    if lines["started"] != [["1"]]:
        failures.append("the game was not started")
    if lines["expansion"] != [[f"openzt:expansion/{EXPANSION}"]]:
        failures.append(f"the selected expansion is {lines['expansion']}")
    placed = [count for key, count in lines.get("type", []) if key == TYPE_KEY]
    if placed != ["1"]:
        failures.append(f"{TYPE_KEY} entities loaded: {placed}")
    return failures


def check_refused(lines):
    failures = []
    texts = [text for _, text in lines.get("dialog", [])]
    if len(texts) != 1 or f"{MOD} 1.0.0" not in texts[0]:
        failures.append(f"without the mod the dialogs were {texts}, expected one naming {MOD} 1.0.0")
    if lines["started"] != [["0"]] or lines.get("type"):
        failures.append(f"without the mod something loaded: started {lines['started']}, types {lines.get('type', [])[:3]}")
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--zoo", default="Saved Games/reimplementation-test-zoo.zoo")
    parser.add_argument("--timeout", type=int, default=600)
    parser.add_argument("--no-build", action="store_true")
    args = parser.parse_args()
    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(False):
        sys.exit("build failed")
    install(False)

    config_path = GAME / "openzt.toml"
    config = config_path.read_bytes()
    text = with_expansion(config.decode("utf-8").replace("\r\n", "\n"))
    archive = GAME / "mods" / f"{MOD}.ztd"
    failures = []
    try:
        write_mod(archive)
        with preserved_ini():
            config_path.write_text(with_order(text, [MOD]), encoding="utf-8")
            folder = run("command_line/saved", args.zoo, SCRIPT, 0, False, 1, args.timeout,
                         extra_env={"OPENZT_TEST_EXPANSIONS": "1"})
            save = folder / "cmdline.zoo"
            saved = trailer(save)
            if saved is None or saved[1].get(TYPE_KEY) != f"{MOD} 1.0.0":
                failures.append(f"the save's trailer does not list the mod's type: {saved}")
            failures += check_restored(start_with_save("present", save, args.timeout))

            archive.unlink()
            config_path.write_text(text, encoding="utf-8")
            failures += check_refused(start_with_save("removed", save, args.timeout))
    except Failed as error:
        failures.append(str(error))
    finally:
        config_path.write_bytes(config)
        archive.unlink(missing_ok=True)

    for failure in failures:
        print(failure)
    print(f"{OUT / 'command_line'}: {'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
