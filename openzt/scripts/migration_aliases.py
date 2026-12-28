#!/usr/bin/env python3
"""Checks that a mod can drop its hand-picked string IDs without breaking saves (dynamic string IDs, stage 11).

Installs a generated OpenZT mod that adds an animal (`oztlion`, with the lion's graphics) under hand-picked `cNameID` and
`cHelpID` numbers that no language DLL has, makes it every guest's favourite species and saves. The trailer is then cut off
the save, as a zoo from before trailers has none. The mod is replaced by one that names both IDs `@name`, and that save is
loaded three ways through the determinism runner (`reimplementation_tests/sim_trace.rs`):

1. without `previous_id`: the guests lose their favourite, so the check below can fail;
2. with `previous_id`: the favourite and both IDs are the new ones, served from the mod's strings, and the zoo is saved;
3. that save again: the same, now named by the trailer.

The animal's config is copied from the installed game, so nothing of it is committed. The mod is removed and `openzt.toml`
restored afterwards. Output goes to `target/tolerance/migration/`.

    py openzt/scripts/migration_aliases.py [--no-build] [--zoo "Saved Games/x.zoo"]
"""
import argparse
import re
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, build, install, zoo_running  # noqa: E402
from save_trailer_file import trailer  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402
from string_id_determinism import with_order  # noqa: E402
from symbolic_name_ids import ANIMAL_CFG, ANIMAL_SOURCE, vanilla_config  # noqa: E402
from vanilla_tolerance import OUT, Failed, actions, run  # noqa: E402

MOD = "openzt_names"
OLD_NAME, OLD_HELP = 27611, 27612


def write_mod(path, version, name, help_name, previous):
    """The mod with `name` and `help_name` as the animal's IDs, declaring the strings if `name` is a reference."""
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as mod:
        mod.writestr("meta.toml", f'name = "{MOD}"\ndescription = "Migration test"\nauthors = ["openzt"]\n'
                                  f'mod_id = "{MOD}"\nversion = "{version}"\n')
        mod.writestr("animal_openzt_names.cfg", ANIMAL_CFG)
        text, count = re.subn(rb"(?mi)^(Type\s*=\s*)lion", rb"\g<1>oztlion", vanilla_config(ANIMAL_SOURCE))
        if count != 1:
            sys.exit(f"{ANIMAL_SOURCE} has {count} Type lines")
        for key, value in ((b"cNameID", name), (b"cHelpID", help_name)):
            text, count = re.subn(rb"(?mi)^(\s*" + key + rb"\s*=\s*)\d+", rb"\g<1>" + value.encode(), text)
            if not count:
                sys.exit(f"{ANIMAL_SOURCE} has no {key.decode()}")
        mod.writestr("animals/oztlion.ai", text)
        if name.startswith("@"):
            strings = ""
            for string, value, old in (("beast", "Oztlion", OLD_NAME), ("beasthelp", "A lion.", OLD_HELP)):
                strings += f'[strings.{string}]\nvalue = "{value}"\n' + (f"previous_id = {old}\n" if previous else "")
            mod.writestr("defs/strings.toml", strings)


def report(folder):
    """The run's `names` report of the animal, with its failed actions."""
    failed = []
    for line in (folder / "actions.tsv").read_text().splitlines()[1:]:
        columns = line.split("\t")
        if columns[2] != "any" and columns[2] != columns[3]:
            failed.append(f"{folder.name}: '{columns[1]}' was {columns[3]} ({columns[8]})")
    (_, values), = actions(folder, "names")
    return values, failed


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--zoo", default="Saved Games/reimplementation-test-zoo.zoo", help="a zoo with guests and animals")
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--no-build", action="store_true")
    args = parser.parse_args()
    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(False):
        sys.exit("build failed")
    install(False)

    config_path = GAME / "openzt.toml"
    config = config_path.read_bytes()
    archive = GAME / "mods" / f"{MOD}.ztd"
    place = "\n".join(["auto_dialog accept", "0 cash 500000", "0 place oztlion near 32,20 radius 40 expect ok",
                       "0 tolerance favourite oztlion", "0 tolerance names oztlion", "0 tolerance save old.zoo expect ok"]) + "\n"
    load = "auto_dialog accept\n0 tolerance names oztlion\n"
    failures, reports = [], {}
    try:
        with preserved_ini():
            config_path.write_text(with_order(config.decode("utf-8").replace("\r\n", "\n"), [MOD]), encoding="utf-8")
            write_mod(archive, "1.0.0", str(OLD_NAME), str(OLD_HELP), False)
            old = run("migration/old", args.zoo, place, 0, False, 1, args.timeout)
            data = (old / "old.zoo").read_bytes()
            if data[-8:] == b"OZTTRAIL":
                data = data[:-12 - int.from_bytes(data[-12:-8], "little")]
            plain = old / "plain.zoo"
            plain.write_bytes(data)

            write_mod(archive, "2.0.0", "@beast", "@beasthelp", False)
            lost = run("migration/lost", plain, load, 0, False, 1, args.timeout)
            write_mod(archive, "2.0.0", "@beast", "@beasthelp", True)
            migrated = run("migration/migrated", plain, load + "0 tolerance save new.zoo expect ok\n", 0, False, 1, args.timeout)
            again = run("migration/again", migrated / "new.zoo", load, 0, False, 1, args.timeout)
            for label, folder in (("old", old), ("lost", lost), ("migrated", migrated), ("again", again)):
                reports[label], failed = report(folder)
                failures += failed
                print(f"{label:9}" + " ".join(f"{key}={value}" for key, value in reports[label].items()))
            saved = trailer(migrated / "new.zoo")
    except Failed as error:
        print(error)
        return 1
    finally:
        config_path.write_bytes(config)
        archive.unlink(missing_ok=True)

    placed, new = reports["old"], reports["migrated"]
    favourites = int(placed["favourites"])
    if (int(placed["name_id"]), int(placed["help_id"])) != (OLD_NAME, OLD_HELP) or not favourites:
        failures.append(f"the first mod's animal: {placed}")
    if int(reports["lost"]["favourites"]) >= favourites:
        failures.append("the favourite survives without previous_id, so migration isn't checked")
    if new["name_id"] in (str(OLD_NAME), "0") or new["help_id"] == str(OLD_HELP):
        failures.append(f"the animal still has an old ID: {new}")
    for label in ("migrated", "again"):
        values = reports[label]
        if (int(values["favourites"]), values["name"], values["help"]) != (favourites, "Oztlion", "A lion."):
            failures.append(f"{label}: {values['favourites']} of {favourites} favourites, '{values['name']}', '{values['help']}'")
    if saved is None or saved[0].get(int(new["name_id"])) != f"{MOD}:beast":
        failures.append(f"the migrated save's trailer doesn't name {new['name_id']}: {saved and saved[0]}")

    for failure in failures:
        print(failure)
    print(f"{OUT / 'migration'}: {'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
