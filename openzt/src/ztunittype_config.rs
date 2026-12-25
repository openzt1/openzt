//! `ZTUnitType`'s three config loaders, the base step of the animal, guest and staff types' own:
//! - `loadCharacteristics_noargs` (`0x4b5c71`): `BFUnitType`'s loader, the unit defaults, then, when the type's vtable
//!   `+0x30` answers a config, `loadCharacteristics` for `<default subtype>/` (the empty prefix without one). The result
//!   is the AND of both.
//! - `loadCharacteristics` (`0x4b5681`): the keys of `<prefix>Characteristics/Integers`, each stored only when present,
//!   and the two image names of `<prefix>Characteristics/Strings`. False without a config, else whether `cPurchaseCost`
//!   and `cNameID` were both read. A user type id in `cNameID` resolves through the global name map, keyed by the zt type.
//! - `loadGlobalCharacteristics` (`0x4bf2ba`): behind vanilla's once-only flag, `BFUnitType`'s loader, then
//!   `zt<class tag>.ai` into a scratch `BFConfigFile` for six global chase and path cost settings.
//!
//! The type stays vanilla memory; its strings stay vanilla-allocated.
//!
//! ## Differences from vanilla
//! - Returns are a clean `0`/`1`.
//! - A water anim speed whose value cannot be read as an int keeps the field (vanilla stores a stale stack word).
//! - A user type with a null zt type pointer resolves like an empty name (vanilla dereferences it).

use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::ztunittype::{LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS, LOAD_GLOBAL_CHARACTERISTICS};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{get_int, get_string, is_user_type_id, BFEntityType, BFUnitType, ZTUnitType};
use crate::bfunittype::ScratchConfig;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{self, c_string_bytes, object_bytes, VanillaString};
use crate::ztanimaltype_config::{concat_section, keys_non_empty, read_u8, rva};
use crate::ztscenerytype_config::{global_file_path, read_u32, resolve_user_type_id_by};

const VTABLE_GET_CONFIG: u32 = 0x30;

const DEFAULT_SUBTYPE: u32 = offset_of!(BFEntityType, default_subtype) as u32;
const ICON_ZOOM: u32 = offset_of!(BFEntityType, icon_zoom) as u32;
const WALKABLE: u32 = offset_of!(BFEntityType, walkable) as u32;
const WALKABLE_BY_TALL: u32 = offset_of!(BFEntityType, walkable_by_tall) as u32;
const IS_TALL: u32 = offset_of!(BFEntityType, is_tall) as u32;
const HEIGHT: u32 = offset_of!(BFEntityType, height) as u32;
const DEPTH: u32 = offset_of!(BFEntityType, depth) as u32;
const CONFIG_FILE: u32 = offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const ZT_TYPE: u32 = offset_of!(BFEntityType, zt_type) as u32;
const FOOTPRINT: u32 = offset_of!(BFEntityType, footprintx) as u32;
const PLACEMENT_FOOTPRINT: u32 = offset_of!(BFEntityType, placement_footprintx) as u32;

const PURCHASE_COST: u32 = offset_of!(BFUnitType, purchase_cost) as u32;
const NAME_ID: u32 = offset_of!(BFUnitType, name_id) as u32;
const HELP_ID: u32 = offset_of!(BFUnitType, help_id) as u32;

/// Six ints of unknown role: `loadCharacteristics_noargs` writes 5, 10, 15 to each triple.
const UNKNOWN_138: u32 = 0x138;
const UNKNOWN_144: u32 = 0x144;
const MAP_FOOTPRINT: u32 = offset_of!(ZTUnitType, map_footprint) as u32;
const WATER_ANIM_SPEEDS: u32 = 0x154;
const INFO_IMAGE_NAME: u32 = offset_of!(ZTUnitType, info_image_name) as u32;
const LIST_IMAGE_NAME: u32 = offset_of!(ZTUnitType, list_image_name) as u32;
const SWIMS: u32 = offset_of!(ZTUnitType, swims) as u32;
const SURFACE: u32 = SWIMS + 1;
const UNDERWATER: u32 = SWIMS + 2;
const ONLY_UNDERWATER: u32 = SWIMS + 3;
const SKIP_TRICK_HAPPINESS: u32 = offset_of!(ZTUnitType, skip_trick_happiness) as u32;
const SKIP_TRICK_CHANCE: u32 = offset_of!(ZTUnitType, skip_trick_chance) as u32;

