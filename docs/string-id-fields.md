# String and type IDs

What `orchestrator/plans/dynamic-string-ids-plan.md` relies on: how many IDs are free to allocate, every place the game
derives one ID from another, and every ID a save holds.

## Allocated IDs

With the `experimental` feature, OpenZT assigns string IDs from keys (`openzt/src/string_ids.rs`). A key's ID is its
FNV-1a hash mapped into `1..30000`, probed forward to the first ID that meets the rules in the plan's "ID allocation".
`resource_manager/string_prepass.rs` allocates every declared key, habitats and locations included, in sorted order,
before the first archive loads.
`BFApp::loadString` serves the string at `N`, its long help at `N + 30000` and its article name at `N + 55000`.

| Key | Names |
|---|---|
| `mod_id:name`, `mod_id:name.attribute` | a string an OpenZT mod declares, or a Fluent message its `cNameID` or `cHelpID` names |
| `mod_id:habitat/name`, `mod_id:location/name` | a habitat or location |
| `openzt:expansion/name` | a custom expansion, allocated after loading |

Types have no key of their own: a `cNameID` or `cHelpID` written `@name` uses the key of that string or message. `mod_id` and string
names are therefore permanent once saves exist. Changing a string's displayed text keeps its ID; renaming the string or
the mod makes a new key, and saves holding the old one treat it as missing (see "Loading"). Renaming is not supported.
`previous_id` covers only a move from a hand-picked number.

A mod declares strings in any `defs/` file and refers to them in patch values:

```toml
[strings]
greeting = "Hello"

[strings.rock]
value = "Rock"
the = "the Rock"      # article name; optional
long = "A rock."      # long help; optional
tooltip = "A rock"    # any other attribute is a string with its own ID

[patches.example]
operation = "set_key"
target = "scenery/other/example.ai"
section = "Characteristics/Integers"
key = "cNameID"
value = "{strings.rock}"   # or {strings.rock.tooltip}, {other_mod.strings.name}
```

`openzt/scripts/string_id_determinism.py` checks that two launches and two load orders give the same IDs, with colliding
string, habitat and location keys.

### `@name` in config files

Any key in a config can be set to `@name` (or `@name.attribute`), a string its mod declares, or `@other.mod:name` for
another mod's. This works in the config files of a `combined` mod and in anything a mod's patches write. The number
replaces the reference before the game parses the file.

In `cNameID` and `cHelpID` the name can also be a Fluent message of `locales/`, with no `[strings]` entry. A `[strings]`
entry of the same name wins. Such a reference gets an ID whether or not any locale has the message, so IDs don't depend on
the language; a missing message is a load warning and the game shows the reference. The long help (`N + 30000`) is the
message's `.long` and the article name (`N + 55000`) its `.the`, each falling back to the value. `the` and `long` have no
ID of their own. A food type (`cFood = 1`) has its name formatted with how full it is, so each locale's message needs
one `%s`; a locale without is not used.

In any other key a name that is neither a declared string nor named by some `cNameID` or `cHelpID` is logged and left as
written.

```ini
[Characteristics/Integers]
cNameID = @rock       ; `the` of `rock` is the article name of a scenery type
cHelpID = @rockhelp   ; `long` of `rockhelp` is the long help

[m/tricks/ring]
id = @ring            ; likewise research `name`, item `nameID`, thoughts and references to these
```

Use `cNameID` and `cHelpID` this way for a mod's own types only. The game looks some stock types up by number (the lion's 5006 in
`ZTHabitat::reviseSpeciesList`, the deer in the cheats and in reproduction), so changing a stock type's `cNameID` breaks
them; vanilla crashes when the lion's is gone.

`openzt/scripts/fluent_name_ids.py` checks messages, with a save made in one language and loaded in another.
`openzt/scripts/symbolic_name_ids.py` checks the strings, and a save round trip through vanilla. There the IDs are kept
and the names are blank: the animal panel's sentence ends early ("<animal> does not like .") and nothing crashes.

### Migrating from hand-picked IDs

A mod that drops its language DLL, or its hand-picked numbers, declares each old number on the string that replaces it,
and writes `@name` where its configs had the number:

```toml
[strings.rock]
value = "Rock"
previous_id = 5500
```

