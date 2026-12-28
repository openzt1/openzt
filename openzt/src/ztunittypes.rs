//! The guest and staff entity-type classes: `ZTGuestType` (vtable `0x62e330`) and `ZTStaffType` (`0x62e630`) with its four
//! subclasses `ZTKeeperType` (`0x62e7d8`), `ZTMaintType` (`0x62e704`), `ZTGuideType` (`0x62e8ac`) and `ZTHelicopterType`
//! (`0x62e980`). Both bases extend `ZTUnitType` ([`crate::ztunittype`], `0x1b4` bytes); the four staff subclasses add no
//! vtable slots. The type objects stay vanilla memory: every `ZTGuest`/`ZTStaff` and the AI and habitat code read them by
//! raw offset, and `loadTypeMembers` builds them through `operator_new`. [`crate::bfentitytype`] holds the field mirrors,
//! each with a `size_of` assertion against the `operator_new` size `loadTypeMembers` allocates.
//!
//! Detoured so far: the class tag slots of all six classes (`getClass`, `isClass`, `isCastClass`; 18 detours, one
//! `#[detour_mod]` per class so a single class can be toggled), `createEntity` of all six, the constructor and both
//! destructor forms of all six, `ZTStaffType`'s `getAnimRoot` and `getSoundRoot`, `changeCharacteristic` of the keeper,
//! maintenance and guide types, and `ZTMaintType::initTaskAvailability`.
//!
//! ## Constructors and destructors
//! Each constructor runs its base class's ([`crate::ztunittype::construct`] for the guest and staff types,
//! [`construct_staff_type`] for the other four), initialises its own fields and installs its vtable:
//! - `ZTGuestType` (`0x5216f1`): two empty vectors at `+0x2d0` and `+0x2dc`, and the `movable` byte.
//! - `ZTStaffType` (`0x51bd29`): the plaque and general-info strings (capacity 8), an empty tooltip vector, monthly cost
//!   `0`, training icon list `0`, weapon range `5`, the dirty word `0` and the `movable` byte.
//! - `ZTKeeperType` (`0x51bde7`): an empty `cDirt` vector. `ZTMaintType` (`0x51bf9e`): an empty `vector<bool>`, then
//!   `initTaskAvailability`. `ZTGuideType` (`0x51c2d6`): the vtable alone. `ZTHelicopterType` (`0x51c7b5`): the loop sound
//!   name and attenuation.
//!
//! Each destructor stores its class vtable, hands its own buffers back to vanilla's allocator and runs its base class's
//! destructor. The guide's and helicopter's bodies are a vtable store and a jump, so their `DESTRUCTOR_1` entry is the body
//! and `DESTRUCTOR_0` the scalar deleting form; for the other four it is the other way round. Vanilla's non-deleting
//! bodies leave `EAX` unspecified; the ports return `this`.
//!
//! ## `createEntity`
//! Every class's `createEntity` is `operator_new(size)`, a null check, then the entity constructor with the type as its
//! only argument: `ZTGuest` `0x348`, `ZTStaff` `0x294`, `ZTKeeper` `0x2ac`, `ZTMaint` `0x2c4`, `ZTGuide` `0x2a4`,
//! `ZTHelicopter` `0x2ac`. The memory comes from vanilla's allocator and stays vanilla-owned: the entity constructors
//! build pool strings and lists in it, and the helicopter's registers it in the world's shadow set. The port allocates with
//! `OPERATOR_NEW` at its address (what vanilla's `createEntity` executes) and runs the entity constructor at its address, so a ported or vanilla constructor behind it is reached
//! either way. A null allocation returns null without running the constructor.
//!
//! ## `getAnimRoot` and `getSoundRoot`
//! `ZTStaffType::getAnimRoot` (`0x4f1d84`) runs `BFEntityType::getAnimRoot` on `this` and `ZTStaffType::getSoundRoot`
//! (`0x58c7de`) runs `ZTUnitType::getSoundRoot` on `this` (the `ZTUnitType` base is at offset `0`); both then return their
//! out-pointer. The keeper, maintenance and helicopter types inherit them through the vtable. `ZTGuideType::getAnimRoot`
//! is a separate, larger function and is not part of this set.
//!
//! ## Class tags
//! Each class owns a startup-built `{begin, end, cap}` string object (`CAST_ZTGuest` `0x638700`, `CAST_ZTStaff` `0x638710`,
//! `CAST_ZTKeeper` `0x638760`, `CAST_ZTGuide` `0x638770`, `CAST_ZTMaint` `0x638780`, helicopter `0x638790`). `getClass` is
//! `MOV EAX, tag; RET`. `isClass` compares the argument string's bytes with the class's own tag, then asks the parent class;
//! `isCastClass` compares the argument's address with the tag object's, then asks the parent class. The parent of the four
//! staff subclasses is `ZTStaffType`; `ZTGuestType` and `ZTStaffType` both end the chain in `ZTUnitType`. The chain runs as
//! Rust calls, never through the parents' addresses, so a parent's detour is not re-entered. Every vanilla body returns a
//! clean `0`/`1` in `EAX` (`MOV EAX, 1` or `XOR EAX, EAX`), so the detours return the same.
//!
//! ## Layout notes
//! - `ZTStaffType`'s constructor writes a `u16` at `+0x1f0` (`dirty_flags`), so the class ends at `+0x1f4`; `ZTKeeperType`,
//!   `ZTMaintType`, `ZTGuideType` and `ZTHelicopterType` start their own fields there.
//! - `ZTMaintType::task_availability` (`+0x200`) is a `vector<bool>` in the start-iterator, finish-iterator,
//!   end-of-storage layout ([`crate::bfentitytype::MsvcVecBool`]), not the three-pointer layout of `vector<T>`. The
//!   constructor zeroes it, then `initTaskAvailability` resizes it to four bits and sets bits from the installed expansions.
//! - `ZTKeeperType`'s `cSicklyAnimalPct` is not a field. It is the process global [`SICKLY_ANIMAL_PCT_RVA`], written by
//!   `ZTKeeperType::loadCharacteristics_noargs` (default `10`) and by the keyed reader, and read by `ZTAnimal::isSickly` and
//!   `ZTAnimal::setEgg`.
//! - Every constructor takes three stack arguments (the type name, the subtype name and the config path) and ends in
//!   `RET 0xc`; the keeper, maintenance, guide and helicopter constructors forward all three to `ZTStaffType`'s.
//! - `changeCharacteristic` (keeper, maintenance, guide) calls `BFEntityType::setCharacteristic` (`0x5b0fa3`, thiscall with
//!   an unused `this`, three stack arguments) to change one field, then ORs a bit into `dirty_flags` and calls
//!   `ZTUI::staffinfo::forceUIUpdate` (`0x5b0f93`), which ignores `ECX`. Change type `0` adds, `1` sets, `2` adds a percentage.
//!   Keeper characteristic `0` changes `+0x100` (bit 1 for expansion `2`, bit 4 for expansion `1`, otherwise bit 2);
//!   keeper characteristic `1` changes `+0x200` and runs only for expansion `1`. Maintenance `0`/`1` change `+0x1f4`/`+0x1f8`
//!   (bits 1 and 2); guide `0` changes `+0x1f8` (bit 1).
//!   The port changes the field with [`set_characteristic`] and runs `forceUIUpdate` at its vanilla address (`.hooked()`,
//!   so a later port is reached).
//!   The dirty bit is ORed into the low byte of
//!   `dirty_flags` only (vanilla's `OR byte ptr`), after the field change and before the panel refresh. The refresh touches
//!   the byte `0x63885c` and the throttle word `0x643cd4` through `staffinfo::update(0)`; with no staff-info panel, or a
//!   hidden one, the byte stays `1`.
//! - `ZTStaffType::loadTypeMembers`'s guide branch compares against the string at `0x64326c` (`"tour"`). The decompile's
//!   `s_ZTScriptMgr_00643260` is the nearest label to the begin pointer in the end-pointer arithmetic, not a string the
//!   code uses.

