//! `ZTAnimalType`'s seven config and resource loaders:
//! - `loadCharacteristics_noargs` (`0x4b659e`): calls `ZTUnitType::loadCharacteristics_noargs`, writes the species
//!   defaults table, then delegates to `loadCharacteristics` for `<default_subtype>/` (falling back to `""`) and, when
//!   `zt_sub_type` differs, `<zt_sub_type>/` plus `ZTUnitType::loadCharacteristics`.
//! - `loadAnimations` (`0x4b511d`): tries `BFEntityType::loadAnimations_prefix` (`0x4b4622`) with `<zt_sub_type>/`,
//!   `<default_subtype>/` (when non-empty), and `""`, calling `getClass` if all three miss.
//! - `loadBSFunctions` (`0x43cd37`): tries `BFEntityType::loadBSFunctions_prefix` (`0x43c83e`) with `<zt_sub_type>\`,
//!   `<default_subtype>\` (when non-empty), and `""`.
//! - `loadIcons_noargs` (`0x4b6500`): tries `BFEntityType::loadIcons` (the port) with `<zt_sub_type>/`,
//!   `<default_subtype>/` (when non-empty), and `""`.
//! - `loadAIPrefs` (`0x4b647c`): when `GLOBAL_ZTAIMgr + 0xf4` is non-zero, updates `this + 0x128` via
//!   `BFIniFile::read("AI", "ShowAnimalAIInfo", current)`.
//! - `loadGlobalCharacteristics` (`0x4b6436`): behind vanilla's once-only guard byte `DAT_0063ffa1`, calls
//!   `ZTUnitType::loadGlobalCharacteristics`, loads `<CAST_ZTAnimal>.ai` into a scratch `BFConfigFile`, writes 27
//!   defaulted animal globals and reads 27 keys from `Characteristics/Integers`.
//! - `loadCharacteristics` (`0x4b6c51`, 2 args `(prefix, log_error)`): table-driven keyed reader over
//!   `<prefix>Characteristics/Strings`, `<prefix>Characteristics/Integers`, category maps (`cCompatibleAnimals`,
//!   `cSuitableObjects`, `cCompatibleTerrain`), `AnimPath`, and `<prefix>tricks`.
//!
//! Every config read goes through vanilla's `BFConfigFile` / `BFEntityType` getters on the config vanilla's `setType`
//! already loaded, and the type is written in place at its vanilla offsets. Strings, vectors, category maps and trick
//! list nodes remain vanilla-allocated and vanilla-owned.
//!
//! ## `loadCharacteristics` sections
//! Split behind `detour_toggles::section_enabled("ZTAnimalType::loadCharacteristics", ..)` for live bisection
//! (outside the live-test build every section runs):
//! - `strings`: clears the four user-type list pointers (`0x48c..0x498`) and reads `<prefix>Characteristics/Strings`
//!   (`cAmbients`, `cPrefIcon`, `cGeneralInfoTextName`, `cPlaqueImageName`).
//! - `integers_head`: `<prefix>Characteristics/Integers` key presence check, `cFamily`/`cGenus`/`species` +
//!   `BFApp::loadString` into `family_name`/`genus_name`, and `cHabitat`..`cKeeperFrequency` (clamped to `0..=2`).
//! - `integers_mid`: `cNotEnoughKeepersChange`..`cFacesYOffset`, including global-seeded defaults
//!   (`cKeeperArrivesChange*`, `cDeathChance`, `cDirtChance`), `cPrey`, `cKeeperFoodType`, and the amphibious water/land
//!   keys gated on `vtable + 0x44`.
//! - `flags_and_eggs`: `cSmallZoodoo`..`cResetPreyPosition` (`== 1` flags, with `cIsJumper`/`cIsClimber` ANDed into the
//!   result and `cAvoidEdges` writing `+0x74`), `cBashStrength`, fence/boxed/egg keys, and `cPrefIconID`.
//! - `categories`: `cCompatibleAnimals`, `cSuitableObjects` (user-type string-list pointers or `setFromIntList`), and
//!   `cCompatibleTerrain` (`setFromIntList`).
//! - `anim_path`: `AnimPath/<zt_sub_type>` into `anim_root` (`+0x478`), only written when the accumulated result is still
//!   true.
//! - `tricks`: `<prefix>tricks/trick` into `ZTUnitType::trick_list` (`+0x1ac`) and `has_tricks` byte (`+0x6f`).
//!
//! ## Differences from vanilla
//! - Return values are a clean `0`/`1` (vanilla leaves upper bytes in `EAX`; callers test `AL`).
//! - `cPrefIcon` and `cPrefIconID` store only the first entry (vanilla loops over the whole list and writes past the
//!   single field, which would overwrite `pref_icon_id` or `anim_root` on a config with more than one entry).
//! - `BFApp::loadString` does not reproduce vanilla's null-`GLOBAL_ZTApp` sentinel store; the buffer is zeroed before
//!   each call so a miss writes `""` deterministically rather than stale stack bytes.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfcategory::SET_FROM_INT_LIST,
    bfconfigfile::{GET_INT_LIST, GET_KEYS, GET_STRING_LIST},
    bfentitytype::{GET_INT, IS_USER_TYPE, LOAD_ICONS},
    bfinifile::READ as INI_READ,
    msvc_std_basic_string::{APPEND_RANGE_0X4055F1, BASIC_STRING_0, ERASE_RANGE},
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::OPERATOR_DELETE,
    ztanimaltype::{
        LOAD_AIPREFS, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_GLOBAL_CHARACTERISTICS, LOAD_ICONS_NOARGS,
    },
    ztshowscriptitem::{CONSTRUCTOR_0 as SHOW_ITEM_CTOR, LOAD_1 as SHOW_ITEM_LOAD},
    ztunittype::{
        LOAD_CHARACTERISTICS as UNIT_LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS as UNIT_LOAD_CHARACTERISTICS_NOARGS,
        LOAD_GLOBAL_CHARACTERISTICS as UNIT_LOAD_GLOBAL_CHARACTERISTICS,
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{get_array, get_string, BFEntityType, BFUnitType, ZTAnimalType, ZTUnitType};
use crate::bfunittype::ScratchConfig;
use crate::detour_toggles::section_enabled;
use crate::pool_vec::PoolVec;
use crate::string_registry::GLOBAL_BFAPP;
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::ztanimaltype::class_tag;
use crate::ztscenerytype_config::{global_file_path, module_address, read_u32};

const LOADER: &str = "ZTAnimalType::loadCharacteristics";

fn run(section: &str) -> bool {
    section_enabled(LOADER, section)
}

const DEFAULT_SUBTYPE: u32 = offset_of!(BFEntityType, default_subtype) as u32;
const ICON_ZOOM: u32 = offset_of!(BFEntityType, icon_zoom) as u32;
const HAS_TRICKS: u32 = 0x6f;
const AVOID_EDGES: u32 = 0x74;
const CONFIG_FILE: u32 = offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const ZT_SUB_TYPE: u32 = offset_of!(BFEntityType, zt_sub_type) as u32;
const AI_PREFS_WORD: u32 = 0x128;
const NAME_ID: u32 = offset_of!(BFUnitType, name_id) as u32;
const TRICK_LIST: u32 = offset_of!(ZTUnitType, trick_list) as u32;

const FAMILY_NAME: u32 = offset_of!(ZTAnimalType, family_name) as u32;
const GENUS_NAME: u32 = offset_of!(ZTAnimalType, genus_name) as u32;
const BOX_FOOTPRINT: u32 = offset_of!(ZTAnimalType, box_footprint) as u32;
const FAMILY: u32 = offset_of!(ZTAnimalType, family) as u32;
const GENUS: u32 = offset_of!(ZTAnimalType, genus) as u32;
const SPECIES: u32 = offset_of!(ZTAnimalType, species) as u32;
const COMPATIBLE_ANIMALS: u32 = offset_of!(ZTAnimalType, compatible_animals) as u32;
const SUITABLE_OBJECTS: u32 = offset_of!(ZTAnimalType, suitable_objects) as u32;
const COMPATIBLE_TERRAIN: u32 = offset_of!(ZTAnimalType, compatible_terrain) as u32;
const PREY: u32 = offset_of!(ZTAnimalType, prey) as u32;
const AMBIENTS_NAME: u32 = offset_of!(ZTAnimalType, ambients_name) as u32;
const KEEPER_FOOD_TYPE: u32 = offset_of!(ZTAnimalType, keeper_food_type) as u32;
const PLAQUE_IMAGE_NAME: u32 = offset_of!(ZTAnimalType, plaque_image_name) as u32;
const GENERAL_INFO_TEXT_NAME: u32 = offset_of!(ZTAnimalType, general_info_text_name) as u32;
const PREF_ICON: u32 = offset_of!(ZTAnimalType, pref_icon) as u32;
const PREF_ICON_ID: u32 = offset_of!(ZTAnimalType, pref_icon_id) as u32;
const ANIM_ROOT: u32 = offset_of!(ZTAnimalType, anim_root) as u32;
const PREY_NAMES: u32 = offset_of!(ZTAnimalType, prey_names) as u32;
const PREF_ICON_ID_NAMES: u32 = offset_of!(ZTAnimalType, pref_icon_id_names) as u32;
const COMPATIBLE_ANIMALS_NAMES: u32 = offset_of!(ZTAnimalType, compatible_animals_names) as u32;
const SUITABLE_OBJECTS_NAMES: u32 = offset_of!(ZTAnimalType, suitable_objects_names) as u32;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_AMPHIBIOUS: u32 = 0x44;
const AI_MGR_PREFS_ENABLED_OFFSET: u32 = 0xf4;
const SHOW_ITEM_SIZE: usize = 0x7c;
const SHOW_ITEM_STRING_OFFSETS: [u32; 6] = [0x70, 0x64, 0x34, 0x28, 0x1c, 0x10];

/// `BFConfigFile::getStringListPtr` (`0x405223`): typed `-> u8` in `generated.rs` but returns the pointer.
const GET_STRING_LIST_PTR_ADDRESS: u32 = 0x0040_5223;
/// `BFEntityType::loadAnimations_prefix` (`0x4b4622`, renamed in Ghidra from `ZTAnimalType::meth_0x4b4622`).
const LOAD_ANIMATIONS_PREFIX_ADDRESS: u32 = 0x004b_4622;
/// `BFEntityType::loadBSFunctions_prefix` (`0x43c83e`, renamed in Ghidra from `ZTAnimalType::meth_0x43c83e`).
const LOAD_BSFUNCTIONS_PREFIX_ADDRESS: u32 = 0x0043_c83e;
/// `list<ZTShowScriptItem>::insert(out_iter, before_node, item)` (`0x4b919a`, stdcall, `RET 0xc`).
const TRICK_LIST_INSERT_ADDRESS: u32 = 0x004b_919a;

const _: () = {
    assert!(DEFAULT_SUBTYPE == 0x10 && ICON_ZOOM == 0x50 && CONFIG_FILE == 0x80 && ZT_SUB_TYPE == 0xa4);
    assert!(NAME_ID == 0x130 && TRICK_LIST == 0x1ac);
    assert!(FAMILY_NAME == 0x1b4 && GENUS_NAME == 0x1c0 && BOX_FOOTPRINT == 0x1d8);
    assert!(FAMILY == 0x1e4 && GENUS == 0x1e8 && SPECIES == 0x1ec);
    assert!(COMPATIBLE_ANIMALS == 0x2c0 && SUITABLE_OBJECTS == 0x2cc && COMPATIBLE_TERRAIN == 0x2d8 && PREY == 0x2e4);
    assert!(AMBIENTS_NAME == 0x3bc && KEEPER_FOOD_TYPE == 0x3c8);
    assert!(PLAQUE_IMAGE_NAME == 0x450 && GENERAL_INFO_TEXT_NAME == 0x45c && PREF_ICON == 0x468 && PREF_ICON_ID == 0x474 && ANIM_ROOT == 0x478);
    assert!(PREY_NAMES == 0x48c && PREF_ICON_ID_NAMES == 0x490 && COMPATIBLE_ANIMALS_NAMES == 0x494 && SUITABLE_OBJECTS_NAMES == 0x498);
};

/// Data addresses and config strings as RVAs from the `zoo.exe` base.
mod names {
    pub(super) const EMPTY_STRING_RVA: u32 = 0x0023_8084;
    pub(super) const SLASH_RVA: u32 = 0x0023_80a4;
    pub(super) const BACKSLASH_RVA: u32 = 0x0023_8ff0;
    pub(super) const GLOBAL_AI_MGR_RVA: u32 = 0x0023_8098;
    pub(super) const INI_SECTION_AI_RVA: u32 = 0x0023_8db0;
    pub(super) const INI_KEY_SHOW_ANIMAL_AI_INFO_RVA: u32 = 0x0025_2010;

    pub(super) const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
    pub(super) const SECTION_STRINGS_RVA: u32 = 0x0023_f9e8;
    pub(super) const SECTION_ANIM_PATH_RVA: u32 = 0x0024_06b4;
    pub(super) const SECTION_TRICKS_RVA: u32 = 0x0024_06ac;
    pub(super) const KEY_TRICK_RVA: u32 = 0x0024_06a4;
    pub(super) const LITERAL_EMPTY_RVA: u32 = 0x0023_86f0;
    pub(super) const KEY_V_RVA: u32 = 0x0023_f8d0;

    // Once-only flag and globals written by `loadGlobalCharacteristics` (and seeded into per-species defaults).
    pub(super) const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0023_ffa1;
    pub(super) const GLOBAL_ESCAPED_CHECK_RVA: u32 = 0x0023_93e0;
    pub(super) const GLOBAL_MURKY_WATER_CHECK_RVA: u32 = 0x0023_93e4;
    pub(super) const GLOBAL_UNKNOWN_6393E8_RVA: u32 = 0x0023_93e8;
    pub(super) const GLOBAL_UI_THRESHOLD_RVA: u32 = 0x0023_93f4;
    pub(super) const GLOBAL_CAPTIVITY_CHECK_RVA: u32 = 0x0023_93f8;
    pub(super) const GLOBAL_ENERGY_CHECK_RVA: u32 = 0x0023_93fc;
    pub(super) const GLOBAL_HABITAT_CHECK_RVA: u32 = 0x0023_9400;
    pub(super) const GLOBAL_REPRODUCTION_CHECK_RVA: u32 = 0x0023_9404;
    pub(super) const GLOBAL_BUILDING_USE_CHECK_RVA: u32 = 0x0023_9408;
    pub(super) const GLOBAL_HUNGER_CHECK_RVA: u32 = 0x0023_940c;
    pub(super) const GLOBAL_KEEPER_CHECK_RVA: u32 = 0x0023_9410;
    pub(super) const GLOBAL_BORED_CHECK_RVA: u32 = 0x0023_9414;
    pub(super) const GLOBAL_WATER_CHECK_RVA: u32 = 0x0023_9418;
    pub(super) const GLOBAL_HEALTH_CHECK_RVA: u32 = 0x0023_941c;
    pub(super) const GLOBAL_SOCIAL_CHECK_RVA: u32 = 0x0023_9420;
    pub(super) const GLOBAL_OTHER_CHECK_RVA: u32 = 0x0023_9424;
    pub(super) const GLOBAL_BOXED_CHECK_RVA: u32 = 0x0023_9448;
    pub(super) const GLOBAL_RATTLE_CHANCE_RVA: u32 = 0x0023_944c;
    pub(super) const GLOBAL_BREATH_CHECK_RVA: u32 = 0x0023_9450;
    pub(super) const GLOBAL_MATE_PICK_DELAY_RVA: u32 = 0x0023_9454;
    pub(super) const GLOBAL_DIRT_CHANCE_CHANCE_RVA: u32 = 0x0023_94ac;
    pub(super) const GLOBAL_ZAP_CHECK_RVA: u32 = 0x0023_9520;
    pub(super) const GLOBAL_KEEPER_ARRIVES_CHANGE_RVA: u32 = 0x0023_ffa4;
    pub(super) const GLOBAL_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA: u32 = 0x0023_ffa8;
    pub(super) const GLOBAL_DEATH_CHANCE_RVA: u32 = 0x0023_ffac;
    pub(super) const GLOBAL_DIRT_CHANCE_RVA: u32 = 0x0023_ffb0;
    pub(super) const GLOBAL_DEFENSE_RADIUS_RVA: u32 = 0x0024_1560;
    pub(super) const GLOBAL_DEATH_CHANGE_RVA: u32 = 0x0024_1564;

    // Global config keys
    pub(super) const KEY_CAPTIVITY_CHECK_RVA: u32 = 0x0024_1790;
    pub(super) const KEY_OTHER_CHECK_RVA: u32 = 0x0024_1784;
    pub(super) const KEY_KEEPER_CHECK_RVA: u32 = 0x0024_1774;
    pub(super) const KEY_SOCIAL_CHECK_RVA: u32 = 0x0024_1764;
    pub(super) const KEY_HUNGER_CHECK_RVA: u32 = 0x0023_fe80;
    pub(super) const KEY_BREATH_CHECK_RVA: u32 = 0x0024_1754;
    pub(super) const KEY_HEALTH_CHECK_RVA: u32 = 0x0024_1744;
    pub(super) const KEY_MURKY_WATER_CHECK_RVA: u32 = 0x0024_1730;
    pub(super) const KEY_ENERGY_CHECK_RVA: u32 = 0x0023_fe90;
    pub(super) const KEY_ESCAPED_CHECK_RVA: u32 = 0x0024_1720;
    pub(super) const KEY_BORED_CHECK_RVA: u32 = 0x0024_1714;
    pub(super) const KEY_ZAP_CHECK_RVA: u32 = 0x0024_1708;
    pub(super) const KEY_REPRODUCTION_CHECK_RVA: u32 = 0x0024_16f4;
    pub(super) const KEY_HABITAT_CHECK_RVA: u32 = 0x0024_16e4;
    pub(super) const KEY_UI_THRESHOLD_RVA: u32 = 0x0023_f678;
    pub(super) const KEY_BUILDING_USE_CHECK_RVA: u32 = 0x0024_16d0;
    pub(super) const KEY_WATER_CHECK_RVA: u32 = 0x0024_16c4;
    pub(super) const KEY_KEEPER_ARRIVES_CHANGE_RVA: u32 = 0x0023_fff4;
    pub(super) const KEY_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA: u32 = 0x0023_ffd4;
    pub(super) const KEY_MATE_PICK_DELAY_RVA: u32 = 0x0024_16b4;
    pub(super) const KEY_DEATH_CHANCE_RVA: u32 = 0x0023_ffc4;
    pub(super) const KEY_DIRT_CHANCE_CHANCE_RVA: u32 = 0x0024_16a0;
    pub(super) const KEY_DIRT_CHANCE_RVA: u32 = 0x0023_ffb8;
    pub(super) const KEY_DEATH_CHANGE_RVA: u32 = 0x0024_1690;
    pub(super) const KEY_BOXED_CHECK_RVA: u32 = 0x0024_1684;
    pub(super) const KEY_RATTLE_CHANCE_RVA: u32 = 0x0024_1674;
    pub(super) const KEY_DEFENSE_RADIUS_RVA: u32 = 0x0024_1664;

    // Per-species string keys
    pub(super) const KEY_AMBIENTS_RVA: u32 = 0x0024_0028;
    pub(super) const KEY_PREF_ICON_RVA: u32 = 0x0024_001c;
    pub(super) const KEY_GENERAL_INFO_TEXT_NAME_RVA: u32 = 0x0023_fc08;
    pub(super) const KEY_PLAQUE_IMAGE_NAME_RVA: u32 = 0x0023_fbf4;

    // Per-species integer/flag/list keys
    pub(super) const KEY_FAMILY_RVA: u32 = 0x0024_0014;
    pub(super) const KEY_GENUS_RVA: u32 = 0x0024_000c;
    pub(super) const KEY_HABITAT_RVA: u32 = 0x0023_f8c4;
    pub(super) const KEY_LOCATION_RVA: u32 = 0x0023_f8b8;
    pub(super) const KEY_ERA_RVA: u32 = 0x0023_f8b0;
    pub(super) const KEY_ATTRACTIVENESS_RVA: u32 = 0x0024_0738;
    pub(super) const KEY_HUNGER_THRESHOLD_RVA: u32 = 0x0023_fc34;
    pub(super) const KEY_HUNGER_INCREMENT_RVA: u32 = 0x0023_fc20;
    pub(super) const KEY_HUNGRY_HEALTH_CHANGE_RVA: u32 = 0x0024_0724;
    pub(super) const KEY_FOOD_UNIT_VALUE_RVA: u32 = 0x0024_0714;
    pub(super) const KEY_KEEPER_FOOD_UNITS_EATEN_RVA: u32 = 0x0024_06fc;
    pub(super) const KEY_NEEDED_FOOD_RVA: u32 = 0x0024_0814;
    pub(super) const KEY_NO_FOOD_CHANGE_RVA: u32 = 0x0024_0694;
    pub(super) const KEY_INITIAL_HAPPINESS_RVA: u32 = 0x0023_fca8;
    pub(super) const KEY_MAX_HITS_RVA: u32 = 0x0024_0808;
    pub(super) const KEY_PCT_HITS_RVA: u32 = 0x0024_07fc;
    pub(super) const KEY_MAX_ENERGY_RVA: u32 = 0x0023_fc9c;
    pub(super) const KEY_MIN_DIRTY_RVA: u32 = 0x0024_07f0;
    pub(super) const KEY_MAX_DIRTY_RVA: u32 = 0x0024_07e4;
    pub(super) const KEY_SICK_CHANGE_RVA: u32 = 0x0023_fc90;
    pub(super) const KEY_OTHER_ANIMAL_SICK_CHANGE_RVA: u32 = 0x0024_07cc;
    pub(super) const KEY_SICK_CHANCE_RVA: u32 = 0x0023_fc84;
    pub(super) const KEY_SICK_RANDOM_CHANCE_RVA: u32 = 0x0024_07b8;
    pub(super) const KEY_CROWD_RVA: u32 = 0x0024_07b0;
    pub(super) const KEY_CROWD_HAPPINESS_CHANGE_RVA: u32 = 0x0024_0798;
    pub(super) const KEY_CAPTIVITY_RVA: u32 = 0x0024_078c;
    pub(super) const KEY_REPRODUCTION_CHANCE_RVA: u32 = 0x0024_0778;
    pub(super) const KEY_REPRODUCTION_INTERVAL_RVA: u32 = 0x0024_0760;
    pub(super) const KEY_MATING_TYPE_RVA: u32 = 0x0024_0754;
    pub(super) const KEY_OFFSPRING_RVA: u32 = 0x0024_0748;
    pub(super) const KEY_KEEPER_FREQUENCY_RVA: u32 = 0x0024_0680;
    pub(super) const KEY_NOT_ENOUGH_KEEPERS_CHANGE_RVA: u32 = 0x0024_0668;
    pub(super) const KEY_SOCIAL_RVA: u32 = 0x0024_0660;
    pub(super) const KEY_HABITAT_PREFERENCE_RVA: u32 = 0x0024_064c;
    pub(super) const KEY_OTHER_ANIMAL_ANGRY_CHANGE_RVA: u32 = 0x0024_0634;
    pub(super) const KEY_FLIES_RVA: u32 = 0x0024_062c;
    pub(super) const KEY_HAPPY_HABITAT_CHANGE_RVA: u32 = 0x0024_0618;
    pub(super) const KEY_ANGRY_HABITAT_CHANGE_RVA: u32 = 0x0024_0604;
    pub(super) const KEY_VERY_ANGRY_HABITAT_CHANGE_RVA: u32 = 0x0024_05ec;
    pub(super) const KEY_PCT_HABITAT_RVA: u32 = 0x0024_05e0;
    pub(super) const KEY_ALL_CROWDED_CHANGE_RVA: u32 = 0x0024_05cc;
    pub(super) const KEY_HABITAT_SIZE_RVA: u32 = 0x0024_05bc;
    pub(super) const KEY_NUMBER_ANIMALS_MIN_RVA: u32 = 0x0024_05a8;
    pub(super) const KEY_NUMBER_ANIMALS_MAX_RVA: u32 = 0x0024_0594;
    pub(super) const KEY_NUMBER_MIN_CHANGE_RVA: u32 = 0x0024_0580;
    pub(super) const KEY_NUMBER_MAX_CHANGE_RVA: u32 = 0x0024_056c;
    pub(super) const KEY_BABY_BORN_CHANGE_RVA: u32 = 0x0024_055c;
    pub(super) const KEY_ENERGY_INCREMENT_RVA: u32 = 0x0023_fc70;
    pub(super) const KEY_ENERGY_THRESHOLD_RVA: u32 = 0x0023_fc5c;
    pub(super) const KEY_DIRTY_INCREMENT_RVA: u32 = 0x0024_054c;
    pub(super) const KEY_DIRTY_THRESHOLD_RVA: u32 = 0x0024_053c;
    pub(super) const KEY_SICK_TIME_RVA: u32 = 0x0024_0530;
    pub(super) const KEY_BABY_TO_ADULT_RVA: u32 = 0x0024_0520;
    pub(super) const KEY_OTHER_FOOD_RVA: u32 = 0x0024_0514;
    pub(super) const KEY_ANIMAL_DENSITY_RVA: u32 = 0x0024_0504;
    pub(super) const KEY_MURKY_WATER_THRESHOLD_RVA: u32 = 0x0024_04ec;
    pub(super) const KEY_VERY_MURKY_WATER_THRESHOLD_RVA: u32 = 0x0024_04d0;
    pub(super) const KEY_EXTREMELY_MURKY_WATER_THRESHOLD_RVA: u32 = 0x0024_04b0;
    pub(super) const KEY_MURKY_WATER_CHANGE_RVA: u32 = 0x0024_049c;
    pub(super) const KEY_VERY_MURKY_WATER_CHANGE_RVA: u32 = 0x0024_0484;
    pub(super) const KEY_EXTREMELY_MURKY_WATER_CHANGE_RVA: u32 = 0x0024_0468;
    pub(super) const KEY_POO_WATER_IMPACT_RVA: u32 = 0x0024_0458;
    pub(super) const KEY_MURKY_WATER_HEALTH_CHANGE_RVA: u32 = 0x0024_0440;
    pub(super) const KEY_VERY_MURKY_WATER_HEALTH_CHANGE_RVA: u32 = 0x0024_0424;
    pub(super) const KEY_EXTREMELY_MURKY_WATER_HEALTH_CHANGE_RVA: u32 = 0x0024_0400;
    pub(super) const KEY_BREATH_THRESHOLD_RVA: u32 = 0x0024_03ec;
    pub(super) const KEY_BREATH_INCREMENT_RVA: u32 = 0x0024_03d8;
    pub(super) const KEY_PREY_RVA: u32 = 0x0024_03d0;
    pub(super) const KEY_KEEPER_RVA: u32 = 0x0024_03c8;
    pub(super) const KEY_TREE_PREF_RVA: u32 = 0x0024_03bc;
    pub(super) const KEY_KEEPER_FOOD_TYPE_RVA: u32 = 0x0023_faa0;
    pub(super) const KEY_ROCK_PREF_RVA: u32 = 0x0024_03b0;
    pub(super) const KEY_SPACE_PREF_RVA: u32 = 0x0024_03a4;
    pub(super) const KEY_ELEVATION_PREF_RVA: u32 = 0x0024_0394;
    pub(super) const KEY_DEPTH_MIN_RVA: u32 = 0x0024_0388;
    pub(super) const KEY_DEPTH_MAX_RVA: u32 = 0x0024_037c;
    pub(super) const KEY_DEPTH_CHANGE_RVA: u32 = 0x0024_036c;
    pub(super) const KEY_SALINITY_CHANGE_RVA: u32 = 0x0024_035c;
    pub(super) const KEY_SALINITY_HEALTH_CHANGE_RVA: u32 = 0x0024_0344;
    pub(super) const KEY_HAPPY_REPRODUCE_THRESHOLD_RVA: u32 = 0x0024_0328;
    pub(super) const KEY_BUILDING_USE_CHANCE_RVA: u32 = 0x0024_0314;
    pub(super) const KEY_NO_MATE_CHANGE_RVA: u32 = 0x0024_0304;
    pub(super) const KEY_TIME_DEATH_RVA: u32 = 0x0024_02f8;
    pub(super) const KEY_WATER_NEEDED_RVA: u32 = 0x0024_0854;
    pub(super) const KEY_LAND_NEEDED_RVA: u32 = 0x0024_0848;
    pub(super) const KEY_ENTER_WATER_CHANCE_RVA: u32 = 0x0024_0834;
    pub(super) const KEY_ENTER_LAND_CHANCE_RVA: u32 = 0x0024_0820;
    pub(super) const KEY_UNDERWATER_NEEDED_RVA: u32 = 0x0024_02e4;
    pub(super) const KEY_ENTER_TANK_CHANCE_RVA: u32 = 0x0024_02d0;
    pub(super) const KEY_DRINK_WATER_CHANCE_RVA: u32 = 0x0024_02bc;
    pub(super) const KEY_CHASE_ANIMAL_CHANCE_RVA: u32 = 0x0024_02a8;
    pub(super) const KEY_CLIMBS_CLIFFS_RVA: u32 = 0x0024_0298;
    pub(super) const KEY_RAMPAGE_THRESHOLD_RVA: u32 = 0x0024_0284;
    pub(super) const KEY_RAMPAGE_CHANCE_RVA: u32 = 0x0024_0274;
    pub(super) const KEY_RAMPAGE_TIME_MIN_RVA: u32 = 0x0024_0264;
    pub(super) const KEY_RAMPAGE_TIME_MAX_RVA: u32 = 0x0024_0254;
    pub(super) const KEY_FACES_Y_OFFSET_RVA: u32 = 0x0024_0244;
    pub(super) const KEY_SMALL_ZOODOO_RVA: u32 = 0x0024_0234;
    pub(super) const KEY_GIANT_ZOODOO_RVA: u32 = 0x0024_0224;
    pub(super) const KEY_DINO_ZOODOO_RVA: u32 = 0x0024_0218;
    pub(super) const KEY_IS_JUMPER_RVA: u32 = 0x0024_020c;
    pub(super) const KEY_CRUSHES_FENCES_RVA: u32 = 0x0024_01fc;
    pub(super) const KEY_IS_CLIMBER_RVA: u32 = 0x0024_01f0;
    pub(super) const KEY_IS_SPECIAL_ANIMAL_RVA: u32 = 0x0024_01dc;
    pub(super) const KEY_NEED_SHELTER_RVA: u32 = 0x0024_01cc;
    pub(super) const KEY_NEED_TOYS_RVA: u32 = 0x0024_01c0;
    pub(super) const KEY_BABIES_ATTACK_RVA: u32 = 0x0024_01b0;
    pub(super) const KEY_IS_MAN_EATER_RVA: u32 = 0x0024_01a4;
    pub(super) const KEY_PREATTACK_RVA: u32 = 0x0024_0198;
    pub(super) const KEY_HELI_RECOVERY_RVA: u32 = 0x0024_0188;
    pub(super) const KEY_AVOID_EDGES_RVA: u32 = 0x0023_f8d4;
    pub(super) const KEY_KEEP_MOVING_RVA: u32 = 0x0024_017c;
    pub(super) const KEY_STAY_SICK_RVA: u32 = 0x0024_0170;
    pub(super) const KEY_RESET_PREY_POSITION_RVA: u32 = 0x0024_015c;
    pub(super) const KEY_BASH_STRENGTH_RVA: u32 = 0x0024_014c;
    pub(super) const KEY_TEST_FENCE_CHANCE_RVA: u32 = 0x0023_fc48;
    pub(super) const KEY_TEST_FENCE_CHANCE_DROP_RVA: u32 = 0x0024_0134;
    pub(super) const KEY_MIN_TEST_FENCE_CHANCE_RVA: u32 = 0x0024_0120;
    pub(super) const KEY_ZAP_HAPPINESS_CHANGE_RVA: u32 = 0x0024_010c;
    pub(super) const KEY_TEST_FENCE_OFFSET_RVA: u32 = 0x0024_00f8;
    pub(super) const KEY_BOXED_ICON_ZOOM_RVA: u32 = 0x0024_00e8;
    pub(super) const KEY_LAYS_EGGS_RVA: u32 = 0x0024_00dc;
    pub(super) const KEY_EATS_EGGS_RVA: u32 = 0x0024_00d0;
    pub(super) const KEY_TIME_TO_HATCH_RVA: u32 = 0x0024_00c0;
    pub(super) const KEY_EGG_ICON_ZOOM_RVA: u32 = 0x0024_00b0;
    pub(super) const KEY_MIN_HATCH_HITS_RVA: u32 = 0x0024_00a0;
    pub(super) const KEY_BOX_FOOTPRINT_X_RVA: u32 = 0x0024_0090;
    pub(super) const KEY_BOX_FOOTPRINT_Y_RVA: u32 = 0x0024_0080;
    pub(super) const KEY_BOX_FOOTPRINT_Z_RVA: u32 = 0x0024_0070;
    pub(super) const KEY_EGG_FOOTPRINT_X_RVA: u32 = 0x0024_0060;
    pub(super) const KEY_EGG_FOOTPRINT_Y_RVA: u32 = 0x0024_0050;
    pub(super) const KEY_EGG_FOOTPRINT_Z_RVA: u32 = 0x0024_0040;
    pub(super) const KEY_PREF_ICON_ID_RVA: u32 = 0x0024_0034;
    pub(super) const SECTION_COMPATIBLE_ANIMALS_RVA: u32 = 0x0024_06e8;
    pub(super) const SECTION_SUITABLE_OBJECTS_RVA: u32 = 0x0024_06d4;
    pub(super) const SECTION_COMPATIBLE_TERRAIN_RVA: u32 = 0x0024_06c0;
}

pub(crate) fn rva(offset: u32) -> u32 {
    module_address(offset)
}

pub(crate) fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

fn read_i32(address: u32) -> i32 {
    get_from_memory::<i32>(address)
}

pub(crate) fn own_config(this: u32) -> u32 {
    if read_u32(this + CONFIG_LOADED) != 0 {
        this + CONFIG_FILE
    } else {
        0
    }
}

unsafe fn call_get_class(this: u32) {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) };
}

