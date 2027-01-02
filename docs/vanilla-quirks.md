# Vanilla quirks register

Central list of behaviours in real Zoo Tycoon code that a reimplementation either **keeps** (observable, or needed for
parity with the live comparison tests) or **deliberately does not reproduce** (a crash on an unreachable path). Each entry
names the function, what vanilla does, and the decision. Source-level detail lives in the doc comment of the function
named in the entry; this file is the index. Add an entry whenever a port meets a quirk, and link it from the code comment.

Decisions: **Kept** = port reproduces vanilla exactly. **Guarded** = port adds a null/bounds guard where vanilla would
crash. **Skipped** = port omits dead or crash-only code.

This is a first sweep (grep of `quirk`, "unconditional", "null guard" and plan-doc observations); it is not exhaustive.
Many more sit in the long `habitat.rs` and `zoostatus.rs` doc comments.

## ZTTankExhibit (`openzt/src/zthabitat/tank_exhibit.rs`)

| Function | Quirk | Decision |
|---|---|---|
| `removeDeadSparkles` | Both erases (sparkle id vector, sparkle pair vector) end with an unconditional `end -= element_size`. If the match is missing, the last element is dropped instead; on an empty id vector `end` wraps below `begin`. | Kept |
| `addRandomSparkle` | RNG draw order is observable: tile index (`% tile count`) is drawn before the entity is created, rotation (`& 7`) after. A tank with no owned tiles divides by zero in vanilla. | Kept order; no-tile case Guarded (spawns nothing) |
| `addRandomSparkle` / `addWaterRipple` | A failed `findTypes` lookup caches `0`, so the lookup is retried on every call. If `addTransient` rejects the entity, it is neither removed nor tracked (leaked). | Kept |
| `addWaterRipple` | Uses the wall entity's `+0x114` position, not the tile's; the tile is only the `addTransient` argument. Entity creation result is used without a null check. | Position Kept; null create Guarded |
| `removeAllSparkles` vs `ById` | `removeAllSparkles` only runs `setIsRemoved`; `ById` and `removeWaterRipples` also run the destroy slot (`+0xcc`). | Kept |
| `setWaterLevel` | Adds ripples twice for the "no water to some water" transition (once before the write, once after). Also removes owned transients twice when draining to zero. | Kept |
| `setWaterPurity` / `loadProperties` | `loadProperties` reads `veryMurkyWaterPurity` and `extremelyMurkyWaterPurity` into the same global (`DAT_0063af0c`); nothing writes `DAT_006390b0`, which `isExtremelyMurkyWater` and `setWaterPurity` read. | Kept (do not "fix"); `loadProperties` not yet ported |
| `getMinDepth` | Despite its name it keeps the *largest* `getDepth - waterOffset` (starting from 2). | Kept |
| `checkEntitiesForDrain` | Vanilla's scenery-type check result is never used (dead). | Skipped |
| `setBaseTerrainType` | An out-of-range terrain index passes a null cell to `paintCell` (crashes vanilla). | Kept (test only uses the `tankTerrain` setting) |
| `setBaseLevel` | Reads the list sentinel for a tank with no owned tiles. | Guarded (does nothing) |
| `fill` | `fill_suppressed` (`+0x199`) stops `fill`, but nothing in the decompile corpus writes it. | Kept |
| `getCostToChangeHeight` | The OOAnalyzer `.c` drops most of the logic; the `.asm` is authoritative. The `PUSH ESI`/`POP ESI` around the vtable `+0x20` call is a register save, not an argument. | Kept (follows `.asm`) |
| `*getPos` getters | A tile with a missing gate faults in vanilla. | Guarded (`None`, out buffer untouched) |
| `ZTHabitatMgr::doShowCheck` | Dispatches through vtable `+0x2c`/`+0x30`, not the `ZTHabitat` base directly, so a tank override runs. A direct base call looked equivalent and was not. | Kept (vtable dispatch) |

## Unit movement (`openzt/src/bfunit/movement.rs`)

