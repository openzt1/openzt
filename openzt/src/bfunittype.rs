//! `BFUnitType`: the type/factory class for `BFUnit`, between `BFEntityType` and `ZTUnitType`
//! (vtable `0x0062e4d8`, `0x144` bytes).
//!
//! Vanilla-layout-compatible (style 1): `ZTUnitType`, `ZTAnimalType`, `ZTGuestType` and the `bfentitytype` console
//! printers read these objects by raw offset, so the type objects stay vanilla memory. [`BFUnitTypeHandle`] is a
//! handle on one, [`crate::bfentitytype::BFUnitType`] the field mirror and [`bfunittype_offsets`] the offsets of the
//! fields this class owns. Nothing here owns an allocation.
//!
//! Detoured so far: the class tag (`getClass`, `isClass`, `isCastClass`), the two small bodies `validateAIFile` and
//! `setIdleAnimation`, the four forwards to `BFEntityType` (`getSoundRoot`, `loadBSFunctions`, `loadData`,
//! `loadAnimations`), the lifecycle (the constructor, both destructor forms and `createEntity`), and the four config loaders
//! (`loadCharacteristics`, `loadCharacteristics_noargs`, `loadIcons_noargs`, `loadGlobalCharacteristics`), and the four
//! anim symbol getters (idle, slow, medium, fast). Every other slot still runs vanilla.
//!
//! ## Config loaders
//! Every read goes through `BFEntityType::getInt` (the port, via `.hooked()`) on the config vanilla's `setType` already
//! loaded; the config engine is not reimplemented. `loadCharacteristics` reads `<prefix>Characteristics/Integers`:
//! the three rates (config passed explicitly, `log_error` forwarded), `cMinHeight`/`cMaxHeight` (zeroed first), and the
//! three `u16` animation speeds (stored only when the key is present). `loadCharacteristics_noargs` writes the defaults,
//! runs `BFEntityType`'s no-argument loader, then loads with `<default subtype>/` (falling back to an empty prefix when
//! that fails or there is no default subtype) and finally with `<zt sub type>/` when that differs from the default
//! subtype. `loadIcons_noargs` runs `BFEntityType::loadIcons` with `<default subtype>/` or an empty prefix.
//! `loadGlobalCharacteristics` is gated by vanilla's own flag byte (`DAT_00641568`, which stays vanilla-owned and is set
//! after the first attempt whether or not it succeeded), runs `BFEntityType`'s global loader, and loads
//! `<class tag>.ai` into a scratch `BFConfigFile` that is built and torn down through vanilla's own helpers.
//!
//! The constructor runs `BFEntityType`'s (the port, through `.hooked()`) and then installs `BFUnitType`'s vtable.
//! `createEntity` allocates the unit through vanilla's `operator_new` and builds it with `BFUnit`'s constructor (the
//! port, through `.hooked()`); the entity belongs to vanilla's allocator and is freed by vanilla's deleting
//! destructor. The type's destructor (`0x500bda`) is [`destroy`] and its scalar deleting form (`0x5ffd1f`) is
//! `delete_type` over it.
//!
//! The forwards call the base address through `.hooked()`, so they reach `BFEntityType`'s port. `loadData` and
//! `loadAnimations` are 5-byte `jmp` thunks in vanilla. `loadAIPrefs` (`+0x74`) is the shared 3-byte `vf_returnTrue`
//! at `0x404a7e`, too short for a detour and not a `bfunittype` entry, so it stays vanilla.
//!
//! The virtual calls vanilla makes through the type's own vtable (`getClass` at `+0x14`, `getIdleAnimSymbol` at `+0xa4`)
//! stay virtual here, so a subclass override is honoured exactly as it is in vanilla.
//!
//! ## Differences from vanilla
//! - `isClass`: a null class object from the type's own `getClass` never matches (vanilla dereferences it).
//! - `setIdleAnimation`: a null idle-animation symbol, or one with a null begin pointer, is a failed lookup (vanilla
//!   dereferences it). The return is a clean `0`/`1`; vanilla leaves the upper three bytes of `EAX` undefined and every
//!   caller tests `AL` only.
//! - `validateAIFile`: the return is a clean `0`/`1` for the same reason.
//! - `createEntity`: none; a failed allocation still returns null.
//! - `loadCharacteristics`: the section name is a plain byte buffer rather than a copy into a 512-byte stack buffer, so an
//!   over-long prefix no longer overruns it. Returns are clean `0`/`1` (vanilla sets only `AL`; callers test `AL`).
//! - `loadIcons_noargs`: the prefix handed to `BFEntityType::loadIcons` is a `VanillaString` built here rather than a
//!   stack `basic_string`; the callee only reads it.

