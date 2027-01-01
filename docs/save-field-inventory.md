# Save field inventory

Every field a zoo save holds: its offset in the vanilla object, size, name, and the save versions that carry it. Each
table is in write order.

## Contents, in the order of the file

| Part | Section |
|---|---|
| magic, version, language, expansion | File header |
| habitats and tanks, with the show info of show tanks | Habitats and tanks; Shows |
| show scripts and the show id counter | Shows |
| entity id counter, map tiles, entity records, scenario manager, unit counters | World manager |
| the data of each entity record | `ZTAnimal`, `ZTUnit`, `BFUnit`, `BFEntity`, `ZTGuest`, Staff classes, World objects |
| game manager and zoo status | Game manager and zoo status |
| thoughts | Thoughts |
| AI manager and its events | AI manager and events |
| research, awards, marketing, cheat names | Research, awards, marketing and cheat names |
| play time | Play time |

"Load order and version gates" gives the order `load` reads these in, which differs for some versions.

## Status column

| Status | Meaning |
|---|---|
| named | a vanilla reader or writer shows what the field is |
| unused | saved, and no vanilla reader other than save and load was found |
| never set | has a reader, but no vanilla writer of a non-zero value other than load was found |

"Load" is the stream version from which `load` reads the field. Some sections check versions against the decompiled
`load` and others take them from the port; each says which.

The write order, offset and size of every field are checked against the vanilla save functions.

## How fields are surveyed

`ScanFieldAccess.java` (in `~/ghidra_scripts`, outside the repository) is a read-only Ghidra script that lists the
instructions whose memory operand has one of the given displacements, in functions whose full name matches a regex.
Arguments: `<name regex> <hex offset>...`. `ScanFieldAccessToFile.java` takes an output file instead of the regex and
searches every function.

Ghidra prefixes most methods with `OOAnalyzer::`, so the regex must not be anchored at the start. A class-name regex
misses free functions such as `updateInfo`, so an **unused** status is only complete after a scan of every function
(regex `.*`). A common offset such as `+0x14` gives too many hits for that, so those were scanned in the class's methods,
their direct callers and the functions that reference its global, with each hit attributed by hand. How the fields
marked unused or never set have been scanned:

| Fields | Scan |
|---|---|
| animal, behaviour call, behavior set, function call and guest fields, `ZTUnit+0x220`, the habitat guest counts, event `+0x1a` | every function |
| staff `+0x288`, `+0x298`, `+0x2a0` of keepers, maintenance workers and guides, building `+0x1a4` | every function |
| show `+0x14`, show state `+0x04`, show script `+0x08`, `ZooStatus+0x50`, `+0x54` | methods, callers and users of the global |

The scan does not see computed offsets, bulk copies, a wider access that starts at a lower offset, or a read relative to
another base pointer. **unused** is subject to that. The decompiler can also show a field as an indexed access on a
smaller class: animal `+0x374` appears as `[2].field_0xcc` of a `BFEntity`.

The accessors of the animal fields also come from the constructor (`0x00453cc6`) and `initStatusVars`.

## File header (`saveGame`, `0x004769ac`; `loadFile`, `0x00453000`)

| Size | Content | Load |
|---|---|---|
| 4 | `TZFB` | all |
| 4 | save version, `0x6a` | all |
| 4 | language id (`DAT_00638614`) | `0x45` |
| 4 | expansion id | `0x52` |

`loadFile` rejects a wrong magic, a version below `0x26` or above `0x6a`, each with its own error. A language id that
is missing or 0 counts as `0x409`, and entity and exhibit names are kept only when it matches the running language.
`saveGame` removes transient entities before the world save, puts the tank-owned ones back, and deletes the file if a
write failed. It ignores the result of `fclose`.

## Load order and version gates (`ZTWorldMgr::load`, `0x00452e13`)

| Part | Read when the version is |
|---|---|
| four dropped words, before everything | `7` to `10` |
| habitats | all |
| thoughts, before the world | `0xb` to `0x1d` |
| show manager, before the world | `0x61` and up |
| world, game manager | all |
| thoughts, after the world | `0x1e` and up |
| AI manager, research | `0x23` and up |
| awards | `0x3b` and up |
| marketing | `0x3c` and up |
| show manager, after marketing | `0x59` to `0x60` |
| cheat names | called for all; see "Research, awards, marketing and cheat names" |
| play time | `0x3a` and up |

## Habitats and tanks

`ZTHabitatMgr::save` writes the first part of the world data: a header, one record per exhibit and a counter. The world
habitat (`ZTHabitatMgr+0x18`) is not in the exhibit array, so it has no record.

`load` does not rebuild habitats from these records. It parses them into `0x128`-byte records, and `nameLoadedHabitats`
applies each to the habitat that the world load has put on the record's seed tile. Load versions are checked against the
decompiled `ZTHabitatMgr::load`.

### `ZTHabitatMgr::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| (world) | 4, 4 | map size, loaded into `+0x8` and `+0xc` (`ZTWorldMgr::load` sizes the map and megatiles from it) | named | all |
| (tile) | 4, 4 | zoo entrance tile x, y, `+0x10` and `+0x14` (`ZTScenery::addToMap` sets it, `getZooEntranceTile` reads it) | named | all |
| | 4 | exhibit count | named | `0xd` |
| | | that many habitat records | | `0xd` |
| `+0x68` | 4 | next exhibit number, used in a new exhibit's default name (`ZTHabitat::createName`); `load` reads it, then sets 1 | named | `0x40` |

`save` takes the map size from `ZTWorldMgr`, not from `+0x8` and `+0xc`, and the entrance position from the tile
`getZooEntranceTile` returns. `createWorldHabitat` is also given all four manager fields. The readers come from a
decompile of every `ZTHabitatMgr` method and every function that references the manager global.

### Habitat record (`ZTHabitat::save`)

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x40` | 4, 4 | seed tile: x, y of the first owned tile | named | all |
| `+0x154` | string | exhibit name; applied only when `BFApp+0x4d0` is set | named | all |
| `+0x8c` | 4, 4 | entrance (gate) tile x, y; `-1, -1` for none | named | `0x15` |
| `+0x90` | 4 | entrance rotation | named | `0x15` |
| `+0xfc` | 4, float | donations this month (`acceptDonation`; the panel) | named | `0x22` |
| `+0x100` | 4, float | donations last month (`enterNewMonth`) | named | `0x22` |
| `+0x104` | 4, float | total donations (`acceptDonation`) | named | `0x22` |
| `+0x108` | 4, float | upkeep this month (`ZTGoalPuttingFood::complete`, `ZTGoalHealingAnimal::complete`) | named | `0x22` |
| `+0x10c` | 4, float | upkeep last month | named | `0x22` |
| `+0x110` | 4, float | total upkeep | named | `0x22` |
| `+0x114` | 4 | guests visited this month (port `unknown_u32_2`) | never set | `0x22` |
| `+0x118` | 4 | guests visited last month (port `unknown_u32_3`) | never set | `0x22` |
| `+0x11c` | 4 | total guests visited (port `unknown_u32_4`) | never set | `0x22` |
| `+0x120` | 8 | date created (`getPopularity`; the panel) | named | `0x22` |
| `+0x128` | 8 | total time guests have viewed it (port `unknown_nt_time`) | named | `0x25` |
| `+0xec` | 4 | time last serviced (`setTimeLastServiced`, `needsService`) | named | `0x53` |
| | 1 | is a tank | named | `0x55` |
| | 1 | has show info | named | `0x5a` |
| | | show info, when flagged (see the show sections) | | `0x5a` |

The three guest counts are shown by `refillHabitatInfo` and rotated by `enterNewMonth`, but a scan of every function
found no vanilla increment. The names are from the macOS `setGuestsVisited`, `getGuestsVisited` and `tallyGuests`, whose
fields sit `0x14` higher.

`+0x128` is a 64-bit sum of viewing durations: `ZTGoalGawk::leftVA` adds to it (macOS `increaseTimeViewed`), and
`getPopularity` divides it by the exhibit's age. It is zeroed when the exhibit has no animals
(`recalculateCharacteristics`), and load restores it only when the exhibit has animals.

Versions below `0x15` have no entrance. Below `0x22` the nine values from `+0xfc` are zeroed and the creation date is
today; below `0x25` the viewing time is set to today's date value, which looks like a vanilla bug; below `0x53` the
service time is zeroed.

### Tank record (`ZTTankExhibit::save`)

It follows the habitat record.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x184` | 4 | tank height (`setTankHeight`) | named | `0x55` |
| `+0x188` | 4 | water level (`setWaterLevel`) | named | `0x55` |
| `+0x198` | 1 | filled (`fill`, `drain`); 1 below `0x58` | named | `0x58` |
| `+0x18c` | 4 | current water type (`isRightSalinity`, `setSalinity`) | named | `100` |
| `+0x190` | 4 | pending water type, taken over once drained (`setSalinity`, `update`) | named | `100` |
| `+0x1a8` | 4 | water purity (`setWaterPurity`) | named | `100` |

Below version `100` all of the last three load as 100, the two water types included.

## Shows

Show info is written inside a show tank's habitat record. `ZTShowMgr::save` writes the second part of the world data:
the show scripts and the show id counter. The saved `ZTShow` and `ZTShowState` are part of show info.

Field names with a macOS symbol come from accessors there. macOS offsets are `0x8` higher for show info and `0xc`
higher for the per-species record; show and show state offsets are the same.

### `ZTShowInfo::save`, in write order

