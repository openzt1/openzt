//! `ZTBuildingType`'s two large config loaders: `loadCharacteristics_noargs` (`0x4c042c`) and `loadColorRepInfo`
//! (`0x4c195d`). The building's global loader and `pushSatisfier` are in `ztscenerytype_config.rs`.
//!
//! Every read goes through vanilla's `BFConfigFile` getters on the config vanilla's `setType` already loaded, and the
//! type is written in place at its vanilla offsets. Everything the loaders allocate (slot vectors, string buffers, the
//! colour-rep vectors) comes from vanilla's allocator through vanilla's own container helpers and stays vanilla-owned.
//!
//! ## `loadCharacteristics_noargs`
//! Split into sections, each behind `detour_toggles::section_enabled("ZTBuildingType::loadCharacteristics_noargs", ..)`
//! so a live test can bisect a difference to one of them (outside the live-test build every section runs):
//! - `defaults`: the scenery loader (`ZTSceneryType::loadCharacteristics_noargs`, through its detour), then every default
//!   `0x16c..0x1fc` (capacity, costs, flags, the three strings emptied, the sound attenuations).
//! - `rebuild`: the colour-rep vectors are emptied (`0x218` elements destroyed, `0x224` and `0x230` end pulled back to
//!   begin). This runs before the config check, so a type with no config still loses them.
//! - A type with no config (`+0x84 == 0`) returns `false` here, with `0x23c`, `0x23d`, `0x23f` and `0x240` as the type's
//!   constructor left them.
//! - `capacity`: `cCapacity` (default `1`), `cToySatisfaction`, `cShelter`.
//! - `slots`: `slots/name` lists the slot sections; the slot vector (`0x1ac`) is resized to that many `SlotType`s through
//!   vanilla's `resize`, then each slot reads its `id` list (a copied id vector, or for a user type the string-list
//!   pointer), `birthUser`, the five on-water/on-land/return flags, `filter` (a config-owned string pointer), `slotpos` and
//!   `slotposz`, `entrpos` and `entrposz` (one entrance per pair, resized through vanilla's helper), `exitpos` and
//!   `exitposz`, `capacity`, `facing`, and when `cHasDrawSlots` names a section the draw positions (`p`) and up to four
//!   draw-order vectors (`order`, each name's `o`).
//! - `integers`: the remaining `cHide*`/`cUser*`/`cDirectEntrance`/`cIdler`/`cExhibitViewer`/`c*Change`/`cAlternatePanelTitle`/
//!   `cTimeInside`/`cCommerce` ints. The `0`/`1` flags are read into locals and converted (`== 1`) to their bytes. Vanilla
//!   converts every flag in one block at the end; each section here converts the flags it read, which leaves the same
//!   bytes and lets one section run alone.
//! - `floats`: `cDefaultCost`..`cPriceFactor` only when `cCommerce == 1`, then `cUpkeep`.
//! - `sounds`: `cUserLoadAnim`, `UseSound/name`, `loops`, `attenuation`, `AmbientSound/name`, `attenuation`. A found name
//!   is copied over the existing string the way vanilla's inlined `assign` does (overwrite, then append the rest or erase
//!   the tail).
//! - `lists`: `Sells` and `Removes` key lists, copied into the vectors at `0x200` and `0x20c` (vanilla's inlined
//!   vector assignment).
//! - `colorrep`: `cIsColorReplaced`; when set, `<building class tag>.ai` is loaded into a scratch `BFConfigFile` and the
//!   type's `loadColorRepInfo` (through the vtable, `+0xa0`) reads its `colorrep` section from it. A failed load or read
//!   makes the whole loader return `false`.
//! - `random`: `cUseRandomSlot`, `cRandomUse` (then `cMinUsePeriod`/`cMaxUsePeriod`, whose success joins the result),
//!   `cUseAnimCount`, `cStrictBuildingCapacity`.
//!
//! The result is the scenery loader's result, ANDed with the colour-rep outcome and, for `cRandomUse == 1`, with both
//! period reads. Vanilla's last step, a footprint check over every slot position and entrance, is a pure function whose
//! result is discarded, so it is not ported.
//!
//! ## `0x23c..0x254`
//! The loader owns this range: `0x23c` (`cUserInAnim`) and `0x23e` (`cShelter`) are defaulted before the config check and
//! set after it; `0x23d` (`cCommerce`), `0x23f` (`cUseRandomSlot`) and `0x240` (`cReturnBuilding`) are only written after
//! it; `0x241` (`cRandomUse`), `0x244`, `0x248`, `0x24c` and `0x250` follow. The port writes exactly the bytes vanilla
//! writes. The constructor (`ztscenerytype.rs`) zeroes the whole range first, so a type without a config keeps zeros
//! there rather than uninitialised heap bytes.
//!
//! ## `loadColorRepInfo`
//! `BFEntityType::loadColorRepInfo` (the port) runs first over the constant `"colorrep"` (the section argument is
//! ignored) and its result is the loader's result; the rest only runs when it succeeded. The `replace` entries size the
//! `vector<vector<byte[3]>>` at `0x218` (vanilla's `resize`); each entry's `ui_info` names contribute one RGB triple, read
//! from `forecolor` of the config passed in, to that entry's vector. The `title` ints are appended to the vector at
//! `0x224`, the byte vector at `0x230` is sized to the palette-list count and zeroed, and every `defaultpal` name is
//! loaded as a palette map and its position in the matching palette list is recorded.
//!
//! ## Differences from vanilla
//! - A slot list or colour list with fewer ints than vanilla indexes (`slotpos`, `exitpos`, `forecolor` with under two or
//!   three values) reads the missing ones as `0` where vanilla dereferences a null or stale pointer.
//! - More than four `order` names fill only the four vectors a slot has; vanilla writes past the slot.
//! - A `defaultpal` name beyond the palette-list count is skipped after its palette map has loaded.
//! - A null `config` argument to `loadColorRepInfo` reads from the type's own config.
//! - The footprint check is omitted.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::{GET_FLOAT, GET_INT, GET_INT_LIST, GET_KEYS, GET_STRING, GET_STRING_LIST},
    bfentitytype::{IS_USER_TYPE, LOAD_COLOR_REP_INFO as ENTITY_LOAD_COLOR_REP_INFO},
    gxgraphicsmgr::LOAD_PALETTE_MAP,
    msvc_std_basic_string::{APPEND_RANGE_0X4055F1, ASSIGN_RANGE, ASSIGN_RANGE_0X405C1F, ERASE_RANGE},
    msvc_std_vector_slottype::RESIZE as SLOT_VECTOR_RESIZE,
    poolalloc::DEALLOCATE_N_4,
    ztbuildingtype_slottype::{SLOT_TYPE_0, SLOT_TYPE_1},
    ztscenerytype::LOAD_CHARACTERISTICS_NOARGS as SCENERY_LOAD_CHARACTERISTICS_NOARGS,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{BFEntityType, ZTBuildingSlotType, ZTBuildingType};
use crate::bfunittype::ScratchConfig;
use crate::detour_toggles::section_enabled;
use crate::pool_vec::PoolVec;
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::vanilla_vector::{assign_words, push_word};
use crate::ztscenerytype::building_class_tag;
use crate::ztscenerytype_config::{global_file_path, module_address, read_u32};

const LOADER: &str = "ZTBuildingType::loadCharacteristics_noargs";

fn run(section: &str) -> bool {
    section_enabled(LOADER, section)
}