Loading a save, with or without a trailer, turns 5500 into the ID of `rock` in every field below, unless:

- the trailer lists 5500 under a key, or
- something loaded still goes by 5500: a string table (including a DLL that is still installed), an override string, a
  user-content type, or a config's `cNameID`, `cHelpID`, `nameID`, `name` or trick `id`, or
- two keys declare it.

Previous IDs are never allocated. An attribute such as `tooltip` can't have one; declare it as a string of its own.
References saved to user-content (`.uca`, `.ucs`, `.ucb`) types before trailers can't be repaired: their IDs were counted
in load order.

A plain `.ztd` without `meta.toml` has no key namespace; it becomes a `combined` mod by adding `meta.toml` and `defs/`.

Checked by the live test `SAVE_ALIASES_LIVE` (every field) and `openzt/scripts/migration_aliases.py` (a real mod moving
to keys).

## Type sources

`provenance.rs` records which mod (ID and version) or ztd (lowercase file name) defined each entity type, keyed
`class/type/subtype` as a save names it. `list_type_sources()` lists them.

A type comes from a `(section, key)` of a manifest such as `animals.cfg` (two such entries where subtypes or a second
level are involved), or from the name of a `.ucs`/`.ucb`/`.uca` file. Its source is the one that first supplied all of
them in one file, in load order, counting files a later archive replaces and what mod patches write. So:

- A mod that overrides a stock type's manifest or `.ai` file does not take the type over.
- A mod that adds a subtype or a new entry to a stock manifest owns what it added.
- The game lists the files of archives OpenZT skips or fails to load, and makes a type from a user-content file's name
  alone, so those names are recorded against that archive too.

Checked by the live test `TYPE_PROVENANCE_LIVE` (every loaded type has a source) and
`openzt/scripts/type_provenance.py` (generated mods).

## Save trailer

With the `experimental` feature, the port's `ZTWorldMgr::save` appends a trailer after the world data
(`openzt/src/save_trailer.rs`, which documents the byte layout). Saves are written in payload format 3 (sectioned;
format 1 stays readable). Each section carries a 4-byte tag, `u16` version, `u16` flags (bit 0 = required), `u32`
length, `u32` CRC-32 and body, and is omitted when empty:

