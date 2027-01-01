#![allow(dead_code)]
/// Centralized registry for accessing global C++ manager instances
mod globals;

/// Reimplementation of the BFRegistry, a vanilla system used to store pointers to the ZT*Mgr classes. In theory this
/// allowed customization via zoo.ini, but in practice it appears unused.
mod bfregistry;

/// bfmgr module reimplements the destructors of `BFMgr`, the base of every manager.
mod bfmgr;

/// Hooks into the vanilla game's logging system to re-log messages with the default OpenZT logger.
mod capture_ztlog;

/// Basic development console, includes a server that listens for a client connection to recieve commands from,
/// functions for registering commands with a function callback and hooks so that a command is run every game update
mod command_console;

mod ztworld;
pub(crate) use ztworld as ztworldmgr;

mod resource_manager;

/// Centralized logging initialization
pub mod logging;

/// Terminal User Interface console
#[cfg(feature = "tui")]
mod tui_console;

/// Reading and changing the state of the UI, contains hooks for UI elements and some basic UI manipulation functions.
mod ztui;

/// Assembly patches and functions to fix bugs in the vanilla game.
///
/// Currently fixes a crash when a maintenance worker tries to fix a
/// fence 1 tile away from the edge of the map, and a bug where the
/// game crashes if a zoo wall that is one tile away from the edge
/// of the map is deleted.
#[cfg(target_os = "windows")]
mod bugfix;

/// Methods for reading the vanilla ZTAdvTerrainMgr class, which contains information about terrain types.
mod ztadvterrainmgr;

/// Reimplementation of vanilla handling of Expansion Packs, including the ability to define custom expansions.
///
/// Default behaviour adds in an expansion called "Custom Content" which includes all non-vanilla entities.
/// Expanding the Expansion dropdown is also handled here.
mod expansions;

/// Reimplementation of the vanilla BFApp::loadString, has functions to add a string to the OpenZT string registry,
/// will fallback to the vanilla BFApp::loadString if the string is not found in the registry.
mod string_registry;

/// Measures the ID space free for allocated string and type IDs.
mod string_ids;

/// Text mods ship as Project Fluent files.
mod localisation;

/// Records which mod or ztd defined each entity type.
mod provenance;

/// The trailer appended to saved zoos: the keys behind their IDs and the content they use.
mod save_trailer;

/// Refusing to load a save whose mods or ztds aren't installed.
mod missing_content;

/// Atomic saves for `ZTUI::gameopts::saveGame` (write to `.tmp`, back up to `.bak`, rename on success).
mod atomic_save;

/// Helper methods for parsing binary data, including reading and writing binary data to and from buffers.
mod binary_parsing;

/// Encoding utilities for handling text from game files with various encodings (UTF-8, Windows ANSI code pages).
mod encoding_utils;

/// Win32 SYSTEMTIME and FILETIME tick conversion utilities.
pub mod systemtime;

/// Basic 2D and 3D geometry types and directions.
pub mod geom;

/// Vanilla MSVC container layouts: `std::deque` iterators, `std::list` nodes and freelists, the red-black tree behind
/// `std::map`/`std::set`, and the 3-word `std::vector` header.
pub mod msvc_deque;
pub mod vanilla_list;
pub mod vanilla_pool;
pub mod vanilla_rbtree;
pub mod vanilla_vector;

/// ZTAF Animation file format parsing, writing and some modification methods.
///
/// Based on documentation at <https://github.com/jbostoen/ZTStudio/wiki/ZT1-Graphics-Explained>
mod animation;

/// Structs that mirror ZT Entity types and their properties. Currently there are many missing fields.
mod bfentitytype;

/// BFConfigFile is the vanilla base class for anything that loads itself from a .cfg-style INI
/// block (e.g. the ZTResearch* classes); this module models its raw memory layout.
mod bfconfigfile;
/// bfinifile module reimplements BFIniFile, the reader and writer of the game's zoo.ini settings.
mod bfinifile;
/// bfinternat module reimplements vanilla's currency text functions.
mod bfinternat;
/// bfcategory module reimplements the vanilla BFCategory id-to-value map.
mod bfcategory;