const CONFIG_FILE: u32 = offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const REPLACE_COLOR_PALETTES: u32 = offset_of!(BFEntityType, replace_color_palettes) as u32;
/// `BFEntityType`'s "colours are replaced" byte, which `cIsColorReplaced` sets.
const IS_COLOR_REPLACED: u32 = 0x5a;
const VTABLE_LOAD_COLOR_REP_INFO: u32 = 0xa0;
const PALETTE_LIST_STRIDE: u32 = 12;

const CAPACITY: u32 = 0x16c;
const TOY_SATISFACTION: u32 = 0x170;
const TIME_INSIDE: u32 = 0x174;
const DEFAULT_COST: u32 = 0x178;
const LOW_COST: u32 = 0x17c;
const MED_COST: u32 = 0x180;
const HIGH_COST: u32 = 0x184;
const PRICE_FACTOR: u32 = 0x188;
const UPKEEP: u32 = 0x18c;
const WORD_190: u32 = 0x190;
const HIDE_USER: u32 = 0x194;
const SET_USER_FACING: u32 = 0x195;
const DRAW_USER: u32 = 0x196;
const HIDE_COST_CHANGE: u32 = 0x197;
const HIDE_COMMERCE_INFO: u32 = 0x198;
const HIDE_REGULAR_INFO: u32 = 0x199;
const HOLDS_ONTO_USER: u32 = 0x19a;
const USER_TRACKER: u32 = 0x19b;
const IDLER: u32 = 0x19c;
const EXHIBIT_VIEWER: u32 = 0x19d;
const ALTERNATE_PANEL_TITLE: u32 = 0x1a0;
const DIRECT_ENTRANCE: u32 = 0x1a4;
const HIDE_BUILDING: u32 = 0x1a5;
const USER_STAYS_OUTSIDE: u32 = 0x1a6;
const USER_TELEPORTS_INSIDE: u32 = 0x1a7;
const USER_USES_EXIT: u32 = 0x1a8;
const USER_USES_ENTRANCE_AS_EMERGENCY_EXIT: u32 = 0x1a9;
const SLOTS: u32 = 0x1ac;
const ADULT_CHANGE: u32 = 0x1b8;
const CHILD_CHANGE: u32 = 0x1bc;
const HUNGER_CHANGE: u32 = 0x1c0;
const THIRST_CHANGE: u32 = 0x1c4;
const BATHROOM_CHANGE: u32 = 0x1c8;
const ENERGY_CHANGE: u32 = 0x1cc;
const USER_LOAD_ANIM: u32 = 0x1d0;
const USE_SOUND: u32 = 0x1dc;
const USE_SOUND_LOOPS: u32 = 0x1e8;
const USE_SOUND_ATTENUATION: u32 = 0x1ec;
const AMBIENT_SOUND: u32 = 0x1f0;
const AMBIENT_SOUND_ATTENUATION: u32 = 0x1fc;
const SELLS: u32 = 0x200;
const REMOVES: u32 = 0x20c;
const COLOR_UI_INFO: u32 = 0x218;
const COLOR_TITLES: u32 = 0x224;
const COLOR_DEFAULT_PALETTE: u32 = 0x230;
const USER_IN_ANIM: u32 = 0x23c;
const COMMERCE: u32 = 0x23d;
const SHELTER: u32 = 0x23e;
const USE_RANDOM_SLOT: u32 = 0x23f;
const RETURN_BUILDING: u32 = 0x240;
const RANDOM_USE: u32 = 0x241;
const MIN_USE_PERIOD: u32 = 0x244;
const MAX_USE_PERIOD: u32 = 0x248;
const USE_ANIM_COUNT: u32 = 0x24c;
const STRICT_BUILDING_CAPACITY: u32 = 0x250;

const SLOT_SIZE: u32 = size_of::<ZTBuildingSlotType>() as u32;
const SLOT_POSITION: u32 = offset_of!(ZTBuildingSlotType, position) as u32;
const SLOT_ENTRANCES: u32 = offset_of!(ZTBuildingSlotType, entrances) as u32;
const SLOT_USER_TYPE_IDS: u32 = offset_of!(ZTBuildingSlotType, user_type_ids) as u32;
const SLOT_EXIT_POSITION: u32 = offset_of!(ZTBuildingSlotType, exit_position) as u32;
const SLOT_CAPACITY: u32 = offset_of!(ZTBuildingSlotType, capacity) as u32;
const SLOT_FACING: u32 = offset_of!(ZTBuildingSlotType, facing) as u32;
const SLOT_BIRTH_USER: u32 = offset_of!(ZTBuildingSlotType, birth_user_type_id) as u32;
const SLOT_FILTER: u32 = offset_of!(ZTBuildingSlotType, filter) as u32;
const SLOT_USER_TYPE_NAMES: u32 = offset_of!(ZTBuildingSlotType, user_type_names) as u32;
const SLOT_HAS_DRAW_SLOTS: u32 = offset_of!(ZTBuildingSlotType, has_draw_slots) as u32;
const SLOT_IS_RETURN_SLOT: u32 = offset_of!(ZTBuildingSlotType, is_return_slot) as u32;
const SLOT_ENTRANCE_ON_WATER: u32 = offset_of!(ZTBuildingSlotType, entrance_on_water) as u32;
const SLOT_ENTRANCE_ON_LAND: u32 = offset_of!(ZTBuildingSlotType, entrance_on_land) as u32;
const SLOT_EXIT_ON_WATER: u32 = offset_of!(ZTBuildingSlotType, exit_on_water) as u32;
const SLOT_EXIT_ON_LAND: u32 = offset_of!(ZTBuildingSlotType, exit_on_land) as u32;
const SLOT_DRAW_POSITIONS: u32 = offset_of!(ZTBuildingSlotType, draw_positions) as u32;
const SLOT_DRAW_ORDERS: u32 = offset_of!(ZTBuildingSlotType, draw_orders) as u32;
const DRAW_ORDER_COUNT: usize = 4;
const POSITION_SIZE: u32 = 12;

const _: () = {
    assert!(CONFIG_FILE == 0x80 && REPLACE_COLOR_PALETTES == 0x28);
    assert!(SLOT_SIZE == 0x88 && SLOT_POSITION == 0 && SLOT_ENTRANCES == 0xc && SLOT_USER_TYPE_IDS == 0x18 && SLOT_EXIT_POSITION == 0x24);
    assert!(SLOT_CAPACITY == 0x30 && SLOT_FACING == 0x34 && SLOT_BIRTH_USER == 0x38 && SLOT_FILTER == 0x3c && SLOT_USER_TYPE_NAMES == 0x40);
    assert!(SLOT_HAS_DRAW_SLOTS == 0x44 && SLOT_IS_RETURN_SLOT == 0x45 && SLOT_EXIT_ON_LAND == 0x49 && SLOT_DRAW_POSITIONS == 0x4c && SLOT_DRAW_ORDERS == 0x58);
    assert!(offset_of!(ZTBuildingType, slots) == SLOTS as usize);
};