use std::sync::atomic::{AtomicBool, Ordering};

use std::ffi::c_void;

use openzt_detour::generated::{
    bfentitytype::GET_ANIM_ROOT as ENTITY_GET_ANIM_ROOT,
    standalone::OPERATOR_NEW,
    ztui_staffinfo::FORCE_UIUPDATE as STAFFINFO_FORCE_UIUPDATE,
    zthelicopter::CONSTRUCTOR as ZTHELICOPTER_CONSTRUCTOR,
    ztkeeper::CONSTRUCTOR as ZTKEEPER_CONSTRUCTOR,
    ztstaff::CONSTRUCTOR as ZTSTAFF_CONSTRUCTOR,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::{set_characteristic, BFEntityType, BFUnitType, ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
use crate::globals::get_module_base;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::objects_equal;
use crate::zthelicopter::HELICOPTER_SIZE;
use crate::ztguest::{construct as construct_guest, GUEST_SIZE};
use crate::ztguide::{ZTGuide, GUIDE_SIZE};
use crate::ztkeeper::KEEPER_SIZE;
use crate::ztmaint::{ZTMaint, MAINT_SIZE};
use crate::ztscenerytype::delete_type;
use crate::ztstaff::STAFF_SIZE;
use crate::ztunittype::{
    construct as construct_unit_type, construct_string, destroy as destroy_unit_type, get_sound_root as unit_get_sound_root,
    is_cast_class as unit_is_cast_class, is_class as unit_is_class,
};
use crate::{std_vectors, vanilla_pool, vanilla_string};

/// `GLOBAL_KEEPER_SICKLY_ANIMAL_PCT` (`0x6386f8`): the percentage of max health below which an animal counts as sickly.
pub(crate) const SICKLY_ANIMAL_PCT_RVA: u32 = 0x0023_86f8;

/// The six classes this module covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeClass {
    Guest,
    Staff,
    Keeper,
    Maint,
    Guide,
    Helicopter,
}

impl TypeClass {
    pub(crate) const ALL: [TypeClass; 6] = [TypeClass::Guest, TypeClass::Staff, TypeClass::Keeper, TypeClass::Maint, TypeClass::Guide, TypeClass::Helicopter];

    fn index(self) -> usize {
        self as usize
    }

    /// Vtable RVA the class's constructor installs.
    pub(crate) fn vtable_rva(self) -> u32 {
        match self {
            TypeClass::Guest => 0x0022_e330,
            TypeClass::Staff => 0x0022_e630,
            TypeClass::Keeper => 0x0022_e7d8,
            TypeClass::Maint => 0x0022_e704,
            TypeClass::Guide => 0x0022_e8ac,
            TypeClass::Helicopter => 0x0022_e980,
        }
    }

    /// Bytes `loadTypeMembers` allocates for the class (`ZTStaffType`'s own size is the extent of its constructor's stores).
    pub(crate) fn size(self) -> u32 {
        use crate::bfentitytype::{ZTGuestType, ZTGuideType, ZTHelicopterType, ZTKeeperType, ZTMaintType, ZTStaffType};
        use std::mem::size_of;
        (match self {
            TypeClass::Guest => size_of::<ZTGuestType>(),
            TypeClass::Staff => size_of::<ZTStaffType>(),
            TypeClass::Keeper => size_of::<ZTKeeperType>(),
            TypeClass::Maint => size_of::<ZTMaintType>(),
            TypeClass::Guide => size_of::<ZTGuideType>(),
            TypeClass::Helicopter => size_of::<ZTHelicopterType>(),
        }) as u32
    }

    /// Bytes `createEntity` allocates for the entity of this type.
    pub(crate) fn entity_size(self) -> u32 {
        match self {
            TypeClass::Guest => GUEST_SIZE,
            TypeClass::Staff => STAFF_SIZE,
            TypeClass::Keeper => KEEPER_SIZE,
            TypeClass::Maint => MAINT_SIZE,
            TypeClass::Guide => GUIDE_SIZE,
            TypeClass::Helicopter => HELICOPTER_SIZE,
        }
    }

    /// RVA of the class-tag string object `getClass` returns.
    pub(crate) fn tag_rva(self) -> u32 {
        match self {
            TypeClass::Guest => 0x0023_8700,
            TypeClass::Staff => 0x0023_8710,
            TypeClass::Keeper => 0x0023_8760,
            TypeClass::Maint => 0x0023_8780,
            TypeClass::Guide => 0x0023_8770,
            TypeClass::Helicopter => 0x0023_8790,
        }
    }

    /// The class `isClass`/`isCastClass` ask next; `None` ends the chain in `ZTUnitType`.
    pub(crate) fn base(self) -> Option<TypeClass> {
        match self {
            TypeClass::Guest | TypeClass::Staff => None,
            TypeClass::Keeper | TypeClass::Maint | TypeClass::Guide | TypeClass::Helicopter => Some(TypeClass::Staff),
        }
    }

    pub(crate) fn test_name(self) -> &'static str {
        match self {
            TypeClass::Guest => "ZTGUESTTYPE",
            TypeClass::Staff => "ZTSTAFFTYPE",
            TypeClass::Keeper => "ZTKEEPERTYPE",
            TypeClass::Maint => "ZTMAINTTYPE",
            TypeClass::Guide => "ZTGUIDETYPE",
            TypeClass::Helicopter => "ZTHELICOPTERTYPE",
        }
    }
}