use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfentitytype::{
        CONSTRUCTOR as ENTITY_CONSTRUCTOR, FIND_ANIM, GET_INT as ENTITY_GET_INT, GET_SOUND_ROOT as ENTITY_GET_SOUND_ROOT, LOAD_ANIMATIONS as ENTITY_LOAD_ANIMATIONS,
        LOAD_BSFUNCTIONS as ENTITY_LOAD_BSFUNCTIONS, LOAD_CHARACTERISTICS_NOARGS as ENTITY_LOAD_CHARACTERISTICS_NOARGS, LOAD_DATA as ENTITY_LOAD_DATA,
        LOAD_ICONS as ENTITY_LOAD_ICONS,
    },
    bfunit::CONSTRUCTOR as BFUNIT_CONSTRUCTOR,
    bfunittype::{
        CONSTRUCTOR, CREATE_ENTITY, GET_CLASS, GET_SOUND_ROOT, IS_CAST_CLASS, IS_CLASS, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_CHARACTERISTICS, LOAD_CHARACTERISTICS_NOARGS,
        GET_FAST_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL, GET_MEDIUM_ANIM_SYMBOL, GET_SLOW_ANIM_SYMBOL, LOAD_DATA, LOAD_GLOBAL_CHARACTERISTICS, LOAD_ICONS_NOARGS, SET_IDLE_ANIMATION,
        VALIDATE_AIFILE, DESTRUCTOR_0, DESTRUCTOR_1,
    },
    standalone::OPERATOR_NEW,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{BFEntityType, BFUnitType};
use crate::bfunit::BF_UNIT_SIZE;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, objects_equal, VanillaString};
use crate::ztscenerytype::delete_type;
use crate::zthelicopter::{lazy_symbol, LazySymbol};

/// A unit type in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BFUnitTypeHandle(pub u32);

impl BFUnitTypeHandle {
    pub(crate) fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    pub(crate) fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }
}

/// Offsets of the [`BFUnitType`] fields from the start of the type.
pub mod bfunittype_offsets {
    use super::*;

    pub const SLOW_RATE: u32 = offset_of!(BFUnitType, slow_rate) as u32;
    pub const MEDIUM_RATE: u32 = offset_of!(BFUnitType, medium_rate) as u32;
    pub const FAST_RATE: u32 = offset_of!(BFUnitType, fast_rate) as u32;
    pub const SLOW_ANIM_SPEED: u32 = offset_of!(BFUnitType, slow_anim_speed) as u32;
    pub const MEDIUM_ANIM_SPEED: u32 = offset_of!(BFUnitType, medium_anim_speed) as u32;
    pub const FAST_ANIM_SPEED: u32 = offset_of!(BFUnitType, fast_anim_speed) as u32;
    pub const MIN_HEIGHT: u32 = offset_of!(BFUnitType, min_height) as u32;
    pub const MAX_HEIGHT: u32 = offset_of!(BFUnitType, max_height) as u32;
    pub const UNKNOWN_11C: u32 = offset_of!(BFUnitType, unknown_11c) as u32;
    pub const UNKNOWN_120: u32 = offset_of!(BFUnitType, unknown_120) as u32;
    pub const UNKNOWN_124: u32 = offset_of!(BFUnitType, unknown_124) as u32;
    pub const PURCHASE_COST: u32 = offset_of!(BFUnitType, purchase_cost) as u32;
    pub const NAME_ID: u32 = offset_of!(BFUnitType, name_id) as u32;
    pub const HELP_ID: u32 = offset_of!(BFUnitType, help_id) as u32;
}