unsafe fn is_amphibious(this: u32) -> bool {
    let method: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_IS_AMPHIBIOUS) };
    low_byte_bool(unsafe { method(this) })
}

unsafe fn is_user_type(this: u32) -> bool {
    unsafe { IS_USER_TYPE.hooked()(this as *const u32) }
}

pub(crate) unsafe fn keys_non_empty(config: u32, section: &[u8]) -> bool {
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *mut u32, section.as_ptr()) };
    !keys.is_empty()
}

pub(crate) unsafe fn string_list_ptr(config: u32, section: u32, key: u32) -> u32 {
    let getter: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { function_at(GET_STRING_LIST_PTR_ADDRESS) };
    unsafe { getter(config, section, key) }
}

pub(crate) unsafe fn int_list(config: u32, section: u32, key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_INT_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, section as *const i8, key as *const i8) };
    list
}

pub(crate) unsafe fn string_list(config: u32, section: &[u8], key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_STRING_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, section.as_ptr() as *const i8, key as *const i8) };
    list
}

/// Vanilla's inlined `std::string::assign(first, last)`: overwrite existing bytes, then append the remainder or erase
/// the tail. Matches vanilla's capacity and NUL termination.
unsafe fn assign_string_inline(string: u32, text: u32, length: u32) {
    let end = read_u32(string + 4);
    let mut position = read_u32(string);
    for index in 0..length {
        if position == end {
            unsafe {
                APPEND_RANGE_0X4055F1.original()(string as *const c_void, (text + index) as *const u32, (text + length) as *const u32, 0);
            }
            return;
        }
        save_to_memory::<u8>(position, read_u8(text + index));
        position += 1;
    }
    unsafe { ERASE_RANGE.original()(string as *const c_void, position as *const u32, end as *const u32) };
}