/// Address of `class`'s class-tag string object (what its `getClass` returns).
pub(crate) fn class_tag(class: TypeClass) -> u32 {
    get_module_base("zoo.exe") as u32 + class.tag_rva()
}

/// `getClass` of every class in the family: the address of the class's own tag object.
pub(crate) fn get_class(class: TypeClass) -> u32 {
    class_tag(class)
}

/// `isClass` (guest `0x40175b`, staff `0x4aa5ae`, keeper `0x4aa6b4`, maintenance `0x4aa570`, guide `0x4aa6f2`,
/// helicopter `0x4aa866`): whether the string object `name` has the same bytes as the class's own tag, or else as a parent
/// class's tag (staff classes ask `ZTStaffType`, then `ZTUnitType`; the guest asks `ZTUnitType`).
pub(crate) unsafe fn is_class(class: TypeClass, this: u32, name: u32) -> bool {
    if objects_equal(name, class_tag(class)) {
        return true;
    }
    match class.base() {
        Some(base) => unsafe { is_class(base, this, name) },
        None => unsafe { unit_is_class(this, name) },
    }
}

/// `isCastClass` (guest `0x40fb0d`, staff `0x40fe86`, keeper `0x40fea8`, maintenance `0x40ff21`, guide `0x412647`,
/// helicopter `0x40d401`): whether `candidate` is the class's own tag object (by address), or else answers to a parent class.
pub(crate) unsafe fn is_cast_class(class: TypeClass, this: u32, candidate: u32) -> bool {
    if candidate == class_tag(class) {
        return true;
    }
    match class.base() {
        Some(base) => unsafe { is_cast_class(base, this, candidate) },
        None => unsafe { unit_is_cast_class(this, candidate) },
    }
}

/// `createEntity` (guest `0x4f6060`, staff `0x6112d9`, keeper `0x457b4e`, maintenance `0x4c5ead`, guide `0x59b550`,
/// helicopter `0x4e5725`): an entity of `class` over the type `this`, in vanilla's allocator. Null when the allocation fails.
pub(crate) unsafe fn create_entity(class: TypeClass, this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.hooked()(class.entity_size()) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { construct_entity(class, memory, this) }
}

/// The entity constructor of `class` over `memory`, with `ty` as its type.
unsafe fn construct_entity(class: TypeClass, memory: u32, ty: u32) -> u32 {
    let (at, ty_ptr) = (memory as *const u32, ty as *const u32);
    unsafe {
        match class {
            TypeClass::Guest => construct_guest(memory, ty),
            TypeClass::Staff => ZTSTAFF_CONSTRUCTOR.hooked()(at, ty) as u32,
            TypeClass::Keeper => ZTKEEPER_CONSTRUCTOR.hooked()(at, ty_ptr) as u32,
            TypeClass::Maint => ZTMaint(memory).construct(ty),
            TypeClass::Guide => ZTGuide(memory).construct(ty),
            TypeClass::Helicopter => ZTHELICOPTER_CONSTRUCTOR.hooked()(at, ty_ptr) as u32,
        }
    }
}

const MOVABLE: u32 = std::mem::offset_of!(BFEntityType, movable) as u32;
/// The guest type's two `vector<u32>`s, the last one first in the order its destructor frees them.
const GUEST_VECTORS: [u32; 2] = [0x2dc, 0x2d0];
const STAFF_PLAQUE_IMAGE_NAME: u32 = std::mem::offset_of!(ZTStaffType, plaque_image_name) as u32;
const STAFF_GENERAL_INFO_TEXT_NAME: u32 = std::mem::offset_of!(ZTStaffType, general_info_text_name) as u32;
const STAFF_MONTHLY_COST: u32 = std::mem::offset_of!(ZTStaffType, monthly_cost) as u32;
const STAFF_TRAINING_ICON_LIST: u32 = std::mem::offset_of!(ZTStaffType, training_icon_list) as u32;
const STAFF_TOOLTIP_IDS: u32 = std::mem::offset_of!(ZTStaffType, training_tooltip_ids) as u32;
const STAFF_WEAPON_RANGE: u32 = std::mem::offset_of!(ZTStaffType, weapon_range) as u32;
const STAFF_DEFAULT_WEAPON_RANGE: u32 = 5;
const KEEPER_DIRT: u32 = std::mem::offset_of!(ZTKeeperType, dirt) as u32;
const HELICOPTER_SOUND_NAME: u32 = std::mem::offset_of!(ZTHelicopterType, loop_sound_name) as u32;
const HELICOPTER_SOUND_ATTEN: u32 = std::mem::offset_of!(ZTHelicopterType, loop_sound_atten) as u32;
/// The words of the maintenance type's `vector<bool>`, and the one that ends its storage.
const VEC_BOOL_WORDS: u32 = 5;
const VEC_BOOL_END_OF_STORAGE: u32 = 0x10;

const _: () = {
    assert!(MOVABLE == 0x55 && std::mem::size_of::<ZTGuestType>() >= 0x2e8);
    assert!(STAFF_PLAQUE_IMAGE_NAME == 0x1c0 && STAFF_GENERAL_INFO_TEXT_NAME == 0x1cc && STAFF_MONTHLY_COST == 0x1bc);
    assert!(STAFF_TRAINING_ICON_LIST == 0x1d8 && STAFF_TOOLTIP_IDS == 0x1dc && STAFF_WEAPON_RANGE == 0x1ec);
    assert!(KEEPER_DIRT == 0x20c && HELICOPTER_SOUND_NAME == 0x1f4 && HELICOPTER_SOUND_ATTEN == 0x1f8);
};

fn vtable(class: TypeClass) -> u32 {
    get_module_base("zoo.exe") as u32 + class.vtable_rva()
}

fn zero_words(address: u32, words: u32) {
    for index in 0..words {
        save_to_memory::<u32>(address + index * 4, 0);
    }
}

/// `ZTGuestType::ZTGuestType` (`0x5216f1`). Returns `this`.
pub(crate) unsafe fn construct_guest_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_unit_type(this, type_name, subtype, config_path) };
    for vector in GUEST_VECTORS {
        zero_words(this + vector, 3);
    }
    save_to_memory::<u32>(this, vtable(TypeClass::Guest));
    save_to_memory::<u8>(this + MOVABLE, 1);
    this
}

/// `ZTGuestType::~ZTGuestType` (`0x4cbb9c`): the two vectors (last first), then the unit type destructor.
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_guest_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Guest));
    for vector in GUEST_VECTORS {
        std_vectors::free_buffer(this + vector, std_vectors::WORD_SIZE);
    }
    unsafe { destroy_unit_type(this) };
}