/// ztgame module has commands to interact with the live zoo stats such as cash, num animals, species, guests, etc. via the vanilla ZTGameMgr class, and MenuMusicHandler.
mod ztgame;
pub(crate) use ztgame as ztgamemgr;
#[allow(unused_imports)]
pub(crate) use ztgame::menu_music_handler as ztgamemgr_menumusichandler;

/// ztgameopts module - `ZTUI::gameopts` reimplementation (`startNewGame` / `0x004ca15d`).
mod ztgameopts;

/// zoostatus module - vanilla ZooStatus reimplementation. ZooStatus is the finance/rating tracker ZTGameMgr
/// embeds inline at its own +0x10; ztgamemgr.rs's per-method call sites call the reimplemented
/// `impl ZooStatus` methods directly since both stay vanilla-layout-compatible in the same memory
/// block. Stage 8 adds this module's own address-level detours (`zoostatus::init()` below).
mod zoostatus;

/// ztmapview is the main view in zoo tycoon, all map interaction is done through this class.
pub mod ztmapview;

/// zthabitat module has commands to interact with habitats/exhibits/tanks via the vanilla ZTHabitatMgr class.
mod zthabitat;
pub(crate) use zthabitat as zthabitatmgr;

/// ztresearch module has structs and methods for the vanilla ZTResearchMgr/ZTResearchBranch/ZTResearchCategory/ZTResearchProgram
/// classes, which drive the zoo's research tree, funding levels and program completion effects.
mod ztresearch;

/// ztmarketing module has structs and methods for the vanilla ZTMarketingMgr/ZTMarketing/
/// ZTMarketingFundingLevel classes, which drive the zoo's marketing spend and funding-level selection.
mod ztmarketing;

/// ztthought module has structs and methods for the vanilla ZTThoughtMgr/ZTThought classes, which
/// track the "thought bubble" messages guests/animals display (e.g. "caught prey").
mod ztthought;
pub(crate) use ztthought as ztthoughtmgr;

/// ztmegatilemgr module has structs and methods for the vanilla ZTMegatileMgr/ZTMegatile classes, which
/// recalculate terrain "megatile" (5x5 tile block) guest-density/esthetic-bonus characteristics.
mod ztmegatilemgr;

/// ztawardmgr module has structs and methods for the vanilla ZTAwardMgr class, which tracks earned
/// zoo-achievement awards and the award.cfg catalogue.
mod ztawardmgr;

/// ztscenario module has the scenario goal engine: `ZTScenarioSimpleGoal`'s goal evaluation.
mod ztscenario;

/// ztaimgr module has the vanilla ZTAIMgr/BFAIMgr AI manager's leaf vtable methods (random-walk extents,
/// move-speed classifiers, constant parameter lookup, entity removal).
mod ztaimgr;

/// ztshow module contains the Marine Mania show subsystem:
/// ZTShow, ZTShowInfo, ZTShowMgr, ZTShowScriptMgr, ZTShowState, ZTShowScriptState, ZTShowUI.
mod ztshow;
#[allow(unused_imports)]
pub(crate) use ztshow::info as ztshowinfo;
#[allow(unused_imports)]
pub(crate) use ztshow::mgr as ztshowmgr;
#[allow(unused_imports)]
pub(crate) use ztshow::script as ztshowscriptmgr;
#[allow(unused_imports)]
pub(crate) use ztshow::script_state as ztshowscriptstate;
#[allow(unused_imports)]
pub(crate) use ztshow::state as ztshowstate;
#[allow(unused_imports)]
pub(crate) use ztshow::ui as ztshowui;

/// bfevent module reimplements the `BFEvent` record (constructor/init/load/save) that `ZTShowInfo`'s and
/// `BFEventMgr`'s event vectors hold by value.
mod bfevent;
mod bfeventlistener;
mod bfeventmgr;

/// owned_strings module holds the Rust-owned buffers behind vanilla-layout strings and `vector<string>`s that the
/// behavior-set code keeps (`BFFunctionCall`, `BFBehaviorSet`), freeing vanilla-built ones through vanilla's allocator.
mod owned_strings;

/// bfscriptmgr module reimplements `BFScriptMgr::parseFunction`, the call-string parser behind
/// `BFBehaviorSet::executeCall`.
mod bfscriptmgr;

