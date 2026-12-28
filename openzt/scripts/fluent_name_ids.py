#!/usr/bin/env python3
"""Checks that `cNameID` and `cHelpID` can name Fluent messages, and that a save made in one language loads in another
(fluent localisation, stage 5).

Installs two generated OpenZT mods with `de-DE` and `en-US` locales. The first redefines two rocks and the carnivore chow,
patches a third rock and adds an animal (`oztlion`, with the lion's graphics), all naming messages `@name`; one rock names
a message of the second mod. Its German chow name lacks the `%s` the game formats a food name with. Three games run
through the determinism runner (`reimplementation_tests/sim_trace.rs`):

1. German: load the zoo, place the types, make the new animal every guest's favourite, save;
2. English: load that save and save it again;
3. German: load the second save.

Every game must give each key the same ID, show each type's strings in its language and keep the entities and favourites,
and the two saves' trailers must name the same keys.

The configs are copied from the installed game, so nothing of it is committed. The mods are removed and `openzt.toml`
restored afterwards. Output goes to `target/tolerance/fluent/`.

    py openzt/scripts/fluent_name_ids.py [--no-build] [--zoo "Saved Games/x.zoo"]
"""
import argparse
import re
import shutil
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, build, install, zoo_running  # noqa: E402
from save_trailer_file import trailer  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402
from string_id_determinism import with_order  # noqa: E402
from symbolic_name_ids import ANIMAL_CFG, ANIMAL_SOURCE, vanilla_config  # noqa: E402
from vanilla_tolerance import OUT, Failed, run  # noqa: E402

MOD, OTHER = "openzt_fluent", "openzt_fluent_b"
# {type: (config, name reference, help reference)}
TYPES = {
    "lrock1": ("scenery/other/lrock1.ai", "@rock", "@rockhelp"),
    "srock1": ("scenery/other/srock1.ai", f"@{OTHER}:pebble", "@pebblehelp"),
    "oztlion": ("animals/oztlion.ai", "@beast", "@beasthelp"),
    "carnchow": ("scenery/other/carnchow.ai", "@chow", "@chow"),
    "lrocka1": ("scenery/other/lrocka1.ai", "@boulder", "@boulderhelp"),
}
# Given its references by a patch, not by a file of the mod's.
PATCHED = "lrocka1"
PATCH = f"""[patch_meta]
on_error = "abort"
[patches.boulder]
operation = "set_keys"
target = "{TYPES[PATCHED][0]}"
section = "Characteristics/Integers"
[patches.boulder.keys]
cNameID = "{TYPES[PATCHED][1]}"
cHelpID = "{TYPES[PATCHED][2]}"
"""
KEYS = [f"{MOD}:{name}" for name in ("rock", "rockhelp", "pebblehelp", "beast", "beasthelp", "chow", "boulder", "boulderhelp")]
KEYS.append(f"{OTHER}:pebble")
# {type: the key of its name, the key of its help}
TYPE_KEYS = {entity: tuple(reference[1:] if ":" in reference else f"{MOD}:{reference[1:]}" for reference in references)
             for entity, (_, *references) in TYPES.items()}

ENGLISH = """\
rock = Oztrock
    .the = the Oztrock
rockhelp = A rock.
    .long = A rock with much to say.
pebblehelp = A pebble.
beast = Oztlion
beasthelp = A lion.
boulder = Oztboulder
boulderhelp = A boulder.
chow = Oztchow %s
    .long = Food for the Oztlion.
"""
GERMAN = """\
rock = Oztfels
    .the = den Oztfels
rockhelp = Ein Fels.
    .long = Ein Fels mit viel zu sagen.
pebblehelp = Ein Kiesel.
beast = Oztlöwe
beasthelp = Ein Löwe.
boulder = Oztbrocken
boulderhelp = Ein Brocken.
chow = Oztfutter
    .long = Futter für den Oztlöwen.
"""
# {locale: {type: (name, article, help, long help)}}. The German chow name has no `%s`, so the English one stands in.
SERVED = {
    "en-US": {
        "lrock1": ("Oztrock", "the Oztrock", "A rock.", "A rock with much to say."),
        "srock1": ("Oztpebble", "Oztpebble", "A pebble.", "A pebble."),
        "oztlion": ("Oztlion", "Oztlion", "A lion.", "A lion."),
        "carnchow": ("Oztchow %s", "Oztchow %s", "Oztchow %s", "Food for the Oztlion."),
        "lrocka1": ("Oztboulder", "Oztboulder", "A boulder.", "A boulder."),
    },
    "de-DE": {
        "lrock1": ("Oztfels", "den Oztfels", "Ein Fels.", "Ein Fels mit viel zu sagen."),
        "srock1": ("Oztkiesel", "Oztkiesel", "Ein Kiesel.", "Ein Kiesel."),
        "oztlion": ("Oztlöwe", "Oztlöwe", "Ein Löwe.", "Ein Löwe."),
        "carnchow": ("Oztchow %s", "Oztchow %s", "Oztchow %s", "Futter für den Oztlöwen."),
        "lrocka1": ("Oztbrocken", "Oztbrocken", "Ein Brocken.", "Ein Brocken."),
    },
}
CHOW_WARNING = f"mod `{MOD}`: `chow` for de-DE is not used"
RUNS = (("placed", "de-DE"), ("loaded", "en-US"), ("back", "de-DE"))