const _: () = {
    assert!(ICON_ZOOM == 0x50 && WALKABLE == 0x56 && WALKABLE_BY_TALL == 0x57 && IS_TALL == 0x58 && HEIGHT == 0x64 && DEPTH == 0x68);
    assert!(CONFIG_LOADED == 0x84 && ZT_TYPE == 0x98 && FOOTPRINT == 0xb4 && PLACEMENT_FOOTPRINT == 0xc0);
    assert!(PURCHASE_COST == 0x12c && NAME_ID == 0x130 && HELP_ID == 0x134 && MAP_FOOTPRINT == 0x150);
    assert!(INFO_IMAGE_NAME == 0x15c && LIST_IMAGE_NAME == 0x168 && SWIMS == 0x17c && SKIP_TRICK_HAPPINESS == 0x180 && SKIP_TRICK_CHANCE == 0x184);
};

/// Data addresses as RVAs from the `zoo.exe` base.
mod data {
    pub(super) const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0023_f636;
    /// `"zt"`, which prefixes the class tag in the global file's name.
    pub(super) const GLOBAL_FILE_PREFIX_RVA: u32 = 0x0024_1804;
    /// `"/"`.
    pub(super) const SLASH_RVA: u32 = 0x0023_80a4;
}

/// Section and key names, from the executable's own string table.
mod names {
    pub(super) const SECTION_INTEGERS: u32 = 0x0023_f870;
    pub(super) const SECTION_STRINGS: u32 = 0x0023_f9e8;
    pub(super) const PURCHASE_COST: u32 = 0x0023_fa00;
    pub(super) const NAME_ID: u32 = 0x0023_f9e0;
    pub(super) const HELP_ID: u32 = 0x0023_f9d8;
    pub(super) const TALL: u32 = 0x0023_fb2c;
    pub(super) const ICON_ZOOM: u32 = 0x0023_f88c;
    pub(super) const FOOTPRINT: [u32; 3] = [0x0023_fa4c, 0x0023_fa40, 0x0023_fa34];
    pub(super) const MAP_FOOTPRINT: u32 = 0x0023_fb1c;
    pub(super) const WALKABLE: u32 = 0x0023_fa20;
    pub(super) const WALKABLE_BY_TALL: u32 = 0x0023_fa10;
    pub(super) const SWIMS: u32 = 0x0023_fa78;
    pub(super) const SURFACE: u32 = 0x0023_fa60;
    pub(super) const UNDERWATER: u32 = 0x0023_fa6c;
    pub(super) const ONLY_UNDERWATER: u32 = 0x0023_fb0c;
    pub(super) const SKIP_TRICK_HAPPINESS: u32 = 0x0023_faf8;
    pub(super) const SKIP_TRICK_CHANCE: u32 = 0x0023_fae4;
    pub(super) const DEPTH: u32 = 0x0023_fa58;
    pub(super) const HEIGHT: u32 = 0x0023_fa2c;
    /// Slow, medium and fast, in field order.
    pub(super) const WATER_ANIM_SPEEDS: [u32; 3] = [0x0023_fb60, 0x0023_fb48, 0x0023_fb34];
    pub(super) const INFO_IMAGE_NAME: u32 = 0x0023_fa80;
    pub(super) const LIST_IMAGE_NAME: u32 = 0x0023_fb74;
}

/// The globals `loadGlobalCharacteristics` fills: key name, global and the default written before the read.
const GLOBAL_SETTINGS: [(u32, u32, u32); 6] = [
    (0x0024_17f4, 0x0023_9524, 5), // cChaseTimeOut
    (0x0024_17e4, 0x0023_9528, 1), // cChaseLookAhead
    (0x0024_17d8, 0x0023_94f8, 5), // cPreyRadius
    (0x0024_17c8, 0x0023_94f4, 5), // cPredatorRadius
    (0x0024_17b8, 0x0023_93ec, 7), // cNonPathCost
    (0x0024_17a0, 0x0023_94b0, 1), // cNonPathCostEmergency
];

/// `BFEntityType::getInt` on the type's own config.
unsafe fn own_int(this: u32, section: &[u8], key: u32, out: u32) -> bool {
    unsafe { get_int(this, section.as_ptr() as u32, rva(key), out, 0, false) }
}