/// bfbehaviorset module reimplements the small `BFBehaviorSet` methods (`setName`, `removeHead`, `clear`,
/// `killChild`, `executeHead`, `executeCall`) that drive the AI behavior-script runner.
mod bfbehaviorset;

/// bfentity module reimplements `BFEntity`'s constructor, the base of every entity class.
mod bfentity;

/// ztscenery module reimplements `ZTScenery`, the base of buildings, fences, food, paths and rubble.
mod ztscenery;
/// ztfence module reimplements `ZTFence`, the `ZTScenery` subclass behind fences and gates.
mod ztfence;

/// zttankwall module reimplements `ZTTankWall`, the `ZTFence` subclass behind tank exhibit walls and gates.
mod zttankwall;

/// bfoverlay module reimplements `BFOverlay`, the `BFEntity` subclass for map overlays.
mod bfoverlay;

/// ztambient module reimplements `ZTAmbient`, the drifting ambient overlay (clouds, birds) with its shadow and sounds.
mod ztambient;

/// ztfood module reimplements `ZTFood`, the food pile scenery class.
mod ztfood;

/// ztrubble module reimplements `ZTRubble`, the rubble scenery class.
mod ztrubble;

/// ztpath module reimplements `ZTPath`, the walkable path scenery class.
mod ztpath;

/// zttankfilter module reimplements `ZTTankFilter`, the scenery class that cleans a tank's water.
mod zttankfilter;

/// leaf_queries module reimplements small read-only vanilla functions (`ZTMapView::isUndoing`, `BFApp::getInstalledExpansion`, ...).
mod leaf_queries;

/// ui_leaves module reimplements small vanilla UI functions (element flags, list box items, global UI triggers).
mod ui_leaves;

/// std_containers module reimplements the `std::string` operations and the `std::list<T>` operations vanilla shares across its list classes.
mod std_containers;

/// std_sort module reimplements the `std::sort` instantiation vanilla shares across its pointer sorts.
mod std_sort;

/// std_vectors module reimplements the `std::vector<T>` operations vanilla shares across its classes.
mod std_vectors;

/// std_trees module reimplements the `std::map`/`std::set` constructors, clears, destructors, inserts and assignment vanilla shares by node size.
mod std_trees;

/// game_rand module reimplements the game's `rand`.
mod game_rand;

/// bfmap module reimplements `BFMap`'s movement rules: `getCollision`, `validateNotBlocked` and `validate`.
mod bfmap;

/// bftile module reimplements `BFTile`'s edge and unit writers and the screen-rectangle helpers beneath them.
mod bftile;

/// bfterrainimage module reimplements `BFTerrainImage::computeImageSize`.
mod bfterrainimage;

/// bfpathfinder module reimplements `BFPathFinder`'s cost, estimate and validity callbacks and `getPenultimatePos`.
mod bfpathfinder;

/// bfgoal module reimplements `BFCogGoal` and holds the layout of `BFGoal`.
mod bfgoal;

/// bfunit module reimplements `BFUnit::getMoveAnimSpeed`.
mod bfunit;

/// bfunittype module holds the `BFUnitType` handle and field offsets, the type/factory class for `BFUnit`.
mod bfunittype;

/// gxmixer module reimplements `GXMixer`'s read-side methods.
mod gxmixer;

/// gxlleanim module reimplements the `GXLLEAnim` and `GXLLEAnimSet` teardown.
mod gxlleanim;

/// dx8sound module reimplements `DX8Sound`'s constructor.
mod dx8sound;
/// sound module reimplements the `SNDSound` handle, the sound manager's small methods and `SoundGroup::play`.
mod sound;
/// type_setters module reimplements the functions that change every matching entity type: the research effects.
mod type_setters;
/// ztcheat module reimplements vanilla's cheats (`ZTCheat`).
mod ztcheat;
mod ztvisibility;
#[cfg(feature = "perf-stats")]
mod perf_stats;

