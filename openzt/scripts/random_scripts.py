#!/usr/bin/env python3
"""Seeded random player-action script generator, batch runner, and divergence shrinker (Stage 11).

Generates deterministic player-action scripts from an integer seed, weighted by the simulation-impact
ranking in `orchestrator/plans/scripted-actions-plan.md`, using only actions from Stages 2-10 with
`expect any`. Runs a batch of seeds within a wall-clock time budget, reuses learned noise masks across
seeds and shrinking steps, and shrinks any diverging script to the shortest prefix and fewest lines
that still diverge.

Examples:
    py openzt/scripts/random_scripts.py --generate-only --seed 1 --out target/sim/seed1.txt
    py openzt/scripts/random_scripts.py --start-seed 1 --count 4 --b vanilla --budget 300
    py openzt/scripts/random_scripts.py --start-seed 1 --count 6 --b port --budget 600
    py openzt/scripts/random_scripts.py --shrink target/sim/random/seed_3.txt --b port --budget 300
"""
import argparse
import os
import random
import shutil
import sys
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import sim_trace  # noqa: E402
from run_test_shards import ROOT, build, install, zoo_running  # noqa: E402


# ---------------------------------------------------------------------------
# Zoo profiles (verified saves from Stage 2a)
# ---------------------------------------------------------------------------

@dataclass
class ZooProfile:
    name: str
    zoo_path: str
    open_rect: tuple[int, int, int, int]  # (x1, y1, x2, y2) safe buildable area
    existing_animals: list[str]
    existing_staff: list[str]
    existing_buildings: list[str]
    show_tile: tuple[int, int] | None = None
    show_species: str | None = None
    habitat_tiles: list[tuple[int, int]] = field(default_factory=list)
    has_research: bool = False
    tank_tiles: list[tuple[int, int]] = field(default_factory=list)


ZOO_PROFILES: dict[str, ZooProfile] = {
    "two-empty-exhibits": ZooProfile(
        name="two-empty-exhibits",
        zoo_path="Saved Games/two-empty-exhibits.zoo",
        open_rect=(24, 30, 44, 46),
        existing_animals=[],
        existing_staff=[],
        existing_buildings=[],
        show_tile=None,
        show_species=None,
        habitat_tiles=[],
        has_research=False,
    ),
    "research_test": ZooProfile(
        name="research_test",
        zoo_path="Saved Games/research_test.zoo",
        open_rect=(24, 24, 40, 38),
        existing_animals=[],
        existing_staff=[],
        existing_buildings=[],
        show_tile=None,
        show_species=None,
        habitat_tiles=[],
        has_research=True,
    ),
    "baseline-show-simple": ZooProfile(
        name="baseline-show-simple",
        zoo_path="Saved Games/baseline-show-simple.zoo",
        open_rect=(28, 62, 44, 74),
        existing_animals=["dolphin"],
        existing_staff=["trainer"],
        existing_buildings=["gstand"],
        show_tile=(16, 92),
        show_species="dolphin",
        habitat_tiles=[(16, 92)],
        has_research=False,
    ),
    "reimplementation-test-zoo": ZooProfile(
        name="reimplementation-test-zoo",
        zoo_path="Saved Games/reimplementation-test-zoo.zoo",
        open_rect=(10, 54, 26, 66),
        existing_animals=["lion", "polarbr", "flamingo", "hippo", "dolphin", "ankylo"],
        existing_staff=["keeper", "maint", "scient", "trainer"],
        existing_buildings=["bgrstnd", "drkstnd", "bathroom"],
        show_tile=None,
        show_species=None,
        habitat_tiles=[(45, 56)],
        has_research=False,
    ),
    "zoomania": ZooProfile(
        name="zoomania",
        zoo_path="Saved Games/Zoomania 85e.zoo",
        open_rect=(40, 60, 80, 124),
        existing_animals=["lion", "elephant", "polarbr", "zebra", "trex", "dolphin", "orca", "tuna"],
        existing_staff=["keeper", "maint", "tour", "scient", "trainer"],
        existing_buildings=["restrant", "giftshp", "drkstnd", "bathroom", "carousal", "bgrstnd"],
        show_tile=(67, 83),
        show_species="dolphin",
        habitat_tiles=[(73, 124), (114, 39), (101, 96), (74, 28), (64, 103), (106, 112)],
        has_research=False,
        tank_tiles=[(74, 69), (42, 53), (46, 82)],
    ),
}

PROFILE_ORDER = [
    "two-empty-exhibits",
    "research_test",
    "baseline-show-simple",
    "reimplementation-test-zoo",
    "zoomania",
]

# Tier weights matching the ranking in orchestrator/plans/scripted-actions-plan.md:
# 1. Animals, food/toys, keepers & habitat assignment
# 2. Fences, gates, paths
# 3. Buildings, scenery, guest prices, selling/firing/bulldozing
# 4. Terrain & water, tanks & shows
# 5. Admission/marketing/research, renames, upgrades, undo, save & reload
TIER_WEIGHTS = [35, 24, 19, 13, 9]

LAND_ANIMALS = [
    "lion/m", "lion/f", "lion/y",
    "polarbr/m", "polarbr/f",
    "flamingo/m", "flamingo/f",
    "hippo/m", "hippo/f",
    "ankylo/egg",
]
ANIMAL_BASES = ["lion", "polarbr", "flamingo", "hippo", "ankylo", "dolphin", "sealion"]
MARINE_ANIMALS = ["dolphin/m", "dolphin/f", "sealion/m"]
FOOD_AND_TOYS = ["carnchow", "lionrck1", "brnchtoy"]
SHELTERS = ["wodhous1", "conhous1", "leanto2"]
STAFF_TYPES = ["keeper", "maint", "tour", "scient", "trainer", "helibase"]
ASSIGNABLE_STAFF = ["keeper", "maint", "tour", "scient", "trainer"]
PATH_TYPES = ["asphpath", "brkpath"]
FENCE_TYPES = ["chainlnk", "concrete"]
BUILDINGS = [
    "bgrstnd", "hdogstnd", "vendfood", "drkstnd", "vendsoda",
    "restrant", "giftshp", "giftcart", "bathroom", "fbatroom",
    "carousal", "repthous", "aviary", "petzoo", "theatre", "compost",
]
CHARGEABLE_BUILDINGS = ["bgrstnd", "hdogstnd", "drkstnd", "restrant", "giftshp", "carousal"]
UPGRADABLE_BUILDINGS = ["repthous", "aviary"]
SCENERY = [
    "acacia", "bush1", "cfir", "lrock1", "srock1", "srckfrm1",
    "bench", "picnic", "trshcan", "fountain", "flower1", "foliage",
]
TANK_SCENERY = ["kelp", "cupcoral", "fircoral"]
SHOW_TOYS = ["dolball", "showhoop"]
TERRAINS = ["1", "2", "3", "4", "grass", "water", "salt_water"]
RENAME_POOL = [
    "Alpha", "Bravo", "Savanna", "Arctic", "Lagoon", "Oasis",
    "Ranger", "Chef", "Guide", "Pavilion",
]