/// The addresses vanilla reads and writes, as the decompiles show them: a change to [`BFUnitType`] that moves a field
/// fails the build here.
const _: () = {
    use bfunittype_offsets::*;
    assert!(SLOW_RATE == 0x100 && MEDIUM_RATE == 0x104 && FAST_RATE == 0x108);
    assert!(SLOW_ANIM_SPEED == 0x10c && MEDIUM_ANIM_SPEED == 0x10e && FAST_ANIM_SPEED == 0x110);
    assert!(MIN_HEIGHT == 0x114 && MAX_HEIGHT == 0x118);
    assert!(UNKNOWN_11C == 0x11c && UNKNOWN_120 == 0x120 && UNKNOWN_124 == 0x124);
    assert!(PURCHASE_COST == 0x12c && NAME_ID == 0x130 && HELP_ID == 0x134);
    assert!(CONFIG_FILE == 0x80 && CONFIG_LOADED == 0x84 && IDLE_ANIM == 0xb0);
};

/// The embedded `BFConfigFile` of the `BFEntityType` base, and its section map's size.
const CONFIG_FILE: u32 = offset_of!(BFEntityType, type_config_file) as u32;
const CONFIG_LOADED: u32 = CONFIG_FILE + 4;
const IDLE_ANIM: u32 = offset_of!(BFEntityType, idle_anim) as u32;
const DEFAULT_SUBTYPE: u32 = offset_of!(BFEntityType, default_subtype) as u32;
const ZT_SUB_TYPE: u32 = offset_of!(BFEntityType, zt_sub_type) as u32;

/// `BFUnitType`'s vtable (`0x62e4d8`).
const VTABLE_BFUNITTYPE_RVA: u32 = 0x0022_e4d8;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_IDLE_ANIM_SYMBOL: u32 = 0xa4;

/// `DAT_006386b0`: the class-tag string object `getClass` returns (a vanilla `{begin, end, cap}` string built at startup).
pub(crate) const CLASS_TAG_RVA: u32 = 0x0023_86b0;
/// `PTR_s_Animations_0063fa90`: a pointer to the string `Animations`, the section `validateAIFile` lists the keys of.
const ANIMATIONS_SECTION_RVA: u32 = 0x0023_fa90;

/// `"Characteristics/Integers"`, the section `loadCharacteristics` reads after the caller's prefix.
const SECTION_INTEGERS_RVA: u32 = 0x0023_f870;
/// `"/"`, appended to a subtype to make a section prefix.
const SLASH_RVA: u32 = 0x0023_80a4;
/// `".ai"`, appended to the class tag to name the global characteristics file.
const AI_SUFFIX_RVA: u32 = 0x0023_f550;
/// `DAT_00641568`: set once `loadGlobalCharacteristics` has made its attempt, whether or not it succeeded.
const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0024_1568;

/// The key names `loadCharacteristics` reads, from the executable's own string table.
mod keys {
    pub(super) const SLOW_RATE_RVA: u32 = 0x0023_fbe8;
    pub(super) const MEDIUM_RATE_RVA: u32 = 0x0023_fbdc;
    pub(super) const FAST_RATE_RVA: u32 = 0x0023_fbd0;
    pub(super) const MIN_HEIGHT_RVA: u32 = 0x0023_fbc4;
    pub(super) const MAX_HEIGHT_RVA: u32 = 0x0023_fbb8;
    pub(super) const SLOW_ANIM_SPEED_RVA: u32 = 0x0023_fba8;
    pub(super) const MEDIUM_ANIM_SPEED_RVA: u32 = 0x0023_fb94;
    pub(super) const FAST_ANIM_SPEED_RVA: u32 = 0x0023_fb84;
}

/// The lazily built strings of the four anim symbol getters: `"idle"`, `"walk"` (slow and medium each own a copy) and
/// `"run"`.
pub(crate) const IDLE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_86dc, string_rva: 0x0023_86d0, text_rva: 0x0023_87d4, destructor: 0x0057_e91d };
pub(crate) const SLOW_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_93a0, string_rva: 0x0023_9390, text_rva: 0x0023_b110, destructor: 0x0057_e950 };
pub(crate) const MEDIUM_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0025_44c4, string_rva: 0x0025_44b8, text_rva: 0x0023_b110, destructor: 0x005f_fdfd };
pub(crate) const FAST_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_b10c, string_rva: 0x0023_b100, text_rva: 0x0023_b118, destructor: 0x0050_711d };

