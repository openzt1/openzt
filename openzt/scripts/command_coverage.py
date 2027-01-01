#!/usr/bin/env python3
"""Porting and port-side execution coverage for Stages 2 to 10, 18 and 19 of player-commands-plan.md.

    py openzt/scripts/sim_trace.py --suite --record port   # first: refresh port-side records
    py openzt/scripts/command_coverage.py                  # report all Stages 2 to 10, 18 and 19
    py openzt/scripts/command_coverage.py --stage 2        # filter to one stage
    py openzt/scripts/command_coverage.py --unported-only  # show only unported targets

Reads `target/sim/executed_<script>_port.tsv` for every suite script and the detoured addresses
`dump_detoured_addresses.py` finds now. Lists, for every target in Stages 2 to 10, 18 and 19,
whether it is still unported and whether a port-side record enters it (during ticks, load, boot,
or never), and writes `target/sim/command_coverage.tsv`.
"""
import argparse
import csv
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sim_trace import CALL_GRAPH, ROOT, discover_suite_scripts  # noqa: E402

SIM = ROOT / "target" / "sim"
DETOURED = ROOT / "private" / "resources" / "detoured_addresses.txt"

STAGE_TITLES = {
    2: "Selection, removal and undo",
    3: "Placement checks",
    4: "Placement preview",
    5: "Fences, tank walls and habitat changes",
    6: "Map clicks",
    7: "Terraforming",
    8: "Bulldozing",
    9: "Habitat assignment and tank editing",
    10: "Panel commands",
    18: "Placing entities",
    19: "Undo",
}