# ---------------------------------------------------------------------------
# Seeded script generator
# ---------------------------------------------------------------------------

def pick_profile(seed: int, profile_name: str) -> ZooProfile:
    if profile_name != "auto":
        if profile_name not in ZOO_PROFILES:
            sys.exit(f"unknown zoo profile '{profile_name}' (choices: auto, {', '.join(PROFILE_ORDER)})")
        return ZOO_PROFILES[profile_name]
    return ZOO_PROFILES[PROFILE_ORDER[(seed - 1) % len(PROFILE_ORDER)]]


def generate_script(
    seed: int,
    profile_name: str = "auto",
    num_actions: int = 28,
    dt: int = 500,
    tail_ticks: int = 1050,
    save_every: int = 50,
    allow_reload: bool = True,
) -> tuple[ZooProfile, list[str], list[str]]:
    """Returns `(profile, header_lines, body_lines)` for a deterministic seeded script."""
    rng = random.Random(seed)
    profile = pick_profile(seed, profile_name)
    auto_dialog = "accept" if rng.random() < 0.8 else "decline"

    x1, y1, x2, y2 = profile.open_rect
    # Track dynamically created entities/structures so later actions hit live targets.
    live_animals: list[str] = list(profile.existing_animals)
    live_staff: list[str] = list(profile.existing_staff)
    live_buildings: list[str] = list(profile.existing_buildings)
    live_scenery: list[str] = []
    live_paths: list[str] = []
    enclosures: list[tuple[int, int, int, int]] = []  # (ex1, ey1, ex2, ey2)
    tanks: list[tuple[int, int, int, int, bool]] = []  # (tx1, ty1, tx2, ty2, is_show)
    if profile.show_tile is not None:
        sx, sy = profile.show_tile
        tanks.append((sx - 2, sy - 2, sx + 2, sy + 2, True))
    tanks.extend((x - 2, y - 2, x + 2, y + 2, False) for x, y in profile.tank_tiles)
    habitat_centers: list[tuple[int, int]] = list(profile.habitat_tiles)
    fence_edges: list[tuple[int, int, str]] = []
    next_enclosure_slot = 0

    body: list[str] = []
    body.append("0 cash 500000")

    tick = rng.randint(2, 5)
    # Seed zoos with no pre-existing habitats get one quick enclosure early so animal/staff
    # actions in Tier 1 have a live habitat to interact with.
    def emit_enclosure(cur_tick: int, is_tank: bool = False, is_show: bool = False) -> int:
        nonlocal next_enclosure_slot
        slot = next_enclosure_slot
        next_enclosure_slot += 1
        w = rng.randint(4, 5)
        h = rng.randint(4, 5)
        # Tile slots cleanly across open_rect to reduce accidental overlap.
        col = slot % 2
        row = (slot // 2) % 2
        ex1 = min(x2 - w, x1 + col * (w + 2))
        ey1 = min(y2 - h, y1 + row * (h + 2))
        ex2 = ex1 + w
        ey2 = ey1 + h
        wall = ("tankwal3" if is_show else "tankwal1") if is_tank else rng.choice(FENCE_TYPES)
        body.append(f"{cur_tick} drag {wall} from {ex1},{ey1} edge n to {ex2},{ey1} edge n expect any")
        body.append(f"{cur_tick + 1} drag {wall} from {ex2},{ey1} edge e to {ex2},{ey2} edge e expect any")
        body.append(f"{cur_tick + 2} drag {wall} from {ex2},{ey2} edge s to {ex1},{ey2} edge s expect any")
        body.append(f"{cur_tick + 3} drag {wall} from {ex1},{ey2} edge w to {ex1},{ey1} edge w expect any")
        cx, cy = (ex1 + ex2) // 2, (ey1 + ey2) // 2
        habitat_centers.append((cx, cy))
        fence_edges.extend([
            (cx, ey1, "n"), (ex2, cy, "e"), (cx, ey2, "s"), (ex1, cy, "w"),
        ])
        if is_tank:
            tanks.append((ex1, ey1, ex2, ey2, is_show))
        else:
            enclosures.append((ex1, ey1, ex2, ey2))
        return cur_tick + 4

    if not live_animals and not habitat_centers:
        tick = emit_enclosure(tick, is_tank=False)
        tick += rng.randint(1, 3)

    def rand_tile() -> tuple[int, int]:
        return rng.randint(x1, x2), rng.randint(y1, y2)

    def rand_target_for_animal() -> str:
        if live_animals and rng.random() < 0.55:
            base = rng.choice(live_animals)
            return f"near entity {base} 0 radius 8"
        if habitat_centers and rng.random() < 0.75:
            hx, hy = rng.choice(habitat_centers)
            return f"near {hx},{hy} radius 4"
        tx, ty = rand_tile()
        return f"at {tx},{ty}"

    def rand_entity_selector(pool: list[str]) -> str:
        t = rng.choice(pool)
        idx = rng.choice([0, -1])
        return f"entity {t} {idx}"

    generated = 0
    while generated < num_actions:
        tier = rng.choices([1, 2, 3, 4, 5], weights=TIER_WEIGHTS, k=1)[0]
        step_gap = rng.randint(1, 6)

        if tier == 1:
            # Animals, food/toys, staff & habitat assignment
            sub = rng.choices(
                ["place_animal", "place_food_toy", "place_staff", "assign_habitat",
                 "unassign_habitat", "move_unit", "cancel_move"],
                weights=[28, 18, 18, 14, 7, 10, 5],
                k=1,
            )[0]
            if sub == "place_animal":
                spec = rng.choice(LAND_ANIMALS)
                base = spec.split("/")[0]
                target = rand_target_for_animal()
                body.append(f"{tick} place {spec} {target} expect any")
                if base not in live_animals:
                    live_animals.append(base)
            elif sub == "place_food_toy":
                item = rng.choice(FOOD_AND_TOYS + SHELTERS)
                target = rand_target_for_animal()
                rot_str = f" rot {rng.randint(0, 3)}" if item in SHELTERS else ""
                body.append(f"{tick} place {item}{rot_str} {target} expect any")
            elif sub == "place_staff":
                st = rng.choice(STAFF_TYPES)
                if live_animals and rng.random() < 0.4:
                    target = f"near entity {rng.choice(live_animals)} 0 radius 10"
                else:
                    target = f"near entrance radius {rng.choice([12, 18, 24])}"
                body.append(f"{tick} place {st} {target} expect any")
                if st in ASSIGNABLE_STAFF and st not in live_staff:
                    live_staff.append(st)
            elif sub == "assign_habitat":
                if not live_staff and rng.random() < 0.8:
                    st = rng.choice(ASSIGNABLE_STAFF)
                    body.append(f"{tick} place {st} near entrance radius 18 expect any")
                    live_staff.append(st)
                else:
                    st_pool = live_staff or ASSIGNABLE_STAFF
                    sel = rand_entity_selector(st_pool)
                    target = rand_target_for_animal()
                    body.append(f"{tick} assign_habitat {sel} {target} expect any")
            elif sub == "unassign_habitat":
                if not live_staff and rng.random() < 0.8:
                    st = rng.choice(ASSIGNABLE_STAFF)
                    body.append(f"{tick} place {st} near entrance radius 18 expect any")
                    live_staff.append(st)
                else:
                    st_pool = live_staff or ASSIGNABLE_STAFF
                    sel = rand_entity_selector(st_pool)
                    if rng.random() < 0.5:
                        body.append(f"{tick} unassign_habitat {sel} all expect any")
                    else:
                        body.append(f"{tick} unassign_habitat {sel} {rand_target_for_animal()} expect any")
            elif sub == "move_unit":
                pool = live_animals + live_staff
                if not pool and rng.random() < 0.8:
                    spec = rng.choice(LAND_ANIMALS)
                    body.append(f"{tick} place {spec} {rand_target_for_animal()} expect any")
                    base = spec.split("/")[0]
                    if base not in live_animals:
                        live_animals.append(base)
                else:
                    sel = rand_entity_selector(pool or ["lion", "keeper"])
                    target = rand_target_for_animal() if rng.random() < 0.8 else f"to {x1},{y1}"
                    body.append(f"{tick} move {sel} {target} expect any")
            else:
                pool = live_animals + live_staff
                if not pool and rng.random() < 0.8:
                    spec = rng.choice(LAND_ANIMALS)
                    body.append(f"{tick} place {spec} {rand_target_for_animal()} expect any")
                    base = spec.split("/")[0]
                    if base not in live_animals:
                        live_animals.append(base)
                else:
                    sel = rand_entity_selector(pool or ["lion", "keeper"])
                    body.append(f"{tick} cancel_move {sel} expect any")

        elif tier == 2:
            # Fences, gates, paths
            sub = rng.choices(
                ["drag_path", "build_enclosure", "drag_fence", "split_or_replace", "move_gate"],
                weights=[30, 20, 20, 15, 15],
                k=1,
            )[0]
            if sub == "drag_path":
                ptype = rng.choice(PATH_TYPES)
                px, py = rand_tile()
                length = rng.randint(2, 5)
                if rng.random() < 0.5:
                    px2, py2 = min(x2, px + length), py
                else:
                    px2, py2 = px, min(y2, py + length)
                body.append(f"{tick} drag {ptype} from {px},{py} to {px2},{py2} expect any")
                if ptype not in live_paths:
                    live_paths.append(ptype)
            elif sub == "build_enclosure" and len(enclosures) < 3:
                tick = emit_enclosure(tick, is_tank=False)
                generated += 4
                tick += step_gap
                continue
            elif sub == "split_or_replace" and enclosures:
                ex1, ey1, ex2, ey2 = rng.choice(enclosures)
                ftype = rng.choice(FENCE_TYPES)
                if rng.random() < 0.5 and ex2 - ex1 >= 3:
                    mid = (ex1 + ex2) // 2
                    body.append(f"{tick} drag {ftype} from {mid},{ey1} edge e to {mid},{ey2} edge e expect any")
                    fence_edges.append((mid, (ey1 + ey2) // 2, "e"))
                else:
                    body.append(f"{tick} drag {ftype} from {ex1},{ey2} edge s to {ex2},{ey2} edge s expect any")
            elif sub == "move_gate" and fence_edges:
                fx, fy, edge = rng.choice(fence_edges)
                body.append(f"{tick} move_gate fence {fx},{fy} {edge} expect any")
            else:
                ftype = rng.choice(FENCE_TYPES)
                fx, fy = rand_tile()
                edge = rng.choice(["n", "e", "s", "w"])
                span = rng.randint(2, 4)
                if edge in ("n", "s"):
                    fx2, fy2 = min(x2, fx + span), fy
                else:
                    fx2, fy2 = fx, min(y2, fy + span)
                body.append(f"{tick} drag {ftype} from {fx},{fy} edge {edge} to {fx2},{fy2} edge {edge} expect any")
                fence_edges.append((fx, fy, edge))

        elif tier == 3:
            # Buildings, scenery, guest prices, selling/firing/bulldozing
            sub = rng.choices(
                ["place_building", "place_scenery", "set_price", "remove_entity",
                 "bulldoze_entity", "bulldoze_fence", "bulldoze_rect"],
                weights=[24, 18, 16, 12, 12, 10, 8],
                k=1,
            )[0]
            if sub == "place_building":
                b = rng.choice(BUILDINGS)
                rot = rng.randint(0, 3)
                rad = rng.choice([18, 24, 30])
                body.append(f"{tick} place {b} rot {rot} near entrance radius {rad} expect any")
                if b not in live_buildings:
                    live_buildings.append(b)
            elif sub == "place_scenery":
                s = rng.choice(SCENERY)
                rot_str = f" rot {rng.randint(0, 3)}" if s in ("bench", "picnic") else ""
                if rng.random() < 0.6:
                    body.append(f"{tick} place {s}{rot_str} near entrance radius 20 expect any")
                else:
                    tx, ty = rand_tile()
                    body.append(f"{tick} place {s}{rot_str} at {tx},{ty} expect any")
                if s not in live_scenery:
                    live_scenery.append(s)
            elif sub == "set_price":
                bpool = [b for b in live_buildings if b in CHARGEABLE_BUILDINGS]
                if not bpool and rng.random() < 0.8:
                    b = rng.choice(CHARGEABLE_BUILDINGS)
                    body.append(f"{tick} place {b} rot {rng.randint(0, 3)} near entrance radius 24 expect any")
                    live_buildings.append(b)
                else:
                    sel = rand_entity_selector(bpool or CHARGEABLE_BUILDINGS)
                    price = rng.choice(["0.25", "1.50", "4.00", "10.00", "25.00", "50.00"])
                    body.append(f"{tick} set_price {sel} {price} expect any")
            elif sub == "remove_entity":
                pool = live_animals + live_staff + live_buildings
                if not pool and rng.random() < 0.8:
                    b = rng.choice(BUILDINGS)
                    body.append(f"{tick} place {b} rot {rng.randint(0, 3)} near entrance radius 24 expect any")
                    live_buildings.append(b)
                else:
                    sel = rand_entity_selector(pool or ["lion", "keeper", "bgrstnd"])
                    body.append(f"{tick} remove {sel} expect any")
            elif sub == "bulldoze_entity":
                pool = live_buildings + live_scenery + live_paths
                if not pool and rng.random() < 0.8:
                    s = rng.choice(SCENERY)
                    body.append(f"{tick} place {s} near entrance radius 20 expect any")
                    live_scenery.append(s)
                else:
                    sel = rand_entity_selector(pool or ["bgrstnd", "foliage", "asphpath"])
                    body.append(f"{tick} bulldoze {sel} expect any")
            elif sub == "bulldoze_fence" and fence_edges:
                fx, fy, edge = rng.choice(fence_edges)
                body.append(f"{tick} bulldoze fence {fx},{fy} {edge} expect any")
            else:
                rx, ry = rand_tile()
                rx2 = min(x2, rx + rng.randint(1, 2))
                ry2 = min(y2, ry + rng.randint(1, 2))
                body.append(f"{tick} bulldoze rect {rx},{ry} to {rx2},{ry2} expect any")

        elif tier == 4:
            # Terrain & water, tanks & shows
            sub = rng.choices(
                ["paint", "terraform", "build_tank", "tank_op", "marine_place", "show_op"],
                weights=[24, 22, 12, 16, 12, 14],
                k=1,
            )[0]
            if sub == "paint":
                terr = rng.choice(TERRAINS)
                brush = rng.choice([1, 2, 3, 5])
                cancel = " cancel" if rng.random() < 0.15 else ""
                if rng.random() < 0.5:
                    tx, ty = rand_tile()
                    body.append(f"{tick} paint {terr} brush {brush} at {tx},{ty}{cancel} expect any")
                else:
                    tx, ty = rand_tile()
                    tx2 = min(x2, tx + rng.randint(1, 3))
                    body.append(f"{tick} paint {terr} brush {brush} from {tx},{ty} to {tx2},{ty}{cancel} expect any")
            elif sub == "terraform":
                op = rng.choice(["raise", "lower", "flatten"])
                style = rng.choice(["smooth", "cliff"])
                brush = rng.choice([1, 2, 3])
                cancel = " cancel" if rng.random() < 0.15 else ""
                tx, ty = rand_tile()
                if op == "flatten":
                    tx2 = min(x2, tx + rng.randint(1, 3))
                    body.append(f"{tick} terraform flatten {style} brush {brush} from {tx},{ty} to {tx2},{ty}{cancel} expect any")
                else:
                    steps = rng.randint(1, 3)
                    body.append(f"{tick} terraform {op} {style} brush {brush} steps {steps} at {tx},{ty}{cancel} expect any")
            elif sub == "build_tank" and len(tanks) < 2 + len(profile.tank_tiles):
                is_show = rng.random() < 0.4
                tick = emit_enclosure(tick, is_tank=True, is_show=is_show)
                generated += 4
                tick += step_gap
                continue
            elif sub == "tank_op" and tanks:
                tx1, ty1, tx2, ty2, _ = rng.choice(tanks)
                cx, cy = (tx1 + tx2) // 2, (ty1 + ty2) // 2
                op = rng.choice(["height", "base", "drain", "fill_fresh", "fill_salt", "filter"])
                if op == "height":
                    delta = rng.choice([-1, 1, 2])
                    body.append(f"{tick} tank_height {delta} at {cx},{cy} expect any")
                elif op == "base":
                    delta = rng.choice([-1, 1])
                    body.append(f"{tick} tank_base {delta} at {cx},{cy} expect any")
                elif op == "drain":
                    body.append(f"{tick} tank_drain at {cx},{cy} expect any")
                elif op == "fill_fresh":
                    body.append(f"{tick} tank_fill fresh at {cx},{cy} expect any")
                elif op == "fill_salt":
                    body.append(f"{tick} tank_fill salt at {cx},{cy} expect any")
                else:
                    body.append(f"{tick} place filter1 at {cx},{max(1, ty1 - 1)} expect any")
            elif sub == "marine_place" and tanks:
                tx1, ty1, tx2, ty2, _ = rng.choice(tanks)
                cx, cy = (tx1 + tx2) // 2, (ty1 + ty2) // 2
                item = rng.choice(MARINE_ANIMALS + TANK_SCENERY)
                body.append(f"{tick} place {item} near {cx},{cy} radius 3 expect any")
                base = item.split("/")[0]
                if base in ("dolphin", "sealion") and base not in live_animals:
                    live_animals.append(base)
            else:
                show_tanks = [t for t in tanks if t[4]]
                if show_tanks:
                    tx1, ty1, tx2, ty2, _ = rng.choice(show_tanks)
                    cx, cy = (tx1 + tx2) // 2, (ty1 + ty2) // 2
                    sp = profile.show_species or "dolphin"
                    sop = rng.choice(["freq", "adm", "trick", "toy", "gstand"])
                    if sop == "freq":
                        freq = rng.choice(["never", "infrequent", "frequent", "continuous"])
                        body.append(f"{tick} show_frequency {freq} at {cx},{cy} expect any")
                    elif sop == "adm":
                        aop = rng.choice(["inc", "dec", "5.00", "10.00"])
                        body.append(f"{tick} show_admission {aop} {sp} at {cx},{cy} expect any")
                    elif sop == "trick":
                        top = rng.choice(["add", "remove", "up", "down"])
                        idx = rng.randint(0, 3)
                        body.append(f"{tick} show_trick {top} {idx} {sp} at {cx},{cy} expect any")
                    elif sop == "toy":
                        toy = rng.choice(SHOW_TOYS)
                        body.append(f"{tick} place {toy} near {cx},{cy} radius 6 expect any")
                    else:
                        body.append(f"{tick} place gstand rot {rng.randint(0, 3)} near {cx},{cy} radius 10 expect any")
                else:
                    # Fallback to terrain paint when no show tank exists yet.
                    tx, ty = rand_tile()
                    body.append(f"{tick} paint {rng.choice(TERRAINS)} brush 2 at {tx},{ty} expect any")

        else:
            # Tier 5: admission, marketing, research, renames, upgrades, undo, save & reload
            sub = rng.choices(
                ["admission", "marketing", "research_funding", "research_category",
                 "rename", "upgrade", "undo", "reload"],
                weights=[14, 12, 14, 12, 14, 10, 14, 10 if allow_reload else 0],
                k=1,
            )[0]
            if sub == "admission":
                op = rng.choice(["inc", "dec", "5.00", "15.00", "30.00"])
                body.append(f"{tick} admission {op} expect any")
            elif sub == "marketing":
                op = rng.choice(["inc", "dec", "0", "1", "2", "3"])
                body.append(f"{tick} marketing {op} expect any")
            elif sub == "research_funding":
                br = rng.choice(["0", "1"])
                op = rng.choice(["inc", "dec"])
                body.append(f"{tick} research_funding {br} {op} expect any")
            elif sub == "research_category":
                br = rng.choice(["0", "1"])
                cat = rng.choice(["0", "1", "all"])
                st = rng.choice(["on", "off"])
                body.append(f"{tick} research_category {br} {cat} {st} expect any")
            elif sub == "rename":
                new_name = f"{rng.choice(RENAME_POOL)} {rng.randint(1, 99)}"
                if habitat_centers and rng.random() < 0.35:
                    hx, hy = rng.choice(habitat_centers)
                    body.append(f'{tick} rename habitat at {hx},{hy} "{new_name}" expect any')
                else:
                    pool = (live_animals + live_staff + live_buildings) or ["lion", "keeper", "bgrstnd"]
                    sel = rand_entity_selector(pool)
                    body.append(f'{tick} rename {sel} "{new_name}" expect any')
            elif sub == "upgrade":
                pool = [b for b in live_buildings if b in UPGRADABLE_BUILDINGS] or UPGRADABLE_BUILDINGS
                sel = rand_entity_selector(pool)
                body.append(f"{tick} upgrade {sel} {rng.randint(0, 1)} expect any")
            elif sub == "undo":
                body.append(f"{tick} undo expect any")
            else:
                mode = rng.choices(["", " bad_header", " bad_version"], weights=[80, 10, 10], k=1)[0]
                body.append(f"{tick} reload{mode} expect any")

        generated += 1
        tick += step_gap

    total_ticks = tick + tail_ticks
    # Round total_ticks up to a clean multiple of save_every so the final tick is aligned.
    if save_every > 1 and total_ticks % save_every != 0:
        total_ticks += save_every - (total_ticks % save_every)

    header = [
        f"# Seeded random script (seed={seed}, profile={profile.name}, actions={len(body)})",
        f"zoo {profile.zoo_path}",
        f"ticks {total_ticks}",
        f"dt {dt}",
        f"save_every {save_every}",
        f"auto_dialog {auto_dialog}",
    ]
    return profile, header, body


def write_script(path: Path, header: list[str], body: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(header) + "\n\n" + "\n".join(body) + "\n", encoding="utf-8")


def strip_comment(line: str) -> str:
    """Cuts a line at its first `#` outside double quotes, as `sim_script_parser.rs` does."""
    quoted = False
    for i, char in enumerate(line):
        if char == '"':
            quoted = not quoted
        elif char == "#" and not quoted:
            return line[:i]
    return line


def read_script_parts(path: Path) -> tuple[list[str], list[str]]:
    """Splits an existing script into `(header_lines, body_lines)`, preserving comments only in header."""
    header: list[str] = []
    body: list[str] = []
    seen_body = False
    for raw in path.read_text(encoding="utf-8").splitlines():
        stripped = strip_comment(raw).strip()
        if not stripped:
            continue
        key = stripped.split(None, 1)[0].lower()
        if not seen_body and key in ("zoo", "ticks", "dt", "save_every", "save-every", "auto_dialog", "auto-dialog"):
            header.append(stripped)
        else:
            seen_body = True
            body.append(stripped)
    return header, body


def set_header_value(header: list[str], key: str, value: str) -> list[str]:
    out = []
    replaced = False
    for line in header:
        stripped = line.split("#", 1)[0].strip()
        if stripped and stripped.split(None, 1)[0].lower().replace("-", "_") == key:
            out.append(f"{key} {value}")
            replaced = True
        else:
            out.append(line)
    if not replaced:
        out.append(f"{key} {value}")
    return out


def line_tick(line: str) -> int:
    return int(line.split(None, 1)[0])


# ---------------------------------------------------------------------------
# Mask cache & comparison helpers
# ---------------------------------------------------------------------------

class MaskCache:
    """Learns each `(zoo, side)` two-load noise mask once and reuses it across seeds and shrinking."""

    def __init__(self, cache_dir: Path, timeout: int, poison: bool, real_clock: bool):
        self.cache_dir = cache_dir
        self.cache_dir.mkdir(parents=True, exist_ok=True)
        self.timeout = timeout
        self.poison = poison
        self.real_clock = real_clock
        self.allowlist = sim_trace.load_script_noise_allowlist()
        self.starts, self.rows = sim_trace.functions()
        self._paths: dict[tuple[str, str], Path] = {}
        self._locks: dict[tuple[str, str], threading.Lock] = {}
        self._locks_guard = threading.Lock()

    def get(self, zoo: str, side: str) -> Path:
        with self._locks_guard:
            lock = self._locks.setdefault((zoo, side), threading.Lock())
        with lock:
            return self._get(zoo, side)

    def _get(self, zoo: str, side: str) -> Path:
        key = (zoo, side)
        if key in self._paths and self._paths[key].exists():
            return self._paths[key]
        safe_zoo = Path(zoo).stem.replace(" ", "_")
        mask_path = self.cache_dir / f"mask_{safe_zoo}_{side}.txt"
        learn_args = argparse.Namespace(
            zoo=zoo, ticks=0, dt=55, save_every=1, poison=self.poison,
            real_clock=self.real_clock, script=None, draws=False, timeout=self.timeout,
        )
        first, _ = sim_trace.run(side, f"rand_mask_{safe_zoo}_{side}_1", learn_args, dump=0)
        second, _ = sim_trace.run(side, f"rand_mask_{safe_zoo}_{side}_2", learn_args, dump=0)
        load_sites = sim_trace.noise_sites(first, second, tick=0)
        sites = sorted(set(load_sites) | set(self.allowlist))
        mask_path.write_text("".join(f"{site:#x}\n" for site in sites), encoding="utf-8")
        extra = f" (+{len(self.allowlist)} allowlisted)" if self.allowlist else ""
        names = ", ".join(sim_trace.name_of(s, self.starts, self.rows) for s in sites)
        print(f"[mask] {safe_zoo} ({side}): {len(load_sites)} load sites{extra}: {names}", flush=True)
        self._paths[key] = mask_path
        return mask_path


@dataclass
class CompareResult:
    status: str  # "match", "trace_diff", "actions_diff", "port_failed", "error"
    first_diff_tick: int | None = None
    first_rng_tick: int | None = None
    first_size_tick: int | None = None
    detail: str = ""
    folder_a: Path | None = None
    folder_b: Path | None = None
    fail_by_tick: int | None = None  # "port_failed": the failure happened at or before this tick


def fail_bound(label: str, ticks: int, save_every: int) -> int | None:
    """The tick a failed run cannot have got past: the one after its last captured tick's interval."""
    trace = ROOT / "target" / "sim" / label / "trace.tsv"
    if not trace.exists():
        return None
    captured = [line.split("\t", 1)[0] for line in trace.read_text().splitlines()]
    return min(int(captured[-1]) + save_every, ticks) if captured else None


def run_side_safe(side: str, label: str, run_args, mask: Path, dump: int | None = None, record: bool = False):
    try:
        folder, rows = sim_trace.run(side, label, run_args, dump=dump, mask=mask, record=record)
        return folder, rows, None
    except SystemExit as exc:
        return None, None, str(exc)


def compare_script(
    script_path: Path,
    side_a: str,
    side_b: str,
    mask_cache: MaskCache,
    timeout: int = 600,
    poison: bool = True,
    real_clock: bool = False,
    label_prefix: str = "rand",
    record_b: bool = False,
    quiet_actions: bool = False,
    both_at_once: bool = True,
) -> CompareResult:
    header, _ = sim_trace.parse_script_meta(script_path)
    zoo = header.get("zoo")
    ticks = header.get("ticks", 200)
    dt = header.get("dt", 55)
    save_every = header.get("save_every", 1)
    run_args = argparse.Namespace(
        zoo=zoo, ticks=ticks, dt=dt, save_every=save_every, poison=poison,
        real_clock=real_clock, script=str(script_path), draws=False, timeout=timeout,
    )
    mask_a = mask_cache.get(zoo, side_a)
    mask_b = mask_cache.get(zoo, side_b)

    (folder_a, rows_a, err_a), (folder_b, rows_b, err_b) = sim_trace.parallel([
        lambda: run_side_safe(side_a, f"{label_prefix}_a_{side_a}", run_args, mask_a),
        lambda: run_side_safe(side_b, f"{label_prefix}_b_{side_b}", run_args, mask_b, record=record_b),
    ]) if both_at_once else [
        run_side_safe(side_a, f"{label_prefix}_a_{side_a}", run_args, mask_a),
        run_side_safe(side_b, f"{label_prefix}_b_{side_b}", run_args, mask_b, record=record_b),
    ]
    if err_a or err_b:
        if err_a and err_b:
            return CompareResult("error", detail=f"both sides failed: A=({err_a}) B=({err_b})")
        if err_b and side_a == "vanilla" and side_b == "port":
            return CompareResult("port_failed", detail=f"port failed: {err_b}",
                                 fail_by_tick=fail_bound(f"{label_prefix}_b_{side_b}", ticks, save_every))
        return CompareResult("error", detail=f"one side failed: A=({err_a}) B=({err_b})")
    if record_b and folder_b is not None:
        sim_trace.save_record(folder_b, side_b, zoo)

    rows_act_a = (folder_a / "actions.tsv").read_text(encoding="utf-8").splitlines()
    rows_act_b = (folder_b / "actions.tsv").read_text(encoding="utf-8").splitlines()
    actions_same = rows_act_a == rows_act_b
    if not quiet_actions and not actions_same:
        sim_trace.compare_actions(folder_a, folder_b)

    shared = sorted(rows_a.keys() & rows_b.keys())
    bad = [t for t in shared if rows_a[t] != rows_b[t]]
    rng_bad = [t for t in shared if rows_a[t][0] != rows_b[t][0]]
    size_bad = [t for t in shared if rows_a[t][1] != rows_b[t][1]]
    if bad:
        return CompareResult(
            status="trace_diff",
            first_diff_tick=bad[0],
            first_rng_tick=rng_bad[0] if rng_bad else None,
            first_size_tick=size_bad[0] if size_bad else None,
            detail=f"{len(bad)}/{len(shared)} ticks differ (first tick {bad[0]}, rng {rng_bad[:1] or 'none'}, len {size_bad[:1] or 'none'})",
            folder_a=folder_a,
            folder_b=folder_b,
        )
    if not actions_same:
        return CompareResult(
            status="actions_diff",
            detail=f"actions.tsv differs ({len(rows_act_a) - 1} vs {len(rows_act_b) - 1} rows)",
            folder_a=folder_a,
            folder_b=folder_b,
        )
    return CompareResult(
        status="match",
        detail=f"{len(shared)} ticks match, {max(0, len(rows_act_a) - 1)} actions match, save {rows_a[shared[-1]][1]} bytes",
        folder_a=folder_a,
        folder_b=folder_b,
    )


def dump_divergence(
    script_path: Path,
    side_a: str,
    side_b: str,
    tick: int,
    mask_cache: MaskCache,
    timeout: int = 600,
    poison: bool = True,
    real_clock: bool = False,
) -> None:
    header, _ = sim_trace.parse_script_meta(script_path)
    zoo = header.get("zoo")
    run_args = argparse.Namespace(
        zoo=zoo,
        ticks=header.get("ticks", 200),
        dt=header.get("dt", 55),
        save_every=header.get("save_every", 1),
        poison=poison,
        real_clock=real_clock,
        script=str(script_path),
        draws=False,
        timeout=timeout,
    )
    mask_a = mask_cache.get(zoo, side_a)
    mask_b = mask_cache.get(zoo, side_b)
    (folder_a, rows_a, err_a), (folder_b, rows_b, err_b) = sim_trace.parallel([
        lambda: run_side_safe(side_a, f"rand_dump_a_{side_a}", run_args, mask_a, dump=tick),
        lambda: run_side_safe(side_b, f"rand_dump_b_{side_b}", run_args, mask_b, dump=tick),
    ])
    if err_a or err_b:
        print(f"[dump] failed: A=({err_a}) B=({err_b})", flush=True)
        return
    print(f"[dump] tick {tick} RNG: {rows_a[tick][0]} / {rows_b[tick][0]}", flush=True)
    sim_trace.compare_dumps(folder_a, folder_b, tick)


# ---------------------------------------------------------------------------
# Divergence shrinker (prefix binary search + ddmin line removal)
# ---------------------------------------------------------------------------

def is_divergence(res: CompareResult) -> bool:
    return res.status in ("trace_diff", "actions_diff")


def horizon(res: CompareResult) -> int | None:
    """Ticks past this one are not needed to reproduce the result."""
    return res.first_diff_tick if res.first_diff_tick is not None else res.fail_by_tick


def shrink_script(
    script_path: Path,
    out_path: Path,
    side_a: str,
    side_b: str,
    mask_cache: MaskCache,
    deadline: float | None,
    initial_result: CompareResult | None = None,
    timeout: int = 600,
    poison: bool = True,
    real_clock: bool = False,
) -> tuple[Path, CompareResult, int]:
    """Shrinks `script_path` to the shortest prefix and fewest lines that still diverge. A script the port fails on
    is shrunk to one the port still fails on; a candidate that only diverges is not kept.

    Returns `(out_path, best_result, steps_run)`.
    """
    header, body = read_script_parts(script_path)
    tmp_path = out_path.parent / f".{out_path.stem}_cand.txt"
    steps = 0

    def time_left() -> bool:
        return deadline is None or time.monotonic() < deadline

    def test_candidate(cand_header: list[str], cand_body: list[str]) -> CompareResult:
        nonlocal steps
        steps += 1
        write_script(tmp_path, cand_header, cand_body)
        return compare_script(
            tmp_path, side_a, side_b, mask_cache,
            timeout=timeout, poison=poison, real_clock=real_clock,
            label_prefix="shrink", quiet_actions=True,
        )

    best_header = list(header)
    best_body = list(body)
    best_res = initial_result
    if best_res is None:
        best_res = test_candidate(best_header, best_body)
        if not is_divergence(best_res) and best_res.status != "port_failed":
            print(f"[shrink] input script did not diverge ({best_res.status}: {best_res.detail})", flush=True)
            write_script(out_path, best_header, best_body)
            return out_path, best_res, steps

    port_failure = best_res.status == "port_failed"

    def reproduces(res: CompareResult) -> bool:
        return res.status == "port_failed" if port_failure else is_divergence(res)

    print(f"[shrink] starting from {len(best_body)} lines ({best_res.detail})", flush=True)

    # Step 1: Cap tick horizon to first differing tick and drop actions past it.
    if horizon(best_res) is not None and time_left():
        cap_tick = horizon(best_res)
        cand_header = set_header_value(best_header, "ticks", str(cap_tick))
        cand_body = [line for line in best_body if line_tick(line) <= cap_tick]
        if len(cand_body) < len(best_body) or cand_header != best_header:
            res = test_candidate(cand_header, cand_body)
            if reproduces(res):
                best_header, best_body, best_res = cand_header, cand_body, res
                print(f"[shrink] capped ticks={cap_tick}, {len(best_body)} lines ({best_res.detail})", flush=True)

    # Step 2: Binary search for the shortest prefix that still diverges.
    if len(best_body) > 0 and time_left():
        # Test empty body first (0 lines) in case the base zoo itself diverges.
        res0 = test_candidate(best_header, [])
        if reproduces(res0):
            best_body, best_res = [], res0
            print(f"[shrink] prefix=0 lines still diverges ({best_res.detail})", flush=True)
        else:
            lo, hi = 0, len(best_body)
            while hi - lo > 1 and time_left():
                mid = (lo + hi) // 2
                res = test_candidate(best_header, best_body[:mid])
                if reproduces(res):
                    hi = mid
                    best_res = res
                    print(f"[shrink] prefix={mid} diverges ({res.detail})", flush=True)
                else:
                    lo = mid
            best_body = best_body[:hi]
            # Tighten tick cap again if the shortest prefix diverged even earlier.
            if horizon(best_res) is not None:
                best_header = set_header_value(best_header, "ticks", str(horizon(best_res)))

    # Step 3: Delta-debugging (ddmin) to remove individual/chunk lines while keeping divergence.
    n = 2
    while len(best_body) >= 2 and time_left():
        chunk_size = max(1, len(best_body) // n)
        reduced = False
        i = 0
        while i < len(best_body) and time_left():
            cand_body = best_body[:i] + best_body[i + chunk_size:]
            res = test_candidate(best_header, cand_body)
            if reproduces(res):
                best_body = cand_body
                best_res = res
                if horizon(res) is not None:
                    best_header = set_header_value(best_header, "ticks", str(horizon(res)))
                print(f"[shrink] removed {chunk_size} line(s) -> {len(best_body)} lines ({res.detail})", flush=True)
                reduced = True
                # Keep same index i since list shrank.
            else:
                i += chunk_size
        if reduced:
            n = max(2, n - 1)
        elif n >= len(best_body):
            break
        else:
            n = min(len(best_body), n * 2)

    if tmp_path.exists():
        tmp_path.unlink()
    write_script(out_path, best_header, best_body)
    print(f"[shrink] finished in {steps} step(s): {len(best_body)} line(s) -> {out_path}", flush=True)
    return out_path, best_res, steps


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--a", choices=["vanilla", "port"], default="vanilla")
    parser.add_argument("--b", choices=["vanilla", "port"], default="port")
    parser.add_argument("--start-seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=4, help="number of seeds in the batch")
    parser.add_argument("--seeds", help="explicit comma-separated list of seeds (overrides --start-seed/--count)")
    parser.add_argument("--zoo-profile", default="auto", choices=["auto", *PROFILE_ORDER])
    parser.add_argument("--actions", type=int, default=28, help="approximate number of random actions per script")
    parser.add_argument("--dt", type=int, default=500, help="milliseconds per tick")
    parser.add_argument("--tail-ticks", type=int, default=1050, help="ticks to run past the last action")
    parser.add_argument("--save-every", type=int, default=50, help="save capture cadence in ticks")
    parser.add_argument("--no-reload", action="store_true", help="disable reload actions in generated scripts")
    parser.add_argument("--budget", type=float, default=600.0, help="wall-clock time budget in seconds for a batch or shrink")
    parser.add_argument("--timeout", type=int, default=600, help="per-process timeout in seconds")
    parser.add_argument("--no-shrink", action="store_true", help="do not shrink diverging scripts")
    parser.add_argument("--no-verify-vanilla", action="store_true",
                        help="skip vanilla-vs-vanilla check on a port divergence before shrinking")
    parser.add_argument("--shrink", help="shrink an existing script instead of running a batch")
    parser.add_argument("--generate-only", action="store_true", help="write one generated script and exit")
    parser.add_argument("--seed", type=int, default=1, help="seed for --generate-only")
    parser.add_argument("--out", help="output path for --generate-only or --shrink")
    parser.add_argument("--record", action="store_true", help="record executed functions on side B (use with --b vanilla)")
    parser.add_argument("--no-poison", dest="poison", action="store_false")
    parser.add_argument("--real-clock", action="store_true")
    parser.add_argument("--release", action="store_true")
    parser.add_argument("--no-build", action="store_true")
    parser.add_argument("--jobs", type=int, default=sim_trace.DEFAULT_JOBS,
                        help=f"games run at once (default {sim_trace.DEFAULT_JOBS}); shrinking tries one candidate at a time")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be at least 1")
    sim_trace.set_jobs(args.jobs)

    if args.generate_only:
        _, header, body = generate_script(
            seed=args.seed,
            profile_name=args.zoo_profile,
            num_actions=args.actions,
            dt=args.dt,
            tail_ticks=args.tail_ticks,
            save_every=args.save_every,
            allow_reload=not args.no_reload,
        )
        out = Path(args.out) if args.out else ROOT / "target" / "sim" / "random" / f"seed_{args.seed}.txt"
        write_script(out, header, body)
        print(f"Wrote {out} ({len(body)} actions)")
        return 0

    if zoo_running():
        sys.exit("Zoo Tycoon is already running")
    if not args.no_build and build(args.release):
        sys.exit("build failed")
    install(args.release)
    with sim_trace.preserved_ini():
        return run_batch(args)


def run_batch(args) -> int:
    work_dir = ROOT / "target" / "sim" / "random"
    work_dir.mkdir(parents=True, exist_ok=True)
    mask_cache = MaskCache(ROOT / "target" / "sim" / "random_cache", args.timeout, args.poison, args.real_clock)
    start_time = time.monotonic()
    deadline = start_time + args.budget if args.budget > 0 else None

    if args.shrink:
        in_path = Path(args.shrink)
        if not in_path.exists():
            sys.exit(f"script not found: {in_path}")
        out_path = Path(args.out) if args.out else work_dir / f"{in_path.stem}_shrunk.txt"
        shrunk, res, steps = shrink_script(
            in_path, out_path, args.a, args.b, mask_cache, deadline,
            timeout=args.timeout, poison=args.poison, real_clock=args.real_clock,
        )
        if res.first_diff_tick is not None:
            dump_divergence(shrunk, args.a, args.b, res.first_diff_tick, mask_cache,
                            timeout=args.timeout, poison=args.poison, real_clock=args.real_clock)
        return 0 if res.status == "match" else 1

    if args.seeds:
        seeds = [int(s.strip()) for s in args.seeds.split(",") if s.strip()]
    else:
        seeds = list(range(args.start_seed, args.start_seed + args.count))

    summary: list[tuple[int, str, int, str, float, str]] = []
    any_issue = False

    # Comparisons run `--jobs` seeds at a time. Shrinking and dumping share labels, so divergences are handled after,
    # one seed at a time.
    def compare_seed(seed):
        elapsed = time.monotonic() - start_time
        if deadline is not None and time.monotonic() >= deadline:
            print(f"[batch] time budget ({args.budget:.0f}s) reached after {elapsed:.1f}s; not running seed {seed}", flush=True)
            return None

        t0 = time.monotonic()
        profile, header, body = generate_script(
            seed=seed,
            profile_name=args.zoo_profile,
            num_actions=args.actions,
            dt=args.dt,
            tail_ticks=args.tail_ticks,
            save_every=args.save_every,
            allow_reload=not args.no_reload,
        )
        script_path = work_dir / f"seed_{seed}.txt"
        write_script(script_path, header, body)
        print(f"\n=== Seed {seed} ({profile.name}, {len(body)} actions, {args.a} vs {args.b}) ===", flush=True)
        res = compare_script(
            script_path, args.a, args.b, mask_cache,
            timeout=args.timeout, poison=args.poison, real_clock=args.real_clock,
            label_prefix=f"s{seed}", record_b=args.record, both_at_once=args.jobs > 1 and len(seeds) == 1,
        )
        print(f"[seed {seed}] {res.status}: {res.detail}", flush=True)
        return seed, profile, body, script_path, res, time.monotonic() - t0

    compared = sim_trace.parallel([lambda seed=seed: compare_seed(seed) for seed in seeds])
    for seed, profile, body, script_path, res, compare_secs in filter(None, compared):
        t0 = time.monotonic() - compare_secs
        note = res.detail
        status = res.status

        if is_divergence(res) or res.status == "port_failed":
            any_issue = True
            # Verify vanilla-vs-vanilla first when comparing vanilla-vs-port so vanilla noise isn't shrunk as a port bug.
            vanilla_clean = True
            if args.a == "vanilla" and args.b == "port" and not args.no_verify_vanilla:
                if deadline is None or time.monotonic() < deadline:
                    vres = compare_script(
                        script_path, "vanilla", "vanilla", mask_cache,
                        timeout=args.timeout, poison=args.poison, real_clock=args.real_clock,
                        label_prefix=f"s{seed}_vv", quiet_actions=True,
                    )
                    if vres.status != "match":
                        vanilla_clean = False
                        status = "vanilla_noise"
                        note = f"vanilla-vs-vanilla also failed: {vres.detail}"
                        print(f"[seed {seed}] VANILLA NOISE: {note}", flush=True)
                        if vres.first_diff_tick is not None:
                            dump_divergence(script_path, "vanilla", "vanilla", vres.first_diff_tick, mask_cache,
                                            timeout=args.timeout, poison=args.poison, real_clock=args.real_clock)
            if vanilla_clean and not args.no_shrink and (deadline is None or time.monotonic() < deadline):
                shrunk_path = work_dir / f"seed_{seed}_shrunk.txt"
                shrunk_path, sres, steps = shrink_script(
                    script_path, shrunk_path, args.a, args.b, mask_cache, deadline,
                    initial_result=res, timeout=args.timeout, poison=args.poison, real_clock=args.real_clock,
                )
                _, sbody = read_script_parts(shrunk_path)
                note = f"shrunk {len(body)}->{len(sbody)} lines ({steps} steps): {sres.detail} [{shrunk_path.name}]"
                if sres.first_diff_tick is not None:
                    dump_divergence(shrunk_path, args.a, args.b, sres.first_diff_tick, mask_cache,
                                    timeout=args.timeout, poison=args.poison, real_clock=args.real_clock)
            elif vanilla_clean and res.first_diff_tick is not None:
                dump_divergence(script_path, args.a, args.b, res.first_diff_tick, mask_cache,
                                timeout=args.timeout, poison=args.poison, real_clock=args.real_clock)
        elif res.status == "error":
            any_issue = True

        summary.append((seed, profile.name, len(body), status, time.monotonic() - t0, note))

    print("\n=== Batch summary ===")
    print(f"{'seed':>6}  {'profile':<26}  {'lines':>5}  {'status':<14}  {'sec':>6}  detail")
    for seed, pname, nlines, status, secs, note in summary:
        print(f"{seed:>6}  {pname:<26}  {nlines:>5}  {status:<14}  {secs:>6.1f}  {note}")
    print(f"Total elapsed: {time.monotonic() - start_time:.1f}s ({len(summary)}/{len(seeds)} seeds)")
    return 1 if any_issue else 0


if __name__ == "__main__":
    sys.exit(main())