/// `BFCategory::setFromIntList` over a pool-allocated copy of `list` (vanilla passes the vector by value and the callee
/// frees the buffer).
unsafe fn set_category_from_int_list(category: u32, list: &PoolVec) {
    let count = list.end().wrapping_sub(list.begin()) >> 2;
    let buffer = if count != 0 {
        unsafe { POOL_ALLOCATE.original()(count * 4) as u32 }
    } else {
        0
    };
    for word in 0..count {
        save_to_memory::<u32>(buffer + word * 4, read_u32(list.begin() + word * 4));
    }
    let end = buffer + count * 4;
    unsafe { SET_FROM_INT_LIST.hooked()(category as *const u32, buffer as *const i32, end as i32, end as i32) };
}

pub(crate) fn concat_section(prefix: &[u8], suffix_rva: u32) -> Vec<u8> {
    let suffix = c_string_bytes(rva(suffix_rva));
    let mut out = Vec::with_capacity(prefix.len() + suffix.len() + 1);
    out.extend_from_slice(prefix);
    out.extend_from_slice(&suffix);
    out.push(0);
    out
}

pub(crate) fn with_suffix(bytes: &[u8], suffix_rva: u32) -> VanillaString {
    let suffix = c_string_bytes(rva(suffix_rva));
    let mut combined = Vec::with_capacity(bytes.len() + suffix.len());
    combined.extend_from_slice(bytes);
    combined.extend_from_slice(&suffix);
    VanillaString::from_bytes(&combined)
}