/// Data addresses and config names as RVAs from the `zoo.exe` base.
mod names {
    pub(super) const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
    pub(super) const SECTION_STRINGS_RVA: u32 = 0x0023_f9e8;
    pub(super) const SECTION_FLOATS_RVA: u32 = 0x0024_11a4;
    pub(super) const EMPTY_STRING_RVA: u32 = 0x0023_8084;
    pub(super) const GAME_MANAGER_RVA: u32 = 0x0023_8048;
    /// `GLOBAL_ZTGraphicsMgr`: a pointer-typed global.
    pub(super) const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
    /// The game manager's field the default cost is copied from.
    pub(super) const GAME_MANAGER_DEFAULT_COST: u32 = 0x1174;
    pub(super) const KEY_CAPACITY_RVA: u32 = 0x0024_13a8;
    pub(super) const KEY_TOY_SATISFACTION_RVA: u32 = 0x0024_1394;
    pub(super) const KEY_SHELTER_RVA: u32 = 0x0024_1388;
    pub(super) const SECTION_SLOTS_RVA: u32 = 0x0024_1380;
    pub(super) const KEY_NAME_RVA: u32 = 0x0023_8d8c;
    pub(super) const KEY_ID_RVA: u32 = 0x0023_8d88;
    pub(super) const KEY_BIRTH_USER_RVA: u32 = 0x0024_145c;
    pub(super) const KEY_IS_RETURN_SLOT_RVA: u32 = 0x0024_144c;
    pub(super) const KEY_ENTRANCE_ON_WATER_RVA: u32 = 0x0024_143c;
    pub(super) const KEY_ENTRANCE_ON_LAND_RVA: u32 = 0x0024_142c;
    pub(super) const KEY_EXIT_ON_WATER_RVA: u32 = 0x0024_1420;
    pub(super) const KEY_EXIT_ON_LAND_RVA: u32 = 0x0024_1414;
    pub(super) const KEY_FILTER_RVA: u32 = 0x0023_f554;
    pub(super) const KEY_SLOT_POS_RVA: u32 = 0x0024_140c;
    pub(super) const KEY_SLOT_POS_Z_RVA: u32 = 0x0024_1400;
    pub(super) const KEY_ENTRANCE_POS_RVA: u32 = 0x0024_13f8;
    pub(super) const KEY_ENTRANCE_POS_Z_RVA: u32 = 0x0024_13ec;
    pub(super) const KEY_EXIT_POS_RVA: u32 = 0x0024_13e4;
    pub(super) const KEY_EXIT_POS_Z_RVA: u32 = 0x0024_13d8;
    pub(super) const KEY_SLOT_CAPACITY_RVA: u32 = 0x0024_13cc;
    pub(super) const KEY_FACING_RVA: u32 = 0x0024_13c4;
    pub(super) const KEY_HAS_DRAW_SLOTS_RVA: u32 = 0x0024_13b4;
    pub(super) const KEY_DRAW_POSITIONS_RVA: u32 = 0x0023_9290;
    pub(super) const KEY_ORDER_RVA: u32 = 0x0023_f5b8;
    pub(super) const KEY_DRAW_ORDER_RVA: u32 = 0x0023_f5c0;
    pub(super) const KEY_HIDE_COST_CHANGE_RVA: u32 = 0x0024_1370;
    pub(super) const KEY_HIDE_COMMERCE_INFO_RVA: u32 = 0x0024_135c;
    pub(super) const KEY_HIDE_REGULAR_INFO_RVA: u32 = 0x0024_1348;
    pub(super) const KEY_HIDE_USER_RVA: u32 = 0x0024_133c;
    pub(super) const KEY_SET_USER_FACING_RVA: u32 = 0x0024_132c;
    pub(super) const KEY_DRAW_USER_RVA: u32 = 0x0024_1320;
    pub(super) const KEY_HIDE_BUILDING_RVA: u32 = 0x0024_1310;
    pub(super) const KEY_USER_STAYS_OUTSIDE_RVA: u32 = 0x0024_12fc;
    pub(super) const KEY_USER_TELEPORTS_INSIDE_RVA: u32 = 0x0024_12e4;
    pub(super) const KEY_USER_USES_EXIT_RVA: u32 = 0x0024_12d4;
    pub(super) const KEY_USER_USES_ENTRANCE_AS_EMERGENCY_EXIT_RVA: u32 = 0x0024_12b0;
    pub(super) const KEY_USER_IN_ANIM_RVA: u32 = 0x0024_12a4;
    pub(super) const KEY_HOLDS_ONTO_USER_RVA: u32 = 0x0024_1294;
    pub(super) const KEY_DIRECT_ENTRANCE_RVA: u32 = 0x0024_1284;
    pub(super) const KEY_RETURN_BUILDING_RVA: u32 = 0x0024_1274;
    pub(super) const KEY_USER_TRACKER_RVA: u32 = 0x0024_1264;
    pub(super) const KEY_IDLER_RVA: u32 = 0x0024_125c;
    pub(super) const KEY_EXHIBIT_VIEWER_RVA: u32 = 0x0024_124c;
    pub(super) const KEY_ADULT_CHANGE_RVA: u32 = 0x0024_123c;
    pub(super) const KEY_CHILD_CHANGE_RVA: u32 = 0x0024_122c;
    pub(super) const KEY_HUNGER_CHANGE_RVA: u32 = 0x0024_121c;
    pub(super) const KEY_THIRST_CHANGE_RVA: u32 = 0x0024_120c;
    pub(super) const KEY_BATHROOM_CHANGE_RVA: u32 = 0x0024_11fc;
    pub(super) const KEY_ENERGY_CHANGE_RVA: u32 = 0x0024_11ec;
    pub(super) const KEY_ALTERNATE_PANEL_TITLE_RVA: u32 = 0x0024_11d4;
    pub(super) const KEY_TIME_INSIDE_RVA: u32 = 0x0024_11c8;
    pub(super) const KEY_COMMERCE_RVA: u32 = 0x0024_11bc;
    pub(super) const KEY_DEFAULT_COST_RVA: u32 = 0x0024_1500;
    pub(super) const KEY_LOW_COST_RVA: u32 = 0x0024_14f4;
    pub(super) const KEY_MED_COST_RVA: u32 = 0x0024_14e8;
    pub(super) const KEY_HIGH_COST_RVA: u32 = 0x0024_14dc;
    pub(super) const KEY_PRICE_FACTOR_RVA: u32 = 0x0024_14cc;
    pub(super) const KEY_UPKEEP_RVA: u32 = 0x0024_119c;
    pub(super) const KEY_USER_LOAD_ANIM_RVA: u32 = 0x0024_118c;
    pub(super) const SECTION_USE_SOUND_RVA: u32 = 0x0024_1180;
    pub(super) const KEY_LOOPS_RVA: u32 = 0x0024_1178;
    pub(super) const KEY_ATTENUATION_RVA: u32 = 0x0024_116c;
    pub(super) const SECTION_AMBIENT_SOUND_RVA: u32 = 0x0024_115c;
    pub(super) const KEY_SELLS_RVA: u32 = 0x0024_1154;
    pub(super) const KEY_REMOVES_RVA: u32 = 0x0024_114c;
    pub(super) const KEY_IS_COLOR_REPLACED_RVA: u32 = 0x0023_fe44;
    pub(super) const KEY_USE_RANDOM_SLOT_RVA: u32 = 0x0024_14bc;
    pub(super) const KEY_RANDOM_USE_RVA: u32 = 0x0024_14b0;
    pub(super) const KEY_MIN_USE_PERIOD_RVA: u32 = 0x0024_1520;
    pub(super) const KEY_MAX_USE_PERIOD_RVA: u32 = 0x0024_1510;
    pub(super) const KEY_USE_ANIM_COUNT_RVA: u32 = 0x0024_14a0;
    pub(super) const KEY_STRICT_BUILDING_CAPACITY_RVA: u32 = 0x0024_1488;
    pub(super) const SECTION_COLOR_REP_RVA: u32 = 0x0024_1468;
    pub(super) const KEY_DEFAULT_PAL_RVA: u32 = 0x0024_147c;
    pub(super) const KEY_UI_INFO_RVA: u32 = 0x0024_1474;
    pub(super) const KEY_REPLACE_RVA: u32 = 0x0023_fe64;
    pub(super) const KEY_FORE_COLOR_RVA: u32 = 0x0023_f55c;
    pub(super) const KEY_TITLE_RVA: u32 = 0x0023_f568;
}

