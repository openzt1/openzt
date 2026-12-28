# `BFApp::loadString` limits

`BFApp::loadString` (`0x404e0a`, `__thiscall`, `this`, string ID, buffer) takes no buffer size. Every caller passes at
least **512 bytes**, and the language DLL path writes at most that.

## What vanilla writes and returns

For a string from a language DLL (`LoadStringFromResource`, `0x404e72`, called with `0x200`):

- the modules in `BFApp+0x458..+0x45c` are tried in order until one gives a non-empty string;
- `LoadStringA` writes at most 511 bytes and a NUL, converting to the process's ANSI code page;
- a DBCS lead byte left alone by the cut is removed (`IsDBCSLeadByte`, so under the UTF-8 code page a character **can**
  be split);
- the return value is the length in bytes of what was written, **without** the NUL, or `0` if no module has the string
  (the buffer then starts with a NUL).

For a user-type ID (`BFEntityType::isUserTypeID`, `0x404cb4`: 19000-21999, and the same range offset by 30000 and by
55000) the player's text is copied from the user type's data **with no bound**, and the return value is its length
without the NUL. With no such type, `0` is returned and the buffer is left alone.

## What the detour does

`string_registry`'s detour answers for OpenZT's own strings, the overrides and the cached language DLL strings. It cuts
them to 511 bytes without splitting a character and returns the number of bytes written. User-type IDs are never
answered from the DLL cache (the DLLs hold placeholders at 19000 and 21999), and reach vanilla, whose unbounded copy is
unchanged.

Text is encoded for the game with `encoding_utils::game_encoding`: the process code page, which is **UTF-8** on a
machine with Windows' "use Unicode UTF-8 for worldwide language support" option. `encoding_utils::encode_to_ansi` is
not the same there: it encodes to the locale's legacy page.

`LOAD_STRING_BOUNDED_LIVE` and `LOAD_STRING_MATCHES_VANILLA_LIVE` cover this.

## Formatted text

Fitting in the buffer is not enough for a string vanilla formats: callers such as `ZTKeeper::getGoalText` `sprintf` the
loaded string and a name into a second 512-byte buffer, unbounded. A format string has to leave room for its arguments.

## Buffers per caller

All 147 `CALL`s of `0x404e0a` in `zoo.exe` (there are no jumps to it and no stored pointers) pass a buffer of 512
bytes, or 516 in `ZTGuest::consumeItem` and one `clickDownload` site. Regenerate with
`openzt/scripts/ghidra/FindLoadStringBuffers.java`. Where it reads a stack buffer short (`ZTUI::showpanel::init`,
`UIControl::load`, `ZTKeeper::getGoalText`, `ZTApp::meth_0x536e86`, `ZooStatus::fGrantDonation`, `fillScenarioList`,
`clickImport`), the disassembly gives 512.

Buffers that are not stack locals:

| Caller | Buffer |
|---|---|
| `BFApp::storeTypedata` (`0x53797b`) | `BFApp+0x29` and `BFApp+0x229` |
| `makeFileFilter` (`0x4cc6eb`) | its caller's stack buffer (`ZTUI::gameopts::loadGame`, `saveGame`) |
| `bfinternat::init` (`0x5358b7`) | globals `0x63bbec`, `0x63bdec`, `0x63bfec`, `0x64d8f0` |
| `ZTUI::general::formatDoubleArg` (`0x6069e8`) | global `0x6548d8` |
| `getAnimalUnhappyWithSceneryString` (`0x616c3e`) | global `0x654b18`, and a stack buffer |

Callers, with the number of call sites in each (the two `switchD` fragments share instructions with
`BFApp::buildString`; `0x626205` is not a defined function in Ghidra and has one site):