/// `ZTStaffType::ZTStaffType` (`0x51bd29`): the base of the four staff types. Returns `this`.
pub(crate) unsafe fn construct_staff_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_unit_type(this, type_name, subtype, config_path) };
    construct_string(this + STAFF_PLAQUE_IMAGE_NAME);
    construct_string(this + STAFF_GENERAL_INFO_TEXT_NAME);
    zero_words(this + STAFF_TOOLTIP_IDS, 3);
    save_to_memory::<u32>(this, vtable(TypeClass::Staff));
    save_to_memory::<u16>(this + DIRTY_FLAGS_OFFSET, 0);
    save_to_memory::<u8>(this + MOVABLE, 1);
    save_to_memory::<u32>(this + STAFF_TRAINING_ICON_LIST, 0);
    save_to_memory::<u32>(this + STAFF_WEAPON_RANGE, STAFF_DEFAULT_WEAPON_RANGE);
    save_to_memory::<u32>(this + STAFF_MONTHLY_COST, 0);
    this
}

/// `ZTStaffType::~ZTStaffType` (`0x57ca11`): the tooltip ids and the two strings (last first), then the unit type
/// destructor.
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_staff_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Staff));
    std_vectors::free_buffer(this + STAFF_TOOLTIP_IDS, std_vectors::WORD_SIZE);
    vanilla_string::free_buffer(this + STAFF_GENERAL_INFO_TEXT_NAME);
    vanilla_string::free_buffer(this + STAFF_PLAQUE_IMAGE_NAME);
    unsafe { destroy_unit_type(this) };
}

/// `ZTKeeperType::ZTKeeperType` (`0x51bde7`). Returns `this`.
pub(crate) unsafe fn construct_keeper_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_staff_type(this, type_name, subtype, config_path) };
    zero_words(this + KEEPER_DIRT, 3);
    save_to_memory::<u32>(this, vtable(TypeClass::Keeper));
    this
}

/// `ZTKeeperType::~ZTKeeperType` (`0x57ca95`).
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_keeper_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Keeper));
    std_vectors::free_buffer(this + KEEPER_DIRT, std_vectors::WORD_SIZE);
    unsafe { destroy_staff_type(this) };
}

/// `ZTMaintType::ZTMaintType` (`0x51bf9e`). Returns `this`.
pub(crate) unsafe fn construct_maint_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_staff_type(this, type_name, subtype, config_path) };
    zero_words(this + MAINT_TASK_AVAILABILITY_OFFSET, VEC_BOOL_WORDS);
    save_to_memory::<u32>(this, vtable(TypeClass::Maint));
    unsafe { maint_init_task_availability(this) };
    this
}

/// `ZTMaintType::~ZTMaintType` (`0x57cafe`): the `vector<bool>`'s words, then the staff type destructor.
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_maint_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Maint));
    let vector = this + MAINT_TASK_AVAILABILITY_OFFSET;
    let begin: u32 = get_from_memory(vector);
    if begin != 0 {
        let words = get_from_memory::<u32>(vector + VEC_BOOL_END_OF_STORAGE).wrapping_sub(begin) as i32 / 4;
        vanilla_pool::free(begin, (words as u32).wrapping_mul(4));
    }
    unsafe { destroy_staff_type(this) };
}

/// `ZTGuideType::ZTGuideType` (`0x51c2d6`). Returns `this`.
pub(crate) unsafe fn construct_guide_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_staff_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this, vtable(TypeClass::Guide));
    this
}

/// `ZTGuideType::~ZTGuideType` (`0x57cb85`).
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_guide_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Guide));
    unsafe { destroy_staff_type(this) };
}

/// `ZTHelicopterType::ZTHelicopterType` (`0x51c7b5`). Returns `this`.
pub(crate) unsafe fn construct_helicopter_type(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe { construct_staff_type(this, type_name, subtype, config_path) };
    save_to_memory::<u32>(this, vtable(TypeClass::Helicopter));
    save_to_memory::<u32>(this + HELICOPTER_SOUND_NAME, 0);
    save_to_memory::<u32>(this + HELICOPTER_SOUND_ATTEN, 0);
    this
}

/// `ZTHelicopterType::~ZTHelicopterType` (`0x57cbae`).
///
/// # Safety
/// `this` is a constructed type that nothing uses afterwards.
pub(crate) unsafe fn destroy_helicopter_type(this: u32) {
    save_to_memory::<u32>(this, vtable(TypeClass::Helicopter));
    unsafe { destroy_staff_type(this) };
}

/// `ZTStaffType::getAnimRoot` (`0x4f1d84`): `BFEntityType`'s animation root written to `out`; returns `out`.
pub(crate) unsafe fn staff_get_anim_root(this: u32, out: u32) -> u32 {
    unsafe { ENTITY_GET_ANIM_ROOT.hooked()(this as *const u32, out as *const c_void) };
    out
}

/// `ZTStaffType::getSoundRoot` (`0x58c7de`): `ZTUnitType`'s sound root written to `out`; returns `out`.
pub(crate) unsafe fn staff_get_sound_root(this: u32, out: u32) -> u32 {
    unsafe { unit_get_sound_root(this, out) };
    out
}


const EXPANSION_ID_OFFSET: u32 = std::mem::offset_of!(BFEntityType, expansion_id) as u32;
const SLOW_RATE_OFFSET: u32 = std::mem::offset_of!(BFUnitType, slow_rate) as u32;
const DIRTY_FLAGS_OFFSET: u32 = std::mem::offset_of!(ZTStaffType, dirty_flags) as u32;
const KEEPER_FOOD_PER_TILE_OFFSET: u32 = std::mem::offset_of!(ZTKeeperType, food_per_tile) as u32;
const MAINT_CLEAN_TRASH_RADIUS_OFFSET: u32 = std::mem::offset_of!(ZTMaintType, clean_trash_radius) as u32;
const MAINT_FIX_FENCE_MODIFIER_OFFSET: u32 = std::mem::offset_of!(ZTMaintType, fix_fence_modifier) as u32;
const MAINT_TASK_AVAILABILITY_OFFSET: u32 = std::mem::offset_of!(ZTMaintType, task_availability) as u32;
const GUIDE_TOUR_GUIDE_BONUS_OFFSET: u32 = std::mem::offset_of!(ZTGuideType, tour_guide_bonus) as u32;

/// `BFApp::installed_expansions` (`0x00638148 + 0x444 = 0x0063858c`, `u16`), as an RVA from `zoo.exe`.
const EXPANSION_FLAGS_RVA: u32 = 0x0023_858c;

const MAINT_TASK_COUNT: u32 = 4;

const _: () = assert!(EXPANSION_ID_OFFSET == 0x54 && SLOW_RATE_OFFSET == 0x100 && DIRTY_FLAGS_OFFSET == 0x1f0 && MAINT_TASK_AVAILABILITY_OFFSET == 0x200);