/// `BFConfigFile::getStringListPtr` (`0x405223`): typed `-> u8` in `generated.rs` but returns a pointer to the
/// config's own string list.
const STRING_LIST_PTR_ADDRESS: u32 = 0x0040_5223;
/// `vector<u32>::_Insert_n(this, position, count, &value)` (`0x4bbea9`, thiscall, `RET 0xc`).
const WORD_VECTOR_INSERT_N_ADDRESS: u32 = 0x004b_bea9;
/// `vector<u32>::erase(this, first, last)` (`0x401f6e`, thiscall, `RET 8`).
const WORD_VECTOR_ERASE_ADDRESS: u32 = 0x0040_1f6e;
/// `vector<int[3]>::resize(this, count, &fill)` (`0x4c16bb`, thiscall, `RET 8`).
const POSITION_VECTOR_RESIZE_ADDRESS: u32 = 0x004c_16bb;
/// `vector<vector<byte[3]>>::resize(this, count, &fill)` (`0x4c1d0c`, thiscall, `RET 8`).
const COLOR_LIST_RESIZE_ADDRESS: u32 = 0x004c_1d0c;
/// `vector<byte>::resize(this, count, &fill)` (`0x4c200c`, thiscall, `RET 8`).
const BYTE_VECTOR_RESIZE_ADDRESS: u32 = 0x004c_200c;
/// `vector<byte[3]>::_Insert_n(this, position, &value, count)` (`0x4c1ed6`, thiscall, `RET 0xc`).
const BYTE3_VECTOR_INSERT_N_ADDRESS: u32 = 0x004c_1ed6;
/// The scalar-deleting destructor of a `vector<byte[3]>` (`0x4f25a5`, thiscall, `RET 4`; bit 0 of the argument frees the object).
const BYTE3_VECTOR_DESTROY_ADDRESS: u32 = 0x004f_25a5;

fn read_u8(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

fn read_i32(address: u32) -> i32 {
    get_from_memory::<i32>(address)
}

fn rva(offset: u32) -> u32 {
    module_address(offset)
}

/// `BFConfigFile::getInt`: `*out` is written only when the key is present.
unsafe fn config_int(config: u32, section: u32, key: u32, out: u32) -> bool {
    low_byte_bool(unsafe { GET_INT.original()(config as *const u32, section, key, out as *const u32) } as u32)
}

unsafe fn config_float(config: u32, section: u32, key: u32, out: u32) -> bool {
    low_byte_bool(unsafe { GET_FLOAT.original()(config as *const u32, section, key, out as *const f32) } as u32)
}

/// `BFConfigFile::getString`: `*out` becomes the config's own string pointer when the key is present.
unsafe fn config_string(config: u32, section: u32, key: u32, out: u32) -> bool {
    low_byte_bool(unsafe { GET_STRING.original()(config as *const u32, section as *const u32, key as *const u32, out as *const u32) } as u32)
}

/// `BFConfigFile::getIntList` into a fresh pool vector.
unsafe fn int_list(config: u32, section: u32, key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_INT_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, section as *const i8, key as *const i8) };
    list
}

unsafe fn string_list(config: u32, section: u32, key: u32) -> PoolVec {
    let mut list = PoolVec::four_byte_elements();
    unsafe { GET_STRING_LIST.original()(config as *const u32, list.out_pointer() as *mut u32, section as *const i8, key as *const i8) };
    list
}

/// The config's own `vector<char*>` for `section`/`key`, or `0`.
unsafe fn string_list_ptr(config: u32, section: u32, key: u32) -> u32 {
    let get: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { function_at(STRING_LIST_PTR_ADDRESS) };
    unsafe { get(config, section, key) }
}

/// Element `index` of an int list, `0` past its end.
fn list_word(list: &PoolVec, index: u32) -> i32 {
    let address = list.begin().wrapping_add(index * 4);
    if list.begin() != 0 && address < list.end() {
        read_i32(address)
    } else {
        0
    }
}

fn list_len(list: &PoolVec) -> u32 {
    if list.begin() == 0 {
        0
    } else {
        list.end().wrapping_sub(list.begin()) >> 2
    }
}

fn own_config(this: u32) -> u32 {
    if read_u32(this + CONFIG_LOADED) != 0 {
        this + CONFIG_FILE
    } else {
        0
    }
}

/// The flag ints `loadCharacteristics_noargs` reads into locals and converts to bytes once every read is done.
struct Locals {
    hide_cost_change: i32,
    hide_commerce_info: i32,
    hide_regular_info: i32,
    hide_user: i32,
    set_user_facing: i32,
    draw_user: i32,
    hide_building: i32,
    user_stays_outside: i32,
    user_teleports_inside: i32,
    user_uses_exit: i32,
    emergency_exit: i32,
    user_in_anim: i32,
    holds_onto_user: i32,
    direct_entrance: i32,
    return_building: i32,
    user_tracker: i32,
    idler: i32,
    exhibit_viewer: i32,
    loops: i32,
    use_random_slot: i32,
    commerce: i32,
    is_color_replaced: i32,
    shelter: i32,
}

impl Locals {
    fn new() -> Self {
        Self {
            hide_cost_change: 0,
            hide_commerce_info: 0,
            hide_regular_info: 0,
            hide_user: 0,
            set_user_facing: 1,
            draw_user: 0,
            hide_building: 0,
            user_stays_outside: 1,
            user_teleports_inside: 0,
            user_uses_exit: 0,
            emergency_exit: 0,
            user_in_anim: 0,
            holds_onto_user: 0,
            direct_entrance: 0,
            return_building: 0,
            user_tracker: 0,
            idler: 0,
            exhibit_viewer: 0,
            loops: 0,
            use_random_slot: 0,
            commerce: 0,
            is_color_replaced: 0,
            shelter: 0,
        }
    }
}

/// A flag read as an int that vanilla compares with `1`.
fn flag(value: i32) -> u8 {
    (value == 1) as u8
}

fn address_of(value: &mut i32) -> u32 {
    value as *mut i32 as u32
}

/// Overwrites the string object at `string` with the `length` bytes at `text` the way vanilla's inlined `assign` does:
/// copy over the existing characters, then either hand the rest to an append helper (the text is longer) or erase the
/// tail (it is not).
unsafe fn assign_string_inline(string: u32, text: u32, length: u32, ambient: bool) {
    let end = read_u32(string + 4);
    let mut position = read_u32(string);
    for index in 0..length {
        if position == end {
            unsafe {
                if ambient {
                    ASSIGN_RANGE_0X405C1F.original()(string as *const c_void, (text + index) as *const u32, (text + length) as *const u32, 0);
                } else {
                    APPEND_RANGE_0X4055F1.original()(string as *const c_void, (text + index) as *const u32, (text + length) as *const u32, 0);
                }
            }
            return;
        }
        save_to_memory::<u8>(position, read_u8(text + index));
        position += 1;
    }
    unsafe { ERASE_RANGE.original()(string as *const c_void, position as *const u32, end as *const u32) };
}

/// Empties the string at `string` through vanilla's `assign` over the empty constant, as vanilla's defaults do.
unsafe fn clear_string(string: u32) {
    let empty = rva(names::EMPTY_STRING_RVA);
    unsafe { ASSIGN_RANGE.original()(string as *const c_void, empty as *const u32, empty as *const u8, std::ptr::null()) };
}

fn zero_words(address: u32, count: u32) {
    for word in 0..count {
        save_to_memory::<u32>(address + word * 4, 0);
    }
}