/// ztanimal module reimplements the vanilla ZTAnimal zoo animal entity in place over vanilla memory.
mod ztanimal;
mod ztapp;
mod bfuimgr;
mod ztui_panels;
/// bfresource module reimplements `BFResourceDir`, `BFResourceZip`, `BFResourcePtr` helpers, and `ZLibBuffer`/`ZLibControl`.
mod bfresource;
/// ztanimaltype module reimplements the animal entity-type class (`ZTAnimalType`) in place over vanilla memory.
mod ztanimaltype;
/// ztscenerytype module reimplements the scenery and building entity-type classes (`ZTSceneryType`, `ZTBuildingType`) in place over vanilla memory.
mod ztscenerytype;
/// ztscenerytype_config module reimplements the scenery family's small config loaders (global loaders, `pushSatisfier`, the scenery/food/rubble/path `loadCharacteristics_noargs`).
mod ztscenerytype_config;
/// ztbuildingtype_config module reimplements `ZTBuildingType`'s large config loaders (`loadCharacteristics_noargs`, `loadColorRepInfo`).
mod ztbuildingtype_config;
/// ztanimaltype_config module reimplements `ZTAnimalType`'s seven config and resource loaders.
mod ztanimaltype_config;
/// ztstafftype_config module reimplements the config loaders of `ZTStaffType` and its keeper, maintenance, guide and helicopter subclasses.
mod ztstafftype_config;
/// ztguesttype_config module reimplements `ZTGuestType`'s seven config and resource loaders.
mod ztguesttype_config;
/// ztunittype_config module reimplements `ZTUnitType`'s three config loaders.
mod ztunittype_config;
/// type_members module reimplements the twelve entity-type `loadTypeMembers` boot loaders.
mod type_members;
/// ztitem module reimplements `ZTItem`'s type loader, characteristic loader, and global item registry lookups.
mod ztitem;
/// bfoverlaytype module reimplements the overlay and ambient entity-type classes (`BFOverlayType`, `ZTAmbientType`) in place over vanilla memory.
mod bfoverlaytype;
/// ztscenerysubtypes module reimplements the fence, path, food, tank wall, tank filter and rubble entity-type classes in place over vanilla memory.
mod ztscenerysubtypes;
/// ztguest module reimplements ZTGuest's three megatile-reading methods (fCrowdDensityMegatile/
/// fEstheticBonusMegatile/fStinkyMegatile) - closes the last vanilla read path into ZTMegatileMgr's grid.
mod ztguest;

/// ztguide module reimplements the vanilla ZTGuide staff entity in place over vanilla memory.
mod ztguide;
/// ztbuilding module reimplements the vanilla ZTBuilding building entity in place over vanilla memory.
mod ztbuilding;