"Load" versions are checked against the decompiled vanilla `load` functions. Habitat load reads show info only from `0x5a`.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x68` | 4 | show frequency, `-1` for never (`setShowFrequency`) | named | all |
| `+0xa4` | 4 | index of the next species to perform (`incrementShowIndex`) | named | all |
| `+0x50` | 4, then 4 each | species type ids with a show (`addShow`, `removeShow`) | named | all |
| `+0x44` | 4, then a record each | per-species records, see below | named | all |
| `+0x5c` | 4, then an event each | pending events (`BFEvent`, see the AI manager section) | named | `0x61` |
| `+0x6c` | 4 | AI clock time of the next show (`getNextScheduledTime`) | named | `0x61` |
| `+0x70` | 2 | show info id (`setShowInfoID`) | named | `0x61` |
| `+0x88` | 4, float | show upkeep this month (the grandstands'; `update`) | named | `0x69` |
| `+0x8c` | 4, float | show upkeep last month (`enterNewMonth`) | named | `0x69` |
| `+0x90` | 4, float | total show upkeep | named | `0x69` |
| `+0x94` | 4, float | receipts this month (`incrementReceipts`) | named | `0x6a` |
| `+0x98` | 4, float | receipts last month | named | `0x6a` |
| `+0x9c` | 4, float | total receipts | named | `0x6a` |
| `+0x7c` | 4 | attendance this month (`incrementAttendance`) | named | `0x6a` |
| `+0x80` | 4 | attendance last month | named | `0x6a` |
| `+0x84` | 4 | total attendance | named | `0x6a` |
| `+0x04` | | the embedded `ZTShow`, see below | | |

The show panel (`updateStats`) displays the last nine values. Below `0x6a` the receipts and attendance are rebuilt from
the per-species records. Below `99` a list of 8-byte entries after the species ids is dropped.

### Per-species record, a node of the map at `+0x44`

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x10` | 4 | species type id (the map key) | named | all |
| `+0x1c` | 2 | current show script id | named | all |
| `+0x1e` | 2 | pending script id, taken over once the running show ends (`addScript`) | named | `99` |
| `+0x24` | 4, float | ticket price (`getAdmission`, `setAdmission`) | named | `99` |
| `+0x28` | 4, float | receipts this month | named | `99` |
| `+0x2c` | 4, float | receipts last month | named | `99` |
| `+0x30` | 4, float | total receipts | named | `99` |
| `+0x34` | 4 | attendance this month | named | `99` |
| `+0x38` | 4 | attendance last month | named | `99` |
| `+0x3c` | 4 | total attendance | named | `99` |
| `+0x40` | 8 | date the species' first script was added (`getMonthsOperating`) | named | `99` |