// ---------------------------------------------------------------------------
// 1. `loadCharacteristics_noargs` (0x4b659e)
// ---------------------------------------------------------------------------

/// 32-bit default values written by `ZTAnimalType::loadCharacteristics_noargs` before the config check.
const DEFAULT_DWORDS: &[(u32, i32)] = &[
    (0x074, 0),
    (0x1d8, 2),
    (0x1dc, 2),
    (0x1e0, 2),
    (0x1fc, 100),
    (0x200, 0),
    (0x204, 100),
    (0x208, 0),
    (0x20c, 100),
    (0x210, 5),
    (0x214, 10),
    (0x218, 1),
    (0x21c, 20),
    (0x220, 100),
    (0x224, -20),
    (0x228, 60),
    (0x22c, -100),
    (0x230, 100),
    (0x234, 500),
    (0x238, 0),
    (0x23c, 20),
    (0x240, 100),
    (0x244, 0),
    (0x248, 100),
    (0x24c, 0),
    (0x250, 100),
    (0x254, 0),
    (0x258, -20),
    (0x25c, -10),
    (0x260, 10),
    (0x264, 10),
    (0x268, 40),
    (0x26c, -1),
    (0x270, -1),
    (0x274, 5),
    (0x278, 10),
    (0x27c, 70),
    (0x280, 0),
    (0x284, 1),
    (0x288, 1),
    (0x28c, 1),
    (0x294, 1),
    (0x29c, 1),
    (0x2a0, 10),
    (0x2ac, -5),
    (0x2b0, -5),
    (0x2bc, 70),
    (0x2f0, 0x251c),
    (0x2f4, -30),
    (0x2f8, 0),
    (0x2fc, 50),
    (0x300, 60),
    (0x304, 20),
    (0x308, -10),
    (0x30c, -20),
    (0x310, 10),
    (0x314, 30),
    (0x318, -10),
    (0x31c, 60),
    (0x320, 15),
    (0x324, 70),
    (0x328, 15),
    (0x32c, 70),
    (0x330, 5),
    (0x334, 1),
    (0x338, 1),
    (0x33c, 1),
    (0x340, 1),
    (0x344, 100),
    (0x348, 1),
    (0x350, 5),
    (0x354, 60),
    (0x358, 5),
    (0x35c, 0),
    (0x360, 0),
    (0x364, -5),
    (0x368, -5),
    (0x36c, -5),
    (0x37c, 0),
    (0x380, -19),
    (0x384, 0x1389),
    (0x388, 100),
    (0x390, 10),
    (0x394, 10),
    (0x398, 1),
    (0x39c, 40),
    (0x3a0, 0),
    (0x3a4, 40),
    (0x3a8, 0),
    (0x3ac, 0),
    (0x3b0, 0),
    (0x3b8, 1),
    (0x3c8, 0),
    (0x3dc, 0),
    (0x3e0, 0),
    (0x3e4, 0),
    (0x3e8, 0),
    (0x3ec, 0),
    (0x3f0, 0),
    (0x3f4, -100), // copies happiness_min (+0x22c)
    (0x3f8, 0),
    (0x3fc, 0),
    (0x400, 0),
    (0x40c, 0),
    (0x410, 2),
    (0x414, 2),
    (0x418, 2),
    (0x41c, 0),
    (0x420, 0),
    (0x424, 60),
    (0x428, 20),
    (0x42c, 1),
    (0x430, -5),
    (0x434, -10),
    (0x438, -15),
    (0x43c, -5),
    (0x440, -10),
    (0x444, -15),
    (0x448, 1),
];

/// 8-bit default values (all `0`) written by `ZTAnimalType::loadCharacteristics_noargs` before the config check.
const DEFAULT_BYTES: &[u32] = &[
    0x3cc, 0x3cd, 0x3ce, 0x3cf, 0x3d0, 0x3d1, 0x3d2, 0x3d3, 0x3d4, 0x3d5, 0x3d6, 0x3d7, 0x3d8, 0x404, 0x405, 0x44c, 0x44d,
];

/// `ZTAnimalType::loadCharacteristics_noargs` (`0x4b659e`).
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { UNIT_LOAD_CHARACTERISTICS_NOARGS.original()(this as *const u32) };

    for &(offset, value) in DEFAULT_DWORDS {
        save_to_memory::<i32>(this + offset, value);
    }
    for &offset in DEFAULT_BYTES {
        save_to_memory::<u8>(this + offset, 0);
    }

    if own_config(this) == 0 {
        return ok;
    }

    let default_sub = object_bytes(this + DEFAULT_SUBTYPE);
    let mut run_empty = default_sub.is_empty();
    if !run_empty {
        let prefix = with_suffix(&default_sub, names::SLASH_RVA);
        ok = low_byte_bool(unsafe { LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix.as_ptr(), true) });
        if !ok {
            run_empty = true;
        }
    }
    if run_empty {
        let empty = VanillaString::from_bytes(&[]);
        ok &= low_byte_bool(unsafe { LOAD_CHARACTERISTICS.hooked()(this as *const u32, empty.as_ptr(), false) });
    }

    let sub_type = object_bytes(this + ZT_SUB_TYPE);
    if sub_type != default_sub {
        let prefix = with_suffix(&sub_type, names::SLASH_RVA);
        unsafe {
            LOAD_CHARACTERISTICS.hooked()(this as *const u32, prefix.as_ptr(), false);
            UNIT_LOAD_CHARACTERISTICS.original()(this as *const u32, prefix.as_ptr() as *const i32, 0);
        }
    }

    ok
}

// ---------------------------------------------------------------------------
// 2. Small file loaders: `loadAnimations`, `loadBSFunctions`, `loadIcons_noargs`, `loadAIPrefs`
// ---------------------------------------------------------------------------

unsafe fn call_load_animations_prefix(this: u32, prefix: &VanillaString) -> bool {
    let helper: unsafe extern "thiscall" fn(u32, *const u32) -> u32 = unsafe { function_at(LOAD_ANIMATIONS_PREFIX_ADDRESS) };
    low_byte_bool(unsafe { helper(this, prefix.as_ptr()) })
}