/// ztkeeper module reimplements the vanilla ZTKeeper staff entity in place over vanilla memory.
mod ztkeeper;
/// ztstaff module reimplements the vanilla ZTStaff base class (assigned-habitat list, leaf getters) in place over vanilla memory.
mod ztstaff;
/// ztunit module reimplements the vanilla ZTUnit base class (getters, animation, lifecycle, goals, movement, satisfiers,
/// buildings, shows and messages) in place over vanilla memory.
mod ztunit;
/// ztunittype module reimplements the vanilla ZTUnitType entity-type class (readers and class tests so far) in place over vanilla memory.
mod ztunittype;
/// ztunittypes module covers the guest and staff entity-type classes (`ZTGuestType`, `ZTStaffType` and its keeper,
/// maintenance, guide and helicopter subclasses); nothing is detoured yet.
mod ztunittypes;
/// ztmaint module reimplements the vanilla ZTMaint staff entity (and the ZTMaintTaskPool helpers) in place over vanilla memory.
mod ztmaint;
/// zthelicopter module reimplements the vanilla ZTHelicopter rescue helicopter (a ZTStaff subclass) in place over vanilla memory.
mod zthelicopter;
/// ztgoalheli module reimplements the vanilla ZTGoalHeli* goal classes (the rescue helicopter's goals) in place over vanilla memory.
mod ztgoalheli;
/// ztgoalbuilding module reimplements the vanilla ZTGoalBuilding* doing goals (Building, Do, Enter, Exit) in place over vanilla memory.
mod ztgoalbuilding;
/// ztgoalbuildingtravel module reimplements the vanilla building-travel goals (BuildingEntrance, BuildingReturn, TargetBuilding) in place over vanilla memory.
mod ztgoalbuildingtravel;
/// ztgoalladder module reimplements the vanilla ladder sub-goals (LadderBaseInside, LadderBaseOutside,
/// LadderDownInside, LadderDownOutside, LadderUpInside, LadderUpOutside) in place over vanilla memory.
mod ztgoalladder;
/// ztgoaltank module reimplements the vanilla tank-door main goals (TankEnter, TankExit) in place over vanilla memory.
mod ztgoaltank;
/// ztgoalscenery module reimplements the vanilla scenery-gawking main goals (Scenery, SceneryDo) in place over vanilla memory.
mod ztgoalscenery;
/// ztgoalwater module reimplements the vanilla water main goals (SurfaceBreath, WaterDrown, WaterRecover) in place over vanilla memory.
mod ztgoalwater;
/// ztgoaleat module reimplements the vanilla eating and drinking main goals (Eat, EatStanding, EatingStanding, DrinkWater) in place over vanilla memory.
mod ztgoaleat;
/// ztgoalchase module reimplements the vanilla chasing and avoidance goals (Chase, ChaseAnimal, Avoid) in place over vanilla memory.
mod ztgoalchase;
/// ztgoalpreattack module reimplements the vanilla animal preattack/defense sub-goal (ZTGoalPreattack) in place over vanilla memory.
mod ztgoalpreattack;
/// ztgoalsick module reimplements the vanilla guest-sickness main goal (ZTGoalSick) in place over vanilla memory.
mod ztgoalsick;
/// ztgoalgawk module reimplements the vanilla guest exhibit-gawking main goal (ZTGoalGawk) in place over vanilla memory.
mod ztgoalgawk;
/// ztgoalguest module reimplements the vanilla guest viewing & leaving main goals (ZTGoalGuestHabitat, ZTGoalGuestVA, ZTGoalLeave) in place over vanilla memory.
mod ztgoalguest;
/// ztgoalguide module reimplements the vanilla tour guide viewing-area & duties main goals (ZTGoalGuideVA, ZTGoalGuideDuties) in place over vanilla memory.
mod ztgoalguide;
/// ztgoalshow module reimplements the vanilla marine-show goals (ZTGoalGoToShow, ZTGoalReturnFromShow, ZTGoalConductShow, ZTGoalTrickFood) in place over vanilla memory.
mod ztgoalshow;
/// ztgoalotherfood module reimplements ZTGoalOtherFood in place over vanilla memory.
mod ztgoalotherfood;
/// ztgoalsite module reimplements ZTGoalSite in place over vanilla memory.
mod ztgoalsite;
/// ztgoallitter module reimplements the vanilla guest-litter & maintenance sub-goals (ZTGoalZooDoo, ZTGoalBagDoo, ZTGoalTrashCan) in place over vanilla memory.
mod ztgoallitter;

/// ztgoalhabitat module reimplements the vanilla keeper habitat goals (ZTGoalHabitatDuties, ZTGoalKeeperHabitat) in place over vanilla memory.
mod ztgoalhabitat;
/// ztgoalkeeperfood module reimplements the vanilla keeper food goals (ZTGoalKeeperFood, ZTGoalPutFood, ZTGoalPuttingFood) in place over vanilla memory.
mod ztgoalkeeperfood;

/// ztgoalkeepercare module reimplements the vanilla keeper health and dirt goals (ZTGoalHealAnimal, ZTGoalHealingAnimal, ZTGoalCleanDirt, ZTGoalCleaningDirt) in place over vanilla memory.
mod ztgoalkeepercare;

/// ztgoalrescue module reimplements the vanilla rescue goals (ZTGoalCaptureAnimal, ZTGoalTranqAnimal, ZTGoalRetrieveAnimal) in place over vanilla memory.
mod ztgoalrescue;

/// ztgoalmaint module reimplements the vanilla trash and maintenance goals (ZTGoalMaintDuties, ZTGoalTrashPile, ZTGoalSweepTrash, ZTGoalEmptyTrash) in place over vanilla memory.
mod ztgoalmaint;

/// ztgoalfence module reimplements the vanilla fence repair goals (ZTGoalGoToFence, ZTGoalFixFence) in place over vanilla memory.
mod ztgoalfence;

/// ztgoaltankupkeep module reimplements the vanilla tank upkeep goals (ZTGoalCleanTank, ZTGoalCleaningTank, ZTGoalGoToFilter, ZTGoalFixFilter) in place over vanilla memory.
mod ztgoaltankupkeep;

