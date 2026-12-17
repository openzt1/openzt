//! Sizes in bytes of the vanilla classes that live tests fake. Each one is the size vanilla passes to `operator new`; the
//! address is that call site in `zoo.exe`.
//!
//! A fake of a polymorphic base needs the size of the most derived class the code under test will treat it as.

// Managers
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
/// `0x00453d49`, `ZTAnimalType::createEntity`. The largest `BFUnit` subclass, so also the size of a unit fake whose
/// class is not fixed.
pub(crate) const ZT_ANIMAL: usize = 0x3b8;

// Other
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