/// `ZTAnimalType::loadAnimations` (`0x4b511d`).
pub(crate) unsafe fn load_animations(this: u32) -> bool {
    let sub_prefix = with_suffix(&object_bytes(this + ZT_SUB_TYPE), names::SLASH_RVA);
    if unsafe { call_load_animations_prefix(this, &sub_prefix) } {
        return true;
    }
    let default_sub = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_sub.is_empty() {
        let def_prefix = with_suffix(&default_sub, names::SLASH_RVA);
        if unsafe { call_load_animations_prefix(this, &def_prefix) } {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    if unsafe { call_load_animations_prefix(this, &empty) } {
        return true;
    }
    unsafe { call_get_class(this) };
    false
}

unsafe fn call_load_bsfunctions_prefix(this: u32, out_vec: u32, name: u32, prefix: &VanillaString) -> bool {
    let helper: unsafe extern "thiscall" fn(u32, u32, u32, *const u32) -> u32 = unsafe { function_at(LOAD_BSFUNCTIONS_PREFIX_ADDRESS) };
    low_byte_bool(unsafe { helper(this, out_vec, name, prefix.as_ptr()) })
}

/// `ZTAnimalType::loadBSFunctions` (`0x43cd37`).
pub(crate) unsafe fn load_bsfunctions(this: u32, out_vec: u32, name: u32) -> bool {
    let sub_prefix = with_suffix(&object_bytes(this + ZT_SUB_TYPE), names::BACKSLASH_RVA);
    if unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &sub_prefix) } {
        return true;
    }
    let default_sub = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_sub.is_empty() {
        let def_prefix = with_suffix(&default_sub, names::BACKSLASH_RVA);
        if unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &def_prefix) } {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    unsafe { call_load_bsfunctions_prefix(this, out_vec, name, &empty) }
}

/// `ZTAnimalType::loadIcons_noargs` (`0x4b6500`).
pub(crate) unsafe fn load_icons_noargs(this: u32) -> bool {
    let sub_prefix = with_suffix(&object_bytes(this + ZT_SUB_TYPE), names::SLASH_RVA);
    if low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, sub_prefix.as_ptr()) }) {
        return true;
    }
    let default_sub = object_bytes(this + DEFAULT_SUBTYPE);
    if !default_sub.is_empty() {
        let def_prefix = with_suffix(&default_sub, names::SLASH_RVA);
        if low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, def_prefix.as_ptr()) }) {
            return true;
        }
    }
    let empty = VanillaString::from_bytes(&[]);
    low_byte_bool(unsafe { LOAD_ICONS.hooked()(this as *const u32, empty.as_ptr()) })
}

/// `ZTAnimalType::loadAIPrefs` (`0x4b647c`).
pub(crate) unsafe fn load_ai_prefs(this: u32) -> bool {
    let ai_mgr = read_u32(rva(names::GLOBAL_AI_MGR_RVA));
    if ai_mgr == 0 || read_u32(ai_mgr + AI_MGR_PREFS_ENABLED_OFFSET) == 0 {
        return true;
    }
    let key = VanillaString::from_bytes(&c_string_bytes(rva(names::INI_KEY_SHOW_ANIMAL_AI_INFO_RVA)));
    let section = VanillaString::from_bytes(&c_string_bytes(rva(names::INI_SECTION_AI_RVA)));
    let current = read_u32(this + AI_PREFS_WORD);
    let updated = unsafe { INI_READ.original()(section.as_ptr(), key.as_ptr(), current) };
    save_to_memory::<u32>(this + AI_PREFS_WORD, updated);
    true
}

// ---------------------------------------------------------------------------
// 3. `loadGlobalCharacteristics` (0x4b6436)
// ---------------------------------------------------------------------------

/// Defaults written to vanilla globals before reading `Characteristics/Integers` from `<CAST_ZTAnimal>.ai`.
const GLOBAL_DEFAULTS: &[(u32, i32)] = &[
    (names::GLOBAL_CAPTIVITY_CHECK_RVA, 5),
    (names::GLOBAL_OTHER_CHECK_RVA, 5),
    (names::GLOBAL_SOCIAL_CHECK_RVA, 5),
    (names::GLOBAL_HUNGER_CHECK_RVA, 5),
    (names::GLOBAL_BREATH_CHECK_RVA, 5),
    (names::GLOBAL_MURKY_WATER_CHECK_RVA, 5),
    (names::GLOBAL_BORED_CHECK_RVA, 5),
    (names::GLOBAL_ZAP_CHECK_RVA, 5),
    (names::GLOBAL_BUILDING_USE_CHECK_RVA, 5),
    (names::GLOBAL_KEEPER_ARRIVES_CHANGE_RVA, 100),
    (names::GLOBAL_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA, 100),
    (names::GLOBAL_KEEPER_CHECK_RVA, 10),
    (names::GLOBAL_HEALTH_CHECK_RVA, 10),
    (names::GLOBAL_REPRODUCTION_CHECK_RVA, 10),
    (names::GLOBAL_UNKNOWN_6393E8_RVA, 10),
    (names::GLOBAL_DIRT_CHANCE_RVA, 10),
    (names::GLOBAL_BOXED_CHECK_RVA, 2),
    (names::GLOBAL_RATTLE_CHANCE_RVA, 10),
    (names::GLOBAL_DEFENSE_RADIUS_RVA, 2),
    (names::GLOBAL_UI_THRESHOLD_RVA, 50),
    (names::GLOBAL_DIRT_CHANCE_CHANCE_RVA, 50),
    (names::GLOBAL_ENERGY_CHECK_RVA, 3),
    (names::GLOBAL_HABITAT_CHECK_RVA, 3),
    (names::GLOBAL_MATE_PICK_DELAY_RVA, 3),
    (names::GLOBAL_WATER_CHECK_RVA, 30),
    (names::GLOBAL_DEATH_CHANCE_RVA, 99),
    (names::GLOBAL_DEATH_CHANGE_RVA, -21),
];

/// Keys read from `<CAST_ZTAnimal>.ai`'s `Characteristics/Integers`: `(key_rva, global_rva, required)`.
/// Required keys pass `log_error = true` and AND their result into the return value; optional ones pass `false`.
const GLOBAL_KEYS: &[(u32, u32, bool)] = &[
    (names::KEY_CAPTIVITY_CHECK_RVA, names::GLOBAL_CAPTIVITY_CHECK_RVA, true),
    (names::KEY_OTHER_CHECK_RVA, names::GLOBAL_OTHER_CHECK_RVA, true),
    (names::KEY_KEEPER_CHECK_RVA, names::GLOBAL_KEEPER_CHECK_RVA, true),
    (names::KEY_SOCIAL_CHECK_RVA, names::GLOBAL_SOCIAL_CHECK_RVA, true),
    (names::KEY_HUNGER_CHECK_RVA, names::GLOBAL_HUNGER_CHECK_RVA, true),
    (names::KEY_BREATH_CHECK_RVA, names::GLOBAL_BREATH_CHECK_RVA, true),
    (names::KEY_HEALTH_CHECK_RVA, names::GLOBAL_HEALTH_CHECK_RVA, true),
    (names::KEY_MURKY_WATER_CHECK_RVA, names::GLOBAL_MURKY_WATER_CHECK_RVA, false),
    (names::KEY_ENERGY_CHECK_RVA, names::GLOBAL_ENERGY_CHECK_RVA, true),
    (names::KEY_ESCAPED_CHECK_RVA, names::GLOBAL_ESCAPED_CHECK_RVA, true),
    (names::KEY_BORED_CHECK_RVA, names::GLOBAL_BORED_CHECK_RVA, true),
    (names::KEY_ZAP_CHECK_RVA, names::GLOBAL_ZAP_CHECK_RVA, true),
    (names::KEY_REPRODUCTION_CHECK_RVA, names::GLOBAL_REPRODUCTION_CHECK_RVA, true),
    (names::KEY_HABITAT_CHECK_RVA, names::GLOBAL_HABITAT_CHECK_RVA, true),
    (names::KEY_UI_THRESHOLD_RVA, names::GLOBAL_UI_THRESHOLD_RVA, true),
    (names::KEY_BUILDING_USE_CHECK_RVA, names::GLOBAL_BUILDING_USE_CHECK_RVA, true),
    (names::KEY_WATER_CHECK_RVA, names::GLOBAL_WATER_CHECK_RVA, true),
    (names::KEY_KEEPER_ARRIVES_CHANGE_RVA, names::GLOBAL_KEEPER_ARRIVES_CHANGE_RVA, true),
    (names::KEY_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA, names::GLOBAL_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA, true),
    (names::KEY_MATE_PICK_DELAY_RVA, names::GLOBAL_MATE_PICK_DELAY_RVA, true),
    (names::KEY_DEATH_CHANCE_RVA, names::GLOBAL_DEATH_CHANCE_RVA, true),
    (names::KEY_DIRT_CHANCE_CHANCE_RVA, names::GLOBAL_DIRT_CHANCE_CHANCE_RVA, true),
    (names::KEY_DIRT_CHANCE_RVA, names::GLOBAL_DIRT_CHANCE_RVA, true),
    (names::KEY_DEATH_CHANGE_RVA, names::GLOBAL_DEATH_CHANGE_RVA, true),
    (names::KEY_BOXED_CHECK_RVA, names::GLOBAL_BOXED_CHECK_RVA, true),
    (names::KEY_RATTLE_CHANCE_RVA, names::GLOBAL_RATTLE_CHANCE_RVA, true),
    (names::KEY_DEFENSE_RADIUS_RVA, names::GLOBAL_DEFENSE_RADIUS_RVA, false),
];