/// ztsoundscape module reimplements the vanilla ZTSoundscape crowd/world ambient-audio crossfade
/// class (structs + constructor + init + update, plus the CONSTRUCTOR/INIT/UPDATE detours).
mod ztsoundscape;

/// ambients module reimplements the vanilla Ambients/AmbientsGroup classes ZTSoundscape (and,
/// independently, ZTViewingArea/ZTHabitat) own - structs + constructor + destructor + play, plus the
/// CONSTRUCTOR/PLAY/DESTRUCTOR detours.
mod ambients;

mod experimental;

/// Roof tag extension for scenery entities
mod roofs;

/// DLL dependency validation for Zoo Tycoon game DLLs
mod dll_dependencies;

/// Global runtime state store for cross-module state sharing
pub mod runtime_state;

/// Keyboard shortcut registration system for game thread callbacks
pub mod shortcuts;

/// Patches in the current OpenZT build version into the game's version string.
mod version;

// TODO: Move this to resource_manager/openzt_mods
/// OpenZT mod structs
mod mods;

/// Utility functions for working with the game's memory, including reading and writing memory, and patching the game's assembly.
/// Common structs like ZTString are also defined here
mod util;

/// Tracks which pointers a class's Rust `create` detour allocated, so its destructor detours free only those through `Box`.
mod alloc_registry;

/// A shared, vanilla-allocator-owned `std::string` helper for class-reimplementation modules that need
/// to build temporary vanilla string arguments or receive one via the RVO convention.
mod vanilla_string;
/// pool_vec is a scope guard that returns a vanilla pool vector's buffer to `PoolAlloc`.
mod pool_vec;

/// Loads settings from the zoo.ini file and commands/functions for reading and writing settings during runtime
mod settings;

/// Scripting module for OpenZT using the mlua library. Contains functions for loading and running Lua scripts, and registering Rust functions to be called from Lua.
pub mod scripting;

/// RPC server for testing OpenZT functionality
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) mod sim_script_parser;

#[cfg(feature = "reimplementation-tests")]
pub mod reimplementation_tests;

/// Runtime enable/disable switches for every `#[detour_mod]` detour and per-section switches for large ported loaders, used by live
/// tests to run vanilla's body for a set of ports. Always compiled so the section check costs nothing outside the live-test build.
mod detour_toggles;

/// Integration tests that run via detours in live game (for CI)
#[cfg(feature = "integration-tests")]
pub mod integration_tests;

#[cfg(target_os = "windows")]
use openzt_detour_macro::detour_mod;

#[cfg(target_os = "windows")]
use tracing::info;

#[cfg(target_os = "windows")]
#[detour_mod]
mod zoo_init {
    use super::*;
    use openzt_detour::generated::bfapp::LOAD_LANG_DLLS;

