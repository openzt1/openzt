#!/usr/bin/env python3
"""Checks that a mod's types can name `cNameID` and `cHelpID` by key (dynamic string IDs, stage 8).

Installs a generated OpenZT mod that redefines two rocks, patches a third and adds an animal (`oztlion`, with the lion's
graphics), all naming their IDs `@name`, then runs three games through the determinism runner (`reimplementation_tests/sim_trace.rs`):

1. ports on: load the zoo, place the types, make the new animal every guest's favourite, save;
2. vanilla (every port off): load that save, run it, save and reload half way through, save;
3. ports on: load the second save.

The first save's trailer (`save_trailer.rs`) must name the new animal's allocated ID by key and list it as the mod's
content, but not the redefined stock rocks; the save vanilla writes has no trailer.

Four more games check that a load remaps IDs (stage 7). One writes the IDs of the mod's strings into the ID fields of the
zoo and saves; the others load it as it is, load it with `OPENZT_SHUFFLE_IDS` set, which gives every key and user-content
type another ID, and save, and load that save without it. Every ID field must name the same keys each time.

The configs are copied from the installed game, so nothing of it is committed. `lrock1` names strings with `the` and
`long` attributes and `srock1` names strings without them. The mod is removed and `openzt.toml` restored afterwards.
Output goes to `target/tolerance/names/`.

    py openzt/scripts/symbolic_name_ids.py [--no-build] [--zoo "Saved Games/x.zoo"]
"""
import argparse
import configparser
import re
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from run_test_shards import GAME, build, install, zoo_running  # noqa: E402
from save_trailer_file import trailer  # noqa: E402
from sim_trace import preserved_ini  # noqa: E402
from string_id_determinism import with_order  # noqa: E402
from vanilla_tolerance import OUT, Failed, actions, run  # noqa: E402