/// `ZTAnimalType::loadGlobalCharacteristics` (`0x4b6436`).
pub(crate) unsafe fn load_global_characteristics(this: u32) -> bool {
    let flag = rva(names::GLOBAL_LOADED_FLAG_RVA);
    if read_u8(flag) != 0 {
        return true;
    }
    unsafe { UNIT_LOAD_GLOBAL_CHARACTERISTICS.original()(this as *const u32) };

    let path = global_file_path(&object_bytes(class_tag()));
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let mut ok = unsafe { config.attempt(&path) };

    if ok && config.entries() != 0 {
        for &(global_rva, default_value) in GLOBAL_DEFAULTS {
            save_to_memory::<i32>(rva(global_rva), default_value);
        }
        let section = concat_section(&[], names::SECTION_INTEGERS_RVA);
        if unsafe { keys_non_empty(config.address(), &section) } {
            for &(key_rva, global_rva, required) in GLOBAL_KEYS {
                let found = low_byte_bool(unsafe {
                    GET_INT.hooked()(
                        this as *const u32,
                        section.as_ptr() as *const i8,
                        rva(key_rva) as *const i8,
                        rva(global_rva) as *mut i32,
                        config.address() as *const u32,
                        required,
                    )
                });
                if required {
                    ok &= found;
                }
            }
        }
    }

    unsafe { config.release() };
    save_to_memory::<u8>(flag, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    ok
}

// ---------------------------------------------------------------------------
// 4. Keyed `loadCharacteristics` (0x4b6c51)
// ---------------------------------------------------------------------------

/// One integer key read in `ZTAnimalType::loadCharacteristics`.
/// - `explicit_config`: pass `this + 0x80` as the config argument instead of `0`.
/// - `required`: forward `log_error` and AND the return value into `ok`.
struct IntKey {
    key_rva: u32,
    offset: u32,
    explicit_config: bool,
    required: bool,
}

const fn req(key_rva: u32, offset: u32) -> IntKey {
    IntKey { key_rva, offset, explicit_config: true, required: true }
}

const fn opt(key_rva: u32, offset: u32) -> IntKey {
    IntKey { key_rva, offset, explicit_config: false, required: false }
}

const fn opt_cfg(key_rva: u32, offset: u32) -> IntKey {
    IntKey { key_rva, offset, explicit_config: true, required: false }
}

const HEAD_INT_KEYS: &[IntKey] = &[
    req(names::KEY_HABITAT_RVA, 0x1f0),
    req(names::KEY_LOCATION_RVA, 0x1f4),
    opt(names::KEY_ERA_RVA, 0x1f8),
    opt(names::KEY_ATTRACTIVENESS_RVA, 0x3b8),
    req(names::KEY_HUNGER_THRESHOLD_RVA, 0x20c),
    req(names::KEY_HUNGER_INCREMENT_RVA, 0x214),
    req(names::KEY_HUNGRY_HEALTH_CHANGE_RVA, 0x210),
    opt(names::KEY_FOOD_UNIT_VALUE_RVA, 0x218),
    req(names::KEY_KEEPER_FOOD_UNITS_EATEN_RVA, 0x21c),
    req(names::KEY_NEEDED_FOOD_RVA, 0x220),
    req(names::KEY_NO_FOOD_CHANGE_RVA, 0x224),
    req(names::KEY_INITIAL_HAPPINESS_RVA, 0x228),
    req(names::KEY_MAX_HITS_RVA, 0x234),
    req(names::KEY_PCT_HITS_RVA, 0x23c),
    req(names::KEY_MAX_ENERGY_RVA, 0x248),
    opt(names::KEY_MIN_DIRTY_RVA, 0x254),
    opt(names::KEY_MAX_DIRTY_RVA, 0x250),
    req(names::KEY_SICK_CHANGE_RVA, 0x258),
    req(names::KEY_OTHER_ANIMAL_SICK_CHANGE_RVA, 0x25c),
    req(names::KEY_SICK_CHANCE_RVA, 0x260),
    opt(names::KEY_SICK_RANDOM_CHANCE_RVA, 0x264),
    req(names::KEY_CROWD_RVA, 0x268),
    opt(names::KEY_CROWD_HAPPINESS_CHANGE_RVA, 0x26c),
    req(names::KEY_CAPTIVITY_RVA, 0x274),
    req(names::KEY_REPRODUCTION_CHANCE_RVA, 0x278),
    req(names::KEY_REPRODUCTION_INTERVAL_RVA, 0x27c),
    req(names::KEY_MATING_TYPE_RVA, 0x280),
    req(names::KEY_OFFSPRING_RVA, 0x284),
    req(names::KEY_KEEPER_FREQUENCY_RVA, 0x288),
];

const MID_INT_KEYS_BEFORE_KEEPER_ARRIVES: &[IntKey] = &[
    req(names::KEY_NOT_ENOUGH_KEEPERS_CHANGE_RVA, 0x290),
    req(names::KEY_SOCIAL_RVA, 0x294),
    req(names::KEY_HABITAT_PREFERENCE_RVA, 0x2bc),
    req(names::KEY_OTHER_ANIMAL_ANGRY_CHANGE_RVA, 0x2f4),
    opt(names::KEY_FLIES_RVA, 0x2f8),
];

const MID_INT_KEYS_AFTER_KEEPER_ARRIVES: &[IntKey] = &[
    req(names::KEY_HAPPY_HABITAT_CHANGE_RVA, 0x304),
    req(names::KEY_ANGRY_HABITAT_CHANGE_RVA, 0x308),
    req(names::KEY_VERY_ANGRY_HABITAT_CHANGE_RVA, 0x30c),
    req(names::KEY_PCT_HABITAT_RVA, 0x310),
    req(names::KEY_ALL_CROWDED_CHANGE_RVA, 0x318),
    req(names::KEY_HABITAT_SIZE_RVA, 0x298),
    req(names::KEY_NUMBER_ANIMALS_MIN_RVA, 0x29c),
    req(names::KEY_NUMBER_ANIMALS_MAX_RVA, 0x2a0),
    req(names::KEY_NUMBER_MIN_CHANGE_RVA, 0x2ac),
    req(names::KEY_NUMBER_MAX_CHANGE_RVA, 0x2b0),
    req(names::KEY_BABY_BORN_CHANGE_RVA, 0x31c),
    req(names::KEY_ENERGY_INCREMENT_RVA, 0x320),
    req(names::KEY_ENERGY_THRESHOLD_RVA, 0x324),
    opt(names::KEY_DIRTY_INCREMENT_RVA, 0x328),
    opt(names::KEY_DIRTY_THRESHOLD_RVA, 0x32c),
    req(names::KEY_SICK_TIME_RVA, 0x330),
    req(names::KEY_NO_FOOD_CHANGE_RVA, 0x224),
    req(names::KEY_BABY_TO_ADULT_RVA, 0x344),
    req(names::KEY_OTHER_FOOD_RVA, 0x348),
    req(names::KEY_ANIMAL_DENSITY_RVA, 0x314),
    opt_cfg(names::KEY_MURKY_WATER_THRESHOLD_RVA, 0x424),
    opt_cfg(names::KEY_VERY_MURKY_WATER_THRESHOLD_RVA, 0x428),
    opt_cfg(names::KEY_EXTREMELY_MURKY_WATER_THRESHOLD_RVA, 0x42c),
    opt_cfg(names::KEY_MURKY_WATER_CHANGE_RVA, 0x430),
    opt_cfg(names::KEY_VERY_MURKY_WATER_CHANGE_RVA, 0x434),
    opt_cfg(names::KEY_EXTREMELY_MURKY_WATER_CHANGE_RVA, 0x438),
    opt_cfg(names::KEY_POO_WATER_IMPACT_RVA, 0x448),
    opt_cfg(names::KEY_MURKY_WATER_HEALTH_CHANGE_RVA, 0x43c),
    opt_cfg(names::KEY_VERY_MURKY_WATER_HEALTH_CHANGE_RVA, 0x440),
    opt_cfg(names::KEY_EXTREMELY_MURKY_WATER_HEALTH_CHANGE_RVA, 0x444),
    opt(names::KEY_BREATH_THRESHOLD_RVA, 0x1fc),
    opt(names::KEY_BREATH_INCREMENT_RVA, 0x200),
];

const MID_INT_KEYS_AFTER_FOOD_TYPE: &[IntKey] = &[
    req(names::KEY_ROCK_PREF_RVA, 0x350),
    req(names::KEY_SPACE_PREF_RVA, 0x354),
    req(names::KEY_ELEVATION_PREF_RVA, 0x358),
    opt_cfg(names::KEY_DEPTH_MIN_RVA, 0x35c),
    opt_cfg(names::KEY_DEPTH_MAX_RVA, 0x360),
    opt_cfg(names::KEY_DEPTH_CHANGE_RVA, 0x364),
    opt_cfg(names::KEY_SALINITY_CHANGE_RVA, 0x368),
    opt_cfg(names::KEY_SALINITY_HEALTH_CHANGE_RVA, 0x36c),
    req(names::KEY_HAPPY_REPRODUCE_THRESHOLD_RVA, 0x378),
    req(names::KEY_BUILDING_USE_CHANCE_RVA, 0x37c),
    req(names::KEY_NO_MATE_CHANGE_RVA, 0x380),
    req(names::KEY_TIME_DEATH_RVA, 0x384),
];

const AMPHIBIOUS_INT_KEYS: &[IntKey] = &[
    req(names::KEY_WATER_NEEDED_RVA, 0x390),
    req(names::KEY_LAND_NEEDED_RVA, 0x398),
    req(names::KEY_ENTER_WATER_CHANCE_RVA, 0x39c),
    req(names::KEY_ENTER_LAND_CHANCE_RVA, 0x3a4),
];

const MID_INT_KEYS_TAIL: &[IntKey] = &[
    opt_cfg(names::KEY_UNDERWATER_NEEDED_RVA, 0x394),
    opt_cfg(names::KEY_ENTER_TANK_CHANCE_RVA, 0x3a0),
    req(names::KEY_DRINK_WATER_CHANCE_RVA, 0x3a8),
    req(names::KEY_CHASE_ANIMAL_CHANCE_RVA, 0x3ac),
    req(names::KEY_CLIMBS_CLIFFS_RVA, 0x3b0),
    opt_cfg(names::KEY_RAMPAGE_THRESHOLD_RVA, 0x3f4),
    opt_cfg(names::KEY_RAMPAGE_CHANCE_RVA, 0x3f8),
    opt_cfg(names::KEY_RAMPAGE_TIME_MIN_RVA, 0x3fc),
    opt_cfg(names::KEY_RAMPAGE_TIME_MAX_RVA, 0x400),
    opt_cfg(names::KEY_FACES_Y_OFFSET_RVA, 0x41c),
];

const FENCE_KEYS: &[IntKey] = &[
    opt(names::KEY_TEST_FENCE_CHANCE_RVA, 0x3e0),
    opt(names::KEY_TEST_FENCE_CHANCE_DROP_RVA, 0x3e4),
    opt(names::KEY_MIN_TEST_FENCE_CHANCE_RVA, 0x3e8),
    opt(names::KEY_ZAP_HAPPINESS_CHANGE_RVA, 0x270),
    opt(names::KEY_TEST_FENCE_OFFSET_RVA, 0x3ec),
];

const EGG_AND_FOOTPRINT_KEYS: &[IntKey] = &[
    opt(names::KEY_TIME_TO_HATCH_RVA, 0x408),
    opt(names::KEY_EGG_ICON_ZOOM_RVA, 0x40c),
    opt(names::KEY_MIN_HATCH_HITS_RVA, 0x420),
    opt(names::KEY_BOX_FOOTPRINT_X_RVA, 0x1d8),
    opt(names::KEY_BOX_FOOTPRINT_Y_RVA, 0x1dc),
    opt(names::KEY_BOX_FOOTPRINT_Z_RVA, 0x1e0),
    opt(names::KEY_EGG_FOOTPRINT_X_RVA, 0x410),
    opt(names::KEY_EGG_FOOTPRINT_Y_RVA, 0x414),
    opt(names::KEY_EGG_FOOTPRINT_Z_RVA, 0x418),
];

unsafe fn read_int_key(this: u32, config: u32, section: &[u8], entry: &IntKey, log_error: bool, ok: &mut bool) {
    let cfg = if entry.explicit_config { config } else { 0 };
    let log = entry.required && log_error;
    let found = low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(entry.key_rva) as *const i8,
            (this + entry.offset) as *mut i32,
            cfg as *const u32,
            log,
        )
    });
    if entry.required {
        *ok &= found;
    }
}

unsafe fn read_int_keys(this: u32, config: u32, section: &[u8], table: &[IntKey], log_error: bool, ok: &mut bool) {
    for entry in table {
        unsafe { read_int_key(this, config, section, entry, log_error, ok) };
    }
}

unsafe fn read_flag_byte(this: u32, section: &[u8], key_rva: u32, offset: u32) -> bool {
    let mut value = 0i32;
    let found = low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(key_rva) as *const i8,
            &mut value as *mut i32,
            std::ptr::null(),
            false,
        )
    });
    if found {
        save_to_memory::<u8>(this + offset, (value == 1) as u8);
    }
    found
}