| Function | Quirk | Decision |
|---|---|---|
| `BFPathMove::doProgress` | A diagonal step of 24 or more (54 when `cFootprintX * cFootprintY` is over 4) by a unit that does not cut corners is limited by scaling the direction's components by `0.7072` *before* multiplying by the limit. Both truncate to zero, so the unit turns but does not move. | Kept |
| `BFPathMove::doProgress` | A step over `0x40` becomes `0x10`, not `0x40`. | Kept |
| `BFPathMove::doProgress` | Reads through a null tile when a step has to be validated from or to a tile off the map. | Guarded (step refused) |
| `BFMoveMod::load` | A type outside `1..3` dereferences the factory's null answer. | Guarded (answers false) |
| `BFMoveMod::load` | Overwrites an existing move object without freeing it. | Guarded (frees it) |

## ZooStatus (`openzt/src/zoostatus/zoostatus.rs`)

| Function | Quirk | Decision |
|---|---|---|
| `fGrantDonation` | Grants through the live `GLOBAL_ZTGameMgr`'s embedded `ZooStatus`, not `this`. Only observable on a standalone test instance. | Kept |
| `fChance` | Leaves the upper 3 bytes of `EAX` undefined (`CONCAT31`); callers test `AL` only. A full-width compare misfires. Same shape found in `createHabitat`'s `doTankCheck`/`removeIllegalEntities` reads and a codebase-wide sweep (9 more). | Kept via `util::low_byte_bool` |
| `showPrices` | Unconditional vtable calls through a possibly-null `getElement` result. | Skipped (no call when null) |
| (rating-metric branch) | Each of three branches repeats the same vtable `+0x1c` type check immediately after the first; always true on every reachable path. | Skipped |

## ZTMaint (`openzt/src/ztmaint.rs`)

| Function | Quirk | Decision |
|---|---|---|
| `findFenceToFixOnTile` | Known vanilla crash: repairing a fence on a map-edge tile faults, because the neighbour tile's edge slot is read without a null check (`BFMap::getNeighbor` has no neighbour there). Seen live at `0x4a1ffe` in the real body. | Guarded (the edge tile's own fences are still considered; only the missing neighbour's far-side slot is skipped). Not compared against vanilla, which cannot run on such tiles. |
| `isTargeted` / `setNewTask` | Both walk vanilla lists (world entity list, maintenance task pool) through raw sentinel pointers; `setNewTask` keeps scanning after an unlink, so a task queued twice is unlinked twice. | Kept |
| `ZTMaintTaskPool::listen` | The `0x272e` event returns early without freeing the event vector. | Kept (`listen` is not ported) |

## ZTHabitat (`openzt/src/zthabitat/habitat.rs`)

| Function | Quirk | Decision |
|---|---|---|
| `getOutermostTank` | Dereferences the neighbour's vtable even when `getGateTileOut` found no tile. | Guarded (returns current tank) |
| neighbour walk with boundary pairs | `getGateTileOut` is called on a resolved neighbour with no null guard; a pair can resolve to no habitat (null second tile, unowned tile). | Guarded (skip the pair) |
| animal destination habitat scan | Dereferences both habitat-grid levels unconditionally (UB for out-of-range). A null target habitat matches a portal. | Guarded (bounds-checked read) |
| `recalculateCharacteristics` phase 3 | Computes a running min/max tank water level that is never read. A call that looks like a final `return` (`FUN_004469ba`) is really a relocated continuation of the same function (hot/cold splitting). | Skipped (min/max); continuation must be threaded through when later phases are ported |
| `recalculateCharacteristics` scenery pass | `adv_ptr` contribution is *additional* to the entity-slot scan, not an alternative (jumps into the loop entry). Only the `+0x11c > 0` flag feeds the `iVar31` increment. | Kept (`.asm` confirmed) |
| `addToBuildingList` caller | Merge from amphibious neighbours is unconditional, not tank-only. Easy to misread from the `.c`. | Kept |
| food-target occupant read | Dereferences the occupant with no null guard. | Guarded |
| `ZTHabitat::save` | Reads the entrance tile unguarded. | Left as vanilla ("dead in practice") |
| `PoolAlloc::deallocate(NULL, 0)` | Not harmless; the `create_edge_pairs` load hang came from porting a free as unconditional. Check the `.asm` for `TEST`/`JZ` first. | Kept (guard as vanilla) |