def meta(mod_id):
    return (f'name = "{mod_id}"\ndescription = "Fluent name ID test"\nauthors = ["openzt"]\n'
            f'mod_id = "{mod_id}"\nversion = "1.0.0"\n')


def write_mods(path, other_path):
    with zipfile.ZipFile(other_path, "w", zipfile.ZIP_DEFLATED) as mod:
        mod.writestr("meta.toml", meta(OTHER))
        mod.writestr("locales/en-US/types.ftl", "pebble = Oztpebble\n")
        mod.writestr("locales/de-DE/types.ftl", "pebble = Oztkiesel\n")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as mod:
        mod.writestr("meta.toml", meta(MOD))
        mod.writestr("locales/en-US/types.ftl", ENGLISH)
        mod.writestr("locales/de-DE/types.ftl", GERMAN)
        mod.writestr("defs/patch.toml", PATCH)
        mod.writestr("animal_openzt_fluent.cfg", ANIMAL_CFG)
        for entity, (config, name, help_name) in TYPES.items():
            if entity == PATCHED:
                continue
            if entity == "oztlion":
                text, count = re.subn(rb"(?mi)^(Type\s*=\s*)lion", rb"\g<1>" + entity.encode(), vanilla_config(ANIMAL_SOURCE))
                if count != 1:
                    sys.exit(f"{ANIMAL_SOURCE} has {count} Type lines")
            else:
                text = vanilla_config(config)
            for key, reference in ((b"cNameID", name), (b"cHelpID", help_name)):
                text, count = re.subn(rb"(?mi)^(\s*" + key + rb"\s*=\s*)\d+", rb"\g<1>" + reference.encode(), text)
                if not count:
                    sys.exit(f"{config} has no {key.decode()}")
            mod.writestr(config, text)


def with_language(config, locale):
    config, count = re.subn(r"(?m)^language\s*=.*$", f'language = "{locale}"', config)
    return config if count else config + f'\n[localisation]\nlanguage = "{locale}"\n'


def names():
    return [f"0 tolerance allocations {MOD}", *(f"0 tolerance names {entity}" for entity in TYPES)]


def scripts():
    place = ["auto_dialog accept", "0 cash 500000"]
    for entity, tile in zip(TYPES, ("20,20", "26,20", "32,20", "44,20", "38,20")):
        place.append(f"0 place {entity} near {tile} radius 40 expect ok")
    place += ["0 tolerance favourite oztlion", *names(), "0 tolerance save placed.zoo expect ok"]
    load = ["auto_dialog accept", *names(), "0 tolerance save loaded.zoo expect ok"]
    back = ["auto_dialog accept", *names()]
    return ["\n".join(lines) + "\n" for lines in (place, load, back)]


def reports(folder):
    """{type: {key: value}} of the run's `names` actions, the mods' keys and IDs, and the failed actions."""
    found, ids, failed = [], {}, []
    for line in (folder / "actions.tsv").read_text(encoding="utf-8").splitlines()[1:]:
        columns = line.split("\t")
        if columns[2] != "any" and columns[2] != columns[3]:
            failed.append(f"{folder.name}: '{columns[1]}' was {columns[3]} ({columns[8]})")
        elif columns[1].split()[1] == "tolerance":
            values = dict(item.split("=", 1) for item in columns[8].split(",") if "=" in item)
            if columns[1].split()[2] == "names":
                found.append(values)
            elif columns[1].split()[2] == "allocations":
                ids = {key: int(number) for key, number in values.items()}
    return dict(zip(TYPES, found)), ids, failed