MOD = "openzt_names"
# {type: (config, name key, help key)}
TYPES = {
    "lrock1": ("scenery/other/lrock1.ai", "rock", "rockhelp"),
    "srock1": ("scenery/other/srock1.ai", "pebble", "pebblehelp"),
    "oztlion": ("animals/oztlion.ai", "beast", "beasthelp"),
    "lrocka1": ("scenery/other/lrocka1.ai", "boulder", "boulderhelp"),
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
cNameID = "@boulder"
cHelpID = "@boulderhelp"
"""
# The stock lion's `cNameID` must stay: the game looks it up by number.
ANIMAL_SOURCE = "animals/lion.ai"
ANIMAL_CFG = """[animals]
oztlion = animals/oztlion.ai
[oztlion/subtypes]
m
f
y
"""
STRINGS = """\
[strings.rock]
value = "Oztrock"
the = "the Oztrock"
[strings.pebble]
value = "Oztpebble"
[strings.rockhelp]
value = "A rock."
long = "A rock with much to say."
[strings.pebblehelp]
value = "A pebble."
[strings]
beast = "Oztlion"
beasthelp = "A lion."
boulder = "Oztboulder"
boulderhelp = "A boulder."
""" + "".join(f'field_{field} = "{field}"\n' for field in (
    "guest_return_building", "guest_seen", "unit_trick", "rubble_source", "thought", "show_schedule_added",
    "show_map_added", "show_current_species", "show_keeper_type", "script_species", "script_trick_upcoming",
    "script_item_building", "script_item_help"))
# {type: (name, article, help, long help)}
SERVED = {
    "lrock1": ("Oztrock", "the Oztrock", "A rock.", "A rock with much to say."),
    "srock1": ("Oztpebble", "Oztpebble", "A pebble.", "A pebble."),
    "oztlion": ("Oztlion", "Oztlion", "A lion.", "A lion."),
    "lrocka1": ("Oztboulder", "Oztboulder", "A boulder.", "A boulder."),
}
ROCKS = ("lrock1", "srock1", "lrocka1")


def vanilla_config(name):
    """The bytes of `name` in the archive the game takes it from: the first folder of `zoo.ini`'s resource path."""
    ini = configparser.ConfigParser(strict=False, interpolation=None, allow_no_value=True)
    ini.read_string((GAME / "zoo.ini").read_text(encoding="latin-1"))
    for folder in ini["resource"]["path"].split(";"):
        for archive in sorted((GAME / folder).glob("*.ztd"), key=lambda path: path.name.lower(), reverse=True):
            with zipfile.ZipFile(archive) as ztd:
                for entry in ztd.namelist():
                    if entry.lower() == name:
                        return ztd.read(entry)
    sys.exit(f"{name} is in no archive")


def write_mod(path):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as mod:
        mod.writestr("meta.toml", f'name = "{MOD}"\ndescription = "Name ID test"\nauthors = ["openzt"]\n'
                                  f'mod_id = "{MOD}"\nversion = "1.0.0"\n')
        mod.writestr("defs/strings.toml", STRINGS)
        mod.writestr("defs/patch.toml", PATCH)
        mod.writestr("animal_openzt_names.cfg", ANIMAL_CFG)
        for entity, (config, name, help_name) in TYPES.items():
            if entity == PATCHED:
                continue
            if entity in ROCKS:
                text = vanilla_config(config)
            else:
                text, count = re.subn(rb"(?mi)^(Type\s*=\s*)lion", rb"\g<1>" + entity.encode(), vanilla_config(ANIMAL_SOURCE))
                if count != 1:
                    sys.exit(f"{ANIMAL_SOURCE} has {count} Type lines")
            for key, reference in ((b"cNameID", name), (b"cHelpID", help_name)):
                text, count = re.subn(rb"(?mi)^(\s*" + key + rb"\s*=\s*)\d+", rb"\g<1>@" + reference.encode(), text)
                if not count:
                    sys.exit(f"{config} has no {key.decode()}")
            mod.writestr(config, text)


def reports(folder):
    """[{type: {key: value}}] for each round of `names` actions, and the failed actions of the run."""
    rounds, failed = [], []
    for line in (folder / "actions.tsv").read_text().splitlines()[1:]:
        columns = line.split("\t")
        words = columns[1].split()
        if columns[2] != "any" and columns[2] != columns[3]:
            failed.append(f"{folder.name}: '{columns[1]}' was {columns[3]} ({columns[8]})")
    for _, values in actions(folder, "names"):
        if not rounds or len(rounds[-1]) == len(TYPES):
            rounds.append({})
        rounds[-1][list(TYPES)[len(rounds[-1])]] = values
    return rounds, failed


def names(tick):
    return [f"{tick} tolerance names {entity}" for entity in TYPES]


def check_trailers(placed, played, beast_id):
    saved = trailer(placed)
    if saved is None:
        return ["the port's save has no trailer"]
    ids, content = saved
    print("trailer ids:", ids)
    print("trailer content:", content)
    failures = []
    if ids.get(beast_id) != f"{MOD}:beast":
        failures.append(f"the trailer names {beast_id} {ids.get(beast_id)}, not {MOD}:beast")
    added = {key: source for key, source in content.items() if key.split("/")[1] in TYPES}
    if not added or any(key.split("/")[1] != "oztlion" or source != f"{MOD} 1.0.0" for key, source in added.items()):
        failures.append(f"the mod's types in the trailer's content: {added}")
    if trailer(played) is not None:
        failures.append("vanilla's save has a trailer")
    return failures


def scripts(ticks):
    place = ["auto_dialog accept", "0 cash 500000"]
    for entity, tile in zip(TYPES, ("20,20", "26,20", "32,20", "38,20")):
        place.append(f"0 place {entity} near {tile} radius 40 expect ok")
    place += ["0 tolerance favourite oztlion", *names(0), "0 tolerance save placed.zoo expect ok"]
    play = ["auto_dialog accept", *names(0), *names(ticks // 2), f"{ticks // 2} reload expect ok", *names(ticks // 2), *names(ticks),
            f"{ticks} tolerance save played.zoo expect ok"]
    check = ["auto_dialog accept", *names(0)]
    return ["\n".join(lines) + "\n" for lines in (place, play, check)]


def refs(folder):
    """{field: "key*count|..."} of the run's `refs` action."""
    (_, values), = actions(folder, "refs")
    return values


def check_remap(args):
    """The four games of the module's last paragraph. Returns the failures."""
    keyed_script = "\n".join([
        "auto_dialog accept", "0 cash 500000", "0 place oztlion near 32,20 radius 40 expect ok",
        "0 tolerance favourite oztlion", "0 tolerance inject_keyed expect ok", "0 tolerance save keyed.zoo expect ok"]) + "\n"
    load = "auto_dialog accept\n0 tolerance names oztlion\n0 tolerance refs\n"
    keyed = run("names/keyed", args.zoo, keyed_script, 0, False, 1, args.timeout)
    plain = run("names/plain", keyed / "keyed.zoo", load + "0 tolerance save plain.zoo expect ok\n", 0, False, 1, args.timeout)
    moved = run("names/moved", keyed / "keyed.zoo", load + "0 tolerance save moved.zoo expect ok\n", 0, False, 1, args.timeout,
                shuffle=True)
    back = run("names/back", moved / "moved.zoo", load, 0, False, 1, args.timeout)
    restored = run("names/restored", plain / "plain.zoo", load, 0, False, 1, args.timeout)

    failures = []
    for folder in (keyed, plain, moved, back, restored):
        failures += reports(folder)[1]
    if failures:
        return failures
    ids = [dict(actions(folder, "names")[0][1])["name_id"] for folder in (plain, moved, back)]
    if ids[0] == ids[1] or ids[0] != ids[2]:
        failures.append(f"the new animal's ID, plain, shuffled and plain again: {ids}")
    # `back` has been through one load more than `plain`, as `restored` has.
    for label, expected, actual in (("shuffled", refs(plain), refs(moved)), ("back", refs(restored), refs(back))):
        for field in expected:
            if expected[field] != actual.get(field):
                failures.append(f"{label} {field}: {actual.get(field)}, expected {expected[field]}")
    named = [field for field, value in refs(moved).items() if MOD in value or "user:" in value]
    print("fields naming keys under shuffled IDs:", " ".join(named))
    if len(named) < 14:
        failures.append(f"only {named} hold keys")
    before, after = trailer(plain / "plain.zoo"), trailer(moved / "moved.zoo")
    if before is None or after is None:
        return failures + ["a save has no trailer"]
    keys = [{key: number for number, key in ids.items()} for ids, _ in (before, after)]
    # A few keys can keep their ID: every probe that starts among the user-type IDs ends just above them.
    same = sorted(key for key in keys[0] if keys[0].get(key) == keys[1].get(key))
    if set(keys[0]) != set(keys[1]) or len(same) > len(keys[0]) // 4:
        failures.append(f"keys {set(keys[0]) ^ set(keys[1])} in one trailer only, {same} under one ID in both")
    users = sum(1 for key in keys[0] if not key.startswith(MOD))
    print(f"trailer keys: {len(keys[0])}, of which user-content types and other keys: {users}")
    return failures


def check(rounds):
    """Compares the rounds, in order: placed (ports); loaded, before the reload, reloaded and played (vanilla); loaded
    again (ports)."""
    failures = []
    placed, *vanilla, last = rounds
    for entity, expected in SERVED.items():
        first = placed[entity]
        ids = (first["name_id"], first["help_id"])
        if not all(1 <= int(value) < 30000 for value in ids) or ids[0] == ids[1]:
            failures.append(f"{entity}: IDs {ids} are not allocated ones")
        for label, report in (("placed", first), ("after vanilla", last[entity])):
            served = tuple(report[key] for key in ("name", "article", "help", "long"))
            if served != expected:
                failures.append(f"{entity} {label}: served {served}, expected {expected}")
            unhappy = report["unhappy"].rstrip(".")
            if entity in ROCKS and not (unhappy.startswith(report["animal"] + " ") and unhappy.endswith(" " + expected[1])):
                failures.append(f"{entity} {label}: unhappy message '{report['unhappy']}' does not end with '{expected[1]}'")
        for number, report in enumerate([*(part[entity] for part in vanilla), last[entity]]):
            if (report["name_id"], report["help_id"]) != ids:
                failures.append(f"{entity} round {number + 1}: IDs {report['name_id']}, {report['help_id']}, placed {ids}")
            if int(report["count"]) < int(first["count"]) or int(first["count"]) == 0:
                failures.append(f"{entity} round {number + 1}: {report['count']} entities, placed {first['count']}")
    favourites = [int(part["oztlion"]["favourites"]) for part in rounds]
    # Vanilla replaces a favourite it doesn't know with a random species on load, so each load must keep the count.
    loads = [(favourites[0], favourites[1]), (favourites[2], favourites[3]), (favourites[4], favourites[5])]
    if 0 in favourites or any(saved != loaded for saved, loaded in loads):
        failures.append(f"guests with the new animal as favourite, by round: {favourites}")
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--zoo", default="Saved Games/reimplementation-test-zoo.zoo", help="a zoo with guests and animals")
    parser.add_argument("--ticks", type=int, default=400, help="ticks the vanilla run lasts")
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
    place, play, check_script = scripts(args.ticks)
    try:
        write_mod(archive)
        with preserved_ini():
            config_path.write_text(with_order(config.decode("utf-8").replace("\r\n", "\n"), [MOD]), encoding="utf-8")
            placed = run("names/placed", args.zoo, place, 0, False, 100, args.timeout)
            played = run("names/played", placed / "placed.zoo", play, args.ticks, True, 100, args.timeout)
            checked = run("names/checked", played / "played.zoo", check_script, 0, False, 1, args.timeout)
            remap_failures = check_remap(args)
    except Failed as error:
        print(error)
        return 1
    finally:
        config_path.write_bytes(config)
        archive.unlink(missing_ok=True)

    rounds, failures = [], remap_failures
    for folder in (placed, played, checked):
        part, failed = reports(folder)
        rounds += part
        failures += failed
    if len(rounds) != 6 or any(len(part) != len(TYPES) for part in rounds):
        failures.append(f"expected 6 complete rounds of reports, got {[len(part) for part in rounds]}")
    else:
        failures += check(rounds)
        failures += check_trailers(placed / "placed.zoo", played / "played.zoo", int(rounds[0]["oztlion"]["name_id"]))
        for label, part in zip(("placed", "vanilla", "vanilla", "vanilla reloaded", "vanilla played", "checked"), rounds):
            for entity, report in part.items():
                print(f"{label:16} {entity}: " + " ".join(f"{key}={value}" for key, value in report.items()))
    for failure in failures:
        print(failure)
    print(f"{OUT / 'names'}: {'FAIL' if failures else 'PASS'}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