## Other

| Area | Quirk | Decision |
|---|---|---|
| `ZTShowScriptMgr` trick-list walk | `+0x1ac` list needs a second pointer indirection (a dummy head), not an embedded sentinel. | Kept |
| `ZTShowInfo` constructor / `addScript` | Dereferences `GLOBAL_ZTAIMgr`/`ZTGameMgr` unconditionally on a first insert. Not a vanilla bug in a running game; crashes only in the test harness's stripped boot. | Kept (see the test comments in `tests/ztshow.rs`) |
| `ztshowstate` (`generated.rs` `ZTSHOW_STATE`) | Entry is really `ZTShow`'s destructor and needs a `ZTShow*`. | Surfaced to generator, not hand-edited |
| `ztgamemgr_menumusichandler` (`MENU_MUSIC_HANDLER_0`) | Destructor-shaped entry belongs to the enclosing class and adjusts `this`. | Surfaced to generator |
| `generated.rs` pointer-as-integer params | Some regenerated signatures take pointers as `u32`/`i32`; ABI-identical, cast at the call site. | Kept |
| `BFEntity` vtable `+0xa8`/`+0xcc` | `setIsRemoved(bool, bool)` and destroy; callers pass `(1, 0)` and `(0)` as 32-bit stack args. | Kept |
| C runtime small-block heap (`msvc_crt::sbh_alloc_new_region`, `0x4ab8c9`) | Growing the region table with `HeapReAlloc` leaves the cached scan and deferred-region pointers aimed at the old table; faults only when the new region then fails to allocate. | Not patched; see [crt-small-block-heap-region-table.md](crt-small-block-heap-region-table.md) |
| Entity and exhibit naming (`createName`, `setName`, `loadFile`, `BFEntity::load`, `ZTHabitatMgr::nameLoadedHabitats`) | Vanilla never records whether the player renamed an entity or exhibit. All UI rename handlers (`changeHabitatName`, `changeAnimalName`, `changeStaffName`, `changeGuestName`, `changeCBuildingName`, `changeNCBuildingName`, `changeFilterName`, `changeHeliName`) and `ZTHabitatMgr::nameHabitat` only call `setName`, which overwrites the name string (`BFEntity +0x108` / `ZTHabitat +0x154`), and neither `BFEntity::save` nor `ZTHabitat::save` writes a renamed flag. Default names come from the seven `createName` overrides: `BFEntity::createName`/`ZTScenery::createName` (`loadString(type->getNameID())`), `ZTUnit::createName`/`ZTBuilding::createName` (same, plus `" "` at `0x00639110` and ungrouped `bfinternat::getNumberText(count, false)` when `type + 0x5b` is set), `ZTGuest::createName` (`loadString(0x2523)` plus optional `" "` and number, falling back to `BFEntity::createName`), `ZTFood::createName` (`0x1932 + fullness` formatted into `type->getNameID()`), and `ZTHabitat::createName` (`"World"` for the world habitat, else `loadString(0x1840\|0x1841\|0x1842)` plus `" "` and number; `ZTHabitat::setName` and `nameLoadedHabitats` also copy the exhibit name onto its entrance gate fence). On load, `loadFile` sets `DAT_00638618` (`ZTApp + 0x4d0`) to `saved_lang_id == current_lang_id`, and both `BFEntity::load` and `nameLoadedHabitats` discard all saved names when it is `0`. | Kept in vanilla mode; under `experimental`, `save_trailer`'s optional `NAME` section records non-default entity/exhibit names so they survive language changes (and saves without `NAME` keep all saved names across languages). |

## Process notes

- A narrow live test passing does not rule out an undefined-upper-bytes bug; see the `CONCAT31` rule in `AGENTS.md`.
- Where a quirk crashes vanilla only on an unreachable path, prefer a guard plus a comment ("dead in practice") over a
  byte-exact reproduction, and say so in the entry.
- Quirks found by reading the `.asm` against the `.c` (Stage 3 `getCostToChangeHeight`, Stage 4 `setWaterLevel`) are the
  most common source; the OOAnalyzer `.c` can drop branches or mislabel continuations.