/// The defaults `loadCharacteristics_noargs` writes before it looks at the config.
const DEFAULT_SLOW_RATE: u32 = 0x12;
const DEFAULT_MEDIUM_RATE: u32 = 0x1b;
const DEFAULT_FAST_RATE: u32 = 0x24;
const DEFAULT_ANIM_SPEED: u16 = 100;
const DEFAULT_UNKNOWN_11C: u32 = 0x3dcc_cccd;
const DEFAULT_UNKNOWN_120: u32 = 0x3f00_0000;
const DEFAULT_UNKNOWN_124: u32 = 0x3f66_6666;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `BFUnitType::getClass` (`0x5ffd3d`): the address of the class-tag string object.
pub(crate) fn get_class() -> u32 {
    module_address(CLASS_TAG_RVA)
}

/// The string object the type's own `getClass` (vtable `+0x14`) returns, which a subclass overrides.
unsafe fn class_object(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `BFUnitType::getIdleAnimSymbol` (`0x405bf9`): the address of the symbol's string.
pub(crate) fn get_idle_anim_symbol() -> u32 {
    lazy_symbol(IDLE_SYMBOL)
}

/// `BFUnitType::getSlowAnimSymbol` (`0x413792`): the address of the symbol's string.
pub(crate) fn get_slow_anim_symbol() -> u32 {
    lazy_symbol(SLOW_SYMBOL)
}

/// `BFUnitType::getMediumAnimSymbol` (`0x5ffd43`): the address of the symbol's string.
pub(crate) fn get_medium_anim_symbol() -> u32 {
    lazy_symbol(MEDIUM_SYMBOL)
}

/// `BFUnitType::getFastAnimSymbol` (`0x4a5294`): the address of the symbol's string.
pub(crate) fn get_fast_anim_symbol() -> u32 {
    lazy_symbol(FAST_SYMBOL)
}

/// `BFUnitType::isClass` (`0x4022e2`): whether the string object `name` equals the class tag, or else the type's own
/// class (virtual `getClass`).
pub(crate) unsafe fn is_class(this: u32, name: u32) -> bool {
    if objects_equal(name, get_class()) {
        return true;
    }
    let class = unsafe { class_object(this) };
    class != 0 && objects_equal(class, name)
}

/// `BFUnitType::isCastClass` (`0x40fbd6`): whether `class` is the class-tag object itself, or else the very object the
/// type's own `getClass` returns (identity, not content).
pub(crate) unsafe fn is_cast_class(this: u32, class: u32) -> bool {
    class == get_class() || unsafe { class_object(this) } == class
}

/// `BFUnitType::validateAIFile` (`0x5fff9c`): whether the type's own config has a non-empty `Animations` section. The
/// key vector is vanilla-allocated and handed back to vanilla's pool.
pub(crate) unsafe fn validate_ai_file(this: u32) -> bool {
    if get_from_memory::<u32>(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let section = get_from_memory::<u32>(module_address(ANIMATIONS_SECTION_RVA));
    let mut keys = PoolVec::sized(4);
    crate::bfconfigfile::get_keys(this + CONFIG_FILE, keys.out_pointer() as u32, section);
    !keys.is_empty()
}

/// `BFUnitType::setIdleAnimation` (`0x4b551d`): stores the animation named by the type's own idle-animation symbol
/// (virtual `getIdleAnimSymbol`, `+0xa4`) as the idle animation. A failed lookup leaves the stored animation alone and
/// calls the type's `getClass`, as vanilla does.
pub(crate) unsafe fn set_idle_animation(this: u32) -> bool {
    let idle_symbol: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_IDLE_ANIM_SYMBOL) };
    let symbol = unsafe { idle_symbol(this) };
    let name = if symbol == 0 { 0 } else { get_from_memory::<u32>(symbol) };
    let anim = if name == 0 { 0 } else { unsafe { FIND_ANIM.hooked()(this as *const u32, name as *const i8) as u32 } };
    if anim == 0 {
        unsafe { class_object(this) };
        return false;
    }
    save_to_memory::<u32>(this + IDLE_ANIM, anim);
    true
}

/// `BFUnitType::getSoundRoot` (`0x4309f7`): `BFEntityType`'s sound root written to `out`; returns `out`.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    unsafe { ENTITY_GET_SOUND_ROOT.hooked()(this as *const u32, out as *const c_void) };
    out
}