Below `99` the price and the money and attendance fields are 0, the date is today, and the pending id stays `0xffff`
(from the record's constructor).

### `ZTShow::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x04` | 2 | show script id (`setShowScriptID`) | named | `0x61` |
| `+0x06` | 2 | show info id (`setShowInfoID`); load looks up `+0x10` from it | named | `0x61` |
| `+0x08` | 4 | performing species type id (`setShowUnitTypeID`) | named | `0x61` |
| `+0x0c` | 4 | keeper type id (`setShowUnitTypeID`) | named | `0x61` |
| `+0x14` | 4 | none; `init` zeroes it | unused | `0x61` |
| `+0x18` | | the embedded `ZTShowState`, see below | | |

Version `0x65` alone has one more byte at the end, which is dropped.

### `ZTShowState::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x04` | 2 | none; `init` zeroes it | unused | `0x61` |
| `+0x06` | 1 | ready: the show has been announced (`getReady`) | named | `0x61` |
| `+0x07` | 1 | started (`getStarted`) | named | `0x61` |
| `+0x08` | 1 | stopped (`getStopped`) | named | `0x61` |
| `+0x0c` | 4 | AI clock when the show started (`ZTShow::start`) | named | `0x61` |
| `+0x10` | 4 | tricks scored (`doTrickEvent`, `calculatePercentAdjustment`) | named | `0x61` |
| `+0x14` | 4 | satisfaction possible (`doTrickEvent`, `calculateSatisfactionPercent`) | named | `0x61` |
| `+0x18` | 4 | satisfaction earned, likewise | named | `0x61` |
| `+0x20` | 4, then a state each | number of script states; the port writes the count of the map at `+0x1c` | named | `0x61` |

The two unused fields, here and at `ZTShow+0x14`, were scanned in the show classes, the show UI and every other direct
caller of a `ZTShow`, `ZTShowInfo` or `ZTShowState` method (`ScanShowCallers.java`); none reads them.

### `ZTShowScriptState::save`, in write order

One per performing unit.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x04` | 2 | show script id | named | `0x61` |
| `+0x08` | 4 | unit id | named | `0x61` |
| `+0x0c` | 2 | trick index, `0xffff` for none | named | `0x61` |
| `+0x0e` | 1 | trick over (`doCurrentItem`, `abortCurrentItem`; port `flag_a`) | named | `0x61` |
| `+0x0f` | 1 | not scored: set on abort (`doTrickEvent`; port `skip_scoring`) | named | `0x61` |
| `+0x10` | 1 | trick announced (`prepareCurrentItem`; port `flag_c`) | named | `0x61` |
| `+0x11` | 1 | unit in place to perform (set by the handler of event `0x2725`; port `flag_d`) | named | `0x61` |
| `+0x12` | 1 | trick call done (`doCurrentItem`; port `trick_done`) | named | `0x61` |
| `+0x13` | 1 | unit through its script (`run`, `isShowScriptDone`; port `flag_f`) | named | `0x61` |

### `ZTShowMgr::save`, in write order

`ZTShowScriptMgr::save` writes the scripts and its counter, then the show id counter follows. The port keeps the
scripts in a Rust store; offsets below are those of the vanilla objects. Load versions are checked against vanilla.

| Where | Size | Name | Status | Load |
|---|---|---|---|---|
| script map | 4 | script count, then the scripts | named | `0x59` |
| `DAT_0063e484` | 2 | script id counter (`ZTShowScriptMgr::makeID`) | named | `0x61` |
| `DAT_0063e480` | 2 | show info id counter (`ZTShowMgr::makeID`) | named | `0x61` |

Each script (`ZTShowScript`, loads from `0x59`):

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x04` | 2 | script id | named |
| `+0x08` | 4 | none; the constructor and `init` set `-1` (port `sentinel`) | unused |
| `+0x0c` | 4 | species type id; `addItem` takes only items of this species | named |
| `+0x10` | 4, then items | item count and the items | named |

Each item (`ZTShowScriptItem`). The config key is the one `ZTShowScriptItem::load` reads from the trick's section.

| Offset | Size | Config key or meaning | Load |
|---|---|---|---|
| `+0x04` | 1 | `defaultavailable` | `0x59` |
| `+0x05` | 1 | `visible` | `0x59` |
| `+0x06` | 2 | `id`, the trick id | `0x59` |
| `+0x08` | 4 | species type id, set by the constructor (port `item_type`) | `0x59` |
| `+0x0c` | 4 | `type`; `doTrickEvent` does not score type 3 (port `sentinel`) | `0x59` |
| `+0x10` | string | `name` | `0x59` |
| `+0x1c` | string | `anim` | `0x59` |
| `+0x28`, `+0x34` | strings | `keeperpretrick`, `keeperposttrick` | `0x59` |
| `+0x40` | 4 | `building` | `0x59` |
| `+0x44` | 4 | `complexity` | `0x59` |
| `+0x48` | 1 | `returntokeeper` | `0x59` |
| `+0x4c` | 4 | `satisfaction` | `0x59` |
| `+0x50` | 4 | `satisfactiondelta` | `0x59` |
| `+0x54` | 4 | current satisfaction (`recalcShowStats`; starts at `satisfaction`) | `0x59` |
| `+0x58` | 4 | `minimumdepth` | `0x59` |
| `+0x5c`, `+0x60` | 4, 4 | `normalHelpID`, `grayedHelpID` | `0x67` |
| `+0x64`, `+0x70` | strings | `normalIcon`, `grayedIcon` | `0x67` |

## World manager

`BFWorldMgr::save` (`0x00477b4e`) writes the parts below in order. The layouts and load versions are checked against the decompiled save and load functions.

| Part | Size | Content |
|---|---|---|
| entity id counter | 4 | `DAT_00638738` (see "The entity id counter" below) |
| map tiles | 10 each | every tile, row by row |
| entity records | 4, then records | entity count and records |
| `BFUIMgr` participants | 0 | each participant's own save; the list is always empty in vanilla |
| scenario manager | 4, or more | see below |
| unit counters | 4, then entries | see below |

### Map tiles (`BFTile::save`, `0x00479975`)

The map size is not written here: it is in the `ZTHabitatMgr` header, earlier in the save. The layout is the same in
every version. `load` clears each tile before reading it.

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x3c` | 4 | elevation, the base height of the tile's corners (`getCornerElevation`) | named |
| `+0x81` | 1 | slope: each corner's height above the base, two bits each (`setCornerElevation`) | named |
| `+0x80` | 1 | terrain type | named |
| `+0x82` | 4 | edge flags: four two-bit fields in one byte, written as a word with their order reversed | named |

Among the fields not saved are the owner (`+0x88`), the in-zoo flag (`+0x83`) and the saved path word (`+0x4c`); `clear`
resets the last two.

### Entity records

| Size | Content | Load |
|---|---|---|
| string | class name, from the type's `getClass` | all |
| string | type name (type `+0x98`) | all |
| string | subtype name (type `+0xa4`) | all |
| 4 | length of the entity data in bytes | `0x46` |
| | the entity's own save (the class sections below) | all |

A string is a 4-byte length, then the bytes; 4096 bytes or more fails the save or load.

`load` finds the type by the three names, then by `building`, `building` and the subtype. With no type, it skips the
record by its length from `0x46` and fails below that. The length is used for nothing else, so a record that loads must
read exactly what was written. An entity of a transient type, found by its three names, is loaded and then deleted.

### Scenario manager (`BFScenarioMgr::save`, `0x0047a6e2`)

With no scenario path this is one zero word. Otherwise:

| Offset | Size | Content | Load |
|---|---|---|---|
| | 4 | length of the rest of this block | all |
| `+0x24` | 4, then bytes | scenario file path | `0x33` |
| | 4 | length of the goal states | `0x33` |
| `+0x34` | 4 each | each goal's state, in the order the scenario file builds them | `0x33` |

A state is 0 pending, 1 complete, 2 failed or 3 timed out; other values load as 0. A simple goal and the timer write one
word. A group or chain writes its own word, then each child's (its state is read from `0x56`). Goals the save does not
cover load as pending.

Below `0x33` the first word is the path length, the path follows, and no goal state is saved. A manager that is not
running (`+0x30` is 0) skips the block on load.

Goal states are matched by position only: if the scenario file's goal list changes, saved states go to other goals.

### Unit counters (`DAT_0063e260`)

A count, then for each entry a codename string and a 4-byte count, in byte order of the codenames. These count the units
of each codename (`BFEntityType::getUnitCount`). Reading a name creates it with 0, so zero entries are written; `load`
drops them. The port keeps the map in a Rust store (`counter_map`).

### The entity id counter

`DAT_00638738`, the 4 bytes `BFWorldMgr` saves before the map tiles, is the entity id counter. `BFEntity::init` reads it,
and `load` renumbers the entities of versions below `0xb` from it.

## `ZTAnimal::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x2a8` | 4 | happiness | named | all |
| `+0x2b0` | 4 | hunger | named | all |
| `+0x2b8` | 4 | health | named | all |
| `+0x2c0` | 4 | tiredness (tranquillising sets it to the type maximum) | named | all |
| `+0x3a7` | 1 | sick | named | all |
| `+0x3a8` | 1 | sleeping | named | all |
| `+0x3a9` | 1 | eating | named | all |
| `+0x3aa` | 1 | angry | named | all |
| `+0x3ab` | 1 | none | unused | all |
| `+0x378` | 4 | keeper count, compared with the type requirement (`doKeeperCheck`); vanilla only writes 1 | never set | all |
| `+0x390` | 1 | none | unused | all |
| `+0x2d0` | 4 | none | unused | all |
| `+0x2d4` | 4 | hunger gain multiplier (`doHungerCheck`) | named | all |
| `+0x2d8` | 4 | rest gain multiplier (`doSleepCheck`) | named | all |
| `+0x2dc` | 4 | none | unused | all |
| `+0x2e0` | 4 | happiness drain multiplier (`doConditionals`) | named | all |
| `+0x26c` | string | gender text, `"Male"` or `"Female"` | named | all |
| `+0x278` | string | none; `initStatusVars` sets it empty | unused | all |
| `+0x2f4` | 4 | hunger check countdown | named | `5` |
| `+0x2f8` | 4 | health check countdown | named | `5` |
| `+0x300` | 4 | sleep check countdown (`ZTGoalTranqAnimal::complete` zeroes it) | named | `5` |
| `+0x308` | 4 | angry neighbour check countdown (`doOtherCheck`; also read by `doHabitatCheck`) | named | `5` |
| `+0x30c` | 4 | keeper check countdown | named | `5` |
| `+0x310` | 4 | pressure countdown | named | `5` |
| `+0x314` | 4 | habitat check countdown | named | `5` |
| `+0x318` | 4 | bored check countdown | named | `5` |
| `+0x324` | 4 | social check countdown | named | `5` |
| `+0x328` | 4 | reproduce check countdown | named | `5` |
| `+0x334` | 4 | none; never initialised | unused | `5` |
| `+0x338` | 4 | none; never initialised | unused | `5` |
| `+0x33c` | 4 | message countdown | named | `5` |
| `+0x2c8` | 4 | dirt counter (`putDownDirt`) | named | `0xe` |
| `+0x39c` | 1 | keeper has arrived | named | `0x10` |
| `+0x39e` | 1 | food not found: the next failed search complains (also set by `stopEating`) | named | `0x10` |
| `+0x3a3` | 1 | escaped | named | `0x12` |
| `+0x304` | 4 | escaped check countdown | named | `0x13` |
| `+0x3a4` | 1 | chasing | named | `0x16` |
| `+0x3a5` | 1 | caught (set by `ZTGoalChase::fCaught`) | named | `0x16` |
| `+0x2e4` | 4 | target unit id: prey, playmate or chase target (`ZTGoalChase::init`) | named | `0x16` |
| `+0x32c` | 4 | baby to adult countdown | named | `0x1f` |
| `+0x330` | 4 | reproduction cooldown: counts up to the type limit, zeroed by a birth | named | `0x1f` |
| `+0x2e8` | 4 | mate id | named | `0x1f` |
| `+0x288` | 8 | date it last finished eating (`doConditionals`); the animal panel shows how long ago (`updateInfo`) | named | `0x21` |
| `+0x290` | 8 | date it last woke (`doSleepCheck`); the animal panel shows how long ago (`updateInfo`) | named | `0x21` |
| `+0x39f` | 1 | seeking keeper food | named | `0x23` |
| `+0x3a0` | 1 | read, but vanilla only ever writes 0 | never set | `0x23` |
| `+0x2ec` | 4 | parent's mate id, set at birth; read by `fGetMate` | named | `0x29` |
| `+0x2f0` | 4 | parent id, set at birth; read by `fGetMate` | named | `0x29` |
| `+0x348` | 4 | mate wait | named | `0x2b` |
| `+0x34c` | 4 | death countdown | named | `0x2b` |
| `+0x350` | 4 | none; never initialised; load discards the value | unused | `0x2b` |
| `+0x3a6` | 1 | dying | named | `0x2b` |
| `+0x39d` | 1 | death has arrived | named | `0x2c` |
| `+0x320` | 4 | water check countdown | named | `0x2e` |
| `+0x391` | 4 | has escape info | named | `0x2f` |
| escape record | 32 | see below; only while `+0x391` is set | named | `0x2f` |
| `+0x354` | 4 | boxed check countdown | named | `0x34` |
| `+0x374` | 4 | id of the staff member coming to capture it (`ZTStaff::foundEscapedAnimal`; `doneCapture` and `box` zero it) | named | `0x34` |
| `+0x393` | 1 | tranquillised (`ZTGoalTranqAnimal::complete`; cleared on waking) | named | `0x34` |
| `+0x394` | 1 | boxed | named | `0x34` |
| `+0x3a1` | 1 | wants water | named | `0x36` |
| `+0x3a2` | 1 | drinking | named | `0x39`, `0x3d`+ |
| `+0x3b0` | 1 | rampaging | named | `0x4c` |
| `+0x358` | 4 | zero health ticks | named | `0x4d` |
| `+0x35c` | 4 | rampage counter | named | `0x4d` |
| `+0x3b1` | 1 | targeting a building | named | `0x4e` |
| `+0x395` | 1 | egg | named | `0x4f` |
| `+0x398` | 4 | egg timer | named | `0x4f` |
| `+0x360` | 4 | breath | named | `0x57` |
| `+0x364` | 4 | breath check countdown | named | `0x57` |
| `+0x3b4` | 8 | home gate tile, as two coordinates | named | `0x65` |

The `ZTUnit::save` fields follow.

"Load" is the stream version from which `ZTAnimal::load` reads the field, checked against its decompile. Besides the
table:

- Below `0x10` one byte is read into the removed flag, `+0x13c`, after `+0x3aa`.
- From `5` to `0x35`, one dword is read and dropped between `+0x334` and `+0x338`.
- A loaded `+0x3a3` adds the animal to the escaped list (`DAT_00638fb0`).
- `+0x348` is clamped to `DAT_00639454 - 1`, and `+0x34c` to the type's `+0x384` less 1.
- The habitat cache `+0x388` and the eat context `+0x38c` are zeroed for every version.
- A failed read returns early, without `ZTUnit::load`, after the escape record's words and after the gate tile.

### Escape record, pointed to by `+0x384`

16 bytes. `pickRandomDest` copies it from the habitat's per-species escapability tree (habitat `+0x16c`), and
`evaluateEscape` fills it in. Sizes are in the record; the stream holds four bytes for each tile coordinate and flag.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x4` | 4, saved as x, y | tile the escape starts from (`evaluateEscape`; `intoNewTile` runs the reached handler there) | named | `0x2f` |
| `+0x8` | 4, saved as x, y | destination tile (`evaluateEscape`, `intoNewTile`) | named | `0x2f` |
| `+0xc` | 4 | escape kind: `1` jump, `2` climb, `3` break the fence, `4` exit tank | named | `0x2f` |
| `+0x1` | 1 | start tile reached (`setReachedEscapeTile`) | named | `0x2f` |
| `+0x2` | 1 | the destination is the path step itself, not the tile across the fence (`evaluateEscape`); `intoNewTile` then runs the transition handler on the destination too | named | `0x2f` |
| `+0x3` | 1 | fence broken (`breakEscapeFence`) | named | `0x51` |

The stream order is the two tiles, `+0xc`, then `+0x1`, `+0x2`, `+0x3`. `+0x0` (the species can escape; cleared when
the path search fails) is not saved, and load sets it to 1. A tile outside the map loads as none.

## Animal flag bytes: who sets and clears them

`clearGoal` zeroes `+0x39f`..`+0x3a2`, `+0x3a4` and `+0x3a5`; `initStatusVars` zeroes all of them.

| Offset | Set by | Also cleared by |
|---|---|---|
| `+0x39c` | `setKeeperArrives` | `doConditionals` |
| `+0x39d` | `ZTHabitat::triggerDeathArrived` | `doConditionals` |
| `+0x39e` | `doHungerCheck`, `stopEating(param)` | `fEat` |
| `+0x39f` | `doHungerCheck` | `doHungerCheck`, `ZTGoalKeeperFood::decide` |
| `+0x3a0` | none | `doHungerCheck` |
| `+0x3a1` | `doBoredCheck` | `ZTGoalDrinkWater::decide`, `doHungerCheck`, `setEscaped` |
| `+0x3a2` | `ZTGoalDrinkWater::complete` | `doHungerCheck`, `setEscaped` |
| `+0x3a3` | `setEscaped` | `setEscaped` |
| `+0x3a4` | `doBoredCheck`, `doEscapedCheck` | `stopChase`, `updateGoals`, `abortGoal`, three goal `init`s |
| `+0x3a5` | `ZTGoalChase::fCaught` | `fCaught`, `stopChase`, `ZTUnit::releasePredator` |
| `+0x3a6` | `doReproduceCheck` (old age), `setDying` | `setDying` |
| `+0x3a7` | `doHealthCheck`, `updateStatusVariables` | `setMaxHealth` |
| `+0x3a8` | `doSleepCheck` | `doSleepCheck`, `stopEverything` |
| `+0x3a9` | `fEat` | `stopEating`, `doHungerCheck` |
| `+0x3aa` | `updateStatusVariables` | `updateStatusVariables` |
| `+0x3b0` | `doEscapedCheck` (logs "Rampaging") | `doEscapedCheck`, `doAmbientAnims` |
| `+0x3b1` | `ZTAIMgr::fTargetBuilding` | `fTargetBuilding`, `fTargetBuildingF`, `ZTGoalTargetBuilding::complete`, `doEscapedCheck`, `doAmbientAnims` |

## Offsets that belong to other classes

These names in the port are not names of animal fields, although the offset matches:

- `+0x2f0` "service type" and `+0x314` "tiles per adult" are `ZTAnimalType` fields.
- `+0x32c` "found escaped animal" is a vtable slot of staff, not a field.

The births write `+0x2ec`, `+0x2f0` and `+0x32c` from `FUN_0047f14b`, which Ghidra has not named.

## Uninitialised fields in the save

`+0x334`, `+0x338` and `+0x350` are saved, but neither the constructor nor `initStatusVars` sets them, and
`operator new` (`__nh_malloc`) does not zero the block. A new animal therefore writes leftover heap bytes. Two saves of
otherwise equal zoos can differ at these offsets. Load restores `+0x334` and `+0x338` and discards `+0x350`. This has
not been observed in a running game.

## `ZTUnit::save`, in write order

Shared by animals, guests and staff. It follows the animal's own fields. `BFUnit::save` follows it.

"Load" is the stream version from which `ZTUnit::load` reads the field, checked against its decompile.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x24c` | 1 | avoiding: the next goal update looks for what to flee | named | `0x16` |
| `+0x22c` | 4 | id of the predator or unit being avoided | named | `0x23` |
| `+0x25c` | 1 | caught (`fWasCaught`) | named | `0x23` |
| `+0x238` | 12 | target position (`setTargetPos`); load rebuilds the target tile `+0x234` from it | named | `0x23` |
| `+0x244` | 8 | building tile, as two coordinates (`setBuildingTile`) | named | `0x23` |
| `+0x214` | 8 | offset inside the building tile (`setBuildingGoal`, `validateBuilding`); z at `+0x21c` is not saved | named | `0x23` |
| `+0x220` | 12 | read by `ZTGoalBuildingEntrance::decide`; vanilla only writes the default | never set | `0x23` |
| `+0x24d` | 1 | building slot (`0xff` for none) | named | `0x23` |
| `+0x24e` | 1 | index of the need being satisfied | named | `0x23` |
| `+0x230` | 4 | non-path cost (`getNonPathCost`) | named | `0x23` |
| `+0x252` | 1, then 2 | trick type; not for guests | named | `0x61` |
| `+0x254` | 1, then 2 | show id; not for guests | named | `0x61` |
| `+0x24f` | 1 | due at the show: set when it starts (`handleShowEvents`) | named | `0x62` |
| `+0x250` | 1 | due back from the show: set when it stops (`ZTShow::clearUnitGoals`) | named | `0x62` |

Versions `0x10`..`0x39` also carry one extra byte first. Below `0x5b` the target position is in tile units; below `0x56`
`+0x220` is a tile and an offset.

## `BFUnit::save`, in write order

It follows the `ZTUnit` fields. `BFEntity::save` follows it.

"Load" is the stream version from which the field is read, checked against the decompiled `BFUnit`, `BFCogGoal`,
`BFMoveMod` and `BF3DPathMove` loads.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x20d` | 1 | finished: suppresses a non-forced move start (`setMoving`; `clearStateVariables` zeroes it) | named | `0x10` |
| `+0x20c` | 1 | moving (`setMoving`) | named | `0x10` |
| `+0x1f8` | 4 | speed (`setSpeed`, `BFMove::update`) | named | `0x23` |
| `+0x20e` | 1 | cog goal invalid | named | `0x23` |
| `+0x20f` | 1 | turning costs extra on the own tile: `fRandomWalk` sets it for its path search and clears it, `getEdgeCost` reads it | named | `0x23` |
| `+0x200` | 4 | AI info shown (`setSelected` toggles it, `getAIInfoOn` returns it) | named | `0x23` |
| `BFCogGoal` | | see below | | `0x23` |
| `+0x1d8` | 4 | travel direction (`BFPathMove::doProgress`) | named | `0x23` |
| `+0x1dc` | 12 | world destination; below `0x4b` it is a tile, two words | named | `0x23` |
| `+0x1e8` | 4 | speed-time remainder (`BFMove::update`) | named | `0x23` |
| `BFBSCall` | | see below | | `0x23` |
| `+0x154` | 4, then 12 each | path steps: a count, then x, y, z of each; z from `0x54` | named | `0x23` |
| `+0x204` | 1 | guest speed variation, `rand() % 11` (`ZTGuest::init`); load zeroes a value above 10 | named | `0x2e` |
| `+0x211` | 1 | on the map as an entity, not as a unit (`addToMap`; `doBoxedCheck` sets it, `unbox` clears it) | named | `0x3e` |
| `+0x208` | 4 | vertical direction: `-1` diving, `1` rising (`BF3DPathMove::doProgress`) | named | `0x54` |
| `BFMoveMod` | | see below | | `0x54` |
| `+0x1ec` | string | move target name (`setMoveTarget`) | named | `0x55` |
| `+0x1fc` | 2 | animation speed percentage while moving (`setAnimSpeed`, `updateAnimation`) | named | `0x62` |

`+0x204` stays zero for units other than guests, since `BFUnit::init` zeroes it and only `ZTGuest::init` draws it.
`ZTGuest::setSpeed` adds it, less 5, to the requested speed when `ZTAIMgr+0x11c` is set.

### `BFCogGoal`, embedded at `+0x15c`

Order and offsets match `BFCogGoal::save` and `load`. The load versions inside it are its own.

Readers: `update` and `updateSub` pass the ids to the goal factory, `BFGoal::getDone` and `BFSubGoal::getDone` return the
done bytes, and `checkDuration` compares the clock and duration.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x170` | 4 | goal id | named | `0x23` |
| `+0x174` | 4 | sub-goal id | named | `0x23` |
| `+0x178` | 4 | target id | named | `0x23` |
| `+0x17c` | 4 | sub-goal target id | named | `0x23` |
| `+0x188` | 12 | target position; load rebuilds the tile `+0x180` from it. Below `0x56` it is a tile, two words | named | `0x23` |
| `+0x194` | 12 | sub-goal target position, for the tile `+0x184`, likewise | named | `0x23` |
| `+0x1a8` | 1 | goal done | named | `0x23` |
| `+0x1a9` | 1 | sub-goal done | named | `0x23` |
| `+0x1a0` | 4 | AI clock when the goal was set (`checkDuration`) | named | `0x35` |
| `+0x1a4` | 4 | goal duration (`setDuration`, `checkDuration`) | named | `0x35` |
| `+0x1ac` | 4 | goal type, or `-1` for no goal; then the goal's save slot | named | `0x48` |
| `+0x1b0` | 4 | sub-goal type, likewise | named | `0x48` |

When a loaded goal or sub-goal type differs from its id, `load` marks the main goal aborted (goal object `+0x10`), for
a sub-goal too. The port does the same.

### `BFBSCall`, embedded at `+0x1c8`

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x1c8` | string | behaviour call name; only load can give it text, and `ZTGuest::clearGoal` empties it | unused |
| `+0x1d4` | 1 | behaviour call flag; the constructor and `ZTGuest::clearGoal` set it to 1 | unused |

Only the constructor, destructor, `save` and `load` take the call's address (no other `LEA` or `ADD` of `0x1c8` on a
unit), so nothing hands it to `setBS` or copies it. A call built by the constructor is saved as an empty name and a flag
of 1.