# (stage, address, name) for every target in Stages 2 to 10, 18 and 19 of player-commands-plan.md,
# including the Stage 2-10 additions from docs/function-identification.md ("Porting list").
TARGETS = [
    # Stage 2: Selection, removal and undo
    (2, 0x0040248A, "ZTMapView::clearConflictingEntities"),
    (2, 0x0041E145, "ZTMapView::prepareToDeleteEntity"),
    (2, 0x00443C33, "ZTMapView::getTempEntity"),
    (2, 0x00443DF7, "ZTMapView::cancelEntityMove"),
    (2, 0x0046AB75, "ZTMapView::pickUpSelectedEntity"),
    (2, 0x0048D065, "ZTMapView::removeSelectedEntity"),
    (2, 0x0048D0C3, "ZTMapView::setSelectedEntity_tail_0x48d0c3"),
    (2, 0x004B2322, "ZTMapView::setSelectedEntity"),
    (2, 0x004DF44E, "ZTMVTempEntityList::addEntity"),
    (2, 0x004F15C8, "ZTUndoBuffer::clear"),
    (2, 0x004F16F0, "ZTMapView::clearUndoActions"),
    (2, 0x004F8A1F, "ZTUndoBuffer::addAction"),
    (2, 0x004F8B35, "UBEntry::UBEntry"),
    (2, 0x004F9621, "ZTMapView::cancelCurrentOperation"),
    (2, 0x0050A0B0, "ZTMapView::removeEntityFromMap"),
    (2, 0x0050BF8D, "ZTMapView::confirmRemove"),
    (2, 0x005B32DE, "ZTMapView::addUndoAction"),
    # Stage 3: Placement checks
    (3, 0x004828A1, "BFMap::getChangedTerrainBounds"),
    (3, 0x00489303, "BFMap::validateSelection_tail_0x489303"),
    (3, 0x004DCCF6, "BFMap::validateSelection"),
    (3, 0x004DD8E8, "BFMap::canAddPath"),
    (3, 0x004DF3E8, "ZTMapView::checkLandPlacement"),
    (3, 0x004DFC95, "BFMap::getBlockingEntities"),
    (3, 0x004E027A, "ZTMapView::checkFencePlacement"),
    (3, 0x004E04EE, "BFTile::hasSharedEntity"),
    (3, 0x004E18A2, "ZTMapView::getBaseTileUnderWaterSurface"),
    # Stage 4: Placement preview
    (4, 0x004DED90, "ZTMapView::setEntityPosition"),
    (4, 0x004DFAE5, "ZTMapView::isObjectSurfacePlacement"),
    (4, 0x004E1564, "ZTMapView::setEntityPosition_tail_0x4e1564"),
    (4, 0x004E68BF, "ZTMapView::setEntityPosition_tail_0x4e68bf"),
    (4, 0x004F189A, "ZTMapView::setTempEntity"),
    (4, 0x004F885E, "ZTMapView::setEntityPosition_tail_0x4f885e"),
    # Stage 5: Fences, tank walls and habitat changes
    (5, 0x00486965, "ZTMapView::replaceFence"),
    (5, 0x0048E56C, "ZTMapView::doSnake"),
    (5, 0x0048EB89, "ZTMapView::doYSnake"),
    (5, 0x0048EC4B, "ZTMapView::doXSnake"),
    (5, 0x0048EDC3, "ZTMapView::setTankWallSnakeOrder"),
    (5, 0x0048F0FC, "ZTMapView::doSnake_tail_0x48f0fc"),
    (5, 0x004E1064, "ZTMapView::setPlaceGateMode"),
    (5, 0x0050A6D5, "ZTMapView::checkFenceDeletesHabitat"),
    (5, 0x0050A8D8, "ZTMapView::confirmMergeHabitats"),
    (5, 0x0050AE37, "ZTMapView::addHabitatNameUndoActions"),
    # Stage 6: Map clicks
    (6, 0x004428A8, "ZTMapView::handleMouseMove"),
    (6, 0x004D83D7, "ZTMapView::handleLeftButtonDown"),
    (6, 0x004D8533, "ZTMapView::handleLeftButtonUp"),
    (6, 0x004F96FD, "ZTMapView::handleRightButtonUp"),
    # Stage 7: Terraforming
    (7, 0x00404FD2, "ZTTerraformMode::isTerraforming"),
    (7, 0x004497F7, "ZTTerraformMode::setTerraformBrushSize"),
    (7, 0x004819B4, "ZTTerraformMode::doTerraform"),
    (7, 0x004D9D8F, "ZTTerraformMode::unhiliteHabitats"),
    (7, 0x004D9DB8, "ZTTerraformMode::unhighlight"),
    (7, 0x004DA19C, "ZTMapView::commitTerraform"),
    (7, 0x004DA252, "ZTTerraformMode::commitTerraform"),
    (7, 0x004DA3BD, "ZTTerraformMode::exit_override"),
    (7, 0x004DA485, "ZTTerraformMode::activate"),
    (7, 0x004DC202, "ZTTerraformMode::handleMouseMove"),
    (7, 0x004DC362, "ZTTerraformMode::hiliteHabitats"),
    (7, 0x004DC468, "ZTTerraformMode::highlight"),
    (7, 0x004DC588, "ZTTerraformMode::handleLeftButtonUp"),
    (7, 0x004DC5BA, "ZTTerraformMode::handleLeftButtonDown"),
    (7, 0x004DCE9A, "ZTTerraformMode::doTerrainPaint"),
    (7, 0x004FB08C, "ZTEcon::canAfford"),
    (7, 0x006097EF, "ZTMapView::cancelTerraform"),
    (7, 0x00619368, "ZTTerraformMode::cancelTerraform"),
    # Stage 8: Bulldozing
    (8, 0x00508C23, "ZTBulldozerMode::selectTankMergeFence"),
    (8, 0x00508F36, "ZTBulldozerMode::canDelete"),
    (8, 0x00508FCE, "ZTBulldozerMode::checkMouseOverEntity"),
    (8, 0x00509071, "ZTBulldozerMode::handleMouseMove"),
    (8, 0x005090B5, "ZTBulldozerMode::checkTankMerge"),
    (8, 0x00509144, "ZTBulldozerMode::setHighlightedEntity"),
    (8, 0x00509176, "ZTMapView::removeHighlightedEntity"),
    (8, 0x005092F4, "ZTBulldozerMode::removeMultipleEntities"),
    (8, 0x00509605, "ZTBulldozerMode::highlightMultiSelection"),
    (8, 0x005096E8, "ZTMapView::setBulldozer"),
    (8, 0x00509735, "ZTBulldozerMode::activate"),
    (8, 0x005097DB, "ZTBulldozerMode::exit_override"),
    (8, 0x0050989A, "ZTBulldozerMode::handleLeftButtonUp"),
    (8, 0x00509A31, "ZTBulldozerMode::handleLeftButtonDown"),
    (8, 0x0050BD6D, "ZTBulldozerMode::removeLeftoverFences"),
    # Stage 9: Habitat assignment and tank editing
    (9, 0x00468FE4, "ZTUI::tankmodify::setSalinity"),
    (9, 0x004691CD, "ZTUI::tankmodify::adjustTankHeight"),
    (9, 0x0046937E, "ZTUI::tankmodify::adjustTankBase"),
    (9, 0x00471CD7, "ZTAssignHabitatMode::activate"),
    (9, 0x00471D52, "ZTAssignHabitatMode::checkMouseOverEntity"),
    (9, 0x00471F3A, "ZTAssignHabitatMode::exit_override"),
    (9, 0x00472061, "ZTAssignHabitatMode::handleLeftButtonUp"),
    (9, 0x00489D80, "ZTTankHeightMode::activate"),
    (9, 0x00489E38, "ZTTankHeightMode::handleLeftButtonDown"),
    (9, 0x00489E6C, "ZTTankHeightMode::handleMouseMove"),
    (9, 0x00489EFC, "ZTTankHeightMode::adjustPrice"),
    (9, 0x00489F53, "ZTTankHeightMode::canAfford"),
    (9, 0x00489FC3, "ZTTankHeightMode::handleLeftButtonUp"),
    (9, 0x00489FCD, "ZTTankHeightMode::exit_override"),
    (9, 0x004FB5AB, "ZTTankHeightMode::checkHitTest"),
    (9, 0x004FB8FE, "ZTTankHeightMode::getMousePos"),
    (9, 0x004FB95B, "ZTTankHeightMode::getHitBuffer"),
    (9, 0x005E60CE, "ZTAssignHabitatMode::checkMouseOverEntity_tail_0x5e60ce"),
    (9, 0x00611487, "ZTUI::tankmodify::drainTank"),
    (9, 0x006115F2, "ZTUI::tankmodify::fillTank"),
    # Stage 10: Panel commands
    (10, 0x0046C2B9, "changeFunding"),
    (10, 0x0046C2E0, "ZTResearchBranch::increaseFunding"),
    (10, 0x0046EC56, "ZTShowInfo::setAdmission"),
    (10, 0x00474826, "ZTUI::showpanel::recalcShowStats"),
    (10, 0x00474D1F, "ZTShowInfo::getMonthsOperating"),
    (10, 0x00474E4A, "ZTShowInfo::getAverageReceipts"),
    (10, 0x00474E76, "ZTShowInfo::getAverageAttendance"),
    (10, 0x00474EA0, "ZTShowInfo::getAverageUpkeep"),
    (10, 0x00474F67, "ZTShowInfo::getAdmission"),
    (10, 0x004758AA, "increaseAdmission"),
    (10, 0x0047594F, "addTrick"),
    (10, 0x004E6711, "unclickHireStaffList"),
    (10, 0x004E69B8, "clickHireStaffList"),
    (10, 0x004E770D, "ZTUI::hirestaff::randomizeSex"),
    (10, 0x00589A3E, "changeMarketingFunding"),
    (10, 0x00589A66, "ZTMarketing::increaseFunding"),
    (10, 0x00594F4F, "ZTMarketing::setFundingLevel"),
    (10, 0x0061536B, "editAdmission"),
    (10, 0x00615576, "decreaseAdmission"),
    (10, 0x00615609, "removeTrick"),
    (10, 0x00615662, "moveTrickUp"),
    (10, 0x0061569E, "moveTrickDown"),
    (10, 0x006156DA, "setShowTimes"),
    (10, 0x00617FF2, "clickNCBuildingUpgrade"),
    (10, 0x0061A547, "ZTResearchBranch::decreaseFunding"),
    (10, 0x0061A668, "ZTMarketing::decreaseFunding"),
    # Stage 18: Placing entities
    (18, 0x004D9088, "ZTMapView::placeEntityOnMap"),
    # Stage 19: Undo
    (19, 0x004DE527, "ZTMapView::undoLastAction"),
    (19, 0x004DE9C4, "ZTUndoBuffer::lock"),
    (19, 0x005B6710, "ZTMapView::undoLastAction_tail_0x5b6710"),
]