// ------------------------------------------------------------------------------------------------------------------
// loadCharacteristics_noargs
// ------------------------------------------------------------------------------------------------------------------

/// The scenery loader and every default.
unsafe fn write_defaults(this: u32) -> bool {
    let scenery = low_byte_bool(unsafe { SCENERY_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const c_void) } as u32);
    if !run("defaults") {
        return scenery;
    }
    let game_manager = read_u32(rva(names::GAME_MANAGER_RVA));
    save_to_memory::<u32>(this + CAPACITY, 0x7fff_ffff);
    save_to_memory::<u32>(this + ALTERNATE_PANEL_TITLE, 0);
    save_to_memory::<u32>(this + TIME_INSIDE, 0);
    save_to_memory::<u32>(this + DEFAULT_COST, if game_manager == 0 { 0 } else { read_u32(game_manager + names::GAME_MANAGER_DEFAULT_COST) });
    for offset in [LOW_COST, MED_COST, HIGH_COST, PRICE_FACTOR] {
        save_to_memory::<f32>(this + offset, 1.0);
    }
    save_to_memory::<u32>(this + UPKEEP, 0);
    save_to_memory::<u32>(this + WORD_190, 1);
    for offset in [HIDE_COST_CHANGE, HIDE_COMMERCE_INFO, HIDE_REGULAR_INFO, HIDE_USER, DRAW_USER, HIDE_BUILDING, USER_TELEPORTS_INSIDE] {
        save_to_memory::<u8>(this + offset, 0);
    }
    save_to_memory::<u8>(this + SET_USER_FACING, 1);
    save_to_memory::<u8>(this + USER_STAYS_OUTSIDE, 1);
    zero_words(this + ADULT_CHANGE, 6);
    unsafe {
        clear_string(this + USER_LOAD_ANIM);
        clear_string(this + USE_SOUND);
    }
    save_to_memory::<u8>(this + USE_SOUND_LOOPS, 0);
    save_to_memory::<u32>(this + USE_SOUND_ATTENUATION, 0);
    unsafe { clear_string(this + AMBIENT_SOUND) };
    save_to_memory::<u32>(this + AMBIENT_SOUND_ATTENUATION, 0);
    save_to_memory::<u8>(this + IS_COLOR_REPLACED, 0);
    save_to_memory::<u8>(this + USER_IN_ANIM, 0);
    save_to_memory::<u8>(this + SHELTER, 0);
    save_to_memory::<u8>(this + RANDOM_USE, 0);
    save_to_memory::<u32>(this + MIN_USE_PERIOD, 0);
    save_to_memory::<u32>(this + MAX_USE_PERIOD, 0);
    save_to_memory::<u32>(this + USE_ANIM_COUNT, 1);
    save_to_memory::<u32>(this + STRICT_BUILDING_CAPACITY, 0);
    scenery
}

/// Empties the colour-rep vectors: the `0x218` elements are destroyed, and `0x224` and `0x230` end back at begin.
unsafe fn rebuild_color_vectors(this: u32) {
    let destroy: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { function_at(BYTE3_VECTOR_DESTROY_ADDRESS) };
    let (begin, end) = (read_u32(this + COLOR_UI_INFO), read_u32(this + COLOR_UI_INFO + 4));
    if begin != 0 && end > begin {
        for element in (begin..end).step_by(PALETTE_LIST_STRIDE as usize) {
            unsafe { destroy(element, 0) };
        }
    }
    save_to_memory::<u32>(this + COLOR_UI_INFO + 4, begin);
    save_to_memory::<u32>(this + COLOR_TITLES + 4, read_u32(this + COLOR_TITLES));
    save_to_memory::<u32>(this + COLOR_DEFAULT_PALETTE + 4, read_u32(this + COLOR_DEFAULT_PALETTE));
}

/// One slot's section: `name` is the config-owned section name, `slot` the `SlotType` in the type's vector.
unsafe fn load_slot(this: u32, config: u32, slot: u32, name: u32) {
    unsafe {
        if IS_USER_TYPE.hooked()(this as *const u32) {
            save_to_memory::<u32>(slot + SLOT_USER_TYPE_NAMES, string_list_ptr(config, name, rva(names::KEY_ID_RVA)));
        } else {
            let ids = int_list(config, name, rva(names::KEY_ID_RVA));
            assign_words(slot + SLOT_USER_TYPE_IDS, ids.begin(), ids.end());
        }

        let mut value = 0i32;
        config_int(config, name, rva(names::KEY_BIRTH_USER_RVA), address_of(&mut value));
        save_to_memory::<i32>(slot + SLOT_BIRTH_USER, value);
        for (key, offset, default) in [
            (names::KEY_IS_RETURN_SLOT_RVA, SLOT_IS_RETURN_SLOT, 0),
            (names::KEY_ENTRANCE_ON_WATER_RVA, SLOT_ENTRANCE_ON_WATER, 0),
            (names::KEY_ENTRANCE_ON_LAND_RVA, SLOT_ENTRANCE_ON_LAND, 1),
        ] {
            value = default;
            config_int(config, name, rva(key), address_of(&mut value));
            save_to_memory::<u8>(slot + offset, (value == 1) as u8);
        }
        for (key, offset, default) in [(names::KEY_EXIT_ON_WATER_RVA, SLOT_EXIT_ON_WATER, 0), (names::KEY_EXIT_ON_LAND_RVA, SLOT_EXIT_ON_LAND, 1)] {
            value = default;
            config_int(config, name, rva(key), address_of(&mut value));
            save_to_memory::<u8>(slot + offset, (value == 1) as u8);
        }
        config_string(config, name, rva(names::KEY_FILTER_RVA), slot + SLOT_FILTER);

        let position = int_list(config, name, rva(names::KEY_SLOT_POS_RVA));
        let mut position_z = 0i32;
        config_int(config, name, rva(names::KEY_SLOT_POS_Z_RVA), address_of(&mut position_z));
        save_to_memory::<i32>(slot + SLOT_POSITION, list_word(&position, 0));
        save_to_memory::<i32>(slot + SLOT_POSITION + 4, list_word(&position, 1));
        save_to_memory::<i32>(slot + SLOT_POSITION + 8, position_z);

        let entrances = int_list(config, name, rva(names::KEY_ENTRANCE_POS_RVA));
        let entrance_z = int_list(config, name, rva(names::KEY_ENTRANCE_POS_Z_RVA));
        let entrance_count = list_len(&entrances) >> 1;
        let resize_positions: unsafe extern "thiscall" fn(u32, u32, *const u32) = function_at(POSITION_VECTOR_RESIZE_ADDRESS);
        let fill = [0u32; 3];
        resize_positions(slot + SLOT_ENTRANCES, entrance_count, fill.as_ptr());
        for index in 0..entrance_count {
            let element = read_u32(slot + SLOT_ENTRANCES) + index * POSITION_SIZE;
            save_to_memory::<i32>(element, list_word(&entrances, index * 2));
            save_to_memory::<i32>(element + 4, list_word(&entrances, index * 2 + 1));
            save_to_memory::<i32>(element + 8, list_word(&entrance_z, index));
        }

        let exit = int_list(config, name, rva(names::KEY_EXIT_POS_RVA));
        let mut exit_z = 0i32;
        config_int(config, name, rva(names::KEY_EXIT_POS_Z_RVA), address_of(&mut exit_z));
        save_to_memory::<i32>(slot + SLOT_EXIT_POSITION, list_word(&exit, 0));
        save_to_memory::<i32>(slot + SLOT_EXIT_POSITION + 4, list_word(&exit, 1));
        save_to_memory::<i32>(slot + SLOT_EXIT_POSITION + 8, exit_z);

        config_int(config, name, rva(names::KEY_SLOT_CAPACITY_RVA), slot + SLOT_CAPACITY);
        config_int(config, name, rva(names::KEY_FACING_RVA), slot + SLOT_FACING);

        let mut draw_section = 0u32;
        let has_draw_slots = config_string(config, name, rva(names::KEY_HAS_DRAW_SLOTS_RVA), &mut draw_section as *mut u32 as u32);
        if has_draw_slots && draw_section != 0 && read_u8(draw_section) != 0 {
            load_draw_slots(config, slot, draw_section);
        }
    }
}