/// Which row of the staff-info panel `changeCharacteristic` asks to redraw (the bit it ORs into `dirty_flags`).
const DIRTY_BIT_FIRST: u8 = 1;
const DIRTY_BIT_SECOND: u8 = 2;
const DIRTY_BIT_THIRD: u8 = 4;

/// The `setCharacteristic` / dirty bit / `forceUIUpdate` tail every `changeCharacteristic` case shares. The bit is ORed into
/// the low byte of `dirty_flags` only, as vanilla's `OR byte ptr [ESI + 0x1f0]` does.
unsafe fn change_field(this: u32, field_offset: u32, value: i32, change_type: u32, dirty_bit: u8) {
    unsafe { set_characteristic(this + field_offset, value, change_type) };
    unsafe { mark_dirty_and_refresh(this, dirty_bit) };
}

unsafe fn mark_dirty_and_refresh(this: u32, dirty_bit: u8) {
    let flags = this + DIRTY_FLAGS_OFFSET;
    save_to_memory::<u8>(flags, get_from_memory::<u8>(flags) | dirty_bit);
    unsafe { STAFFINFO_FORCE_UIUPDATE.hooked()(this as *const c_void) };
}

/// `ZTKeeperType::changeCharacteristic` (`0x59b084`). Characteristic `0` changes the slow rate and marks the row for the
/// type's expansion (`2` first, `1` third, anything else second); characteristic `1` changes food per tile, only for
/// expansion `1`, and marks the second row. Any other characteristic does nothing, not even a UI refresh.
pub(crate) unsafe fn keeper_change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
    match characteristic {
        0 => {
            unsafe { set_characteristic(this + SLOW_RATE_OFFSET, value, change_type) };
            let dirty_bit = match get_from_memory::<u8>(this + EXPANSION_ID_OFFSET) {
                2 => DIRTY_BIT_FIRST,
                1 => DIRTY_BIT_THIRD,
                _ => DIRTY_BIT_SECOND,
            };
            unsafe { mark_dirty_and_refresh(this, dirty_bit) };
        }
        1 if get_from_memory::<u8>(this + EXPANSION_ID_OFFSET) == 1 => unsafe {
            change_field(this, KEEPER_FOOD_PER_TILE_OFFSET, value, change_type, DIRTY_BIT_SECOND);
        },
        _ => {}
    }
}

/// `ZTMaintType::changeCharacteristic` (`0x59b0cf`): characteristic `0` changes the clean-trash radius (first row), `1` the
/// fix-fence modifier (second row). Any other characteristic does nothing.
pub(crate) unsafe fn maint_change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
    match characteristic {
        0 => unsafe { change_field(this, MAINT_CLEAN_TRASH_RADIUS_OFFSET, value, change_type, DIRTY_BIT_FIRST) },
        1 => unsafe { change_field(this, MAINT_FIX_FENCE_MODIFIER_OFFSET, value, change_type, DIRTY_BIT_SECOND) },
        _ => {}
    }
}

/// Sets or clears bit `index` of an MSVC `vector<bool>` starting at `(start_word, start_bit)`.
unsafe fn set_vec_bool_bit(start_word: u32, start_bit: u32, index: u32, value: bool) {
    let bit_pos = start_bit.wrapping_add(index);
    let word_addr = start_word.wrapping_add((bit_pos / 32) * 4);
    let mask = 1u32 << (bit_pos % 32);
    let current = get_from_memory::<u32>(word_addr);
    save_to_memory::<u32>(word_addr, if value { current | mask } else { current & !mask });
}

/// `ZTMaintType::initTaskAvailability` (`0x51bfea`): resizes `task_availability` (`vector<bool>` at `+0x200`) to four
/// bits, clears them all, and enables tasks 0..3 when expansion flag bit 0 (`& 1`) is set and remaining tasks up to 4
/// when expansion flag bit 1 (`& 2`) is set. (Vanilla's initial `getInstalledExpansion(0)` tests `flags & 0`, which is
/// always false.)
pub(crate) unsafe fn maint_init_task_availability(this: u32) {
    let vec = this + MAINT_TASK_AVAILABILITY_OFFSET;
    std_vectors::bool_resize(vec, MAINT_TASK_COUNT, false);

    let start_word = get_from_memory::<u32>(vec);
    let start_bit = get_from_memory::<u32>(vec + 4);
    for idx in 0..MAINT_TASK_COUNT {
        unsafe { set_vec_bool_bit(start_word, start_bit, idx, false) };
    }

    let flags = get_from_memory::<u16>(get_module_base("zoo.exe") as u32 + EXPANSION_FLAGS_RVA);
    let mut idx = 0u32;
    if (flags & 1) != 0 {
        while idx < 3 {
            unsafe { set_vec_bool_bit(start_word, start_bit, idx, true) };
            idx += 1;
        }
    }
    if (flags & 2) != 0 {
        while idx < MAINT_TASK_COUNT {
            unsafe { set_vec_bool_bit(start_word, start_bit, idx, true) };
            idx += 1;
        }
    }
}

/// `ZTGuideType::changeCharacteristic` (`0x59b107`): characteristic `0` changes the tour-guide bonus (first row). Any other
/// characteristic does nothing.
pub(crate) unsafe fn guide_change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
    if characteristic == 0 {
        unsafe { change_field(this, GUIDE_TOUR_GUIDE_BONUS_OFFSET, value, change_type, DIRTY_BIT_FIRST) };
    }
}

#[detour_mod]
mod guest_detours {
    use super::*;
    use openzt_detour::generated::ztguesttype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Guest) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Guest, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Guest, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(TypeClass::Guest, this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_guest_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_guest_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_guest_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

#[detour_mod]
mod staff_detours {
    use super::*;
    use openzt_detour::generated::ztstafftype::{
        CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_ANIM_ROOT, GET_CLASS, GET_SOUND_ROOT, IS_CAST_CLASS, IS_CLASS,
    };

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Staff) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Staff, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Staff, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(TypeClass::Staff, this as u32) as *const u32 }
    }

    #[detour(GET_ANIM_ROOT)]
    unsafe extern "thiscall" fn get_anim_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { staff_get_anim_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { staff_get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_staff_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_staff_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_staff_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_anim_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_ANIM_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
    }
}

#[detour_mod]
mod keeper_detours {
    use super::*;
    use openzt_detour::generated::ztkeepertype::{
        CHANGE_CHARACTERISTIC, CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS,
    };

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Keeper) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Keeper, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Keeper, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(TypeClass::Keeper, this as u32) as *const u32 }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const u32, characteristic: i32, value: i32, change_type: u32) {
        unsafe { keeper_change_characteristic(this as u32, characteristic, value, change_type) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_keeper_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_keeper_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_keeper_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const u32, characteristic, value, change_type) }
        }
    }
}