In other `BFBSCall` objects the flag says whether a later call may replace this one: `BFEntity::setBS` copies it into the
behaviour set, and the entity's queued call at `+0xdc` uses it the same way.

A name of 4096 bytes or more is not written: only the flag is, and the save fails.

### `BFMoveMod`, embedded at `+0x1bc`

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x1bc` | 4 | move mode: 1 free, 2 path, 3 3D path | named | `0x54` |
| `+0x1c4` | 4 | type of the move object, or `-1` for none | named | `0x5d` |

Order and offsets match `BFMoveMod::save` and `load`, `BF3DPathMove::save` and `load`, and the uses in
`BF3DPathMove::doProgress`.

Only a 3D path object saves anything more. Offsets are from the object; below `0x60` load discards three words in place
of the last four rows and resets the object.

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x30` | 1 | begin a new step | named |
| `+0x10` | 12 | position when the step began | named |
| `+0x1c` | 12 | offset to the end of the step | named |
| `+0x28` | 4 | length of the step | named |
| `+0x2c` | 4 | distance covered | named |

## `BFEntity::save`, in write order

The base of every entity record. It follows the `BFUnit` fields of a unit.

"Load" is the stream version from which the field is read, checked against the decompiled `BFEntity::load`.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x114` | 12 | world position x, y, z; load applies it through `setWorldPos`. The height at `+0x120` is not saved | named | all |
| `+0x12c` | 4 | rotation (`BFEntity::init` sets 4) | named | all |
| `+0x124` | 4 | entity id; `init` copies the id counter `DAT_00638738` into it | named | `7` |
| `+0x108` | string | entity name; load keeps it only when `BFApp+0x4d0` is set | named | all |
| `+0x13f` | 1 | visible (`setVisible`; the draw methods read it) | named | `0x23` |
| `+0x138` | 4 | AI clock stamp, see below; a loaded 0 becomes the current clock | named | `0x23` |
| `+0x13c` | 1 | removed (`setIsRemoved`, `isRemoved`) | named | `0x3a` |
| `+0x14` | | behavior set, see below | | `0x3f` |
| `+0xfc` | 4, then 1 each | colour choices: a count, then one palette index per replaceable colour set of the type | named | `0x43` |

Below `0x3f` a behaviour name string follows the entity name. Load runs it through `setBS`; below `0x17`,
`bAvoidPredator` is first replaced by `bRunFromPredator`.

Below `0xb` load replaces the id of a typed entity with the next value of the counter.

`+0x148` (id modulo `ZTAIMgr+0x124`, the id bucket) is not saved; `init` and `load` compute it from the id.

### `+0x138`, the AI clock stamp

Every writer stores the AI clock (`ZTAIMgr+0xec`), except the constructor's 0 and the building timer, which stores a
future time. What the stamp times depends on the class.

| Writer | Stores | Read by |
|---|---|---|
| `ZTAnimal::updateGoals` | when it started avoiding | `ZTUnit::avoidDone` |
| `ZTGoalChase::init` | when the chase started | `ZTUnit::chaseDone`, `avoidDone` |
| `ZTBuilding::addUser` | on the user, when it entered | `ZTGoalBuildingDo::checkDone` |
| `ZTBuilding::initRandomUseTimer` | on the building, clock plus a random interval | `ZTBuilding::updateRandomUseTimer` |

### Colour choices, `+0xfc`

A byte vector (`+0xfc` begin, `+0x100` end, `+0x104` capacity). `BFEntity::initStatusVars` sizes it to the type's
palette list and draws each index at random, `getColorRepInfo` applies them, and `ZTGuest::turnYellow` and `turnRed`
overwrite the first.

Load does not resize the vector: saved bytes beyond its current length are read and dropped, and entries beyond the
saved count keep their values.

### `BFBehaviorSet`, embedded at `+0x14`

Offsets are from the set; add `0x14` for the entity offset. The names are checked against the vanilla methods,
`BFEntity::setBS` and `ZTAIMgr::executeCall`. Where the port's name differs, it is given.

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x40` | string | behaviour name; `load` asks the entity type for its calls | named |
| `+0x58` | 1 | replaceable: `setBS` replaces a running set only if this is set or the call is forced. `setBS` stores its call flag; `clear` sets 1. No other reader found (port `flag_58`) | named |
| `+0x00` | 4, then strings | names of the active child sets: `initChild` pushes, `killChild` pops | named |
| `+0x34` | string | text of the call last parsed (`executeCall`) | named |
| `+0x0c` | | parsed `BFFunctionCall`, see below | |
| `+0x4c` | 1, then a set | child flag, then the child set in this same order | named |
| `+0x28` | 4, then strings | calls still to run; `load` fills it | named |
| `+0x5c` | 1 | loaded: `load` fetched at least one call | named |
| `+0x5a` | 1 | current call done: the handler's result is copied here, and the next execute drops the call and parses the next. `killChild` also sets it (port `removed`) | named |
| `+0x59` | 1 | running: set by `setName` and `executeCall`, cleared when the calls run out (port `dirty`) | named |
| `+0x5b` | 1 | restart requested by a forced `setBS`: the next execute sets the mixer's "links changed" byte, entity `+0xd6`, and drops no call (port `pending`) | named |