unsafe fn load_string_from_app(this: u32, id: u32, target: u32, log_error: bool) -> bool {
    let mut buffer = [0u8; 512];
    let len = unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    if len == 0 && log_error {
        unsafe { call_get_class(this) };
    }
    let text_len = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len()) as u32;
    unsafe { assign_string_inline(target, buffer.as_ptr() as u32, text_len) };
    len != 0
}

unsafe fn load_strings_section(this: u32, config: u32, prefix: &[u8], ok: &mut bool) {
    save_to_memory::<u32>(this + PREY_NAMES, 0);
    save_to_memory::<u32>(this + PREF_ICON_ID_NAMES, 0);
    save_to_memory::<u32>(this + COMPATIBLE_ANIMALS_NAMES, 0);
    save_to_memory::<u32>(this + SUITABLE_OBJECTS_NAMES, 0);

    let section = concat_section(prefix, names::SECTION_STRINGS_RVA);
    if !unsafe { keys_non_empty(config, &section) } {
        return;
    }

    let mut text_ptr = 0u32;
    if unsafe { get_string(this, section.as_ptr() as u32, rva(names::KEY_AMBIENTS_RVA), &mut text_ptr as *mut u32 as u32, 0, false) } {
        let len = c_string_bytes(text_ptr).len() as u32;
        unsafe { assign_string_inline(this + AMBIENTS_NAME, text_ptr, len) };
    } else {
        unsafe { assign_string_inline(this + AMBIENTS_NAME, rva(names::EMPTY_STRING_RVA), 0) };
    }

    let pref_list = unsafe { string_list_ptr(config, section.as_ptr() as u32, rva(names::KEY_PREF_ICON_RVA)) };
    let first_icon = if pref_list != 0 && read_u32(pref_list) != read_u32(pref_list + 4) {
        read_u32(read_u32(pref_list))
    } else {
        0
    };
    if first_icon != 0 {
        let len = c_string_bytes(first_icon).len() as u32;
        unsafe { assign_string_inline(this + PREF_ICON, first_icon, len) };
    } else {
        unsafe { assign_string_inline(this + PREF_ICON, rva(names::EMPTY_STRING_RVA), 0) };
    }

    let found_info = unsafe { get_string(this, section.as_ptr() as u32, rva(names::KEY_GENERAL_INFO_TEXT_NAME_RVA), &mut text_ptr as *mut u32 as u32, 0, false) };
    *ok = found_info;
    if found_info {
        let len = c_string_bytes(text_ptr).len() as u32;
        unsafe { assign_string_inline(this + GENERAL_INFO_TEXT_NAME, text_ptr, len) };
    }

    if unsafe { get_string(this, section.as_ptr() as u32, rva(names::KEY_PLAQUE_IMAGE_NAME_RVA), &mut text_ptr as *mut u32 as u32, 0, false) } {
        let len = c_string_bytes(text_ptr).len() as u32;
        unsafe { assign_string_inline(this + PLAQUE_IMAGE_NAME, text_ptr, len) };
    }
}

unsafe fn load_integers_head(this: u32, config: u32, section: &[u8], log_error: bool, ok: &mut bool) {
    let found_family = low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(names::KEY_FAMILY_RVA) as *const i8,
            (this + FAMILY) as *mut i32,
            config as *const u32,
            log_error,
        )
    });
    let found_genus = low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(names::KEY_GENUS_RVA) as *const i8,
            (this + GENUS) as *mut i32,
            config as *const u32,
            log_error,
        )
    });
    save_to_memory::<u32>(this + SPECIES, read_u32(this + NAME_ID));

    let loaded_family = unsafe { load_string_from_app(this, read_u32(this + FAMILY), this + FAMILY_NAME, log_error) };
    let loaded_genus = unsafe { load_string_from_app(this, read_u32(this + GENUS), this + GENUS_NAME, log_error) };
    *ok &= found_family && found_genus && loaded_family && loaded_genus;

    unsafe { read_int_keys(this, config, section, HEAD_INT_KEYS, log_error, ok) };

    let keeper_freq = read_i32(this + 0x288);
    if keeper_freq >= 3 {
        save_to_memory::<i32>(this + 0x288, 2);
        *ok = false;
    } else if keeper_freq < 0 {
        save_to_memory::<i32>(this + 0x288, 0);
        *ok = false;
    }
}

unsafe fn load_integers_mid(this: u32, config: u32, section: &[u8], log_error: bool, ok: &mut bool) {
    unsafe { read_int_keys(this, config, section, MID_INT_KEYS_BEFORE_KEEPER_ARRIVES, log_error, ok) };

    save_to_memory::<i32>(this + 0x2fc, read_i32(rva(names::GLOBAL_KEEPER_ARRIVES_CHANGE_RVA)));
    unsafe { read_int_key(this, config, section, &opt(names::KEY_KEEPER_ARRIVES_CHANGE_RVA, 0x2fc), log_error, ok) };

    save_to_memory::<i32>(this + 0x300, read_i32(rva(names::GLOBAL_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA)));
    unsafe { read_int_key(this, config, section, &opt(names::KEY_KEEPER_ARRIVES_CHANGE_AMPHIBIOUS_RVA, 0x300), log_error, ok) };

    unsafe { read_int_keys(this, config, section, MID_INT_KEYS_AFTER_KEEPER_ARRIVES, log_error, ok) };

    if unsafe { is_user_type(this) } {
        let ptr = unsafe { string_list_ptr(config, section.as_ptr() as u32, rva(names::KEY_PREY_RVA)) };
        save_to_memory::<u32>(this + PREY_NAMES, ptr);
    } else {
        *ok &= unsafe { get_array(this, section.as_ptr() as u32, rva(names::KEY_PREY_RVA), this + PREY, 0, false) };
    }

    unsafe { read_int_key(this, config, section, &opt(names::KEY_KEEPER_RVA, 0x2f0), log_error, ok) };
    unsafe { read_int_key(this, config, section, &req(names::KEY_TREE_PREF_RVA, 0x34c), log_error, ok) };

    let mut food_type = 0i32;
    if low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(names::KEY_KEEPER_FOOD_TYPE_RVA) as *const i8,
            &mut food_type as *mut i32,
            std::ptr::null(),
            false,
        )
    }) {
        save_to_memory::<i32>(this + KEEPER_FOOD_TYPE, food_type);
    }

    unsafe { read_int_keys(this, config, section, MID_INT_KEYS_AFTER_FOOD_TYPE, log_error, ok) };

    save_to_memory::<i32>(this + 0x388, read_i32(rva(names::GLOBAL_DEATH_CHANCE_RVA)));
    unsafe { read_int_key(this, config, section, &opt(names::KEY_DEATH_CHANCE_RVA, 0x388), log_error, ok) };

    save_to_memory::<i32>(this + 0x38c, read_i32(rva(names::GLOBAL_DIRT_CHANCE_RVA)));
    unsafe { read_int_key(this, config, section, &opt(names::KEY_DIRT_CHANCE_RVA, 0x38c), log_error, ok) };

    if unsafe { is_amphibious(this) } {
        unsafe { read_int_keys(this, config, section, AMPHIBIOUS_INT_KEYS, log_error, ok) };
    }

    unsafe { read_int_keys(this, config, section, MID_INT_KEYS_TAIL, log_error, ok) };
}

unsafe fn load_flags_and_eggs(this: u32, config: u32, section: &[u8], log_error: bool, ok: &mut bool) {
    unsafe {
        read_flag_byte(this, section, names::KEY_SMALL_ZOODOO_RVA, 0x3ce);
        read_flag_byte(this, section, names::KEY_GIANT_ZOODOO_RVA, 0x3d0);
        read_flag_byte(this, section, names::KEY_DINO_ZOODOO_RVA, 0x3cf);
        *ok &= read_flag_byte(this, section, names::KEY_IS_JUMPER_RVA, 0x3cd);
        read_int_key(this, config, section, &opt(names::KEY_CRUSHES_FENCES_RVA, 0x3dc), log_error, ok);
        *ok &= read_flag_byte(this, section, names::KEY_IS_CLIMBER_RVA, 0x3cc);
        read_flag_byte(this, section, names::KEY_IS_SPECIAL_ANIMAL_RVA, 0x3d1);
        read_flag_byte(this, section, names::KEY_NEED_SHELTER_RVA, 0x3d2);
        read_flag_byte(this, section, names::KEY_NEED_TOYS_RVA, 0x3d3);
        read_flag_byte(this, section, names::KEY_BABIES_ATTACK_RVA, 0x3d4);
        read_flag_byte(this, section, names::KEY_IS_MAN_EATER_RVA, 0x3d5);
        read_flag_byte(this, section, names::KEY_PREATTACK_RVA, 0x3d6);
        read_flag_byte(this, section, names::KEY_HELI_RECOVERY_RVA, 0x3d7);
    }

    let mut avoid_edges = 0i32;
    if low_byte_bool(unsafe {
        GET_INT.hooked()(
            this as *const u32,
            section.as_ptr() as *const i8,
            rva(names::KEY_AVOID_EDGES_RVA) as *const i8,
            &mut avoid_edges as *mut i32,
            std::ptr::null(),
            false,
        )
    }) {
        save_to_memory::<i32>(this + AVOID_EDGES, avoid_edges);
    }

    unsafe {
        read_flag_byte(this, section, names::KEY_KEEP_MOVING_RVA, 0x44c);
        read_flag_byte(this, section, names::KEY_STAY_SICK_RVA, 0x44d);
        read_flag_byte(this, section, names::KEY_RESET_PREY_POSITION_RVA, 0x3d8);
        read_int_key(this, config, section, &req(names::KEY_BASH_STRENGTH_RVA, 0x3b4), log_error, ok);
        read_int_keys(this, config, section, FENCE_KEYS, log_error, ok);
    }

    save_to_memory::<i32>(this + 0x3f0, read_i32(this + ICON_ZOOM));
    unsafe {
        read_int_key(this, config, section, &opt(names::KEY_BOXED_ICON_ZOOM_RVA, 0x3f0), log_error, ok);
        read_flag_byte(this, section, names::KEY_LAYS_EGGS_RVA, 0x404);
        read_flag_byte(this, section, names::KEY_EATS_EGGS_RVA, 0x405);
        read_int_keys(this, config, section, EGG_AND_FOOTPRINT_KEYS, log_error, ok);
    }

    if unsafe { is_user_type(this) } {
        let ptr = unsafe { string_list_ptr(config, section.as_ptr() as u32, rva(names::KEY_PREF_ICON_ID_RVA)) };
        save_to_memory::<u32>(this + PREF_ICON_ID_NAMES, ptr);
    } else {
        let list = unsafe { int_list(config, section.as_ptr() as u32, rva(names::KEY_PREF_ICON_ID_RVA)) };
        if !list.is_empty() {
            save_to_memory::<u32>(this + PREF_ICON_ID, read_u32(list.begin()));
        }
    }
}