#[detour_mod]
mod maint_detours {
    use super::*;
    use openzt_detour::generated::ztmainttype::{
        CHANGE_CHARACTERISTIC, CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, INIT_TASK_AVAILABILITY, IS_CAST_CLASS, IS_CLASS,
    };

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const i32) -> *const u32 {
        get_class(TypeClass::Maint) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const i32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Maint, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const i32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Maint, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const i32) -> *const u32 {
        unsafe { create_entity(TypeClass::Maint, this as u32) as *const u32 }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const i32, characteristic: i32, value: i32, change_type: u32) {
        unsafe { maint_change_characteristic(this as u32, characteristic, value, change_type) }
    }

    #[detour(INIT_TASK_AVAILABILITY)]
    unsafe extern "thiscall" fn init_task_availability_detour(this: *const c_void) {
        unsafe { maint_init_task_availability(this as u32) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const i32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const i32 {
        unsafe { construct_maint_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const i32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const i32) -> *const i32 {
        unsafe { destroy_maint_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const i32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_maint_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable destructor detour");
                super::INIT_TASK_AVAILABILITY_DETOUR.disable().expect("disable initTaskAvailability detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable destructor detour");
                super::INIT_TASK_AVAILABILITY_DETOUR.enable().expect("enable initTaskAvailability detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const i32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const i32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const i32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const i32) as u32 }
        }
        pub(crate) fn change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const i32, characteristic, value, change_type) }
        }
        pub(crate) fn init_task_availability(this: u32) {
            unsafe { super::INIT_TASK_AVAILABILITY_DETOUR.call(this as *const std::ffi::c_void) }
        }
    }
}

#[detour_mod]
mod guide_detours {
    use super::*;
    use openzt_detour::generated::ztguidetype::{
        CHANGE_CHARACTERISTIC, CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS,
    };

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Guide) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Guide, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Guide, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(TypeClass::Guide, this as u32) as *const u32 }
    }

    #[detour(CHANGE_CHARACTERISTIC)]
    unsafe extern "thiscall" fn change_characteristic_detour(this: *const u32, characteristic: i32, value: i32, change_type: u32) {
        unsafe { guide_change_characteristic(this as u32, characteristic, value, change_type) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_guide_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_guide_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_guide_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable destructor detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn change_characteristic(this: u32, characteristic: i32, value: i32, change_type: u32) {
            unsafe { super::CHANGE_CHARACTERISTIC_DETOUR.call(this as *const u32, characteristic, value, change_type) }
        }
    }
}

#[detour_mod]
mod helicopter_detours {
    use super::*;
    use openzt_detour::generated::zthelicoptertype::{CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_CLASS, IS_CAST_CLASS, IS_CLASS};