The entity (`+0x50`) and the pointer derived from it (`+0x54`) are not saved.

Versions up to `0x3e` hold no behavior set.

### `BFFunctionCall`, at `+0x0c` of a set

| Offset | Size | Name | Status |
|---|---|---|---|
| `+0x00` | string | function name | named |
| `+0x0c` | 4, then strings | arguments | named |
| `+0x18` | 1 | done, written by the handler; `ZTAIMgr::executeCall` copies it to the set's `+0x5a` | named |
| `+0x19` | 1 | play mode is `"wait"` rather than `"normal"`: `fPlaySpecialF` sets it and `fPlayTimeF` passes it to `fPlayTime`, which never reads it | unused |
| `+0x1a` | 1 | none; only zeroed, copied, saved and loaded | unused |

A string of 4096 bytes or more, in the set or the call, is not written, and the save fails.

## `ZTGuest::save`, in write order

The guest's own fields. The `ZTUnit::save` fields follow them.

"Load" is the stream version from which `ZTGuest::load` reads the field, checked against its decompile.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x2a8` | 4 | happiness | named | all |
| `+0x2b0` | 4 | hunger | named | all |
| `+0x2b8` | 4 | thirst | named | all |
| `+0x2c0` | 4 | energy need (`doEnergyCheck`, `getEnergyPct`) | named | all |
| `+0x2c8` | 4 | bathroom need | named | all |
| `+0x336` | 1 | has noticed a bad smell (`doEnvironmentEffectCheck`; `initStatusVars` sets it on game date 1/1) | named | all |
| `+0x2d0` | 4 | none; `initStatusVars` writes 1 | unused | all |
| `+0x2d4` | 4 | hunger gain multiplier (`doHungerCheck`); vanilla only writes 1 | named | all |
| `+0x2d8` | 4 | thirst gain multiplier (`doThirstyCheck`); vanilla only writes 1 | named | all |
| `+0x2dc` | 4 | energy gain multiplier (`doEnergyCheck`); vanilla only writes 1 | named | all |
| `+0x2e0` | 4 | bathroom gain multiplier (`doBathroomCheck`); vanilla only writes 1 | named | all |
| `+0x320` | 4 | female: `1` for `"woman"` and `"girl"`, `0` for `"man"` and `"boy"`, else random (`initStatusVars`) | named | `3` |
| `+0x324` | 4 | child: `1` for `"girl"` and `"boy"`, likewise (`addChanges`, `ZooStatus::fCreateGuest`) | named | `3` |
| `+0x2e8` | 4 | hunger check countdown | named | `5` |
| `+0x2ec` | 4 | thirst check countdown | named | `5` |
| `+0x2f0` | 4 | bathroom check countdown | named | `5` |
| `+0x2f4` | 4 | leave zoo check countdown | named | `5` |
| `+0x2f8` | 4 | souvenir check countdown | named | `5` |
| `+0x2fc` | 4 | energy check countdown | named | `5` |
| `+0x304` | 4 | trash check countdown | named | `5` |
| `+0x308` | 4 | none; `initStatusVars` draws it like a countdown and nothing reads or ticks it | unused | `5` |
| `+0x30c` | 4 | viewing area check countdown | named | `5` |
| `+0x310` | 4 | environment check countdown | named | `5` |
| `+0x26c` | 4, then 4 each | carried item ids, one slot per item kind (`addItem`, `getItem`) | named | `5` |
| `+0x278` | 4, then 4 each | type ids of species seen, up to 5 (`ZTGoalGawk::init`, `doMimic`) | named | `5` |
| `+0x284` | 4 | low 19 bits: return building name id; bit 19: water recovering | named | `0x5e` |
| `+0x288` | string | return building name (`setReturnBuildingString`) | named | `0x5e` |
| `+0x260` | 4, then 8 each | visited sites: tile x and y (`addVisitedSite`, at most 10); the z word is not saved | named | `9` |
| `+0x300` | 4 | chase check countdown | named | `0x13` |
| `+0x339` | 1 | leaving the zoo | named | `0x16` |
| `+0x33a` | 1 | predator seen (`doChaseCheck`, `doConditionals`) | named | `0x16` |
| `+0x314` | 4 | countdown to dropping the predator-seen flag (`doConditionals`; `doChaseCheck` also writes it) | named | `0x16` |
| `+0x33b` | 1 | screaming (`runScreaming`, `doAmbientAnims`) | named | `0x1f` |
| `+0x33c` | 1 | wants a souvenir (`doBuySouvenirCheck`, `addItem`) | named | `0x1f` |
| `+0x2a0` | 8 | date of arrival (`initStatusVars`, `resetGuestsWithoutRemoving`); the info panel reads it (`updateInfo`) | named | `0x21` |
| `+0x31c` | 4 | favourite species type id (`addBabyBornBonus`, `ZTGoalSite::setSiteGoal`) | named | `0x21` |
| `+0x33e` | 1 | stand down: need checks and random actions wait (`getRandomOK`) | named | `0x23` |
| `+0x33f` | 1 | has just eaten (`ZTGoalEat::complete`); need checks wait, `clearGoal` zeroes it | named | `0x23` |
| `+0x298` | 8 | date it entered the viewing area (`ZTGoalGawk::enteredVA`); `leftVA` times the stay with it | named | `0x25` |
| `+0x334` | 2 | sites visited count (`addVisitedSite`; zeroed by `ZTGoalGawk::init`, `ZTGoalSite::decide`, `updateGoals`) | named | `0x2a` |
| `+0x337` | 1 | following a tour guide (`followGuide`, `releaseGuests`) | named | `0x36` |
| `+0x338` | 1 | tour guide bonus taken (`ZTGoalGuestVA::complete`; `followGuide` and `clearGoal` zero it) | named | `0x38` |
| `+0x2e4` | 4 | id of the tour guide followed | named | `0x41` |

Besides the table:

- Versions `3` to `0x42` hold four palette indices for `+0xfc` before `+0x320` (4 bytes each up to `7`, then 1). One
  that is out of range for the guest type loads as 0.
- Versions `3` to `0x40` hold three more values after `+0x324` (1, 4 and 1 bytes), which are dropped.
- Version `5` holds a list of 8-byte entries between the items and the species, which is dropped.
- Versions `5` to `0x5d` hold two strings in place of `+0x284` and `+0x288`, both dropped.
- A loaded `+0x33c` is zeroed when item slot 3 is filled.
- A loaded `+0x31c` that names no animal type is replaced with a random one.
- A loaded `+0x334` of 0 is replaced with the number of visited sites.
- Every version sets `+0x328` from the rotation (`+0x12c`) and zeroes `+0x32c`.

Not saved: the need deltas (`+0x2ac`, `+0x2b4`, `+0x2bc`, `+0x2c4`, `+0x2cc`), the reset countdown `+0x318`, the viewing
area ids `+0x328` and `+0x32c`, and `+0x33d`.

The unread and always-1 results come from a scan of every function for these offsets. `getGawkTime` reads `+0x2d0` and
`+0x2dc` of the guest type, not of the guest.

## Staff classes

`ZTKeeper`, `ZTMaint`, `ZTGuide` and `ZTHelicopter` save their own fields, then `ZTStaff::save`, which saves its
fields, then `ZTUnit::save`. The load versions are checked against each class's decompiled `load`.

### `ZTStaff::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x288` | 4 | none; `initStatusVars` draws it from the type and nothing reads or ticks it | unused | `0x10` |
| `+0x28c` | 4 | conditionals countdown (`doConditionals`) | named | `0x16` |
| `+0x264` | 4, then 8 each | assigned habitats, as the x and y of each gate tile; `-1, -1` for no tile | named | `0x1a` |
| `+0x290` | 4 | id of the escaped animal being captured (`foundEscapedAnimal`, `doneCapture`) | named | `0x4b` |

The habitat list itself (`+0x260`) is not saved; the gate tiles at `+0x264` stand in for it (`reassignHabitats`).

### `ZTKeeper::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x2a0` | 4 | habitat selection disabled: blocks `getRandomAssignedHabitat` and `getNeediestHabitat`; vanilla only writes 0 | never set | `0x10` |
| `+0x294` | 4 | food to leave (`ZTGoalHabitatDuties::needFood`, `ZTGoalPutFood::complete`) | named | `0x23` |
| `+0x298` | 4 | sick animal count (`ZTGoalHabitatDuties::needHeal`) | named | `0x23` |
| `+0x29c` | 4 | dirt tile count (`ZTGoalHabitatDuties::needClean`) | named | `0x23` |
| `+0x2a4` | 4 | food type to leave (`needFood`, `ZTGoalPuttingFood`) | named | `0x23` |
| `+0x2a8` | 1 | pathing to a habitat gate (`ZTGoalKeeperHabitat::decide`, `getTerrainCost`) | named | `0x23` |

Version `0x10` alone holds 25 more bytes after `+0x2a0`, which are dropped. Versions `0x34` to `0x4a` hold one more
dword, read into `ZTStaff` `+0x290`.

### `ZTMaint::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x2a0` | 4 | none; `initStatusVars` zeroes it | unused | `0x23` |
| `+0x298` | 4 | previous task kind; written, never read | unused | `0x5c` |
| `+0x294` | 4 | current task kind; read only to copy it into `+0x298` | named | `0x5c` |
| `+0x2bc` | 2 | number of available task kinds (`ZTGoalMaintDuties::decide`) | named | `0x5c` |
| `+0x2a8` | 4, then 1 each | available flag of each task kind, a `vector<bool>` (`isTaskAvailable`) | named | `0x5c` |

Load reads at most as many flags as the vector already holds.

`ZTGoalMaintDuties::decide` moves `+0x294` to `+0x298` and stores the kind of the task it takes: `0` for a task of goal
id `9`, `1` for `7` or `0xb`, `2` for `0x10` and `3` for `0x1a`. With no task, `setGoalToRandom` draws each of the two
from `0` to `2` with the shared RNG.

For the reload divergence of `determinism-coverage-findings.md`: a difference at `+0x298` changes nothing by itself,
since nothing reads it. It can only come from an earlier difference in the tasks taken or in the RNG sequence, so it is
the symptom to trace back from.

### `ZTGuide::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x298` | 4 | habitat selection disabled: blocks `getRandomAssignedHabitat` and `getNeediestVA`; vanilla only writes 0 | never set | `0x10` |
| `+0x29c` | 4 | crowd check countdown (`doConditionals`) | named | `0x36` |
| `+0x294` | 4, then 4 each | ids of the guests following (`addGuest`, `removeGuest`, `releaseGuests`) | named | `0x41` |
| `+0x2a0` | 1 | followers told about the viewing area (`ZTGoalGuideVA::checkDone`; `clearGoal` and `updateGoals` zero it) | named | `0x42` |

Version `0x10` alone holds two more bytes after `+0x298` and no other guide fields. Versions `0x36` to `0x40` hold one
dword in place of the follower list, which is dropped.

### `ZTHelicopter::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x294` | 4 | id of the helibase building, 0 for none (`setBuildingGoal`) | named | `0x4b` |
| `+0x298` | 4 | flight mode, 0 when landed (`setMode`) | named | `0x4b` |
| `+0x29c` | 4 | heading: `setWorldDest` points it at the destination and `getNextPos` returns it; `-1` at first | named | `0x4b` |

The rotor sound and its fade (`+0x2a0`, `+0x2a4`, `+0x2a8`) are not saved; `initAfterLoad` restarts them.

## World objects

Scenery, buildings, fences, tank walls, tank filters, rubble, overlays and ambients, and paths and food.

The save and load slots (`+0x68`, `+0x6c`) of every entity vtable in `zoo.exe` were compared. Besides units (above), the
saved classes and their bases, confirmed from each decompiled `save` and `load`, are:

| Class | Vtable | Base | Own saved fields |
|---|---|---|---|
| `ZTScenery` | `0x62d950` | `BFEntity` | food units |
| `ZTFood` | `0x62dd08` | `ZTScenery` | none; its slots hold `ZTScenery::save` and `load` |
| `ZTPath` | `0x62da88` | `ZTScenery` | none; `save` and `load` only call `ZTScenery`'s |
| `ZTBuilding` | `0x62e0b0` | `ZTScenery` | below |
| `ZTFence` | `0x62d808` | `ZTScenery` | below |
| `ZTTankWall` | `0x62dbc0` | `ZTFence` | below |
| `ZTTankFilter` | `0x62de40` | `ZTScenery` | below |
| `ZTRubble` | `0x62df78` | `ZTScenery` | below |
| `BFOverlay` | `0x62d5d0` | `BFEntity` | none |
| `ZTAmbient` | `0x62d6ec` | `BFOverlay` | below |

`BFOverlay::save` and `load` call `BFEntity`'s and return true whatever it returned. No other saved entity class was
found.

### `ZTScenery::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x154` | 4 | food units (`setFoodUnits`, `setAmountFoodUnitsDelta`, `ZTFood::getFullness`, `ZTAnimal::fReduceFood`) | named | `10` |

The `BFEntity::save` fields follow.

A type with the transient byte (type `+0x6d`) set writes neither; from `0x5e` load reads neither. The test is inside
`ZTScenery::save`, so a subclass still writes its own fields after it.

A loaded value is zeroed unless the type's class is `"food"` or its subtype name is `"poo"` or `"dinopoo"`, and is then
applied with `setFoodUnits`.

### `ZTBuilding::save`, in write order

The `ZTScenery::save` fields come first.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x18c` | 4 | occupancy: users inside (`addUser`, `canAddUser`) | named | `0x1c` |
| `+0x190` | 4 | total users (`getTotalUsers`, the building panel) | named | `0x1c` |
| `+0x1a0` | 4, float | total income (`receiveIncome`, `removeUser`; the panel) | named | `0x1c` |
| `+0x1ac` | 4, float | price (`setCost`, `receiveIncome`, `buyItem`) | named | `0x1c` |
| `+0x164` | 4, then 8 each | users: unit id and slot index (`addUser`, `initAfterLoad`) | named | `0x1c` |
| `+0x19c` | 4 | trash in a trash can (type id `0x1779`; `ZTGoalEmptyTrash` zeroes it); show running on a grandstand (`emptyGrandstands` zeroes it); tranquillisations on a helibase (`ZTHelicopter::doneTranq` adds one, the helicopter panel shows it) | named | `0x20` |
| `+0x1a4` | 4, float | this month's income is moved here by `enterNewMonth`; nothing reads it | unused | `0x24` |
| `+0x1a8` | 4, float | this month's income (`receiveIncome`, `removeUser`); read only by `enterNewMonth` | named | `0x24` |
| `+0x194` | 4 | last month's users (`getLastMonthUsers`) | named | `0x24` |
| `+0x198` | 4 | this month's users (`getThisMonthUsers`) | named | `0x24` |
| `+0x180` | 8 | date built (`resetConstructionDate`; the panel shows the age) | named | `0x24` |
| `+0x1b0` | 4, float | total upkeep (`enterNewMonth` adds `getUpkeep`; the panel) | named | `0x44` |
| `+0x188` | 4 | upgrade index (`useUpgrade`, `getCurrentUpgrade`) | named | `0x4a` |
| `+0x158` | 4, then 4 each | ids of the units living in the building (`addMember`, `removeMember`) | named | `0x4b` |