    // Note(finn): We hook the LoadLangDLLs function to perform some later initialization steps. Starting
    //  the console starts a new thead which is not recommended in the DllMain function.
    #[detour(LOAD_LANG_DLLS)]
    unsafe extern "thiscall" fn load_lang_dlls(this: *const u32) -> u32 {
        // Load config to determine logging settings
        let config = resource_manager::mod_config::get_openzt_config();

        // Initialize console and logging with config settings
        #[cfg(feature = "tui")]
        let tui_config = Some(&config.tui);
        #[cfg(not(feature = "tui"))]
        let tui_config = None;

        if let Err(e) = logging::init_with_console(&config.logging, tui_config) {
            eprintln!("Failed to initialize logging: {}", e);
            return 0; // Return 0 to indicate failure
        }

        info!("OpenZT initialization starting");

        // Initialize TUI if enabled
        #[cfg(feature = "tui")]
        if config.tui.enabled
            && let Err(e) = tui_console::init(&config.tui)
        {
            info!("Failed to initialize TUI: {}", e);
        }

        // Its hook runs the console's commands and delivers mods' events.
        if cfg!(any(feature = "command-console", feature = "experimental")) {
            command_console::init();
        }
        resource_manager::init();
        dll_dependencies::init();
        expansions::init();
        string_registry::init();
        bugfix::init();
        version::init();
        ztui::init();
        bfuimgr::init();
        ztui_panels::init();
        ztworldmgr::init();
        bfentitytype::init();
        settings::init();
        scripting::init();
        scripting::sources::init();
        shortcuts::init();
        roofs::init();

        if cfg!(feature = "capture_ztlog") {
            use crate::capture_ztlog;
            info!("Feature 'capture_ztlog' enabled");
            capture_ztlog::init();
        }

        if cfg!(feature = "experimental") {
            info!("Feature 'experimental' enabled");
            string_ids::init();
            localisation::init();
            provenance::init();
            save_trailer::init();
            missing_content::init();
            atomic_save::init();
            ztadvterrainmgr::init();
            ztgame::init();
            zoostatus::init();
            experimental::init();
            ztmapview::init();
            ztui_panels::init_experimental();
            zthabitatmgr::init();
            ztresearch::init();
            ztmarketing::init();
            ztthoughtmgr::init();
            ztmegatilemgr::init();
            bfmgr::init();
            ztawardmgr::init();
            ztscenario::init();
            ztaimgr::init();
            bfevent::init();
            bfeventlistener::init();
            bfeventmgr::init_detours();
            bfscriptmgr::init();
            bfbehaviorset::init();
            bfentity::init();
            bfentitytype::init_detours();
            ztscenery::init();
            ztfence::init();
            zttankwall::init();
            bfoverlay::init();
            ztambient::init();
            ztfood::init();
            ztrubble::init();
            ztpath::init();
            zttankfilter::init();
            bfmap::init();
            bftile::init();
            bfterrainimage::init();
            leaf_queries::init();
            ui_leaves::init();
            bfcategory::init();
            bfconfigfile::init();
            bfinifile::init();
            bfinternat::init();
            bfresource::init();
            std_containers::init();
            std_vectors::init();
            std_sort::init();
            std_trees::init();
            msvc_deque::init();
            game_rand::init();
            bfpathfinder::init();
            bfgoal::init();
            bfunit::init();
            bfunittype::init();
            gxmixer::init();
            gxlleanim::init();
            dx8sound::init();
            sound::init();
            type_setters::init();
            ztcheat::init();
            ztvisibility::init();
            ztshow::init();
            ztguest::init();
            ambients::init();
            ztsoundscape::init();
            ztunit::init();
            ztunittype::init();
            ztunittypes::init();
            ztstaff::init();
            ztbuilding::init();
            ztkeeper::init();
            ztmaint::init();
            ztgameopts::init();
            zthelicopter::init();
            ztgoalheli::init();
            ztgoalbuilding::init();
            ztgoalbuildingtravel::init();
            ztgoalladder::init();
            ztgoaltank::init();
            ztgoalscenery::init();
            ztgoalwater::init();
            ztgoaleat::init();
            ztgoalchase::init();
            ztgoalpreattack::init();
            ztgoalsick::init();
            ztgoalgawk::init();
            ztgoalguest::init();
            ztgoalguide::init();
            ztgoalshow::init();
            ztgoalotherfood::init();
            ztgoalsite::init();
            ztgoallitter::init();
            ztgoalhabitat::init();
            ztgoalkeeperfood::init();
            ztgoalkeepercare::init();
            ztgoalrescue::init();
            ztgoalmaint::init();
            ztgoalfence::init();
            ztgoaltankupkeep::init();
            ztguide::init();
            ztanimal::init();
            ztanimaltype::init();
            ztscenerytype::init();
            ztscenerytype_config::init();
            ztbuildingtype_config::init();
            ztanimaltype_config::init();
            ztstafftype_config::init();
            ztguesttype_config::init();
            ztunittype_config::init();
            type_members::init();
            ztitem::init();
            bfoverlaytype::init();
            ztscenerysubtypes::init();
        }
        unsafe { LOAD_LANG_DLLS_DETOUR.call(this) }
    }
}

#[cfg(target_os = "windows")]
pub fn init() {
    // If integration tests are enabled, run those instead of the main game
    #[cfg(feature = "integration-tests")]
    {
        integration_tests::init();
        return;
    }

    // Initialize the detours
    unsafe {
        zoo_init::init_detours().expect("Failed to initialize detours");
    }
}