    #[detour(GET_CLASS)]
    unsafe extern "thiscall" fn get_class_detour(_this: *const u32) -> *const u32 {
        get_class(TypeClass::Helicopter) as *const u32
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(TypeClass::Helicopter, this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(TypeClass::Helicopter, this as u32, class as u32) as u32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(TypeClass::Helicopter, this as u32) as *const u32 }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct_helicopter_type(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_helicopter_type(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { delete_type(this as u32, flags, destroy_helicopter_type) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        /// Runs `body` with this class's constructor and non-deleting destructor detours switched off, so that vanilla's
        /// deleting form and derived classes reach vanilla's bodies.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable destructor detour");
            }
            result
        }
        pub(crate) fn get_class(this: u32) -> u32 {
            unsafe { super::GET_CLASS_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

static INITIALISED: [AtomicBool; 6] = [const { AtomicBool::new(false) }; 6];

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and `reimplementation_tests::init()`.
pub fn init() {
    let results = unsafe {
        [
            (TypeClass::Guest, guest_detours::init_detours()),
            (TypeClass::Staff, staff_detours::init_detours()),
            (TypeClass::Keeper, keeper_detours::init_detours()),
            (TypeClass::Maint, maint_detours::init_detours()),
            (TypeClass::Guide, guide_detours::init_detours()),
            (TypeClass::Helicopter, helicopter_detours::init_detours()),
        ]
    };
    for (class, result) in results {
        if let Err(e) = result {
            error!("Failed to initialise {class:?} type detours: {e:?}");
        }
        INITIALISED[class.index()].store(true, Ordering::SeqCst);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::{
        ztguesttype::{CONSTRUCTOR as GUEST_CONSTRUCTOR, DESTRUCTOR_0 as GUEST_DESTRUCTOR},
        ztguidetype::{CONSTRUCTOR as GUIDE_CONSTRUCTOR, DESTRUCTOR_1 as GUIDE_DESTRUCTOR},
        zthelicoptertype::{CONSTRUCTOR as HELICOPTER_CONSTRUCTOR, DESTRUCTOR_1 as HELICOPTER_DESTRUCTOR},
        ztkeepertype::{CONSTRUCTOR as KEEPER_CONSTRUCTOR, DESTRUCTOR_0 as KEEPER_DESTRUCTOR},
        ztmainttype::{CONSTRUCTOR as MAINT_CONSTRUCTOR, DESTRUCTOR_0 as MAINT_DESTRUCTOR},
        ztstafftype::{CONSTRUCTOR as STAFF_CONSTRUCTOR, DESTRUCTOR_0 as STAFF_DESTRUCTOR},
    };

    use super::{TypeClass, INITIALISED};
    use crate::vanilla_string::VanillaString;

    pub(crate) fn initialised(class: TypeClass) -> bool {
        INITIALISED[class.index()].load(std::sync::atomic::Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour of `class`.
    pub(crate) fn detour_status(class: TypeClass) -> Vec<(&'static str, bool)> {
        match class {
            TypeClass::Guest => super::guest_detours::status(),
            TypeClass::Staff => super::staff_detours::status(),
            TypeClass::Keeper => super::keeper_detours::status(),
            TypeClass::Maint => super::maint_detours::status(),
            TypeClass::Guide => super::guide_detours::status(),
            TypeClass::Helicopter => super::helicopter_detours::status(),
        }
    }

    /// Runs `body` with the constructor and destructor-body detours of all six classes, and of their base classes,
    /// switched off, so that `.vanilla()` of any lifecycle entry runs vanilla's whole chain.
    pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
        use crate::bfentitytype::live_support::real_lifecycle as entity;
        entity::with_vanilla_constructor(|| {
            entity::with_vanilla_destructor(|| {
                crate::bfunittype::live_support::real::with_vanilla_lifecycle(|| {
                    crate::ztunittype::live_support::real::with_vanilla_lifecycle(|| {
                        super::guest_detours::test_real::with_vanilla_lifecycle(|| {
                            super::staff_detours::test_real::with_vanilla_lifecycle(|| {
                                super::keeper_detours::test_real::with_vanilla_lifecycle(|| {
                                    super::maint_detours::test_real::with_vanilla_lifecycle(|| {
                                        super::guide_detours::test_real::with_vanilla_lifecycle(|| {
                                            super::helicopter_detours::test_real::with_vanilla_lifecycle(body)
                                        })
                                    })
                                })
                            })
                        })
                    })
                })
            })
        })
    }

    /// The real vanilla `getClass` of `class`, bypassing the port.
    pub(crate) fn real_get_class(class: TypeClass, this: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::get_class(this),
            TypeClass::Staff => staff_detours::test_real::get_class(this),
            TypeClass::Keeper => keeper_detours::test_real::get_class(this),
            TypeClass::Maint => maint_detours::test_real::get_class(this),
            TypeClass::Guide => guide_detours::test_real::get_class(this),
            TypeClass::Helicopter => helicopter_detours::test_real::get_class(this),
        }
    }

    /// The real vanilla `isClass` of `class`, bypassing the port.
    pub(crate) fn real_is_class(class: TypeClass, this: u32, name: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::is_class(this, name),
            TypeClass::Staff => staff_detours::test_real::is_class(this, name),
            TypeClass::Keeper => keeper_detours::test_real::is_class(this, name),
            TypeClass::Maint => maint_detours::test_real::is_class(this, name),
            TypeClass::Guide => guide_detours::test_real::is_class(this, name),
            TypeClass::Helicopter => helicopter_detours::test_real::is_class(this, name),
        }
    }

    /// The real vanilla `isCastClass` of `class`, bypassing the port.
    pub(crate) fn real_is_cast_class(class: TypeClass, this: u32, candidate: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Staff => staff_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Keeper => keeper_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Maint => maint_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Guide => guide_detours::test_real::is_cast_class(this, candidate),
            TypeClass::Helicopter => helicopter_detours::test_real::is_cast_class(this, candidate),
        }
    }

    /// `class`'s `getClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_get_class(class: TypeClass, this: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32) = (this as *const u32, this as *const i32);
        unsafe {
            (match class {
                TypeClass::Guest => ztguesttype::GET_CLASS.hooked()(this_u32),
                TypeClass::Staff => ztstafftype::GET_CLASS.hooked()(this_u32),
                TypeClass::Keeper => ztkeepertype::GET_CLASS.hooked()(this_u32),
                TypeClass::Maint => ztmainttype::GET_CLASS.hooked()(this_i32),
                TypeClass::Guide => ztguidetype::GET_CLASS.hooked()(this_u32),
                TypeClass::Helicopter => zthelicoptertype::GET_CLASS.hooked()(this_u32),
            }) as u32
        }
    }

    /// `class`'s `isClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_is_class(class: TypeClass, this: u32, name: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32, name) = (this as *const u32, this as *const i32, name as *const i8);
        unsafe {
            match class {
                TypeClass::Guest => ztguesttype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Staff => ztstafftype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Keeper => ztkeepertype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Maint => ztmainttype::IS_CLASS.hooked()(this_i32, name),
                TypeClass::Guide => ztguidetype::IS_CLASS.hooked()(this_u32, name),
                TypeClass::Helicopter => zthelicoptertype::IS_CLASS.hooked()(this_u32, name),
            }
        }
    }

    /// `class`'s `isCastClass` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_is_cast_class(class: TypeClass, this: u32, candidate: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32, candidate) = (this as *const u32, this as *const i32, candidate as *const i8);
        unsafe {
            match class {
                TypeClass::Guest => ztguesttype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Staff => ztstafftype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Keeper => ztkeepertype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Maint => ztmainttype::IS_CAST_CLASS.hooked()(this_i32, candidate),
                TypeClass::Guide => ztguidetype::IS_CAST_CLASS.hooked()(this_u32, candidate),
                TypeClass::Helicopter => zthelicoptertype::IS_CAST_CLASS.hooked()(this_u32, candidate),
            }
        }
    }

    /// The real vanilla `createEntity` of `class`, bypassing the port.
    pub(crate) fn real_create_entity(class: TypeClass, this: u32) -> u32 {
        use super::*;
        match class {
            TypeClass::Guest => guest_detours::test_real::create_entity(this),
            TypeClass::Staff => staff_detours::test_real::create_entity(this),
            TypeClass::Keeper => keeper_detours::test_real::create_entity(this),
            TypeClass::Maint => maint_detours::test_real::create_entity(this),
            TypeClass::Guide => guide_detours::test_real::create_entity(this),
            TypeClass::Helicopter => helicopter_detours::test_real::create_entity(this),
        }
    }

    /// `class`'s `createEntity` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_create_entity(class: TypeClass, this: u32) -> u32 {
        use openzt_detour::generated::{ztguesttype, zthelicoptertype, ztguidetype, ztkeepertype, ztmainttype, ztstafftype};
        let (this_u32, this_i32) = (this as *const u32, this as *const i32);
        unsafe {
            (match class {
                TypeClass::Guest => ztguesttype::CREATE_ENTITY.hooked()(this_u32),
                TypeClass::Staff => ztstafftype::CREATE_ENTITY.hooked()(this_u32),
                TypeClass::Keeper => ztkeepertype::CREATE_ENTITY.hooked()(this_u32),
                TypeClass::Maint => ztmainttype::CREATE_ENTITY.hooked()(this_i32),
                TypeClass::Guide => ztguidetype::CREATE_ENTITY.hooked()(this_u32),
                TypeClass::Helicopter => zthelicoptertype::CREATE_ENTITY.hooked()(this_u32),
            }) as u32
        }
    }

    /// A block of [`TypeClass::entity_size`] bytes from vanilla's allocator, every word `fill`, with `class`'s entity
    /// constructor run over it for `ty`. The caller destroys it through the class's deleting destructor.
    pub(crate) fn construct_filled_entity(class: TypeClass, ty: u32, fill: u32) -> u32 {
        let block = unsafe { super::OPERATOR_NEW.original()(class.entity_size()) } as u32;
        for offset in (0..class.entity_size()).step_by(4) {
            crate::util::save_to_memory::<u32>(block + offset, fill);
        }
        unsafe { super::construct_entity(class, block, ty) };
        block
    }

    /// The real vanilla `ZTStaffType::getAnimRoot`, bypassing the port.
    pub(crate) fn real_staff_get_anim_root(this: u32, out: u32) -> u32 {
        super::staff_detours::test_real::get_anim_root(this, out)
    }

    /// The real vanilla `ZTStaffType::getSoundRoot`, bypassing the port.
    pub(crate) fn real_staff_get_sound_root(this: u32, out: u32) -> u32 {
        super::staff_detours::test_real::get_sound_root(this, out)
    }