Older versions:

- Below `0x1c` the first three are zeroed and the price is the type's default cost.
- Below `0x20` the type state is zeroed. Below `0x24` the four monthly values are zeroed and the date is today.
- Below `0x44` the upkeep is zeroed.
- Versions `0x2d` to `0x42` hold palette indices for `+0xfc` after the date: two, or from `0x30` a count and that many.

Load raises the occupancy to the number of saved users if it is lower. Before reading the users it zeroes each slot's
user count and top user. The slots (`+0x170`) and the water capacity (`+0x1c8`) are not saved.

### `ZTFence::save`, in write order

The `ZTScenery::save` fields come first. A failed scenery save skips these.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x15c` | 4 | strength: falls by the type's decay delta each time condition does, 0 when broken (`update`, `setBroken`) | named | `0x37` |
| `+0x160` | 4 | condition: falls by 1 each time the timer runs out, the fence breaks at 0; 500 never deteriorates (`getDeterioration`, `isElectrified`, `canDeteriorate`) | named | `0x37` |
| `+0x168` | 4 | deterioration interval, drawn at random by `setHealthy` | named | `0x37` |
| `+0x16c` | 4 | time left until the next condition step (`update`) | named | `0x37` |

Below `0x37`, or when the scenery load failed, load calls `setHealthy` instead. The broken byte (`+0x164`) is not saved;
`initAfterLoad` calls `setBroken` when the condition is below 1.

### `ZTTankWall::save`, in write order

The `ZTFence::save` fields come first.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x450` | 1 | is a portal (`setIsPortal`, `isPortal`) | named | `101` |
| `+0x451` | 1 | portal is open (`setIsOpenPortal`, `isOpenPortal`) | named | `101` |