/// `BFUnitType::loadBSFunctions` (`0x5fff8a`): `BFEntityType`'s, unchanged.
pub(crate) unsafe fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
    unsafe { ENTITY_LOAD_BSFUNCTIONS.hooked()(this as *const u32, out as *const u32, name as *const u32) }
}

/// `BFUnitType::loadData` (`0x5ffd1a`, a `jmp` thunk): `BFEntityType`'s, unchanged. Returns its result untouched.
pub(crate) unsafe fn load_data(this: u32) -> u32 {
    unsafe { ENTITY_LOAD_DATA.hooked()(this as *const u32) }
}

/// `BFUnitType::loadAnimations` (`0x5fff85`, a `jmp` thunk): `BFEntityType`'s, unchanged.
pub(crate) unsafe fn load_animations(this: u32) -> bool {
    unsafe { ENTITY_LOAD_ANIMATIONS.hooked()(this as *const u32) }
}

/// `prefix` followed by `Characteristics/Integers`, NUL-terminated.
fn integers_section(prefix: &[u8]) -> Vec<u8> {
    let mut section = prefix.to_vec();
    section.extend(c_string_bytes(module_address(SECTION_INTEGERS_RVA)));
    section.push(0);
    section
}

/// `text` followed by `/`.
fn with_slash(text: &[u8]) -> Vec<u8> {
    let mut prefixed = text.to_vec();
    prefixed.extend(c_string_bytes(module_address(SLASH_RVA)));
    prefixed
}

/// `BFEntityType::getInt` (the port, `.hooked()`) on the type's own config unless `config` is given.
unsafe fn get_int(this: u32, section: &[u8], key_rva: u32, out: u32, config: u32, log_error: bool) -> bool {
    unsafe {
        ENTITY_GET_INT.hooked()(this as *const u32, section.as_ptr() as *const i8, module_address(key_rva) as *const i8, out as *const i32, config as *const u32, log_error)
    }
}

/// A `u16` animation speed: `getInt` into a scratch int, stored only when the key is present.
unsafe fn read_anim_speed(this: u32, section: &[u8], key_rva: u32, field: u32) {
    let mut value = 0i32;
    if unsafe { get_int(this, section, key_rva, &mut value as *mut i32 as u32, 0, false) } {
        save_to_memory::<u16>(this + field, value as u16);
    }
}