    /// `ZTStaffType::getAnimRoot` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_staff_get_anim_root(this: u32, out: u32) -> u32 {
        unsafe { openzt_detour::generated::ztstafftype::GET_ANIM_ROOT.hooked()(this as *const u32, out as *const std::ffi::c_void) as u32 }
    }

    /// `ZTStaffType::getSoundRoot` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_staff_get_sound_root(this: u32, out: u32) -> u32 {
        unsafe { openzt_detour::generated::ztstafftype::GET_SOUND_ROOT.hooked()(this as *const u32, out as *const std::ffi::c_void) as u32 }
    }

    /// The byte `ZTUI::staffinfo::forceUIUpdate` sets (`0x63885c`) and the throttle word `staffinfo::update` stores
    /// (`0x643cd4`): the two globals the staff-info panel refresh touches.
    const STAFFINFO_REFRESH_FLAG_RVA: u32 = 0x0023_885c;
    const STAFFINFO_REFRESH_THROTTLE_RVA: u32 = 0x0024_3cd4;

    /// `(refresh flag, throttle)` as the staff-info panel refresh leaves them.
    pub(crate) fn staffinfo_refresh_state() -> (u8, u32) {
        let base = crate::globals::get_module_base("zoo.exe") as u32;
        (
            crate::util::get_from_memory::<u8>(base + STAFFINFO_REFRESH_FLAG_RVA),
            crate::util::get_from_memory::<u32>(base + STAFFINFO_REFRESH_THROTTLE_RVA),
        )
    }

    /// Puts the staff-info panel refresh globals back to `state`.
    pub(crate) fn restore_staffinfo_refresh_state(state: (u8, u32)) {
        let base = crate::globals::get_module_base("zoo.exe") as u32;
        crate::util::save_to_memory::<u8>(base + STAFFINFO_REFRESH_FLAG_RVA, state.0);
        crate::util::save_to_memory::<u32>(base + STAFFINFO_REFRESH_THROTTLE_RVA, state.1);
    }

    /// The real vanilla `changeCharacteristic` of a keeper, maintenance or guide type, bypassing the port.
    pub(crate) fn real_change_characteristic(class: TypeClass, this: u32, characteristic: i32, value: i32, change_type: u32) {
        match class {
            TypeClass::Keeper => super::keeper_detours::test_real::change_characteristic(this, characteristic, value, change_type),
            TypeClass::Maint => super::maint_detours::test_real::change_characteristic(this, characteristic, value, change_type),
            TypeClass::Guide => super::guide_detours::test_real::change_characteristic(this, characteristic, value, change_type),
            _ => panic!("{class:?} has no changeCharacteristic"),
        }
    }

    /// The real vanilla `ZTMaintType::initTaskAvailability`, bypassing the port.
    pub(crate) fn real_maint_init_task_availability(this: u32) {
        super::maint_detours::test_real::init_task_availability(this)
    }

    /// `class`'s `changeCharacteristic` at its vanilla address (the port once the detour is installed).
    pub(crate) fn hooked_change_characteristic(class: TypeClass, this: u32, characteristic: i32, value: i32, change_type: u32) {
        use openzt_detour::generated::{ztguidetype, ztkeepertype, ztmainttype};
        unsafe {
            match class {
                TypeClass::Keeper => ztkeepertype::CHANGE_CHARACTERISTIC.hooked()(this as *const u32, characteristic, value, change_type),
                TypeClass::Maint => ztmainttype::CHANGE_CHARACTERISTIC.hooked()(this as *const i32, characteristic, value, change_type),
                TypeClass::Guide => ztguidetype::CHANGE_CHARACTERISTIC.hooked()(this as *const u32, characteristic, value, change_type),
                _ => panic!("{class:?} has no changeCharacteristic"),
            }
        }
    }

    /// Words filled with this value follow the type's extent; a constructor or destructor that writes past it clobbers them.
    pub(crate) const GUARD_WORD: u32 = 0xc0de_c0de;
    const GUARD_WORDS: usize = 16;

    /// A type built by its real constructor over Rust-owned memory of [`TypeClass::size`] bytes followed by guard words.
    pub(crate) struct StandaloneType {
        class: TypeClass,
        words: Box<[u32]>,
    }

    impl StandaloneType {
        pub(crate) fn class(&self) -> TypeClass {
            self.class
        }

        pub(crate) fn address(&self) -> u32 {
            self.words.as_ptr() as u32
        }

        /// Whether every guard word past the class's size still holds [`GUARD_WORD`].
        pub(crate) fn guard_intact(&self) -> bool {
            self.words[self.class.size() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
        }
    }

    /// Builds a `class` type with vanilla's constructor, every word of its extent first set to `fill`. The `u32` returned is
    /// the constructor's own return value, which must be the fixture's address.
    pub(crate) fn build_standalone_type(class: TypeClass, fill: u32, type_name: &str, subtype: &str) -> (StandaloneType, u32) {
        let extent_words = class.size() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        let fixture = StandaloneType { class, words: words.into_boxed_slice() };

        let this = fixture.address();
        let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
        let path = [0u8];
        let (type_ptr, subtype_ptr, path_ptr) = (type_string.as_ptr(), subtype_string.as_ptr() as *const i32, path.as_ptr());
        let returned = unsafe {
            match class {
                TypeClass::Guest => GUEST_CONSTRUCTOR.vanilla()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Staff => STAFF_CONSTRUCTOR.vanilla()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Keeper => KEEPER_CONSTRUCTOR.vanilla()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Maint => MAINT_CONSTRUCTOR.vanilla()(this as *const i32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Guide => GUIDE_CONSTRUCTOR.vanilla()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
                TypeClass::Helicopter => HELICOPTER_CONSTRUCTOR.vanilla()(this as *const u32, type_ptr, subtype_ptr, path_ptr) as u32,
            }
        };
        (fixture, returned)
    }

    /// Runs the class's own non-deleting vanilla destructor, which hands back every pool buffer the constructor took, then
    /// frees the Rust-owned memory. Returns whether the guard words survived.
    pub(crate) fn destroy_standalone_type(fixture: StandaloneType) -> bool {
        let this = fixture.address();
        unsafe {
            match fixture.class {
                TypeClass::Guest => GUEST_DESTRUCTOR.vanilla()(this as *const u32),
                TypeClass::Staff => STAFF_DESTRUCTOR.vanilla()(this as *const u32),
                TypeClass::Keeper => KEEPER_DESTRUCTOR.vanilla()(this as *const u32),
                TypeClass::Maint => MAINT_DESTRUCTOR.vanilla()(this as *const i32) as *const u32,
                TypeClass::Guide => GUIDE_DESTRUCTOR.vanilla()(this as *const u32),
                TypeClass::Helicopter => HELICOPTER_DESTRUCTOR.vanilla()(this as *const u32),
            };
        }
        fixture.guard_intact()
    }
}