- `SIDS`: each allocated or user-content ID written to a field below, with its key (a `string_ids` key, or the name
  vanilla's user-type map at `0x006435a0` gives the ID);
- `CONT`: the type key and source of each entity in the world whose type no stock ztd defines (the list is in
  `provenance.rs`, compiled from the Complete Collection install);
- `EXPN`: the selected custom expansion, by key. The shared `saveGame` detour (`roofs.rs`) puts `0` in the header
  meanwhile;
- `MODS`: every enabled OpenZT mod's ID and version;
- `SCRP`: mods' saved script state (`scripting/saved.rs`), which holds no string IDs;
- `CHKS`: optional `u32` length and `u32` IEEE CRC-32 of everything before the trailer (header included), written when a
  trailer is written anyway and the save stream is readable (e.g. `atomic_save`'s `"w+b"` temp file; write-only callers
  omit it);
- `NAME`: entity IDs (`u32`) and exhibits by seed tile (`i32`, `i32`) whose saved name is not a default name in the
  saving language. When loaded in a different language (`0x00638618 == 0`), `BFEntity::load` and
  `ZTHabitatMgr::nameLoadedHabitats` apply the saved name for those listed and let vanilla discard the rest; when a save
  has no `NAME` section (vanilla or older saves), every saved name is applied instead.

An unknown optional section (or a known tag with a newer version and flags bit 0 clear) is kept as bytes and written
back by later saves of that zoo, and cleared by a new game or the next load. An unknown required section (flags bit 0
set) refuses the load on the same load paths as missing content, telling the player the save needs a newer OpenZT.
A damaged trailer (bad length, bad section CRC-32, or unreadable payload) or a `CHKS` length/CRC mismatch refuses the
load on the same load paths before the running zoo is touched, showing vanilla's damaged-file message (`0x133`). A save
without a trailer, or one truncated so far that its `OZTTRAIL` footer is gone, is not detected by this check.

A zoo saved with no mod enabled and none of the rest gets no trailer and saves byte-identically to vanilla. Every write site calls
`save_trailer::note(id)`; a new ID field needs one too. A derived ID (`N + 30000`, `N + 55000`) is not recognised.

### Loading

The `ZTUI::gameopts::loadFile` detour reads the trailer before vanilla reads the file. Every load site calls
`save_trailer::remap(id)`, once and before any check; a new ID field needs that too.

- An ID the trailer doesn't list is unchanged, unless it is a previous ID (see "Migrating from hand-picked IDs").
- A listed ID becomes the ID its key has now.
- A key nothing has gets a stand-in, the same one for the whole session: the saved ID if that still meets the
  allocation rules, else one probed from the key. It serves no string and is never allocated, and later saves list it
  under the missing key, so the reference returns with the content.
- The custom expansion is selected after vanilla applies the header. A missing one leaves `0`, and is not recorded in
  later saves.

A stand-in can't keep what the game drops on load: a missing favourite species is replaced, a missing item zeroed and a
missing research record skipped.

### Missing content

A save whose content list names a type nothing loaded has is refused before the running zoo is touched
(`missing_content.rs`), with a message naming the mods (ID and version) or ztds. Only the content list counts: a listed
ID with no key, such as a missing translation, gets a stand-in. A listed type that another mod, version or ztd supplies
now is logged and loaded.

| Way of loading | Vanilla | Checked in |
|---|---|---|
| `ZTUI::gameopts::loadGame` (`0x004cc0d7`), the load buttons | aborts the scenario, then `loadFile` | its `fopen` call at `0x004cc444`, redirected |
| `ZTUI::clickContinue` (`0x00485c7e`) | aborts the scenario, then `loadFile` | its detour, on `zoo.ini`'s `lastfile` |
| `clickGo` (`0x004ca34e`), a new freeform game | `startNewGame` aborts the scenario; `beginScenario` loads its save | its detour, on the scenario's `[start] savegame` |
| `initInstance` (a save on the command line) and `beginScenario` | `loadFile` | the `loadFile` detour |

A refusal leaves its string ID in `0x0063e3e0`, which `loadFile` otherwise sets to `0x131` (not a zoo), `0x132` (too
old), `0x133` (damaged) or `0x134` (too new), and which `ZTUI::gameopts::getErrorStringID` (`0x004a0a1c`) reads and
clears for the caller's dialog. Checked by the live test `MISSING_CONTENT_LIVE`.

A save on the command line (`zoo.exe "<path>"`; an unquoted path is opened only if a space follows it) restores its
custom expansion and mod content, and is refused with the same dialog when the mod is gone. `initInstance` lists the
custom expansions (`ZTUI::expansionselect::setup`) and loads the types before it calls `loadFile`. Checked by the launch
test `openzt/scripts/command_line_load.py`.

Test builds launched with `OPENZT_SHUFFLE_IDS` set give keys and user-content types other IDs, as another mod set
would.

The reimplementation test zoo does get a trailer: its guests know user-content species of installed mods. Byte
comparisons with vanilla therefore cut it off (`save_trailer::world_data_length`), as `sim_trace` does.

Checked by the live tests `SAVE_TRAILER_LIVE` (every field, the expansion and content) and `SAVE_TRAILER_REMAP_LIVE`
(every field after its key moves, goes and comes back), and `openzt/scripts/symbolic_name_ids.py` (a real mod, loaded by
vanilla and by a launch with shuffled IDs).

## ID fields in saves

Addresses are the vanilla save and load functions. "Species", "building" and "keeper" IDs are type IDs (`cNameID`).

### Guests (`ZTGuest::save` `0x0047873e`, `load` `0x00455fa2`)

| Field | Holds | Load with an unknown ID |
|---|---|---|
| `+0x31c` | favourite species | replaced by a random species |
| `+0x284`, low 19 bits | return building name ID (saved with its string) | kept |
| item slots, vector `+0x26c` | item IDs: the `nameID` of an item config | zeroed |
| seen species, vector `+0x278` | up to five species, appended by `ZTGoalGawk::init` and read by `doMimic` | kept |

### Units, scenery and thoughts

| Field | Holds | Save | Load | Load with an unknown ID |
|---|---|---|---|---|
| unit `+0x252` (`u16`, written only if non-zero) | current trick ID; not written for guests | `ZTUnit::save` `0x00478501` | `ZTUnit::load` `0x00454488` | kept |
| rubble `+0x15c` | type ID of the building or scenery the rubble came from | `ZTRubble::save` `0x006159c0` | `ZTRubble::load` `0x0048e392` | kept |
| `ZTThought::string_id` | thought text | `ZTThought::save` `0x0047a234` | `ZTThought::load` `0x00594e63` | kept |

### Shows

| Field | Holds | Save | Load | Load with an unknown ID |
|---|---|---|---|---|
| `ZTShowInfo` vector `+0x50` | scheduled species | `ZTShowInfo::save` `0x00610076` | `ZTShowInfo::load` `0x0046d779` | kept |
| `ZTShowInfo` map key (`+0x44`) | species, or the keeper ID `0x2550` | same | same | kept; two equal keys would collide |
| `ZTShow +0x8` (`ZTShowInfo+0xc`) | species of the current show | `ZTShow::save` `0x00612c91` | `ZTShow::load` `0x0046df38` | kept |
| `ZTShow +0xc` (`ZTShowInfo+0x10`) | keeper type: `0x2550` or `0` | same | same | kept |
| `ZTShowScript +0xc` | species the script is for | `ZTShowScriptMgr::save` `0x00479f44` | `ZTShowScriptMgr::load` `0x004c6ebd` | kept |
| `ZTShowScriptItem +0x6` (`u16`) | trick ID: the string ID of the trick's name (`ZTUI::showpanel::fillTrickLists` loads it) | `ZTShowScriptItem::save` `0x0061c471` | `ZTShowScriptItem::load` `0x0046d2d7` | kept |
| `ZTShowScriptItem +0x8` | species | same | same | item dropped unless it equals the script's species, which `addItem` requires |
| `ZTShowScriptItem +0x40` | building type the trick needs | same | same | kept; the trick fails validation |
| `ZTShowScriptItem +0x5c`, `+0x60` | normal and grayed help text, shown through a `u16` | same | same | kept |

Vanilla writes the script manager, scripts and items field by field. The port encodes them into one buffer
(`ztshow/script/script.rs`, `encode_item` and `encode_script`), so a write-site hook belongs there.

### Research and header

| Field | Holds | Save | Load | Load with an unknown ID |
|---|---|---|---|---|
| research records | branch, category and program IDs. Each is the config's `name` value, the string ID of its display name | `ZTResearchMgr::save` `0x0047a923` | `ZTResearchMgr::load` `0x00593c3c` | record skipped, so that entry's progress is lost |
| header expansion ID | selected expansion; custom IDs count from 5 in config order (`expansions.rs`) | `ZTUI::gameopts::saveGame` `0x004769ac` | `ZTUI::gameopts::loadFile` `0x00453000` | not checked |

The port serialises research into one buffer (`ztresearch/mgr/save.rs`, `serialize`).

### Values that are not IDs

| Saved data | Holds |
|---|---|
| Guest visited-site records | tile `x`, `y` of places seen |
| Other unit, animal and staff integers | entity IDs (predator, prey, mate, parent, followers, escaped animal), world and tile coordinates, need indices, counters, flags, dates |
| Unit `+0x254` | show ID, counted by `ZTShowMgr` |
| Keeper `+0x2a4` | the animal type's food category (`cKeeperFoodType`), not a type ID |
| Cog goal | goal enum, target entity IDs, coordinates, times. Goal objects save nothing |
| Behavior sets, behavior calls, move targets, names, cheat names | text |
| Tank filter, scenery, fence, tank wall, building | health, upkeep, dates, food units, strength, flags, money, user entity IDs, upgrade index |
| Ambient, map tiles | speed; elevation, slope, terrain type index, edge flags |
| Habitats | tiles, name text, money, visit counters, dates, tank water state |
| Show state and script states | entity IDs, trick index, flags |
| Event records (show and AI manager) | event codes, show and entity IDs, scores; some values are raw tile pointers |
| Scenario manager and goals | scenario path and each goal's state. Goal values come from the scenario file |
| Awards | the award config's `id`, a number of its own (`nameID` is separate and not saved) |
| Marketing | funding level index |
| Zoo status, game manager, world counters | money, counts, dates; counters keyed by type codename text |

### How this was checked

- Read every save function reachable from `ZTWorldMgr::save` (`0x0047704c`). All are ported; the entity classes are
  every override reached from `BFEntity::save` (`0x00477998`).
- `STRING_ID_FIELDS_SAVE_LIVE` saves the test zoo twice with a different value in each world-data field above, and
  requires the two saves to differ at exactly those places. It does not cover the header (`SAVE_TRAILER_LIVE` does).
- A one-off scan of the test zoo after 6000 ticks of play found no other written value that equals a loaded type's name
  ID, apart from world coordinates that happen to coincide.

## Vanilla tolerance

`openzt/scripts/vanilla_tolerance.py` writes IDs that meet the allocation rules into a zoo with a running dolphin show,
loads the save with every port off, and runs it for 2200 ticks. Every 100 ticks it fills the guest, habitat, object and
show panels, so the thought lists and trick lists are read; nothing is drawn. It saves and reloads half way through.
No case crashes or hangs the game, and each ID was confirmed to be in the file vanilla loaded.

### Appended data

A save with 64 KiB appended, ending in a length and a magic, loads and runs exactly as the same save without it: all 23
saves traced during the run are identical.

### Unknown IDs, field by field

| Field | Vanilla result |
|---|---|
| Guest favourite species | a random species on load |
| Guest return building | kept. The guest can't return until another building sets the value; the zoo ends with the same guest count as with a known building type it doesn't have (fewer than with none) |
| Guest items | zeroed on load |
| Guest seen species | kept |
| Rubble source type | kept. The bulldozer clears the pile and refunds $1 |
| Thought text | kept, listed blank |
| Unit current trick, with its script's trick IDs | kept; the trick finishes and shows go on |
| Show script trick not yet reached | the performer abandons it and goes on. Opening the show panel removes it from the script |
| Show script species | kept |
| Show script item species | item dropped on load; vanilla builds a default script |
| Show script item building, help | kept |
| Show schedule and map key (species absent, with its script) | kept; the schedule skips the species and other species' shows go on |
| Show map key with no schedule entry | kept |
| Show current species, keeper type | kept until the next show |
| Research branch, category, program | record skipped |
| Header expansion ID | `0` in the next save |

### States a remap must not produce

These stop a tank's shows for good. A real save doesn't hold them, and a known ID in the same place does the same:

- A performing unit's current trick (`+0x252`) that matches no item of its script: the show never ends.
- A scheduled species with no script in the show map: the schedule never moves past it.

### With the ports on

The script's `standin_` cases repeat every case above and below with the IDs listed in the trailer under keys nothing
has, and the ports on. All pass: no crash, the shows end up as in the vanilla case, and the last save still names a
missing key for each injected ID left. They found two port bugs, fixed:

- `ZTShowScript::load` kept items of another species than their script's. Vanilla loads them through `addItem`, which
  refuses them; keeping them stopped the shows.
- A maintenance task made from a loaded event holds the tile address the saving session had (`BFEvent` writes it raw).
  Following it crashed the ports, with or without any injected ID. `ZTGoalMaintDuties` now passes over a task whose tile
  is not a tile of the map.

### Absent types

Saves whose entities name types the game doesn't have, with their type IDs replaced by unknown ones. Each has units
whose goals target an absent entity (capture and gawk) and a habitat assigned to the trainer.

| Absent | Vanilla result |
|---|---|
| Dolphins, the only performers | entities skipped; no shows |
| Sea lions, sharing the dolphins' show tank | entities skipped; dolphin shows go on |
| The trainer, assigned to the show tank | skipped; no shows |
| Show toys, grandstands, tank filter | skipped; shows go on |
| Tank walls | skipped; the tanks are open, the dolphins escape and most guests leave; no shows |
| All of the above | loads and runs; almost no guests |

The last two are what missing content does to the zoo, not the effect of an ID in a field.

## Free ID count

On the development install (Complete Collection with its installed mods):

| | |
|---|---|
| IDs with `N` and `N + 30000` unused, outside the user type range | 22,496 |
| of those, also with no string at `(N + 55000) & 0xffff` (see below), as "ID allocation" requires | **19,936** |
| language DLLs / strings | 22 modules, 6191 strings |
| `zoo.exe` strings | 0 (it has no string table) |
| configs scanned | about 1,400 |

Counted by `openzt/src/string_ids.rs`: the console command `count_free_string_ids()`, or the
`STRING_IDS_FREE_COUNT_LIVE` test, which writes the same line to `openzt_test.log`.

What counts as used:

- Every string in `zoo.exe`, the `lang*.dll` files and the modules `BFApp::loadString` searches, and OpenZT's override
  strings.
- Every whole number in every loaded `.ai`, `.cfg`, `.ini`, `.lyt`, `.scn`, `.uca`, `.ucb` and `.ucs` resource, comment
  lines excluded. Which keys hold string IDs isn't known for every config, so this over-counts. `.ani` (frame geometry)
  and `.txt` (display text) are not scanned.
- ID 0 is never free: it means "no string".

A table that can't be read is logged and skipped; the strings of every other table still count.

Every literal ID the code passes to `loadString` is defined in a language DLL, so the DLL rule covers them.

## `LoadStringA` keeps 16 bits

`LoadStringA(module, id + 0x10000)` returns the string of `id` (checked against `lang0.dll`). A derived ID above 65535
therefore wraps in vanilla. OpenZT's `loadString` detour receives the full 32-bit value.

## `id + N` derivations

`G` is `GLOBAL_VAL_30000` (`0x00638090`, value 30000).

| Derivation | Where | Applies to | Covered by the rules |
|---|---|---|---|
| `id + G` long help | `BFUIMgr::displayHelp` (`0x0041b100`), `checkLastFile` (`0x0050ef37`, on 7123), `showStartup` (`0x0050f1c8`, on 7127) | help IDs | yes (`N + 30000`) |
| `id - G` | `UIControl::setText` (`0x0041afb5`, falls back to the short string), `UIElement::setTooltipId` (`0x00443bfc`) | any ID of `G` or more | yes (`N < 30000`) |
| `id + 30000` feminine | `ZTUnit::formatNameMessage` (`0x0049cfeb`); `getAnimalUnhappyWithSceneryString` picks 9990 or 39990 | message IDs | yes (`N + 30000`) |
| `id - 30000`, `id - 55000` | `BFEntityType::isUserTypeID` (`0x00404cb4`), `getBaseUserID` (`0x005fe25c`), `getUserDataIndex` (`0x005fe27a`); `BFApp::loadString` answers user type IDs from the type | 19000..=21999 | yes (range excluded) |
| **`cNameID + 55000`** | `getAnimalUnhappyWithSceneryString` (`0x00616c3e`) | any scenery type an animal dislikes | yes (`(N + 55000) & 0xffff`) |

Fixed base plus a small index (not derived from a content ID, and the bases are stock strings): `ZTFood::createName`
(6450 + fullness), `bfinternat::getMonthAbbreviation` (22101 + month), `ZTMapView::confirmMergeHabitats` (157 + 0..3),
`updateInfo` (`0x0047108a`, 3530 + n), `BFUIMgr::start` (600 + n), `checkLastFile` (7123 + n).

### `cNameID + 55000`

The language DLLs hold the name with its article there: 6002 is "Zoo Entrance", 61002 "the Zoo Entrance". The animal
info panel builds "<animal> is unhappy with <that string>" from it, so the plan's rules reserve it:

- 2,560 of the free IDs have some other string at `(N + 55000) & 0xffff`. For `N < 10536` that is a direct hit (e.g.
  `N = 6` shows the long help of 25006); from 10536 up the ID wraps to `N - 10536`.
- An allocated scenery name needs its own string there, or the message ends with nothing.

## How the search was done

- `loadString`'s ID argument traced back from all its call sites, through wrapper parameters (virtual wrappers such as
  `UIControl::setText` are not followed past the vtable).
- Every instruction with an immediate of ±30000, ±55000 or 60000, and every reader of `G`.
- Every constant added to a value returned through a vtable slot `+0x20` (`getNameID`) or `+0x24`, across all
  functions. Small offsets added to an ID read straight from a field are not covered by any of these.