def load_call_graph():
    out = {}
    if not CALL_GRAPH.exists():
        return out
    for line in CALL_GRAPH.read_text(encoding="utf-8").splitlines()[1:]:
        cols = line.split("\t")
        if cols[0].startswith("0x"):
            out[int(cols[0], 16)] = (int(cols[1]), cols[-1])
    return out


def load_port_records():
    """Returns `(tick_scripts, load_addrs, boot_addrs, found_count, missing_names)` over suite port records."""
    scripts = discover_suite_scripts()
    tick_scripts = {}
    load_addrs, boot_addrs = set(), set()
    found, missing = 0, []
    for script in scripts:
        path = SIM / f"executed_{script.stem}_port.tsv"
        if not path.exists():
            missing.append(path.name)
            continue
        found += 1
        with path.open(encoding="utf-8") as f:
            rows = csv.reader(f, delimiter="\t")
            header = next(rows)
            li = header.index("load")
            ti = header.index("first_tick")
            bi = header.index("boot")
            for row in rows:
                addr = int(row[0], 16)
                if row[ti].isdigit():
                    tick_scripts.setdefault(addr, []).append(script.stem)
                if row[li] == "1":
                    load_addrs.add(addr)
                if row[bi] == "1":
                    boot_addrs.add(addr)
    return tick_scripts, load_addrs, boot_addrs, found, missing


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--stage", type=int, choices=sorted(STAGE_TITLES), help="Show only one stage (2..10, 18, 19)")
    parser.add_argument("--unported-only", action="store_true", help="Show only unported targets")
    args = parser.parse_args()

    tick_scripts, load_addrs, boot_addrs, found, missing = load_port_records()
    if found == 0:
        sys.exit("no port-side suite records; run `py openzt/scripts/sim_trace.py --suite --record port` first")

    subprocess.run([sys.executable, str(Path(__file__).with_name("dump_detoured_addresses.py"))], check=True)
    detoured = {int(line.split()[0], 16): line.split()[1] for line in DETOURED.read_text(encoding="utf-8").splitlines()}
    graph = load_call_graph()

    print(f"Port-side suite records: {found} found, {len(missing)} missing"
          + (f" ({', '.join(missing)})" if missing else ""))

    stages = [args.stage] if args.stage else sorted(STAGE_TITLES)
    total_targets = total_ported = total_unported = total_entered = 0
    tsv_rows = ["\t".join(["stage", "address", "instr", "ported", "entered", "tick_scripts", "name", "detour"])]

    for stage in stages:
        items = [t for t in TARGETS if t[0] == stage]
        ported_n = sum(1 for _, a, _ in items if a in detoured)
        unported_n = len(items) - ported_n
        entered_n = sum(1 for _, a, _ in items if a in tick_scripts or a in load_addrs or a in boot_addrs)
        total_targets += len(items)
        total_ported += ported_n
        total_unported += unported_n
        total_entered += entered_n

        print(f"\nStage {stage}: {STAGE_TITLES[stage]} "
              f"({len(items)} targets: {ported_n} ported, {unported_n} unported, {entered_n} entered in port record)")
        for _, addr, name in items:
            detour_loc = detoured.get(addr, "")
            is_ported = bool(detour_loc)
            if args.unported_only and is_ported:
                continue
            instr = graph[addr][0] if addr in graph else 0
            scripts = tick_scripts.get(addr, [])
            if scripts:
                entered = f"tick({len(scripts)})"
            elif addr in load_addrs:
                entered = "load"
            elif addr in boot_addrs:
                entered = "boot"
            else:
                entered = "never"
            state = "ported" if is_ported else "unported"
            suffix = f"  [{detour_loc}]" if is_ported else ""
            print(f"  0x{addr:08x}  {instr:4d}  {state:8s}  {entered:8s}  {name}{suffix}")
            tsv_rows.append("\t".join([
                str(stage), f"0x{addr:08x}", str(instr), state, entered, str(len(scripts)), name, detour_loc,
            ]))

    stage_label = f"Stage {stages[0]}" if len(stages) == 1 else "Stages 2..10, 18, 19"
    print(f"\nTotal ({stage_label}): {total_targets} targets, "
          f"{total_ported} ported, {total_unported} unported, {total_entered} entered in port record")

    if not args.stage and not args.unported_only:
        SIM.mkdir(parents=True, exist_ok=True)
        out_path = SIM / "command_coverage.tsv"
        out_path.write_text("\n".join(tsv_rows) + "\n", encoding="utf-8")
        print(f"Wrote {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