/// `BFUnitType::loadCharacteristics` (`0x4b5faf`) for the section prefix `prefix`: reads the rates, heights and animation
/// speeds from `<prefix>Characteristics/Integers`. Fails without a loaded config (nothing written) and otherwise returns
/// whether all three rates were found; the heights are zeroed first, and each animation speed is stored only if present.
pub(crate) unsafe fn load_characteristics_section(this: u32, prefix: &[u8], log_error: bool) -> bool {
    use bfunittype_offsets::*;
    if get_from_memory::<u32>(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let section = integers_section(prefix);
    let config = this + CONFIG_FILE;

    let slow = unsafe { get_int(this, &section, keys::SLOW_RATE_RVA, this + SLOW_RATE, config, log_error) };
    let medium = unsafe { get_int(this, &section, keys::MEDIUM_RATE_RVA, this + MEDIUM_RATE, config, log_error) };
    let fast = unsafe { get_int(this, &section, keys::FAST_RATE_RVA, this + FAST_RATE, config, log_error) };

    save_to_memory::<u32>(this + MIN_HEIGHT, 0);
    unsafe { get_int(this, &section, keys::MIN_HEIGHT_RVA, this + MIN_HEIGHT, 0, false) };
    save_to_memory::<u32>(this + MAX_HEIGHT, 0);
    unsafe { get_int(this, &section, keys::MAX_HEIGHT_RVA, this + MAX_HEIGHT, 0, false) };

    unsafe {
        read_anim_speed(this, &section, keys::SLOW_ANIM_SPEED_RVA, SLOW_ANIM_SPEED);
        read_anim_speed(this, &section, keys::MEDIUM_ANIM_SPEED_RVA, MEDIUM_ANIM_SPEED);
        read_anim_speed(this, &section, keys::FAST_ANIM_SPEED_RVA, FAST_ANIM_SPEED);
    }
    slow & medium & fast
}

/// `BFUnitType::loadCharacteristics` (`0x4b5faf`): `name` is a string object holding the section prefix.
pub(crate) unsafe fn load_characteristics(this: u32, name: u32, log_error: bool) -> bool {
    unsafe { load_characteristics_section(this, &object_bytes(name), log_error) }
}

/// `BFUnitType::loadCharacteristics_noargs` (`0x4b5de3`): the defaults, `BFEntityType`'s no-argument loader, then the
/// characteristics under `<default subtype>/` (an empty prefix when that is empty or fails), then under `<zt sub type>/`
/// when that differs from the default subtype. The result is the AND of the base loader and the first two loads; the last
/// load's result is ignored. Without a loaded config only the defaults are written and the result is false.
pub(crate) unsafe fn load_characteristics_noargs(this: u32) -> bool {
    use bfunittype_offsets::*;
    save_to_memory::<u32>(this + SLOW_RATE, DEFAULT_SLOW_RATE);
    save_to_memory::<u32>(this + MEDIUM_RATE, DEFAULT_MEDIUM_RATE);
    save_to_memory::<u32>(this + FAST_RATE, DEFAULT_FAST_RATE);
    save_to_memory::<u16>(this + SLOW_ANIM_SPEED, DEFAULT_ANIM_SPEED);
    save_to_memory::<u16>(this + MEDIUM_ANIM_SPEED, DEFAULT_ANIM_SPEED);
    save_to_memory::<u16>(this + FAST_ANIM_SPEED, DEFAULT_ANIM_SPEED);
    save_to_memory::<u32>(this + UNKNOWN_11C, DEFAULT_UNKNOWN_11C);
    save_to_memory::<u32>(this + UNKNOWN_120, DEFAULT_UNKNOWN_120);
    save_to_memory::<u32>(this + UNKNOWN_124, DEFAULT_UNKNOWN_124);
    if get_from_memory::<u32>(this + CONFIG_LOADED) == 0 {
        return false;
    }

    let mut ok = low_byte_bool(unsafe { ENTITY_LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32) });
    let subtype = object_bytes(this + DEFAULT_SUBTYPE);
    let mut loaded_with_subtype = false;
    if !subtype.is_empty() {
        loaded_with_subtype = unsafe { load_characteristics_section(this, &with_slash(&subtype), true) };
        ok &= loaded_with_subtype;
    }
    if !loaded_with_subtype {
        ok &= unsafe { load_characteristics_section(this, b"", false) };
    }

    let zt_sub_type = object_bytes(this + ZT_SUB_TYPE);
    if zt_sub_type != object_bytes(this + DEFAULT_SUBTYPE) {
        unsafe { load_characteristics_section(this, &with_slash(&zt_sub_type), false) };
    }
    ok
}

/// `BFUnitType::loadIcons_noargs` (`0x5ffe58`): `BFEntityType::loadIcons` with `<default subtype>/`, or with an empty
/// prefix (result ignored, always true) when there is no default subtype. False without a loaded config.
pub(crate) unsafe fn load_icons_noargs(this: u32) -> bool {
    if get_from_memory::<u32>(this + CONFIG_LOADED) == 0 {
        return false;
    }
    let subtype = object_bytes(this + DEFAULT_SUBTYPE);
    if subtype.is_empty() {
        let prefix = VanillaString::new("");
        unsafe { ENTITY_LOAD_ICONS.hooked()(this as *const u32, prefix.as_ptr()) };
        return true;
    }
    let prefix = VanillaString::from_bytes(&with_slash(&subtype));
    low_byte_bool(unsafe { ENTITY_LOAD_ICONS.hooked()(this as *const u32, prefix.as_ptr()) })
}

/// A `BFConfigFile` that lives only for one global loader, built and torn down through vanilla's own helpers (the way a
/// vanilla stack `BFConfigFile` is): the tree constructor takes the header node from the pool freelist, and tearing it
/// down clears the tree and puts the header node back. Rust owns the three-word object, never the tree.
pub(crate) struct ScratchConfig {
    words: Box<[u32; 3]>,
}

impl ScratchConfig {
    /// An empty config over vanilla's tree constructor (`0x401e21`), the shape the unit and scenery loaders build.
    pub(crate) unsafe fn new_empty() -> Self {
        let mut config = Self { words: Box::new([0; 3]) };
        crate::std_trees::construct_tree32(config.words.as_mut_ptr() as u32, 0);
        config
    }