/// An int key stored as the flag byte "equals `1`", only when present.
unsafe fn load_flag(this: u32, section: &[u8], key: u32, field: u32) {
    let mut value = 0i32;
    if unsafe { own_int(this, section, key, &raw mut value as u32) } {
        save_to_memory::<u8>(this + field, (value == 1) as u8);
    }
}

/// An int key stored only when present.
unsafe fn load_word(this: u32, section: &[u8], key: u32, field: u32) {
    let mut value = 0i32;
    if unsafe { own_int(this, section, key, &raw mut value as u32) } {
        save_to_memory::<i32>(this + field, value);
    }
}

/// A string key assigned to the type's string at `field`, only when present.
unsafe fn load_image_name(this: u32, section: &[u8], key: u32, field: u32) {
    let mut text = 0u32;
    if unsafe { get_string(this, section.as_ptr() as u32, rva(key), &raw mut text as u32, 0, false) } {
        let length = c_string_bytes(text).len() as u32;
        vanilla_string::assign_range(this + field, text, text + length);
    }
}

/// `ZTUnitType::loadCharacteristics` (`0x4b5681`): `prefix` is a string object holding the section prefix.
pub(crate) unsafe fn load_characteristics(this: u32, prefix: u32) -> bool {
    if read_u32(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let config = this + CONFIG_FILE;
    let prefix = object_bytes(prefix);
    let section = concat_section(&prefix, names::SECTION_INTEGERS);

    let mut ok = crate::bfconfigfile::get_float(config, section.as_ptr() as u32, rva(names::PURCHASE_COST), this + PURCHASE_COST);
    unsafe {
        ok &= own_int(this, &section, names::NAME_ID, this + NAME_ID);
        own_int(this, &section, names::HELP_ID, this + HELP_ID);
        load_flag(this, &section, names::TALL, IS_TALL);
        own_int(this, &section, names::ICON_ZOOM, this + ICON_ZOOM);
    }
    if is_user_type_id(read_u32(this + NAME_ID) as i32) {
        resolve_user_type_id_by(this, ZT_TYPE, NAME_ID, HELP_ID);
    }

    let mut footprint: [i32; 3] = get_from_memory(this + FOOTPRINT);
    for (value, key) in footprint.iter_mut().zip(names::FOOTPRINT) {
        unsafe { own_int(this, &section, key, value as *mut i32 as u32) };
    }
    save_to_memory(this + FOOTPRINT, footprint);
    save_to_memory(this + PLACEMENT_FOOTPRINT, footprint);

    unsafe {
        own_int(this, &section, names::MAP_FOOTPRINT, this + MAP_FOOTPRINT);
        load_flag(this, &section, names::WALKABLE, WALKABLE);
        load_flag(this, &section, names::WALKABLE_BY_TALL, WALKABLE_BY_TALL);
        load_flag(this, &section, names::SWIMS, SWIMS);
        load_flag(this, &section, names::SURFACE, SURFACE);
        load_flag(this, &section, names::UNDERWATER, UNDERWATER);
        load_flag(this, &section, names::ONLY_UNDERWATER, ONLY_UNDERWATER);
        load_word(this, &section, names::SKIP_TRICK_HAPPINESS, SKIP_TRICK_HAPPINESS);
        load_word(this, &section, names::SKIP_TRICK_CHANCE, SKIP_TRICK_CHANCE);
        load_word(this, &section, names::DEPTH, DEPTH);
        load_word(this, &section, names::HEIGHT, HEIGHT);
        for (index, key) in names::WATER_ANIM_SPEEDS.into_iter().enumerate() {
            let field = this + WATER_ANIM_SPEEDS + index as u32 * 2;
            let mut value = get_from_memory::<u16>(field) as i32;
            if own_int(this, &section, key, &raw mut value as u32) {
                save_to_memory::<u16>(field, value as u16);
            }
        }
    }

    let strings = concat_section(&prefix, names::SECTION_STRINGS);
    if unsafe { keys_non_empty(config, &strings) } {
        unsafe {
            load_image_name(this, &strings, names::INFO_IMAGE_NAME, INFO_IMAGE_NAME);
            load_image_name(this, &strings, names::LIST_IMAGE_NAME, LIST_IMAGE_NAME);
        }
    }
    ok
}

/// `ZTUnitType::loadCharacteristics_noargs` (`0x4b5c71`).
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    let ok = unsafe { crate::bfunittype::load_characteristics_noargs(this) };

    for triple in [UNKNOWN_138, UNKNOWN_144] {
        save_to_memory::<[u32; 3]>(this + triple, [5, 10, 15]);
    }
    save_to_memory::<[u16; 3]>(this + WATER_ANIM_SPEEDS, [100; 3]);
    save_to_memory::<f32>(this + PURCHASE_COST, 0.0);
    save_to_memory::<u32>(this + NAME_ID, 0);
    save_to_memory::<u32>(this + HELP_ID, 0);
    save_to_memory::<u32>(this + MAP_FOOTPRINT, 2);
    save_to_memory::<[u8; 4]>(this + SWIMS, [0; 4]);
    save_to_memory::<i32>(this + SKIP_TRICK_HAPPINESS, -100);
    save_to_memory::<u32>(this + SKIP_TRICK_CHANCE, 0);
    save_to_memory::<u32>(this + HEIGHT, 0);
    save_to_memory::<u32>(this + DEPTH, 0);

    let get_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CONFIG) };
    if unsafe { get_config(this) } == 0 {
        return ok;
    }
    let mut prefix = object_bytes(this + DEFAULT_SUBTYPE);
    if !prefix.is_empty() {
        prefix.extend(c_string_bytes(rva(data::SLASH_RVA)));
    }
    let prefix = VanillaString::from_bytes(&prefix);
    let loaded = unsafe { load_characteristics(this, prefix.as_ptr() as u32) };
    ok & loaded
}