/// The draw positions (`p`, triples) and the draw-order vectors (`order`, each name's `o`) of a slot whose `cHasDrawSlots`
/// names `draw_section`.
unsafe fn load_draw_slots(config: u32, slot: u32, draw_section: u32) {
    unsafe {
        save_to_memory::<u8>(slot + SLOT_HAS_DRAW_SLOTS, 1);
        let positions = int_list(config, draw_section, rva(names::KEY_DRAW_POSITIONS_RVA));
        // Vanilla sizes the vector to half the int count (not a third), so the entries past the filled ones stay zero.
        let resize_positions: unsafe extern "thiscall" fn(u32, u32, *const u32) = function_at(POSITION_VECTOR_RESIZE_ADDRESS);
        let fill = [0u32; 3];
        resize_positions(slot + SLOT_DRAW_POSITIONS, list_len(&positions) >> 1, fill.as_ptr());
        for index in 0..list_len(&positions) / 3 {
            let element = read_u32(slot + SLOT_DRAW_POSITIONS) + index * POSITION_SIZE;
            for part in 0..3 {
                save_to_memory::<i32>(element + part * 4, list_word(&positions, index * 3 + part));
            }
        }

        let order_names = string_list_ptr(config, draw_section, rva(names::KEY_ORDER_RVA));
        if order_names == 0 {
            return;
        }
        let (names_begin, names_end) = (read_u32(order_names), read_u32(order_names + 4));
        if names_begin == 0 || names_end <= names_begin {
            return;
        }
        let insert_n: unsafe extern "thiscall" fn(u32, u32, u32, *const u32) = function_at(WORD_VECTOR_INSERT_N_ADDRESS);
        let erase: unsafe extern "thiscall" fn(u32, u32, u32) = function_at(WORD_VECTOR_ERASE_ADDRESS);
        for (order_index, name_slot) in (names_begin..names_end).step_by(4).enumerate().take(DRAW_ORDER_COUNT) {
            let order = int_list(config, read_u32(name_slot), rva(names::KEY_DRAW_ORDER_RVA));
            let vector = slot + SLOT_DRAW_ORDERS + order_index as u32 * POSITION_SIZE;
            let wanted = list_len(&order);
            let current = read_u32(vector + 4).wrapping_sub(read_u32(vector)) >> 2;
            if wanted < current {
                erase(vector, read_u32(vector) + wanted * 4, read_u32(vector + 4));
            } else {
                let zero = 0u32;
                insert_n(vector, read_u32(vector + 4), wanted - current, &zero);
            }
            for word in 0..wanted {
                save_to_memory::<i32>(read_u32(vector) + word * 4, list_word(&order, word));
            }
        }
    }
}

/// Resizes the slot vector to one `SlotType` per name in `slots/name`, then loads each slot.
unsafe fn load_slots(this: u32, config: u32) {
    unsafe {
        let slot_names = string_list(config, rva(names::SECTION_SLOTS_RVA), rva(names::KEY_NAME_RVA));
        let mut fill = [0u32; (SLOT_SIZE / 4) as usize];
        let fill_address = fill.as_mut_ptr() as u32;
        SLOT_TYPE_0.hooked()(fill_address as *const u32);
        SLOT_VECTOR_RESIZE.original()((this + SLOTS) as *const u32, list_len(&slot_names), fill_address as *const u32);
        SLOT_TYPE_1.hooked()(fill_address as *const u32);

        for index in 0..list_len(&slot_names) {
            let name = read_u32(slot_names.begin() + index * 4);
            let slot = read_u32(this + SLOTS) + index * SLOT_SIZE;
            load_slot(this, config, slot, name);
        }
    }
}

/// The ints with no slot or sound involvement, into locals or the type.
unsafe fn load_integers(this: u32, config: u32, locals: &mut Locals) {
    let section = rva(names::SECTION_INTEGERS_RVA);
    unsafe {
        let read = |key: u32, out: u32| {
            config_int(config, section, rva(key), out);
        };
        read(names::KEY_HIDE_COST_CHANGE_RVA, address_of(&mut locals.hide_cost_change));
        read(names::KEY_HIDE_COMMERCE_INFO_RVA, address_of(&mut locals.hide_commerce_info));
        read(names::KEY_HIDE_REGULAR_INFO_RVA, address_of(&mut locals.hide_regular_info));
        read(names::KEY_HIDE_USER_RVA, address_of(&mut locals.hide_user));
        read(names::KEY_SET_USER_FACING_RVA, address_of(&mut locals.set_user_facing));
        read(names::KEY_DRAW_USER_RVA, address_of(&mut locals.draw_user));
        read(names::KEY_HIDE_BUILDING_RVA, address_of(&mut locals.hide_building));
        read(names::KEY_USER_STAYS_OUTSIDE_RVA, address_of(&mut locals.user_stays_outside));
        read(names::KEY_USER_TELEPORTS_INSIDE_RVA, address_of(&mut locals.user_teleports_inside));
        read(names::KEY_USER_USES_EXIT_RVA, address_of(&mut locals.user_uses_exit));
        read(names::KEY_USER_USES_ENTRANCE_AS_EMERGENCY_EXIT_RVA, address_of(&mut locals.emergency_exit));
        read(names::KEY_USER_IN_ANIM_RVA, address_of(&mut locals.user_in_anim));
        read(names::KEY_HOLDS_ONTO_USER_RVA, address_of(&mut locals.holds_onto_user));
        read(names::KEY_DIRECT_ENTRANCE_RVA, address_of(&mut locals.direct_entrance));
        read(names::KEY_RETURN_BUILDING_RVA, address_of(&mut locals.return_building));
        read(names::KEY_USER_TRACKER_RVA, address_of(&mut locals.user_tracker));
        read(names::KEY_IDLER_RVA, address_of(&mut locals.idler));
        read(names::KEY_EXHIBIT_VIEWER_RVA, address_of(&mut locals.exhibit_viewer));
        read(names::KEY_ADULT_CHANGE_RVA, this + ADULT_CHANGE);
        read(names::KEY_CHILD_CHANGE_RVA, this + CHILD_CHANGE);
        read(names::KEY_HUNGER_CHANGE_RVA, this + HUNGER_CHANGE);
        read(names::KEY_THIRST_CHANGE_RVA, this + THIRST_CHANGE);
        read(names::KEY_BATHROOM_CHANGE_RVA, this + BATHROOM_CHANGE);
        read(names::KEY_ENERGY_CHANGE_RVA, this + ENERGY_CHANGE);
        read(names::KEY_ALTERNATE_PANEL_TITLE_RVA, this + ALTERNATE_PANEL_TITLE);
        read(names::KEY_TIME_INSIDE_RVA, this + TIME_INSIDE);
        read(names::KEY_COMMERCE_RVA, address_of(&mut locals.commerce));
    }
    for (offset, value) in [
        (COMMERCE, locals.commerce),
        (HIDE_COST_CHANGE, locals.hide_cost_change),
        (HIDE_REGULAR_INFO, locals.hide_regular_info),
        (HIDE_COMMERCE_INFO, locals.hide_commerce_info),
        (HIDE_USER, locals.hide_user),
        (SET_USER_FACING, locals.set_user_facing),
        (DRAW_USER, locals.draw_user),
        (HIDE_BUILDING, locals.hide_building),
        (USER_STAYS_OUTSIDE, locals.user_stays_outside),
        (USER_TELEPORTS_INSIDE, locals.user_teleports_inside),
        (USER_USES_EXIT, locals.user_uses_exit),
        (USER_USES_ENTRANCE_AS_EMERGENCY_EXIT, locals.emergency_exit),
        (USER_IN_ANIM, locals.user_in_anim),
        (HOLDS_ONTO_USER, locals.holds_onto_user),
        (DIRECT_ENTRANCE, locals.direct_entrance),
        (RETURN_BUILDING, locals.return_building),
        (USER_TRACKER, locals.user_tracker),
        (IDLER, locals.idler),
        (EXHIBIT_VIEWER, locals.exhibit_viewer),
    ] {
        save_to_memory::<u8>(this + offset, flag(value));
    }
}