    /// A config built by `BFConfigFile::BFConfigFile(path)` (`0x4b4516`), which loads the file named by the C string at
    /// `path` itself.
    pub(crate) unsafe fn from_path(path: u32) -> Self {
        let config = Self { words: Box::new([0; 3]) };
        crate::bfconfigfile::construct_from_path(config.address(), path);
        config
    }

    pub(crate) fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    /// The number of entries the tree holds (the word at `+4`).
    pub(crate) fn entries(&self) -> u32 {
        self.words[1]
    }

    pub(crate) unsafe fn release(&self) {
        crate::bfconfigfile::release(self.address());
    }

    /// `BFConfigFile::attempt`: loads the file named by the NUL-terminated `path`.
    pub(crate) unsafe fn attempt(&self, path: &[u8]) -> bool {
        crate::bfconfigfile::attempt(self.address(), path.as_ptr() as u32)
    }

    /// Destroys the section map, header node included.
    pub(crate) unsafe fn tear_down(self) {
        crate::bfconfigfile::destroy_sections(self.address());
    }
}

/// `BFUnitType::loadGlobalCharacteristics` (`0x460006`): once per process (vanilla's flag byte). Runs `BFEntityType`'s
/// global loader, then loads `<class tag>.ai` into a scratch `BFConfigFile` and discards it. The flag is set whether or
/// not the load succeeded. True on later calls, otherwise whether both loads succeeded.
pub(crate) unsafe fn load_global_characteristics(_this: u32) -> bool {
    let flag = module_address(GLOBAL_LOADED_FLAG_RVA);
    if get_from_memory::<u8>(flag) != 0 {
        return true;
    }
    let base = unsafe { crate::bfentitytype::load_global_characteristics() };

    let mut path = object_bytes(module_address(CLASS_TAG_RVA));
    path.extend(c_string_bytes(module_address(AI_SUFFIX_RVA)));
    path.push(0);

    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let attempted = unsafe { config.attempt(&path) };
    unsafe { config.release() };
    save_to_memory::<u8>(flag, 1);
    unsafe { config.release() };
    unsafe { config.tear_down() };
    base & attempted
}

/// `BFUnitType::BFUnitType` (`0x4be68c`): `BFEntityType`'s constructor over `this` (named `type_name`, with `subtype`
/// and the config file at `config_path`), then `BFUnitType`'s vtable. Returns `this`.
pub(crate) unsafe fn construct(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { ENTITY_CONSTRUCTOR.hooked()(this as *const u32, type_name as *const u32, subtype as *const u32, config_path as *const i8) };
    save_to_memory::<u32>(this, module_address(VTABLE_BFUNITTYPE_RVA));
    this
}

