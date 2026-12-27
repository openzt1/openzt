# String and type IDs

What `orchestrator/plans/dynamic-string-ids-plan.md` relies on: how many IDs are free to allocate, and every place the
game derives one ID from another.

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