| Caller | Address | Sites |
|---|---|---|
| `UIControl::setText` | `0x41afb5` | 2 |
| `BFApp::buildString` | `0x41ca7f` | 3 |
| `switchD_0058943f::caseD_64` | `0x41cc71` | 2 |
| `BFEntity::createName` | `0x41e84f` | 1 |
| `ZTGuest::consumeItem` | `0x42d380` | 1 |
| `ZTHabitat::createName` | `0x44df34` | 1 |
| `ZTTankExhibit::fill` | `0x459d94` | 1 |
| `updateInfo` | `0x47108a` | 1 |
| `ZTKeeper::getGoalText` | `0x471399` | 13 |
| `ZTMaint::getGoalText` | `0x4725ea` | 11 |
| `addSpeciesFromHabitat` | `0x47375c` | 1 |
| `collectAnimalTypes` | `0x473978` | 1 |
| `ZTUI::showpanel::fillTrickLists` | `0x4751dc` | 2 |
| `addTrick` | `0x47594f` | 1 |
| `ZTUI::gameopts::saveGame` | `0x4769ac` | 1, and 1 through `makeFileFilter` |
| `ZTHelicopter::getGoalText` | `0x48c9ef` | 5 |
| `ZTTankExhibit::setWaterPurity` | `0x49340d` | 1 |
| `UIMessageQueue::addMessage` | `0x49cd46` | 1 |
| `ZTUnit::formatNameMessage` | `0x49cfeb` | 1 |
| `ZTAnimalType::loadCharacteristics` | `0x4b6c51` | 2 |
| `ZTApp::initInstance` | `0x4bc17f` | 4 |
| `fillScenarioList` | `0x4cacf3` | 1 |
| `makeInitialDir` | `0x4cb6b6` | 1 |
| `ZTUI::gameopts::loadGame` | `0x4cc0d7` | 1, and 1 through `makeFileFilter` |
| `makeFileFilter` | `0x4cc6eb` | 1 |
| `UIControl::load` | `0x4d32c9` | 2 |
| `ZTUnit::createName` | `0x4e1b58` | 1 |
| `ZTBuilding::createName` | `0x4e530d` | 1 |
| `ZTHabitatMgr::formatHabitatMessage` | `0x4e877d` | 1 |
| `ZTThought::getString` | `0x4edbfc` | 1 |
| `ZTScenery::setFoodUnits` | `0x4f429d` | 2 |
| `ZTGuest::createName` | `0x4f70e4` | 1 |
| `ZTFood::createName` | `0x4fd3d4` | 1 |
| `BFUIMgr::confirmDialog` | `0x4fff2c` | 1 |
| `FUN_00512970` | `0x512970` | 9 |
| `FUN_00512c97` | `0x512c97` | 1 |
| `FUN_00513512` | `0x513512` | 1 |
| `ZTUI::showpanel::init` | `0x5167ca` | 1 |
| `ZTUI::expansionselect::init` | `0x516b0a` | 1 |
| `FUN_0051dee9` | `0x51dee9` | 1 |
| `BFUIMgr::start` | `0x51e3b8` | 1 |
| `bfinternat::getMonthAbbreviation` | `0x52f74b` | 1 |
| `ZTApp::getNextScreenshotName` | `0x5330cd` | 1 |
| `BFApp::initInstance` | `0x5340ba` | 1 |
| `FUN_00534288` | `0x534288` | 2 |
| `bfinternat::init` | `0x5358b7` | 4 |
| `FUN_00536de0` | `0x536de0` | 1 |
| `ZTApp::meth_0x536e86` | `0x536e86` | 3 |
| `BFApp::storeTypedata` | `0x53797b` | 2 |
| `switchD_0041ce69::caseD_31` | `0x589498` | 1 |
| `BFEntityType::loadUserData` | `0x597337` | 1 |
| `lpTopLevelExceptionFilter_005fd602` | `0x5fd602` | 1 |
| `FUN_005fdd7e` | `0x5fdd7e` | 1 |
| `BFEntityType::operator_lt` | `0x5fe2b5` | 2 |
| `ZTUI::general::formatDoubleArg` | `0x6069e8` | 1 |
| `FUN_0060b281` | `0x60b281` | 1 |
| `clickImport` | `0x60b4d3` | 1 |
| `clickDownload` | `0x60b7f0` | 2 |
| `downloadCompleted` | `0x60bb54` | 1 |
| `ZTUnit::fZooMessageEntity` | `0x612f22` | 1 |
| `ZooStatus::fGrantDonation` | `0x613e4a` | 2 |
| `setShowSpecies` | `0x6158a0` | 1 |
| `getAnimalUnhappyWithSceneryString` | `0x616c3e` | 2 |
| `ZTGuide::getGoalText` | `0x61b756` | 3 |
| `ZTScenarioSimpleGoal::eval11` | `0x61bb06` | 1 |
| `FUN_00626b71` | `0x626b71` | 26 |
