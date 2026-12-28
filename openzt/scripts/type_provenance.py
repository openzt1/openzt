#!/usr/bin/env python3
"""Checks which mod or ztd each entity type is recorded against (dynamic string IDs, stage 5).

Installs three generated archives and launches the test DLL, running only `TYPE_PROVENANCE_LIVE`:

- an OpenZT mod that adds a scenery type by a manifest of its own and another by patching the game's, and redeclares the
  stock lion and acacia in manifests the type loader reads before the game's;
- a plain ztd that adds a scenery type the same way;
- an OpenZT mod in `dlupdate` that fails to load but has a user-content scenery file, which the game still lists and
  makes a type from.

The archives are removed and `openzt.toml` restored afterwards.

    py openzt/scripts/type_provenance.py [--no-build]
"""
import argparse
import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, ROOT, build, install, zoo_running  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402
from string_id_determinism import with_order  # noqa: E402

OUT = ROOT / "target" / "type_provenance"
TEST = "TYPE_PROVENANCE_LIVE"
MOD, BROKEN, PLAIN = "openzt_prov", "openzt_prov_broken", "zz_openzt_prov_plain.ztd"


def meta(mod_id, version):
    return f'name = "{mod_id}"\ndescription = "Provenance test"\nauthors = ["openzt"]\nmod_id = "{mod_id}"\nversion = "{version}"\n'


def foliage(*names):
    entries = "".join(f"{name} = scenery/foliage/acacia.ai\n" for name in names)
    return f"[objects]\nfoliage = scenery/foliage/foliage.ai\n[foliage]\n{entries}"


PATCH = """[patch_meta]
on_error = "abort"
[patches.bush]
operation = "set_keys"
target = "scenery.cfg"
section = "foliage"
[patches.bush.keys]
oztprovbush = "scenery/foliage/acacia.ai"
"""
# {path under the game folder: {file in the archive: text}}
ARCHIVES = {
    f"mods/{MOD}.ztd": {
        "meta.toml": meta(MOD, "1.2.3"),
        "defs/patch.toml": PATCH,
        "scener_openzt_prov.cfg": foliage("oztprovfern", "acacia"),
        "animal_openzt_prov.cfg": "[animals]\nlion = animals/lion.ai\n[lion/subtypes]\nm\nf\ny\n",
    },
    f"mods/{PLAIN}": {"scener_zz_prov.cfg": foliage("oztprovtree", "acacia")},
    f"dlupdate/{BROKEN}.ztd": {
        "meta.toml": meta(BROKEN, "2.0.0"),
        "defs/broken.toml": "not toml [",
        "scenery/other/oztprovuc.ucs": "[Global]\nType = oztprovuc\n",
    },
}
EXPECTED = {
    "objects/foliage/oztprovfern": f"{MOD} 1.2.3",
    "objects/foliage/oztprovbush": f"{MOD} 1.2.3",
    "objects/foliage/oztprovtree": PLAIN,
    "objects/other/oztprovuc": f"{BROKEN} 2.0.0",
    "objects/foliage/acacia": "config.ztd",
    "animals/lion/m": "config.ztd",
}


def launch(timeout):
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENZT_")}
    env.update(OPENZT_TEST_ONLY=TEST, OPENZT_TEST_LOG=str(OUT / "test.log"), OPENZT_TEST_TIMINGS=str(OUT / "timings.tsv"),
               OPENZT_TEST_SHARDED="1", OPENZT_TEST_NO_DRAW="1", OPENZT_TYPE_SOURCES="1")
    process = subprocess.Popen([str(GAME / "zoo.exe")], cwd=GAME, env=env)
    try:
        process.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        process.kill()
        sys.exit("hung")
    log = OUT / "test.log"
    return log.read_text(encoding="utf-8", errors="replace").splitlines() if log.exists() else []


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

    config_path = GAME / "openzt.toml"
    config = config_path.read_bytes()
    try:
        for path, files in ARCHIVES.items():
            with zipfile.ZipFile(GAME / path, "w", zipfile.ZIP_DEFLATED) as archive:
                for name, text in files.items():
                    archive.writestr(name, text)
        with preserved_ini():
            order = [MOD, PLAIN, BROKEN]
            config_path.write_text(with_order(config.decode("utf-8").replace("\r\n", "\n"), order), encoding="utf-8")
            lines = launch(args.timeout)
    finally:
        config_path.write_bytes(config)
        for path in ARCHIVES:
            (GAME / path).unlink(missing_ok=True)

    sources = {row[1]: row[2] for row in (line.split("\t") for line in lines) if row[0] == "TYPE_SOURCE"}
    failures = [f"{key} is from {sources.get(key)}, expected {source}" for key, source in EXPECTED.items() if sources.get(key) != source]
    if f"Test Passed {TEST}" not in lines:
        failures.append(f"{TEST} did not pass; see {OUT / 'test.log'}")
    for failure in failures:
        print(failure)
    print(f"{len(sources)} types: {'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
