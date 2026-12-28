//! Sizes in bytes of the vanilla classes that live tests fake. Each one is the size vanilla passes to `operator new`; the
//! address is that call site in `zoo.exe`.
//!
//! A fake of a polymorphic base needs the size of the most derived class the code under test will treat it as.

// Managers
/// `0x00527dcc`, `CreateZTGameMgr`
pub(crate) const ZT_GAME_MGR: usize = 0x11b0;
/// `0x00464993`, `ZTWorldMgr::create`
pub(crate) const ZT_WORLD_MGR: usize = 0x218;
/// `0x00525967`, `ZTAIMgr::create`
pub(crate) const ZT_AI_MGR: usize = 0x150;
/// `0x00464927`, `CreateZTHabitatMgr`
pub(crate) const ZT_HABITAT_MGR: usize = 0x70;
/// `0x0051f7a0`, `CreateZTShowMgr`
pub(crate) const ZT_SHOW_MGR: usize = 0x44;
/// `0x005280c5`, `CreateDXSndMgr`
pub(crate) const DX_SND_MGR: usize = 0x30;
/// `0x005ab832`, `ZTHabitat::setIsShowExhibit`
pub(crate) const SND_SOUND: usize = 0x8;
/// `0x004505ff`, `BFSndMgr::newSoundGroup`
pub(crate) const SOUND_GROUP: usize = 0x14;

// Entities
/// `0x005fe1d0`, `BFEntityType::createEntity`
pub(crate) const BF_ENTITY: usize = 0x154;
/// `0x0041297f`, `ZTSceneryType::createEntity`
pub(crate) const ZT_SCENERY: usize = 0x158;
/// `0x004fd1e6`, `ZTFoodType::createEntity`
pub(crate) const ZT_FOOD: usize = 0x158;
/// `0x00451356`, `ZTBuildingType::createEntity`
pub(crate) const ZT_BUILDING: usize = 0x1d0;
/// `0x0045cd73`, `ZTTankWallType::createEntity`
pub(crate) const ZT_TANK_WALL: usize = 0x474;
/// `0x004f6068`, `ZTGuestType::createEntity`
pub(crate) const ZT_GUEST: usize = 0x348;
/// `0x0059b558`
pub(crate) const ZT_GUIDE: usize = 0x2a4;
/// `0x00457b56`
pub(crate) const ZT_KEEPER: usize = 0x2ac;
/// `0x004c5eb5`
pub(crate) const ZT_MAINT: usize = 0x2c4;
/// `0x0048e378`, `ZTRubble` allocation
pub(crate) const ZT_RUBBLE: usize = 0x164;
/// `0x005b3a5d`, `ZTFence` allocation
pub(crate) const ZT_FENCE: usize = 0x178;
/// `0x00453d49`, `ZTAnimalType::createEntity`. The largest `BFUnit` subclass, so also the size of a unit fake whose
/// class is not fixed.
pub(crate) const ZT_ANIMAL: usize = 0x3b8;

// Other
/// `0x00525e29`, `ZTScenarioMgr` allocation
pub(crate) const ZT_SCENARIO_MGR: usize = 0x4c;
/// `0x0044e394`, `ZTHabitatMgr::createHabitat`
pub(crate) const ZT_HABITAT: usize = 0x178;
/// `0x0045b8a7`, `ZTHabitatMgr::createHabitat`
pub(crate) const ZT_TANK_EXHIBIT: usize = 0x1e8;
/// `0x0044eb07`, `ZTHabitat::pathPlaced`
pub(crate) const ZT_VIEWING_AREA: usize = 0x5c;
/// `0x005ab7d6`, `ZTHabitat::setIsShowExhibit`
pub(crate) const ZT_SHOW_INFO: usize = 0xa8;
/// Never allocated on its own: `ZTShowInfo`'s constructor builds it at `+4` (`0x004cc895`) and the next member starts at `+0x44`.
/// It holds a `ZTShowState` at `+0x18` (`0x004cca31`), and that state's last store is a byte at state `+0x24`, so a state is
/// `0x28` and a show `0x18 + 0x28`. The state's tree head is show `+0x34` and its size count, which every vanilla insert reads
/// and bumps, is show `+0x38`.
pub(crate) const ZT_SHOW: usize = 0x40;
/// `0x005c8f67`, `ZTFence::setBroken`
pub(crate) const DX8_SOUND: usize = 0x24;

// Entity types
/// `0x004beacb`, the `ZTAnimalType` loader. The largest entity type, so the size of a type fake whose class is not fixed.
pub(crate) const ZT_ANIMAL_TYPE: usize = 0x49c;

// Show scripts and path types
/// `0x0046d1d9`, `ZTShowScriptMgr::load`
pub(crate) const ZT_SHOW_SCRIPT: usize = 0x14;
/// `0x004b919a`, `list<ZTShowScriptItem>::insert`: a `0x84` byte node less its two links
pub(crate) const ZT_SHOW_SCRIPT_ITEM: usize = 0x7c;
/// Held by value in vectors with a `0x2c` byte stride (`0x0060e8c7`), so it has no `operator new` site.
pub(crate) const BF_PATH_TYPE_INFO: usize = 0x2c;

// Tiles
/// `BFTile`, allocated as an array with a computed size, so it has no single `operator new` site; vanilla's element stride is `0x8c`
/// (the repo's `size_of` assertion and the page-heap finding in `AGENTS.md` agree).
pub(crate) const BF_TILE: usize = 0x8c;

// Units
/// `0x005ffe3e`, the `BFUnit` allocation.
pub(crate) const BF_UNIT: usize = 0x214;

// Embedded in `ZTViewingArea` at `+0x04`; the viewing area's own tile vector starts at `+0x40` and the observable area's last
// vector (`ZTObservableArea::ZTObservableArea`, `0x0044ef63`) ends at its `+0x3c`, so it is exactly `0x3c`.
pub(crate) const ZT_OBSERVABLE_AREA: usize = 0x3c;

// Goals
/// Embedded in `BFUnit` at `+0x158`, so it has no `operator new` site. `BFCogGoal::BFCogGoal` (`0x004f5852`) writes through `+0x5c`,
/// which is also where the repo's `0x60` assertion ends, and the next `BFUnit` member is at `+0x1bc`, so the real size is `0x60`
/// to `0x64`. Nothing known touches `+0x60`.
pub(crate) const BF_COG_GOAL: usize = 0x60;
/// `ZTScenarioGoal::create`; the largest goal class, so also the size of a goal fake whose class is not fixed. The other goals are
/// `0x14` to `0x24`.
pub(crate) const ZT_SCENARIO_SIMPLE_GOAL: usize = 0x50;