The portal animating byte (`+0x452`) is not saved.

### `ZTTankFilter::save`, in write order

The `ZTScenery::save` fields come first. The panel is `ZTUI::filterinfo::updateInfo`.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x15c` | 4 | health (`decay`, `setHealthy`, `filter`) | named | all |
| `+0x168` | 4 | upkeep of the last month of age (the panel, through `getLastMonthUpkeep`) | named | `0x5f` |
| `+0x16c` | 4 | upkeep of this month of age (`chargeUpkeep`; the panel) | named | `0x5f` |
| `+0x170` | 4 | total upkeep (`chargeUpkeep`; the panel) | named | `0x5f` |
| `+0x178` | 8 | date bought (`resetInfo`); `update` works out the age from it | named | `0x5f` |
| `+0x180` | 8 | date last serviced (`service`; the panel shows the months since) | named | `0x5f` |
| `+0x188` | 4 | age in months (`update`; the panel) | named | `0x5f` |

Below `0x5f` load zeroes the upkeep, sets the age to 1 and both dates to today. The timers and the drained state are not
saved.

### `ZTRubble::save`, in write order

The `ZTScenery::save` fields come first.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x158` | 4, then 4 each | ids of all the pieces of one demolition, held through a pointer to a vector; 0 for none (`turnToRubble` shares it, `removeFromMap` removes every piece, `setDrawDithered`) | named | all |
| `+0x15c` | 4 | type id of what was demolished (`turnToRubble`); `getSellPrice` prices the rubble from that type | named | all |

In a running game the pieces share one vector. Each saves the whole list, and load gives each piece its own copy.

### `ZTAmbient::save`, in write order

These come before the `BFOverlay` fields.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x154` | 4 | speed, copied from the type by `initStatusVars` (`updatePosition`) | named | all |
| `+0x158` | 4 | movement remainder: `updatePosition` adds speed times elapsed time and carries what is below 1000 | named | all |

## Game manager and zoo status

`ZTGameMgr::save` writes the parts below in order. `ZooStatus` is embedded at `+0x10`.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| | 4 | zero; `load` reads and discards it | unused | all |
| `+0x10` | | `ZooStatus`, see below | | |
| `+0x1194` | 16 | game date, a `SYSTEMTIME` (`updateSim`) | named | all |
| `+0x0c` | 4, float | cash | named | all |
| `+0x08` | 4 | elapsed simulation ticks (`updateSim`) | named | `0x49` |

### `ZooStatus::save` (`0x0047ad4e`), in write order

Offsets are from the `ZooStatus`; add `0x10` for the game manager. The order and load versions are checked against the decompiled `save` and `load`.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x0c` | 4 | time since the last rating check (`update`) | named | `0xd` |
| `+0x10` | 4 | time since the last message check | named | `0xd` |
| `+0x14` | 4 | time since the last new-guest check | named | `0xd` |
| `+0x18` | 1 | the month changed and the finance checks are due (`updateSim` sets it) | named | `0xd` |
| `+0x1c` | 4 | zoo rating | named | `0xd` |
| `+0x48` | 4 | admission price tier, 0 to 4 (`newguestChecks`) | named | `0xd` |
| `+0x50` | 4 | none; only zeroed by `init` | unused | `0xd` |
| `+0x54` | 4 | none; only zeroed by `init` | unused | `0xd` |
| `+0x120` | 4, float | donations counted this period (`fGrantDonation`) | named | `0xd` |
| `+0x14c` | 4 | current month column, 1 to 12 | named | `0x17` |
| `+0x150` | 4 | current year column, 0 to 19 | named | `0x17` |
| | 4 | category count, 31 | named | `0x17` |
| | 4 | year count, 20 | named | `0x17` |
| `+0x154` | `31 * 12` floats | monthly history | named | `0x17` |
| `+0x724` | `31 * 20` floats | yearly history | named | `0x17` |
| `+0x10d4` | 31 floats | all-time totals | named | `0x17` |
| `+0x1150` | 4, float | adult admission price (`setAdultAdmissionPrice`); 49 below `0x27` | named | `0x27` |
| `+0x1178` | 8 | date of the last animal escape (`animalEscaped`) | named | `0x47` |

`+0x48` is computed again from the price before `newguestChecks` reads it, so the loaded value has no effect.

Below `0x17` `+0x18` is derived from a 4-byte count. Below `0x18` one extra value follows `+0x54` and is dropped. Below
`0x26` the history values are integers, and below `0x19` `load` also adjusts category 14 from the others.

From `0x17`, vanilla reads as many categories and years as the two counts say, drops what does not fit, and zeroes the
categories the save lacks (from `0x26`).

### History categories

The same 31 categories index all three regions (`get_status`). "Sum" rows accumulate; "value" rows are overwritten.
The writers are checked against the vanilla `ZooStatus` methods.

| Category | Meaning | Kind |
|---|---|---|
| 0 | animal food | sum |
| 1 | animal care | sum |
| 2 | animals bought | sum |
| 3 | construction | sum |
| 4 | admissions (`increaseAdmissions`) | sum |
| 5 | admissions income | sum |
| 6 | concessions | sum |
| 7 | no writer in `ZooStatus` or `ZTGameMgr` | |
| 8 | donations | sum |
| 9 | construction refunds | sum |
| 10 | animal refunds | sum |
| 11 | keeper wages | sum |
| 12 | guide wages | sum |
| 13 | maintenance wages | sum |
| 14 | net of all money in and out | sum |
| 15 | zoo value: cash plus the worth of what is in the zoo (`calculateSums`) | value |
| 16 | zoo rating | value |
| 17 | animal rating | value |
| 18 | guest rating | value |
| 19 | research | sum |
| 20 | endowment income | sum |
| 21 | endowment members | sum |
| 22 | members joined | sum |
| 23 | members lost | sum |
| 24 | running total of admissions, monthly only | value |
| 25 | guests in the zoo at the last `calculateSums`, monthly only | value |
| 26 | guest arrivals | sum |
| 27 | no writer in `ZooStatus` or `ZTGameMgr` | |
| 28 | building upkeep | sum |
| 29 | marketing | sum |
| 30 | show admissions | sum |

## Thoughts

Order, offsets and versions are checked against the decompiled functions.

### `ZTThoughtMgr::save` (`0x0047a1a2`)

A count, then each thought (`ZTThought::save`) in list order.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x04` | 4 | thought string id | named | all |
| `+0x08` | 4 | id of the entity thinking it | named | all |
| `+0x0c` | 4 | id of the entity it is about | named | all |
| `+0x10` | 4 | tile x, `-1` for none | named | `0x1e` |
| `+0x14` | 4 | tile y | named | `0x1e` |

`ZTThought::load` looks the two entities up (`+0x18`, `+0x1c`) and the habitat on the tile (`+0x20`). The manager drops
a thought whose nonzero entity id found nothing. Below `0x1e` the order is `+0x04`, `+0x0c`, `+0x08`, and no lookup is
done, so every thought naming an entity is dropped.

## AI manager and events

`BFAIMgr::save` (`0x0047b081`) writes two of its own fields, then the event manager embedded at `+0xa0`. `ZTAIMgr` has
no fields of its own in the save.

Load versions are checked against the decompiled `BFAIMgr::load`, `BFEventMgr::load` and `BFEventInfo::load`.

### `BFAIMgr::save`, in write order

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0xe8` | 4 | AI tick remainder: time left over after dividing by the tick length, `+0xe4` (`update`) | named | `0x23` |
| `+0xec` | 4 | AI clock, in ticks (`update`) | named | `0x23` |
| `+0xa0` | | the embedded `BFEventMgr`, see below | | `0x61` |

`load` ignores the event manager's result. The path failure cache (`+0x12c`) is not saved.

### `BFEventMgr::save`, in write order

Offsets are from the manager.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x00` | 4, then records | vector A: event count and events | named | `0x61` |
| `+0x0c` | 4, then records | vector B, likewise | named | `0x61` |
| `+0x18` | 1 | whether the current vector, which `postEvent` appends to, is A; `+0x1c`, the one `getEvents` reads, is the other | named | `0x61` |

The set of event codes at `+0x20` is not saved. `load` reads and drops every event whose code is in it. The constructor
leaves it empty, and `ZTApp::initInstance` (loop at `0x004bd9c2`) puts `0x272e`..`0x2734` in the AI manager's set: the
seven maintenance work events. They are written to every save and never restored.

`save` stops at the first record it cannot write, and `load` at the first it cannot read.

### `BFEvent::save`, in write order

One `0x1c`-byte record, also used for the pending events of show info (`+0x5c`). Offsets are from the record. The
embedded `BFEventInfo` starts at `+0x4`, so its own offsets are 4 lower.

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x08` | 4 | source id: the sending entity's id, the show info id from show info, 0 from habitats and the world manager | named | `0x61` |
| `+0x0c` | 4 | target id; 0 reaches every listener of the audience (`getEvents`) | named | `0x61` |
| `+0x10` | 4 | value, its meaning set by the event code, see below | named | `0x61` |
| `+0x14` | 2 | second value, likewise | named | `0x61` |
| `+0x16` | 2 | event code | named | `0x61` |
| `+0x18` | 2 | ticks left: `update` carries an event over while this is above 1, and listeners take it below 2 | named | `0x61` |
| `+0x1a` | 1 | source tag, the kind of sender; only written and copied | unused | `0x61` |
| `+0x1b` | 1 | audience, the kind of listener (`getEvents`) | named | `0x61` |