def warned_about_chow(folder):
    """Whether the run that just ended did, from its log."""
    copy = folder / "openzt.log"
    shutil.copy(GAME / "openzt.log", copy)
    return CHOW_WARNING in copy.read_text(encoding="utf-8", errors="replace")


def check(results):
    failures = []
    first = results["placed"]
    ids = first["ids"]
    if sorted(ids) != sorted(KEYS):
        failures.append(f"allocated keys {sorted(ids)}, expected {sorted(KEYS)}")
    for label, locale in RUNS:
        result = results[label]
        if result["ids"] != ids:
            failures.append(f"{label}: allocations {result['ids']}, first game {ids}")
        if result["warned"] != (locale == "de-DE"):
            failures.append(f"{label}: warned about the chow: {result['warned']}")
        if list(result["types"]) != list(TYPES):
            failures.append(f"{label}: reports for {list(result['types'])} only")
            continue
        for entity, report in result["types"].items():
            held = (int(report["name_id"]), int(report["help_id"]))
            expected = tuple(ids.get(key) for key in TYPE_KEYS[entity])
            if held != expected:
                failures.append(f"{label} {entity}: holds IDs {held}, its keys have {expected}")
            served = tuple(report[key] for key in ("name", "article", "help", "long"))
            if served != SERVED[locale][entity]:
                failures.append(f"{label} {entity}: served {served}, expected {SERVED[locale][entity]}")
            placed = first["types"].get(entity, {})
            for key in ("count", "favourites", "entity_names"):
                if report[key] != placed.get(key):
                    failures.append(f"{label} {entity}: {key} {report[key]}, placed {placed.get(key)}")
            if int(report["count"]) == 0:
                failures.append(f"{label} {entity}: none in the world")
    if not failures:
        # The zoo may hold food from before the mod was installed, which keeps its saved name.
        chows = first["types"]["carnchow"]["entity_names"].split("|")
        if not any(chow.startswith("Oztchow ") and "%" not in chow for chow in chows):
            failures.append(f"no placed food is named after the chow message: {chows}")
        if int(first["types"]["oztlion"]["favourites"]) == 0:
            failures.append("no guest has the new animal as favourite")
    return failures


def check_trailers(placed, loaded, ids):
    saved = [trailer(placed), trailer(loaded)]
    if None in saved:
        return ["a save has no trailer"]
    first, second = (numbers for numbers, _ in saved)
    print("trailer ids:", first)
    failures = []
    if first != second:
        failures.append(f"the trailers name different keys: {first} and {second}")
    if first.get(ids.get(f"{MOD}:beast")) != f"{MOD}:beast":
        failures.append(f"the trailer does not name {MOD}:beast: {first}")
    return failures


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
    archives = [GAME / "mods" / f"{mod}.ztd" for mod in (MOD, OTHER)]
    results, failures, folders = {}, [], {}
    try:
        write_mods(*archives)
        with preserved_ini():
            ordered = with_order(config.decode("utf-8").replace("\r\n", "\n"), [MOD, OTHER])
            zoo = args.zoo
            for (label, locale), script in zip(RUNS, scripts()):
                config_path.write_text(with_language(ordered, locale), encoding="utf-8")
                folder = folders[label] = run(f"fluent/{label}", zoo, script, 0, False, 100, args.timeout)
                types, ids, failed = reports(folder)
                results[label] = {"types": types, "ids": ids, "warned": warned_about_chow(folder)}
                failures += failed
                if failed:
                    break
                zoo = folder / f"{label}.zoo"
    except Failed as error:
        print(error)
        return 1
    finally:
        config_path.write_bytes(config)
        for archive in archives:
            archive.unlink(missing_ok=True)

    if not failures:
        failures += check(results)
        failures += check_trailers(folders["placed"] / "placed.zoo", folders["loaded"] / "loaded.zoo", results["placed"]["ids"])
    for label, result in results.items():
        for entity, report in result["types"].items():
            print(f"{label:8} {entity}: " + " ".join(f"{key}={value}" for key, value in report.items()))
    for failure in failures:
        print(failure)
    print(f"{OUT / 'fluent'}: {'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