unsafe fn load_floats(this: u32, config: u32, locals: &Locals) {
    let section = rva(names::SECTION_FLOATS_RVA);
    unsafe {
        if locals.commerce == 1 {
            config_float(config, section, rva(names::KEY_DEFAULT_COST_RVA), this + DEFAULT_COST);
            config_float(config, section, rva(names::KEY_LOW_COST_RVA), this + LOW_COST);
            config_float(config, section, rva(names::KEY_MED_COST_RVA), this + MED_COST);
            config_float(config, section, rva(names::KEY_HIGH_COST_RVA), this + HIGH_COST);
            config_float(config, section, rva(names::KEY_PRICE_FACTOR_RVA), this + PRICE_FACTOR);
        }
        config_float(config, section, rva(names::KEY_UPKEEP_RVA), this + UPKEEP);
    }
}

/// Reads a string key and, when found, copies it over the string object at `target`.
unsafe fn load_sound_name(config: u32, section: u32, key: u32, target: u32, ambient: bool) {
    let mut text = 0u32;
    if unsafe { config_string(config, section, key, &mut text as *mut u32 as u32) } && text != 0 {
        let length = c_string_bytes(text).len() as u32;
        unsafe { assign_string_inline(target, text, length, ambient) };
    }
}

unsafe fn load_sounds(this: u32, config: u32, locals: &mut Locals) {
    let use_sound = rva(names::SECTION_USE_SOUND_RVA);
    let ambient_sound = rva(names::SECTION_AMBIENT_SOUND_RVA);
    unsafe {
        load_sound_name(config, rva(names::SECTION_STRINGS_RVA), rva(names::KEY_USER_LOAD_ANIM_RVA), this + USER_LOAD_ANIM, false);
        load_sound_name(config, use_sound, rva(names::KEY_NAME_RVA), this + USE_SOUND, false);
        config_int(config, use_sound, rva(names::KEY_LOOPS_RVA), address_of(&mut locals.loops));
        config_int(config, use_sound, rva(names::KEY_ATTENUATION_RVA), this + USE_SOUND_ATTENUATION);
        load_sound_name(config, ambient_sound, rva(names::KEY_NAME_RVA), this + AMBIENT_SOUND, true);
        config_int(config, ambient_sound, rva(names::KEY_ATTENUATION_RVA), this + AMBIENT_SOUND_ATTENUATION);
    }
    save_to_memory::<u8>(this + USE_SOUND_LOOPS, flag(locals.loops));
}

/// `Sells` / `Removes`: the section's key pointers, assigned to the vector at `target`.
unsafe fn load_key_list(config: u32, section_rva: u32, target: u32) {
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *const u32, rva(section_rva) as *const u8) };
    assign_words(target, keys.begin(), keys.end());
}

/// `cIsColorReplaced`, then the colour-rep read from `<building class tag>.ai` when it is set. Returns whether the loader
/// is still succeeding.
unsafe fn load_color_rep(this: u32, config: u32, locals: &mut Locals, mut ok: bool) -> bool {
    let section = rva(names::SECTION_INTEGERS_RVA);
    unsafe {
        config_int(config, section, rva(names::KEY_IS_COLOR_REPLACED_RVA), address_of(&mut locals.is_color_replaced));
        save_to_memory::<u8>(this + IS_COLOR_REPLACED, flag(locals.is_color_replaced));
        if locals.is_color_replaced == 0 {
            return ok;
        }
        let path = global_file_path(&object_bytes(building_class_tag()));
        let scratch = ScratchConfig::new_empty();
        scratch.release();
        let attempted = scratch.attempt(&path);
        ok = ok && attempted;
        if ok {
            let color_rep: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = virtual_method(this, VTABLE_LOAD_COLOR_REP_INFO);
            ok = color_rep(this, rva(names::SECTION_COLOR_REP_RVA), scratch.address()) & 0xff != 0;
        }
        scratch.release();
        scratch.tear_down();
    }
    ok
}

unsafe fn load_random_use(this: u32, config: u32, locals: &mut Locals, mut ok: bool) -> bool {
    let section = rva(names::SECTION_INTEGERS_RVA);
    unsafe {
        config_int(config, section, rva(names::KEY_USE_RANDOM_SLOT_RVA), address_of(&mut locals.use_random_slot));
        let mut random_use = 0i32;
        config_int(config, section, rva(names::KEY_RANDOM_USE_RVA), address_of(&mut random_use));
        save_to_memory::<u8>(this + RANDOM_USE, (random_use == 1) as u8);
        if random_use == 1 {
            let minimum = config_int(config, section, rva(names::KEY_MIN_USE_PERIOD_RVA), this + MIN_USE_PERIOD);
            let maximum = config_int(config, section, rva(names::KEY_MAX_USE_PERIOD_RVA), this + MAX_USE_PERIOD);
            ok = ok && minimum && maximum;
        }
        config_int(config, section, rva(names::KEY_USE_ANIM_COUNT_RVA), this + USE_ANIM_COUNT);
        config_int(config, section, rva(names::KEY_STRICT_BUILDING_CAPACITY_RVA), this + STRICT_BUILDING_CAPACITY);
    }
    save_to_memory::<u8>(this + USE_RANDOM_SLOT, flag(locals.use_random_slot));
    ok
}

/// `ZTBuildingType::loadCharacteristics_noargs` (`0x4c042c`).
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    let mut ok = unsafe { write_defaults(this) };
    if run("rebuild") {
        unsafe { rebuild_color_vectors(this) };
    }
    let config = own_config(this);
    if config == 0 {
        return false;
    }

    let mut locals = Locals::new();
    let integers = rva(names::SECTION_INTEGERS_RVA);
    if run("capacity") {
        save_to_memory::<u32>(this + CAPACITY, 1);
        unsafe {
            config_int(config, integers, rva(names::KEY_CAPACITY_RVA), this + CAPACITY);
            if !config_int(config, integers, rva(names::KEY_TOY_SATISFACTION_RVA), this + TOY_SATISFACTION) {
                save_to_memory::<u32>(this + TOY_SATISFACTION, 0);
            }
            if !config_int(config, integers, rva(names::KEY_SHELTER_RVA), address_of(&mut locals.shelter)) {
                locals.shelter = 0;
            }
        }
        save_to_memory::<u8>(this + SHELTER, flag(locals.shelter));
    }
    if run("slots") {
        unsafe { load_slots(this, config) };
    }
    if run("integers") {
        unsafe { load_integers(this, config, &mut locals) };
    }
    if run("floats") {
        unsafe { load_floats(this, config, &locals) };
    }
    if run("sounds") {
        unsafe { load_sounds(this, config, &mut locals) };
    }
    if run("lists") {
        unsafe {
            load_key_list(config, names::KEY_SELLS_RVA, this + SELLS);
            load_key_list(config, names::KEY_REMOVES_RVA, this + REMOVES);
        }
    }
    if run("colorrep") {
        ok = unsafe { load_color_rep(this, config, &mut locals, ok) };
    }
    if run("random") {
        ok = unsafe { load_random_use(this, config, &mut locals, ok) };
    }
    ok
}