Versions up to `0x60` carry no payload. `init` sets `+0x18` to 1, both tag bytes to `'X'` and the rest to 0.

The tags are ASCII letters:

| Letter | Source tag | Audience |
|---|---|---|
| `B` | building | buildings (grandstands) |
| `E` | entity | |
| `H` | habitat | habitats |
| `K` | | keepers |
| `M` | | maintenance task pool |
| `S` | show info | show info |
| `U` | unit | units |
| `W` | world manager | world manager; also what `ZTShow` addresses its show-wide events to |

The `+0x1a` scan covered every function. The only event accesses were `postEvent`, `getEvents`, `update`,
`ZTShowInfo::load` and two record copies. A read relative to another base, such as the embedded `BFEventInfo`
(`+0x16`), would not show.

### Event codes

Event codes are their own number space: string ids with the same numbers are unrelated. Senders are read from the
ports. "Target" is `+0x0c`; a blank value means 0.

Maintenance work, audience `M`, target 0, one tick. `+0x10` is the **tile pointer** of the work. `ZTMaintTaskPool::listen`
turns each into a task. Dropped on load.

| Code | Sent by | Task kind |
|---|---|---|
| `0x272e` | a trash can filling | 9 |
| `0x272f` | a guest dropping trash, a building scattering it, a grave marker placed | 7 |
| `0x2730` | animal dirt, a habitat's cleanup tiles, scenery left without an animal habitat | `0xb` |
| `0x2731` | a fence worn | `0x10` |
| `0x2732` | a fence broken | `0x10`, front of the queue |
| `0x2733` | a tank filter decayed | `0x1a` |
| `0x2734` | a tank filter broken | `0x1a`, front of the queue |

Shows. The audiences are those the ports send to. The world manager also forwards `0x2711`..`0x2713`, `0x2715`,
`0x2717` and `0x272a`..`0x272d` from `W` to habitats and grandstands, keeping both values.

| Code | Meaning | Audience (target) | `+0x10` | `+0x14` |
|---|---|---|---|---|
| `0x2711` | show announced | `W` | | |
| `0x2713` | sent on the show's own info; forwarded to grandstands as `0x2712` | `W` | | |
| `0x2714` | start the show (`ZTShowInfo::listen`); sender not identified | `S` | | |
| `0x2715` | show ended | `W` | satisfaction percent | rest bonus |
| `0x2716` | abort the show: habitat removed or tank drained | `S` (show id) | | |
| `0x2717` | show aborted | `W` | | |
| `0x271a` | no trick this turn; units take it as the show starting | `U` (unit) | | |
| `0x271b` | unit arrived at the show | `U` (unit), `W`, `S` (show id) | | |
| `0x271d` | next trick | `W`, `U` (unit), `K` | | trick index, to keepers |
| `0x271e` | trick ended | `U` (itself) | | |
| `0x271f` | keeper's part after a trick | `K` | | trick index |
| `0x2722` | trick aborted | `U` (itself) | | |
| `0x2723` | item or show stopped | `W`, `U` (unit) | | |
| `0x2724` | trick cue | `U` (unit) | | |
| `0x2725` | trick called | `W`, `U` (unit), `S` (show id) | | |
| `0x272a` | bad trick | `W` | trick score, 0 if unscored | margin past the threshold |
| `0x272b` | ordinary trick (skipped by guests' reactions) | `W` | trick score | |
| `0x272c` | good trick | `W` | trick score | margin |
| `0x272d` | great trick | `W` | trick score | margin |
| `0x2735` | applause sound | `W` | show id | sound argument |
| `0x2736` | boo sound | `W` | show id | |

`0x2735` and `0x2736` are delayed `0x87` ticks. No pointer was found in the values of a show event.

## Research, awards, marketing and cheat names

Order, offsets and versions are checked against the decompiled functions.

### `ZTResearchMgr::save` (`0x0047a923`)

A zero word, then tagged records for every branch, each followed by its categories and each category by its programs,
then a tag of `-1`. Every record starts with a 4-byte tag and the object's id. `load` reads the block above `0x27` and
matches records by id.

| Record | Tag | Field | Size | Name | Status |
|---|---|---|---|---|---|
| branch | 0 | `+0x0c` | 4 | branch id | named |
| | | `+0x44` | 4 | funding level index; out of range loads as 0 | named |
| category | 1 | `+0x0c` | 4 | category id | named |
| | | `+0x34` | 1 | available for research (`pickRandomProgram`) | named |
| program | 2 | `+0x30` | 4 | program id | named |
| | | `+0x38` | 4, float | progress towards the cost at `+0x34` | named |

`load` first resets every branch to funding level 0, every category to available and every program to no progress. It
then runs `onCompletion` for the finished programs and `pickRandomProgram` for each branch. **The current program is not
saved**: the branch takes the first unfinished program with progress, or a random one of the lowest priority.

### `ZTAwardMgr::save` (`0x0047a064`)

A count, then a 4-byte award id each. `load` empties the list and adds each id with `addAward`.

### `ZTMarketingMgr::save` (`0x0047a0d7`)

One word: the funding level index, `+0xc` of the `ZTMarketing` object, or 0 without one. `load` reads it above `0x3a`;
an index out of range loads as 0.

### `ZTCheat::save` (`0x0047a10c`)

A count, then each name of the set at `DAT_00641860` as a length and bytes: the entity names whose name cheat has
fired (the port's `set_name`), so that a one-time bonus is not paid again. `load` empties the set for every version and
reads it from `0x68`.

## Play time (`ZTWorldMgr::save`, `0x0047704c`)

| Offset | Size | Name | Status | Load |
|---|---|---|---|---|
| `+0x208` | 4 | play time, milliseconds (`ZTWorldMgr::update`) | named | `0x3a` |
| `+0x204` | 4 | play time, seconds | named | `0x3a` |

Both are written even when an earlier part failed to save. Below `0x43` one more word follows and is dropped.

## Where the ports differ

- A show info record of a save below `99` gets pending script id 0 in the port and `0xffff` in vanilla (see "Shows").

## Outstanding port cleanup

Names and comments in the ports that disagree with this document.

### `ZTAnimal`

- Rename the port's constants to match (plan stage 8).
- One name for escape record `+0x2`: the port has `REC_STEP_IS_DESTINATION` and `REC_TRANSITION_AGAIN`.

### Habitats

- Rename in the port: `unknown_u32_2`, `unknown_u32_3`, `unknown_u32_4` and `unknown_nt_time` (the type is a 64-bit
  duration, not a date).
- Correct the port's comment that nothing reads `+0x128`.
- `refillHabitatInfo` adds show info `+0x88`, `+0x8c` and `+0x90`, the show upkeep, to the three upkeep rows.

### Shows

- Rename in the port: `flag_a`, `flag_c`, `flag_d`, `flag_f` of `ZTShowScriptState`; `sentinel` of a script (unused)
  and of an item (the trick `type`), and `ItemSnapshot::item_type`, which holds the trick type.

### `BFUnit`

- Rename in the port: `field_200`, `field_204`, `field_20f`, `BFCogGoal::field_48`.
- `BFUnitTail` calls `+0x174` `cog_goal_state` and `+0x180` `thought_state`; they are the sub-goal id and target tile.
- One name for animal `+0x374`: the port has `ESCAPE_TIMER`, `ESCAPE_WORD` and `ANIMAL_CAPTURED_BY_OFFSET`.

### `BFEntity`

- Rename in the port: `FIELD_138`, `FLAG_13C`, `FLAG_13F`, `EXTRA_BYTES`, `AIMGR_DEFAULT_FIELD_138`,
  `WORLD_SAVE_TAG_RVA`, `unknown_flag1` in `ztworld/entity.rs`.
- Correct the port's comments that call `+0xfc` a string or an unconstructed buffer.
- Rename in the port: `flag_58`, `dirty`, `removed` and `pending` of `BfBehaviorSet`; `flag_19` and `flag_1a` of
  `BfFunctionCall`; `ModeA` and `ModeB` of the play modes (`"normal"` and `"wait"`).

### `ZTGuest`

- Rename in the port: `STATE` (female), `CHANGES_MODE` (child), `FIELD_0X298`, `DATE` (arrival date).
- One name each for `+0x336` (`FLAG_0X336`, `SMELL_FLAG`, `SCARED_FLAG`), `+0x33e` (`RANDOM_DONE`, `SEARCH_LOCK`,
  `FORCE_CHECK`), `+0x33f` (`SEARCH_LOCK`, `NEEDS_FLAG`), `+0x338` (`FOLLOW_PENDING`, `FOLLOWING_FLAG_B`) and `+0x334`
  (`SITE_COUNTER`, `WORD_0X334`). `SEARCH_LOCK` names two different bytes.
- Correct the port's comment that `+0x298` is only saved and loaded.

### Staff

- Rename in the port: `INITIAL_COUNTDOWN`; `FIELD_0X294_OFFSET`, `FIELD_0X298_OFFSET` and `FIELD_0X2A0_OFFSET` of
  `ZTMaint`; `FIELD_0X298_OFFSET` of `ZTGuide`.
- Correct the port's comment that nothing reads the maintenance worker's `+0x294` and `+0x298`: `+0x294` is copied.

### World objects

- Rename in the port: `ENTITY_ANIM_FLAGS` in `ztbuilding/lifecycle.rs` is the colour choices vector `+0xfc`.

### `BFEvent`

- `BFEvent`'s `field_08`, `field_10`, `field_14`, `field_18`, `field_1a` and `field_1b` are the source id, the two values,
  the ticks left, the source tag and the audience.

### Zoo status

- `ZooStatus`'s `field_0x48` is the admission price tier and `field_0x4c` the zoo value; the comments calling either
  unresolved are out of date.
- `ZTGameMgr`'s `day_changed_flag` is `ZooStatus+0x18`: the month changed and the finance checks are due.

