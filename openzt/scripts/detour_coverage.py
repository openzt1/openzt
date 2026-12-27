#!/usr/bin/env python3
"""Which ported detours the determinism runs never enter, grouped by why.

    py openzt/scripts/sim_trace.py --suite --record vanilla                  # first: the records this reads
    py openzt/scripts/sim_trace.py --saves --record vanilla --timeout 900
    py openzt/scripts/detour_coverage.py                                     # then: counts per group and stage

Reads `target/sim/executed_<script>_vanilla.tsv` for every suite script and `executed_save_*_vanilla.tsv`, and the
detoured addresses `dump_detoured_addresses.py` finds now. A detour is covered when a run enters its address in the zoo
load or a tick. The rest are joined to `detour_coverage_groups.tsv` (address, group, stage, name, reason) and written to
`target/sim/detour_coverage.tsv`. Exits non-zero when a detour that never ran has no row there.

Groups: `boot` (boot and shutdown), `ui` (UI, rendering, sound), `reachable` (an existing action or save can reach it),
`new` (needs a new action or save), `unreachable`. Stage is the determinism-coverage-plan stage that covers it.
"""
import collections
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dump_detoured_addresses  # noqa: E402
from sim_trace import ROOT, discover_suite_scripts  # noqa: E402

GROUPS_FILE = Path(__file__).resolve().parent / "detour_coverage_groups.tsv"
SIM = ROOT / "target" / "sim"


def records():
    """The records of the runs that exist today, so a renamed script's old record is not counted."""
    paths = [SIM / f"executed_{script.stem}_vanilla.tsv" for script in discover_suite_scripts()]
    missing = [path.name for path in paths if not path.exists()]
    saves = sorted(SIM.glob("executed_save_*_vanilla.tsv"))
    return [path for path in paths if path.exists()] + saves, missing, len(saves)


def main():
    runs, missing, saves = records()
    if not runs:
        sys.exit("no records; run sim_trace.py --suite --record vanilla first")
    detoured_path = ROOT / "private" / "resources" / "detoured_addresses.txt"
    dump_detoured_addresses.main()
    detoured = {int(line.split()[0], 16): line.split()[1] for line in detoured_path.read_text().splitlines()}
    watched = {int(line, 16) for line in (SIM / "watched_vanilla.txt").read_text().split()}

    in_zoo, at_boot = set(), set()
    for path in runs:
        for line in path.read_text().splitlines()[1:]:
            address, _, load, tick, boot = line.split("\t")
            if load == "1" or tick != "-":
                in_zoo.add(int(address, 16))
            elif boot == "1":
                at_boot.add(int(address, 16))
    at_boot -= in_zoo

    rows = {}
    for line in GROUPS_FILE.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            address, group, stage, name, reason = line.split("\t")
            rows[int(address, 16)] = (group, stage, name, reason)

    covered = detoured.keys() & in_zoo
    boot_only = detoured.keys() & at_boot
    never = detoured.keys() - in_zoo - at_boot
    unclassified = sorted(never - rows.keys())

    print(f"{len(runs)} records ({saves} of saves); {len(missing)} suite scripts without one: {', '.join(missing) or 'none'}")
    print(f"{len(detoured)} detoured addresses: {len(covered)} entered in a load or tick, {len(boot_only)} only at boot, "
          f"{len(never)} never; {len(detoured.keys() - watched)} not watched")
    counts = collections.Counter((rows[a][0], rows[a][1]) for a in never if a in rows)
    for (group, stage), count in sorted(counts.items()):
        print(f"  {group:12} stage {stage:3} {count}")
    stale = sorted((rows.keys() & detoured.keys()) - never)
    if stale:
        print(f"{len(stale)} classified rows now run (or run at boot): "
              f"{', '.join(f'{a:#x} {rows[a][2]}' for a in stale[:20])}{' ...' if len(stale) > 20 else ''}")

    out = ["\t".join(["address", "detour", "status", "group", "stage", "name", "reason"])]
    for address in sorted(boot_only | never):
        status = "boot" if address in boot_only else "never"
        row = ("boot", "-", "", "entered at boot") if address in boot_only else rows.get(address, ("?", "?", "", ""))
        out.append("\t".join([f"{address:#010x}", detoured[address], status, *row]))
    (SIM / "detour_coverage.tsv").write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{SIM / 'detour_coverage.tsv'} written")
    if unclassified:
        print(f"{len(unclassified)} never-run detours have no row in {GROUPS_FILE.name}:")
        for address in unclassified:
            print(f"  {address:#010x} {detoured[address]}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