unsafe fn load_categories(this: u32, config: u32) {
    let key_v = rva(names::KEY_V_RVA);
    if unsafe { is_user_type(this) } {
        let animals = unsafe { string_list_ptr(config, rva(names::SECTION_COMPATIBLE_ANIMALS_RVA), key_v) };
        let objects = unsafe { string_list_ptr(config, rva(names::SECTION_SUITABLE_OBJECTS_RVA), key_v) };
        save_to_memory::<u32>(this + COMPATIBLE_ANIMALS_NAMES, animals);
        save_to_memory::<u32>(this + SUITABLE_OBJECTS_NAMES, objects);
    } else {
        let animals = unsafe { int_list(config, rva(names::SECTION_COMPATIBLE_ANIMALS_RVA), key_v) };
        if !animals.is_empty() {
            unsafe { set_category_from_int_list(this + COMPATIBLE_ANIMALS, &animals) };
        }
        let objects = unsafe { int_list(config, rva(names::SECTION_SUITABLE_OBJECTS_RVA), key_v) };
        if !objects.is_empty() {
            unsafe { set_category_from_int_list(this + SUITABLE_OBJECTS, &objects) };
        }
    }

    let terrain = unsafe { int_list(config, rva(names::SECTION_COMPATIBLE_TERRAIN_RVA), key_v) };
    if !terrain.is_empty() {
        unsafe { set_category_from_int_list(this + COMPATIBLE_TERRAIN, &terrain) };
    }
}

unsafe fn load_anim_path(this: u32, config: u32, log_error: bool, ok: &mut bool) {
    let key = read_u32(this + ZT_SUB_TYPE);
    let mut text_ptr = 0u32;
    let found = unsafe { get_string(this, rva(names::SECTION_ANIM_PATH_RVA), key, &mut text_ptr as *mut u32 as u32, config, log_error) };
    *ok &= found;
    if *ok {
        let mut combined = c_string_bytes(text_ptr);
        combined.extend_from_slice(&c_string_bytes(rva(names::SLASH_RVA)));
        unsafe { assign_string_inline(this + ANIM_ROOT, combined.as_ptr() as u32, combined.len() as u32) };
    }
}

unsafe fn destroy_show_script_item_strings(item: u32) {
    for offset in SHOW_ITEM_STRING_OFFSETS {
        unsafe { BASIC_STRING_0.original()((item + offset) as *const c_void) };
    }
}

unsafe fn clear_trick_list(this: u32) {
    let sentinel = read_u32(this + TRICK_LIST);
    let mut node = read_u32(sentinel);
    while node != sentinel {
        let next = read_u32(node);
        unsafe {
            destroy_show_script_item_strings(node + 8);
            OPERATOR_DELETE.original()(node);
        }
        node = next;
    }
    save_to_memory::<u32>(sentinel, sentinel);
    save_to_memory::<u32>(sentinel + 4, sentinel);
}

unsafe fn load_tricks(this: u32, config: u32, prefix: &[u8]) {
    let tricks_section = concat_section(prefix, names::SECTION_TRICKS_RVA);
    let tricks = unsafe { string_list(config, &tricks_section, rva(names::KEY_TRICK_RVA)) };
    let count = tricks.end().wrapping_sub(tricks.begin()) >> 2;
    let empty_literal = c_string_bytes(rva(names::LITERAL_EMPTY_RVA));
    let slash = c_string_bytes(rva(names::SLASH_RVA));
    let section_prefix = &tricks_section[..tricks_section.len() - 1];

    for index in 0..count {
        let trick_name_ptr = read_u32(tricks.begin() + index * 4);
        let trick_name = c_string_bytes(trick_name_ptr);
        if trick_name == empty_literal {
            unsafe { clear_trick_list(this) };
            continue;
        }

        let mut item_section = Vec::with_capacity(section_prefix.len() + slash.len() + trick_name.len() + 1);
        item_section.extend_from_slice(section_prefix);
        item_section.extend_from_slice(&slash);
        item_section.extend_from_slice(&trick_name);
        item_section.push(0);

        let mut item_buf = [0u8; SHOW_ITEM_SIZE];
        let item_ptr = item_buf.as_mut_ptr() as u32;
        unsafe {
            SHOW_ITEM_CTOR.original()(item_ptr as *const u32, 0);
            SHOW_ITEM_LOAD.original()(item_ptr as *const u32, config as *const u32, item_section.as_ptr() as *const i8);
        }
        save_to_memory::<u32>(item_ptr + 8, read_u32(this + NAME_ID));

        let item_id = get_from_memory::<u16>(item_ptr + 6);
        let sentinel = read_u32(this + TRICK_LIST);
        let mut node = read_u32(sentinel);
        let mut duplicate = false;
        while node != sentinel {
            if get_from_memory::<u16>(node + 0xe) == item_id {
                duplicate = true;
                break;
            }
            node = read_u32(node);
        }

        if !duplicate {
            let mut out_iter = 0u32;
            let insert: unsafe extern "stdcall" fn(*mut u32, u32, u32) -> *mut u32 = unsafe { function_at(TRICK_LIST_INSERT_ADDRESS) };
            unsafe { insert(&mut out_iter, sentinel, item_ptr) };
        }
        unsafe { destroy_show_script_item_strings(item_ptr) };
    }

    let sentinel = read_u32(this + TRICK_LIST);
    let has_tricks = read_u32(sentinel) != sentinel;
    save_to_memory::<u8>(this + HAS_TRICKS, has_tricks as u8);
}

/// `ZTAnimalType::loadCharacteristics` (`0x4b6c51`).
pub(crate) unsafe fn load_characteristics(this: u32, prefix_string: u32, log_error: bool) -> bool {
    let config = own_config(this);
    if config == 0 {
        return false;
    }

    let prefix = object_bytes(prefix_string);
    let mut ok = true;

    if run("strings") {
        unsafe { load_strings_section(this, config, &prefix, &mut ok) };
    }

    let integers_section = concat_section(&prefix, names::SECTION_INTEGERS_RVA);
    if unsafe { keys_non_empty(config, &integers_section) } {
        if run("integers_head") {
            unsafe { load_integers_head(this, config, &integers_section, log_error, &mut ok) };
        }
        if run("integers_mid") {
            unsafe { load_integers_mid(this, config, &integers_section, log_error, &mut ok) };
        }
        if run("flags_and_eggs") {
            unsafe { load_flags_and_eggs(this, config, &integers_section, log_error, &mut ok) };
        }
    }

    if run("categories") {
        unsafe { load_categories(this, config) };
    }
    if run("anim_path") {
        unsafe { load_anim_path(this, config, log_error, &mut ok) };
    }
    if run("tricks") {
        unsafe { load_tricks(this, config, &prefix) };
    }

    ok
}

// ---------------------------------------------------------------------------
// Detours and wiring
// ---------------------------------------------------------------------------

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const u32) -> u8 {
        unsafe { load_characteristics_noargs(this as u32) as u8 }
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> u32 {
        unsafe { load_animations(this as u32) as u32 }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bsfunctions_detour(this: *const u32, out_vec: *const u32, name: *const u32) -> bool {
        unsafe { load_bsfunctions(this as u32, out_vec as u32, name as u32) }
    }

    #[detour(LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const u32) -> u32 {
        unsafe { load_icons_noargs(this as u32) as u32 }
    }

    #[detour(LOAD_AIPREFS)]
    unsafe extern "thiscall" fn load_ai_prefs_detour(this: *const u32) -> u32 {
        unsafe { load_ai_prefs(this as u32) as u32 }
    }

    #[detour(LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_detour(this: *const u32) -> u8 {
        unsafe { load_global_characteristics(this as u32) as u8 }
    }

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const u32, log_error: bool) -> u32 {
        unsafe { load_characteristics(this as u32, prefix as u32, log_error) as u32 }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) != 0 }
        }
        pub(crate) fn load_animations(this: u32) -> bool {
            crate::util::low_byte_bool(unsafe { LOAD_ANIMATIONS_DETOUR.call(this as *const u32) })
        }
        pub(crate) fn load_bsfunctions(this: u32, out_vec: u32, name: u32) -> bool {
            unsafe { LOAD_BSFUNCTIONS_DETOUR.call(this as *const u32, out_vec as *const u32, name as *const u32) }
        }
        pub(crate) fn load_icons_noargs(this: u32) -> bool {
            crate::util::low_byte_bool(unsafe { LOAD_ICONS_NOARGS_DETOUR.call(this as *const u32) })
        }
        pub(crate) fn load_ai_prefs(this: u32) -> bool {
            crate::util::low_byte_bool(unsafe { LOAD_AIPREFS_DETOUR.call(this as *const u32) })
        }
        pub(crate) fn load_global(this: u32) -> bool {
            unsafe { LOAD_GLOBAL_CHARACTERISTICS_DETOUR.call(this as *const u32) != 0 }
        }
        pub(crate) fn load_characteristics(this: u32, prefix: u32, log_error: bool) -> bool {
            crate::util::low_byte_bool(unsafe { LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const u32, log_error) })
        }
        /// Disables the `loadCharacteristics` detour for the duration of `body` so vanilla's
        /// `loadCharacteristics_noargs` reaches vanilla's own `loadCharacteristics`.
        pub(crate) fn with_vanilla_load_characteristics<R>(body: impl FnOnce() -> R) -> R {
            let was_enabled = LOAD_CHARACTERISTICS_DETOUR.is_enabled();
            if was_enabled {
                let _ = unsafe { LOAD_CHARACTERISTICS_DETOUR.disable() };
            }
            let result = body();
            if was_enabled {
                let _ = unsafe { LOAD_CHARACTERISTICS_DETOUR.enable() };
            }
            result
        }
        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTAnimalType::loadCharacteristics_noargs", LOAD_CHARACTERISTICS_NOARGS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadAnimations", LOAD_ANIMATIONS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadBSFunctions", LOAD_BSFUNCTIONS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadIcons_noargs", LOAD_ICONS_NOARGS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadAIPrefs", LOAD_AIPREFS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadGlobalCharacteristics", LOAD_GLOBAL_CHARACTERISTICS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadCharacteristics", LOAD_CHARACTERISTICS_DETOUR.is_enabled()),
            ]
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztanimaltype_config detours: {e:?}");
        return;
    }
    INITIALISED.store(true, Ordering::Relaxed);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) use super::detours::test_real as real;

    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::Relaxed)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::test_real::status()
    }

    pub(crate) fn global_loaded_flag() -> u32 {
        rva(names::GLOBAL_LOADED_FLAG_RVA)
    }

    pub(crate) fn global_addresses() -> Vec<u32> {
        let mut addrs: Vec<u32> = GLOBAL_DEFAULTS.iter().map(|&(offset, _)| rva(offset)).collect();
        addrs.push(rva(names::GLOBAL_ESCAPED_CHECK_RVA));
        addrs
    }

    pub(crate) fn ai_mgr_flag_address() -> u32 {
        let ai_mgr = read_u32(rva(names::GLOBAL_AI_MGR_RVA));
        if ai_mgr == 0 {
            0
        } else {
            ai_mgr + AI_MGR_PREFS_ENABLED_OFFSET
        }
    }
}