/// `ZTUnitType::loadGlobalCharacteristics` (`0x4bf2ba`): true on later calls, otherwise whether every load succeeded.
pub(crate) unsafe fn load_global_characteristics(this: u32) -> bool {
    let flag = rva(data::GLOBAL_LOADED_FLAG_RVA);
    if read_u8(flag) != 0 {
        return true;
    }
    let base = unsafe { crate::bfunittype::load_global_characteristics(this) };

    let mut name = c_string_bytes(rva(data::GLOBAL_FILE_PREFIX_RVA));
    name.extend(object_bytes(rva(crate::bfunittype::CLASS_TAG_RVA)));
    let path = global_file_path(&name);

    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    let mut ok = base & attempted;
    if ok && config.entries() != 0 {
        for (_, global, default) in GLOBAL_SETTINGS {
            save_to_memory::<u32>(rva(global), default);
        }
        let section = rva(names::SECTION_INTEGERS);
        for (key, global, _) in GLOBAL_SETTINGS {
            ok &= unsafe { get_int(this, section, rva(key), rva(global), config.address(), false) };
        }
    }
    unsafe { config.release() };
    save_to_memory::<u8>(flag, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    ok
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, prefix: *const i32, _log_error: u32) -> bool {
        unsafe { load_characteristics(this as u32, prefix as u32) }
    }

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_characteristics_noargs_detour(this: *const u32) -> bool {
        unsafe { load_characteristics_noargs(this as u32) }
    }

    #[detour(LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_characteristics_detour(this: *const u32) -> bool {
        unsafe { load_global_characteristics(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn load_characteristics(this: u32, prefix: u32) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, prefix as *const i32, 0) }
        }
        pub(crate) fn load_noargs(this: u32) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_global(this: u32) -> bool {
            unsafe { super::LOAD_GLOBAL_CHARACTERISTICS_DETOUR.call(this as *const u32) }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztunittype_config detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) use super::detours::test_real as real;

    /// The ports a vanilla pole of these loaders would otherwise reach by address.
    const PORTS_REACHED: [&str; 3] = ["ztunittype_config", "bfunittype", "bfentitytype"];

    pub(crate) fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
        crate::detour_toggles::with_disabled(|path, _| PORTS_REACHED.iter().any(|module| path.contains(module)), body)
    }

    /// Whether [`init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    pub(crate) fn global_loaded_flag() -> u32 {
        rva(data::GLOBAL_LOADED_FLAG_RVA)
    }

    /// The six globals `loadGlobalCharacteristics` writes.
    pub(crate) fn global_addresses() -> Vec<u32> {
        GLOBAL_SETTINGS.iter().map(|&(_, global, _)| rva(global)).collect()
    }
}