/// `BFUnitType::createEntity` (`0x5ffe36`): a `BFUnit` of this type, in vanilla's allocator. Null when the allocation
/// fails.
pub(crate) unsafe fn create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(BF_UNIT_SIZE) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { BFUNIT_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

/// `BFUnitType::~BFUnitType` (`0x500bda`): restores `BFUnitType`'s vtable, then runs the `BFEntityType` destructor.
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, module_address(VTABLE_BFUNITTYPE_RVA));
    unsafe { crate::bfentitytype::destroy_entity_type(this) };
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const i32 {
        unsafe { delete_type(this as u32, flags, destroy) as *const i32 }
    }

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class() as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(VALIDATE_AIFILE)]
    unsafe extern "thiscall" fn validate_ai_file_detour(this: *const u32) -> bool {
        unsafe { validate_ai_file(this as u32) }
    }

    #[detour(SET_IDLE_ANIMATION)]
    unsafe extern "thiscall" fn set_idle_animation_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation(this as u32) as u32 }
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bs_functions_detour(this: *const u32, out: *const u32, name: *const u32) -> bool {
        unsafe { load_bs_functions(this as u32, out as u32, name as u32) }
    }

    #[detour(LOAD_DATA)]
    unsafe extern "thiscall" fn load_data_detour(this: *const u32) -> u32 {
        unsafe { load_data(this as u32) }
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> bool {
        unsafe { load_animations(this as u32) }
    }

    #[detour(LOAD_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_characteristics_detour(this: *const u32, name: *const u32, log_error: bool) -> u32 {
        unsafe { load_characteristics(this as u32, name as u32, log_error) as u32 }
    }

    #[detour(LOAD_CHARACTERISTICS_NOARGS)]
    unsafe extern "thiscall" fn load_characteristics_noargs_detour(this: *const u32) -> u32 {
        unsafe { load_characteristics_noargs(this as u32) as u32 }
    }

    #[detour(LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const u32) -> bool {
        unsafe { load_icons_noargs(this as u32) }
    }

    #[detour(GET_IDLE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SLOW_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_slow_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_slow_anim_symbol() as *const u32
    }

    #[detour(GET_MEDIUM_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_medium_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_medium_anim_symbol() as *const u32
    }

    #[detour(GET_FAST_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_fast_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_fast_anim_symbol() as *const u32
    }

    #[detour(LOAD_GLOBAL_CHARACTERISTICS)]
    unsafe extern "thiscall" fn load_global_characteristics_detour(this: *const u32) -> u8 {
        unsafe { load_global_characteristics(this as u32) as u8 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(this as u32) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn validate_ai_file(this: u32) -> bool {
            unsafe { super::VALIDATE_AIFILE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_idle_animation(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn load_bs_functions(this: u32, out: u32, name: u32) -> bool {
            unsafe { super::LOAD_BSFUNCTIONS_DETOUR.call(this as *const u32, out as *const u32, name as *const u32) }
        }
        pub(crate) fn load_data(this: u32) -> u32 {
            unsafe { super::LOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_animations(this: u32) -> bool {
            unsafe { super::LOAD_ANIMATIONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_characteristics(this: u32, name: u32, log_error: bool) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_DETOUR.call(this as *const u32, name as *const u32, log_error) & 0xff != 0 }
        }
        pub(crate) fn load_characteristics_noargs(this: u32) -> bool {
            unsafe { super::LOAD_CHARACTERISTICS_NOARGS_DETOUR.call(this as *const u32) & 0xff != 0 }
        }
        pub(crate) fn load_icons_noargs(this: u32) -> bool {
            unsafe { super::LOAD_ICONS_NOARGS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn load_global_characteristics(this: u32) -> bool {
            unsafe { super::LOAD_GLOBAL_CHARACTERISTICS_DETOUR.call(this as *const u32) != 0 }
        }
        /// Runs `body` with the `loadCharacteristics` detour switched off, so vanilla's `loadCharacteristics_noargs`
        /// reaches vanilla's own `loadCharacteristics`.
        pub(crate) fn with_vanilla_load_characteristics<R>(body: impl FnOnce() -> R) -> R {
            let was_enabled = super::LOAD_CHARACTERISTICS_DETOUR.is_enabled();
            if was_enabled {
                unsafe { super::LOAD_CHARACTERISTICS_DETOUR.disable().ok() };
            }
            let result = body();
            if was_enabled {
                unsafe { super::LOAD_CHARACTERISTICS_DETOUR.enable().ok() };
            }
            result
        }
        /// Runs `body` with the constructor and non-deleting destructor detours switched off, so that vanilla's derived
        /// constructors, destructors and deleting forms chain into vanilla's.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable unit type constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable unit type destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable unit type constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable unit type destructor detour");
            }
            result
        }
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunittype detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) use super::detours::test_real as real;

    /// Whether [`init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_reads_and_writes_the_mirror_fields() {
        let mut ty: BFUnitType = unsafe { std::mem::zeroed() };
        ty.slow_rate = 0x12;
        ty.fast_anim_speed = 100;
        ty.purchase_cost = 12.5;
        ty.unknown_124 = 0.9;
        let handle = BFUnitTypeHandle(&ty as *const BFUnitType as u32);

        assert_eq!(handle.read::<u32>(bfunittype_offsets::SLOW_RATE), 0x12);
        assert_eq!(handle.read::<u16>(bfunittype_offsets::FAST_ANIM_SPEED), 100);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::PURCHASE_COST), 12.5);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::UNKNOWN_124), 0.9);

        handle.write::<u32>(bfunittype_offsets::MAX_HEIGHT, 7);
        handle.write::<f32>(bfunittype_offsets::UNKNOWN_11C, 0.1);
        assert_eq!(ty.max_height, 7);
        assert_eq!(ty.unknown_11c, 0.1);
    }
}