// ------------------------------------------------------------------------------------------------------------------
// loadColorRepInfo
// ------------------------------------------------------------------------------------------------------------------

/// Appends one RGB triple to the `vector<byte[3]>` at `vector`: stored in place when there is room, otherwise through
/// vanilla's grow-and-insert.
unsafe fn push_color(vector: u32, color: [u8; 3]) {
    let (end, capacity) = (read_u32(vector + 4), read_u32(vector + 8));
    if end == capacity {
        let insert: unsafe extern "thiscall" fn(u32, u32, *const u8, u32) = unsafe { function_at(BYTE3_VECTOR_INSERT_N_ADDRESS) };
        unsafe { insert(vector, end, color.as_ptr(), 1) };
    } else {
        for (index, byte) in color.into_iter().enumerate() {
            save_to_memory::<u8>(end + index as u32, byte);
        }
        save_to_memory::<u32>(vector + 4, end + 3);
    }
}

/// `ZTBuildingType::loadColorRepInfo` (`0x4c195d`): `config_param` supplies each entry's `ui_info` list and its colours.
pub(crate) unsafe fn load_color_rep_info(this: u32, config_param: u32) -> bool {
    let section = rva(names::SECTION_COLOR_REP_RVA);
    let base = unsafe { ENTITY_LOAD_COLOR_REP_INFO.hooked()(this as *const u32, section as *const i8, config_param as *const u32) };
    if base & 0xff == 0 {
        return false;
    }
    let own = own_config(this);
    let entry_config = if config_param != 0 { config_param } else { own };

    unsafe {
        let entries = string_list(own, section, rva(names::KEY_REPLACE_RVA));
        let resize_lists: unsafe extern "thiscall" fn(u32, u32, *const u32) = function_at(COLOR_LIST_RESIZE_ADDRESS);
        let fill = [0u32; 3];
        resize_lists(this + COLOR_UI_INFO, list_len(&entries), fill.as_ptr());
        for index in 0..list_len(&entries) {
            let ui_infos = string_list(entry_config, read_u32(entries.begin() + index * 4), rva(names::KEY_UI_INFO_RVA));
            for ui_index in 0..list_len(&ui_infos) {
                let colors = int_list(entry_config, read_u32(ui_infos.begin() + ui_index * 4), rva(names::KEY_FORE_COLOR_RVA));
                let color = [list_word(&colors, 0) as u8, list_word(&colors, 1) as u8, list_word(&colors, 2) as u8];
                push_color(read_u32(this + COLOR_UI_INFO) + index * PALETTE_LIST_STRIDE, color);
            }
        }

        let titles = int_list(own, section, rva(names::KEY_TITLE_RVA));
        for index in 0..list_len(&titles) {
            push_word(this + COLOR_TITLES, list_word(&titles, index) as u32, |begin, capacity_bytes| {
                if begin != 0 {
                    DEALLOCATE_N_4.original()(begin as *const u32, (capacity_bytes >> 2) as i32);
                }
            });
        }

        let palettes = this + REPLACE_COLOR_PALETTES;
        let palette_count = read_u32(palettes + 4).wrapping_sub(read_u32(palettes)) / PALETTE_LIST_STRIDE;
        let resize_bytes: unsafe extern "thiscall" fn(u32, u32, *const u8) = function_at(BYTE_VECTOR_RESIZE_ADDRESS);
        let zero = 0u8;
        resize_bytes(this + COLOR_DEFAULT_PALETTE, palette_count, &zero);
        for index in 0..palette_count {
            save_to_memory::<u8>(read_u32(this + COLOR_DEFAULT_PALETTE) + index, 0);
        }

        let graphics = read_u32(rva(names::GRAPHICS_MGR_RVA));
        let default_palettes = string_list(own, section, rva(names::KEY_DEFAULT_PAL_RVA));
        for index in 0..list_len(&default_palettes) {
            let id = LOAD_PALETTE_MAP.original()(graphics as *const c_void, read_u32(default_palettes.begin() + index * 4) as *const u8) as u32;
            if index >= palette_count {
                continue;
            }
            let list = read_u32(palettes) + index * PALETTE_LIST_STRIDE;
            let size = read_u32(list + 4).wrapping_sub(read_u32(list)) >> 2;
            for position in 0..size {
                if read_u32(read_u32(list) + position * 4) == id {
                    save_to_memory::<u8>(read_u32(this + COLOR_DEFAULT_PALETTE) + index, position as u8);
                    break;
                }
            }
        }
    }
    true
}

// ------------------------------------------------------------------------------------------------------------------
// Detours
// ------------------------------------------------------------------------------------------------------------------

#[detour_mod]
mod detours {
    use super::*;
    use openzt_detour::generated::ztbuildingtype::{LOAD_CHARACTERISTICS_NOARGS as BUILDING_LOAD_NOARGS, LOAD_COLOR_REP_INFO as BUILDING_LOAD_COLOR_REP_INFO};

    #[detour(BUILDING_LOAD_NOARGS)]
    unsafe extern "thiscall" fn load_noargs_detour(this: *const u32) -> bool {
        unsafe { load_characteristics_noargs(this as u32) }
    }

    #[detour(BUILDING_LOAD_COLOR_REP_INFO)]
    unsafe extern "thiscall" fn load_color_rep_info_detour(this: *const u32, _section: *const i8, config: *const u32) -> bool {
        unsafe { load_color_rep_info(this as u32, config as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { super::BUILDING_LOAD_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_color_rep_info(this: u32, section: u32, config: u32) -> bool {
            unsafe { super::BUILDING_LOAD_COLOR_REP_INFO_DETOUR.call(this as *const u32, section as *const i8, config as *const u32) }
        }
        /// Runs `body` with the `loadColorRepInfo` detour switched off, so vanilla's `loadCharacteristics_noargs` reaches
        /// vanilla's own `loadColorRepInfo` through the vtable.
        pub(crate) fn with_vanilla_load_color_rep_info<R>(body: impl FnOnce() -> R) -> R {
            let was_enabled = super::BUILDING_LOAD_COLOR_REP_INFO_DETOUR.is_enabled();
            if was_enabled {
                unsafe { super::BUILDING_LOAD_COLOR_REP_INFO_DETOUR.disable().ok() };
            }
            let result = body();
            if was_enabled {
                unsafe { super::BUILDING_LOAD_COLOR_REP_INFO_DETOUR.enable().ok() };
            }
            result
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztbuildingtype_config detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::atomic::Ordering;

    pub(crate) use super::detours::test_real as real;
    use super::INITIALISED;

    /// Whether [`super::init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    /// The loader name its sections are toggled under, and the sections in the order they run.
    pub(crate) const LOADER: &str = super::LOADER;
    pub(crate) const SECTIONS: [&str; 10] = ["defaults", "rebuild", "capacity", "slots", "integers", "floats", "sounds", "lists", "colorrep", "random"];
}
