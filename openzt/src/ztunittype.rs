//! `ZTUnitType`: the entity-type class between `BFUnitType` and `ZTAnimalType`/`ZTGuestType`/`ZTStaffType` (vtable
//! `0x62e404`, `0x1b4` bytes). The type objects stay vanilla memory (every `ZTUnit` reads its type through
//! `entity_type`); [`crate::bfentitytype::ZTUnitType`] is the field mirror.
//!
//! Detoured so far: the eleven one-line readers and class tests (`getNameID`, `getHelpID`, `getSwims`, `getSurface`,
//! `getUnderwater`, `getOnlyUnderwater`, `isAmphibious`, `getPurchaseCost`, `getSoundRoot`, `isClass`, `isCastClass`),
//! the three lazy type-id caches (`getDirtType`, `getDinoDirtType`, `getTrashType`), the trick lookups (`getTrick`,
//! `setTrickAvailable`, `getShowItem`), `setIdleAnimation`, `setIdleAnimationWater`, `setAvailable`, the six anim symbol
//! getters (idle, slow, medium, fast, water idle, water move) and the six tank anim symbol getters (surf swim, sub idle,
//! surf idle, sub swim, dive, rise), the three resource loader forwards (`loadAnimations`,
//! `loadBSFunctions`, `loadIcons_noargs`) and the lifecycle (`ZTUnitType::ZTUnitType`, both destructors, `loadData`,
//! `createEntity`). The characteristic loaders are in `crate::ztunittype_config`. Each entry is at least 5 bytes in
//! vanilla, so retour can patch it.
//!
//! The anim symbol getters, `setAvailable` and `setIdleAnimationWater` are folded across the unit subclasses' vtables
//! (`setAvailable` also across the scenery ones): each reads only the object's own fields and virtuals.
//!
//! The constructor builds the two image-name strings and the trick list's head node through vanilla's own constructor and
//! `PoolAlloc`, and the destructor hands every buffer back the same way, so each block stays with the allocator that frees
//! it. A standalone fixture (see [`live_support`]) runs the real constructor and destructor over Rust-owned memory.
//! The `ZTAnimalType`, `ZTGuestType` and `ZTStaffType` ports call [`construct`] and [`destroy`] as their base step.
//!
//! The list image member at `+0x174` is an embedded object, not a `BFUnitType`: the constructor stores vtable `0x630c24`
//! and no image, and the destructor deletes the image at `+0x178` through its own virtual destructor (slot 0), then leaves
//! vtable `0x635830` in `+0x174`. The checked-in `ZTUnitType_~ZTUnitType_0.c` shows that step as a `BFUnitType` destructor
//! call; the `.asm` is authoritative.
//!
//! `isClass`, `isCastClass` and `getSoundRoot` are `BFUnitType`'s bodies with a redundant first step: `isClass` and
//! `isCastClass` test the class tag and then call `BFUnitType`'s own test, whose first step is that same tag test, and
//! `getSoundRoot` forwards to `BFUnitType::getSoundRoot`. The ports call the `BFUnitType` ports ([`crate::bfunittype`])
//! directly, so the type's own `getClass` stays a virtual call that a subclass override reaches.
//!
//! The type-id caches stay vanilla's own globals (`0x638730`, `0x638734`, `0x63cbd4`); only those three functions read them.
//! A lookup asks the world manager's `findTypes` (vtable `+0x14`) for class `"objects"`, category `"other"` and the type's
//! name, through vanilla-allocated strings and a pool-owned result vector, and caches the id only when exactly one type
//! came back (a failed lookup retries on the next call).
//!
//! The trick list (`+0x1ac`) is a pointer to a separately allocated dummy head node of a circular doubly linked list of
//! `0x84`-byte nodes: `+0` next, `+4` previous, and from `+8` a `ZTShowScriptItem` (`+4` available flag, `+6` trick id).
//! `getTrick` and `setTrickAvailable` only walk it and write the flag; the nodes stay vanilla's. `getTrickList`, which
//! copies the list, stays vanilla.
//!
//! ## Differences from vanilla
//! - `loadData`: vanilla returns `BFEntityType::loadData`'s result in `EAX`; the generated entry has no return, so the
//!   detour leaves `EAX` undefined. Every caller found ignores it.
//! - The destructors return `this`; vanilla's non-deleting one returns whatever the base destructor left in `EAX`, and
//!   every caller ignores it.
//! - The three type-id getters: with no world manager they return the cache as it stands (vanilla dereferences null).
//! - `isClass`: a null class object from the type's own `getClass` never matches (vanilla dereferences it), inherited
//!   from the `BFUnitType` port.
//! - `isAmphibious`: the return is a clean `0`/`1`; vanilla's is too.

use openzt_detour::generated::bfentitytype::LOAD_DATA as ENTITY_LOAD_DATA;
use openzt_detour::generated::poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE_N_20};
use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};
use openzt_detour::generated::ztui_general::UPDATE_DISPLAY_LISTS;
use openzt_detour::generated::ztunit::CONSTRUCTOR as ZTUNIT_CONSTRUCTOR;
use openzt_detour::generated::ztunittype::{
    CONSTRUCTOR, CREATE_ENTITY, DESTRUCTOR_0, DESTRUCTOR_1, GET_DINO_DIRT_TYPE, GET_DIRT_TYPE, GET_HELP_ID, GET_NAME_ID, GET_ONLY_UNDERWATER, GET_PURCHASE_COST,
    GET_SHOW_ITEM, GET_SOUND_ROOT, GET_SURFACE, GET_SWIMS, GET_TRASH_TYPE, GET_TRICK, GET_UNDERWATER, IS_AMPHIBIOUS, IS_CAST_CLASS, IS_CLASS, LOAD_DATA,
    SET_IDLE_ANIMATION, SET_TRICK_AVAILABLE, GET_DIVE_ANIM_SYMBOL, GET_FAST_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL_WATER,
    GET_MEDIUM_ANIM_SYMBOL, GET_MOVE_ANIM_SYMBOL_WATER, GET_RISE_ANIM_SYMBOL, GET_SLOW_ANIM_SYMBOL, GET_SUB_IDLE_ANIM_SYMBOL,
    GET_SUB_SWIM_ANIM_SYMBOL, GET_SURF_IDLE_ANIM_SYMBOL, GET_SURF_SWIM_ANIM_SYMBOL, LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_ICONS_NOARGS,
    SET_AVAILABLE, SET_IDLE_ANIMATION_WATER,
};
use openzt_detour_macro::detour_mod;
use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::error;

use crate::bfentitytype::ZTUnitType;
use crate::bfunittype::{
    bfunittype_offsets, construct as bfunit_construct, set_idle_animation as bfunit_set_idle_animation, get_sound_root as bfunit_get_sound_root, is_cast_class as bfunit_is_cast_class, is_class as bfunit_is_class,
};
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::VanillaString;
use crate::zthelicopter::{lazy_symbol, LazySymbol};
use crate::ztunit::UNIT_SIZE;

/// The addresses vanilla reads, as the decompiles show them: a change to [`ZTUnitType`] that moves a field fails the
/// build here.
const SWIMS: u32 = offset_of!(ZTUnitType, swims) as u32;
const SURFACE: u32 = offset_of!(ZTUnitType, surface) as u32;
const UNDERWATER: u32 = offset_of!(ZTUnitType, underwater) as u32;
const ONLY_UNDERWATER: u32 = offset_of!(ZTUnitType, only_underwater) as u32;

const _: () = {
    assert!(SWIMS == 0x17c && SURFACE == 0x17d && UNDERWATER == 0x17e && ONLY_UNDERWATER == 0x17f);
    assert!(bfunittype_offsets::PURCHASE_COST == 0x12c && bfunittype_offsets::NAME_ID == 0x130 && bfunittype_offsets::HELP_ID == 0x134);
};

/// `ZTUnitType::getNameID` (`0x401fb7`): the string id of the type's display name.
pub(crate) fn name_id(this: u32) -> u32 {
    get_from_memory(this + bfunittype_offsets::NAME_ID)
}

/// `ZTUnitType::getHelpID` (`0x4e1485`): the string id of the type's help text.
pub(crate) fn help_id(this: u32) -> u32 {
    get_from_memory(this + bfunittype_offsets::HELP_ID)
}

/// `ZTUnitType::getPurchaseCost` (`0x410f39`).
pub(crate) fn purchase_cost(this: u32) -> f32 {
    get_from_memory(this + bfunittype_offsets::PURCHASE_COST)
}

/// `ZTUnitType::getSwims` (`0x401fc1`): the raw flag byte.
pub(crate) fn swims(this: u32) -> u8 {
    get_from_memory(this + SWIMS)
}

/// `ZTUnitType::getSurface` (`0x402112`): the raw flag byte.
pub(crate) fn surface(this: u32) -> u8 {
    get_from_memory(this + SURFACE)
}

/// `ZTUnitType::getUnderwater` (`0x40fc58`): the raw flag byte.
pub(crate) fn underwater(this: u32) -> u8 {
    get_from_memory(this + UNDERWATER)
}

/// `ZTUnitType::getOnlyUnderwater` (`0x40f9a2`): the raw flag byte.
pub(crate) fn only_underwater(this: u32) -> u8 {
    get_from_memory(this + ONLY_UNDERWATER)
}

/// `ZTUnitType::isAmphibious` (`0x410e41`): whether the type goes underwater but not only underwater.
pub(crate) fn is_amphibious(this: u32) -> bool {
    underwater(this) != 0 && only_underwater(this) == 0
}

/// `ZTUnitType::getSoundRoot` (`0x430a08`): `BFUnitType`'s sound root written to `out`; returns `out`.
pub(crate) unsafe fn get_sound_root(this: u32, out: u32) -> u32 {
    unsafe { bfunit_get_sound_root(this, out) }
}

/// `ZTUnitType::isClass` (`0x4022a4`): whether the string object `name` is the class tag, or else the type's own class.
pub(crate) unsafe fn is_class(this: u32, name: u32) -> bool {
    unsafe { bfunit_is_class(this, name) }
}

/// `ZTUnitType::isCastClass` (`0x40f982`): whether `class` is the class-tag object, or else the object the type's own
/// `getClass` returns.
pub(crate) unsafe fn is_cast_class(this: u32, class: u32) -> bool {
    unsafe { bfunit_is_cast_class(this, class) }
}

/// Offsets inside a trick (the `ZTShowScriptItem` at `node + 8`) that vanilla reads and writes.
const TRICK_AVAILABLE: u32 = 4;
const TRICK_ID: u32 = 6;

/// `ZTUnitType::getTrick` (`0x4b933a`): the trick with id `id` in the type's trick list (the address `node + 8`), or `0`.
/// Vanilla compares the zero-extended `u16` id against the full `id`, so an `id` above `0xffff` never matches.
pub(crate) fn get_trick(this: u32, id: u32) -> u32 {
    let head: u32 = get_from_memory(this + offset_of!(ZTUnitType, trick_list) as u32);
    let mut node: u32 = get_from_memory(head);
    while node != head {
        let trick = node + 8;
        if u32::from(get_from_memory::<u16>(trick + TRICK_ID)) == id {
            return trick;
        }
        node = get_from_memory(node);
    }
    0
}

/// `ZTUnitType::setTrickAvailable` (`0x59b599`): sets the available flag of trick `id` and refreshes the show panel's
/// available-trick list; nothing happens when the type has no such trick.
pub(crate) unsafe fn set_trick_available(this: u32, id: u32, available: bool) {
    let trick = get_trick(this, id);
    if trick != 0 {
        save_to_memory::<u8>(trick + TRICK_AVAILABLE, available as u8);
        crate::ztui_panels::update_available_trick_list(this as *const i32 as u32);
    }
}

/// `ZTUnitType::getShowItem` (`0x5a263a`): the item of trick `trick` in the script of show-script id `script`, or `0`.
/// Vanilla passes `GLOBAL_ZTShowMgr` to `getScript` as `this`; the script store is Rust-owned and ignores it, and
/// `getScript` takes only the low 16 bits of `script`.
pub(crate) fn show_item(trick: u16, script: u32) -> u32 {
    let handle = crate::ztshow::script::get_script(script as u16);
    if handle == 0 {
        return 0;
    }
    crate::ztshow::script::get_item_by_trick_id(handle, trick)
}

/// `BFWorldMgr::findTypes` (vtable slot `+0x14`): `(world, out vector, class, category, name)`.
type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32) -> *const [u32; 3];
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;

/// The cache globals' RVAs, and the type name each one looks up (class `"objects"`, category `"other"`).
const DIRT_CACHE_RVA: u32 = 0x0023_8730;
const DINO_DIRT_CACHE_RVA: u32 = 0x0023_8734;
const TRASH_CACHE_RVA: u32 = 0x0023_cbd4;
const TYPE_CLASS: &[u8] = b"objects";
const TYPE_CATEGORY: &[u8] = b"other";
const DIRT_NAME: &[u8] = b"poo";
const DINO_DIRT_NAME: &[u8] = b"dinopoo";
const TRASH_NAME: &[u8] = b"trash";

/// Whether a result vector of `begin..end` holds exactly one four-byte element, the way vanilla tests it.
fn has_single_result(begin: u32, end: u32) -> bool {
    end.wrapping_sub(begin) & 0xffff_fffc == 4
}

/// The type id cached at `cache_rva`, looked up through `findTypes` and cached when the lookup finds exactly one type.
/// `0` while no lookup has succeeded.
fn cached_type_id(cache_rva: u32, name: &[u8]) -> i32 {
    let cache = get_module_base("zoo.exe") as u32 + cache_rva;
    let cached: i32 = get_from_memory(cache);
    if cached != 0 {
        return cached;
    }
    let world = globals().ztworldmgr_ptr() as u32;
    if world == 0 {
        return 0;
    }
    let (class, category, name) = (VanillaString::from_bytes(TYPE_CLASS), VanillaString::from_bytes(TYPE_CATEGORY), VanillaString::from_bytes(name));
    let mut found = PoolVec::four_byte_elements();
    let find_types = unsafe { virtual_method::<FindTypes>(world, WORLD_VTABLE_FIND_TYPES) };
    unsafe { find_types(world, found.out_pointer(), class.as_ptr(), category.as_ptr(), name.as_ptr()) };
    if has_single_result(found.begin(), found.end()) {
        save_to_memory::<i32>(cache, get_from_memory(found.begin()));
    }
    get_from_memory(cache)
}

/// `ZTUnitType::getDirtType` (`0x410438`): the dirt scenery type (`objects`/`other`/`poo`).
pub(crate) fn dirt_type() -> i32 {
    cached_type_id(DIRT_CACHE_RVA, DIRT_NAME)
}

/// `ZTUnitType::getDinoDirtType` (`0x41044c`): the dinosaur dirt scenery type (`objects`/`other`/`dinopoo`).
pub(crate) fn dino_dirt_type() -> i32 {
    cached_type_id(DINO_DIRT_CACHE_RVA, DINO_DIRT_NAME)
}

/// `ZTUnitType::getTrashType` (`0x52cfbe`): the trash scenery type (`objects`/`other`/`trash`).
pub(crate) fn trash_type() -> i32 {
    cached_type_id(TRASH_CACHE_RVA, TRASH_NAME)
}

/// `ZTUnitType`'s vtable (`0x62e404`).
const VTABLE_ZTUNITTYPE_RVA: u32 = 0x0022_e404;
/// The vtable stored at `+0x174` while the list image member is alive (`0x630c24`), and the one it ends with (`0x635830`).
const VTABLE_LIST_IMAGE_RVA: u32 = 0x0023_0c24;
const VTABLE_LIST_IMAGE_BASE_RVA: u32 = 0x0023_5830;

/// Initial capacity of the two image-name strings the constructor builds.
const STRING_CAPACITY: u32 = 8;
/// The three vectors' element size, and the `std::string` inside each element.
const VECTOR_ELEMENT_SIZE: u32 = 0x14;
const VECTOR_ELEMENT_STRING: u32 = 8;
/// A trick-list node (`operator_new`/`operator_delete` block): the six `std::string`s `getTrickList` copies.
const TRICK_NODE_SIZE: u32 = 0x84;
const TRICK_NODE_STRINGS: [u32; 6] = [0x78, 0x6c, 0x3c, 0x30, 0x24, 0x18];

const INFO_IMAGE_NAME: u32 = offset_of!(ZTUnitType, info_image_name) as u32;
const LIST_IMAGE_NAME: u32 = offset_of!(ZTUnitType, list_image_name) as u32;
const LIST_IMAGE_VTABLE: u32 = offset_of!(ZTUnitType, list_image_vtable) as u32;
const LIST_IMAGE: u32 = offset_of!(ZTUnitType, list_image) as u32;
const VECTORS: [u32; 3] = [
    offset_of!(ZTUnitType, unknown_vector_188) as u32,
    offset_of!(ZTUnitType, unknown_vector_194) as u32,
    offset_of!(ZTUnitType, unknown_vector_1a0) as u32,
];
const TRICK_LIST: u32 = offset_of!(ZTUnitType, trick_list) as u32;
const WATER_IDLE_ANIM: u32 = offset_of!(ZTUnitType, water_idle_anim) as u32;

const _: () = {
    assert!(INFO_IMAGE_NAME == 0x15c && LIST_IMAGE_NAME == 0x168 && LIST_IMAGE_VTABLE == 0x174 && LIST_IMAGE == 0x178);
    assert!(VECTORS[0] == 0x188 && VECTORS[1] == 0x194 && VECTORS[2] == 0x1a0 && TRICK_LIST == 0x1ac && WATER_IDLE_ANIM == 0x1b0);
};

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn write(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

/// An empty string of capacity 8 with its first byte cleared, constructed at `slot`.
pub(crate) fn construct_string(slot: u32) {
    crate::vanilla_string::construct_reserved(slot, STRING_CAPACITY);
    save_to_memory::<u8>(read(slot + 4), 0);
}

unsafe fn destroy_string(slot: u32) {
    crate::vanilla_string::free_buffer(slot);
}

/// Destroys the string of every element of the `{begin, end, capacity}` vector at `vector` and returns its `begin`.
unsafe fn destroy_vector_strings(vector: u32) -> u32 {
    let (begin, end) = (read(vector), read(vector + 4));
    let mut element = begin;
    while element != end {
        unsafe { destroy_string(element + VECTOR_ELEMENT_STRING) };
        element = element.wrapping_add(VECTOR_ELEMENT_SIZE);
    }
    begin
}

/// `ZTUnitType::ZTUnitType` (`0x4be558`): `BFUnitType`'s constructor over `this`, then the two image-name strings, the
/// list image member (vtable `0x630c24`, no image), three empty vectors, the trick list's head node (`0x84` bytes from
/// `PoolAlloc`, linked to itself) and the water idle animation. The `0x144..0x188` fields stay as the allocation held
/// them until `loadCharacteristics` sets them. Derived constructors overwrite the vtable afterwards. Returns `this`.
pub(crate) unsafe fn construct(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
    unsafe {
        bfunit_construct(this, type_name, subtype, config_path);
        construct_string(this + INFO_IMAGE_NAME);
        construct_string(this + LIST_IMAGE_NAME);
        write(this + LIST_IMAGE, 0);
        write(this + LIST_IMAGE_VTABLE, module_address(VTABLE_LIST_IMAGE_RVA));
        for vector in VECTORS {
            for word in 0..3 {
                write(this + vector + word * 4, 0);
            }
        }
        let head = POOL_ALLOCATE.original()(TRICK_NODE_SIZE) as u32;
        write(head, head);
        write(head + 4, head);
        write(this + TRICK_LIST, head);
        write(this, module_address(VTABLE_ZTUNITTYPE_RVA));
        write(this + WATER_IDLE_ANIM, 0);
    }
    this
}

/// Destroys every node of the trick list at `head` (six strings each, then the block) and frees the head node.
unsafe fn destroy_trick_list(head: u32) {
    let mut node = read(head);
    while node != head {
        let next = read(node);
        for string in TRICK_NODE_STRINGS {
            unsafe { destroy_string(node + string) };
        }
        unsafe { OPERATOR_DELETE.original()(node) };
        node = next;
    }
    if head != 0 {
        unsafe { OPERATOR_DELETE.original()(head) };
    }
}

/// `ZTUnitType::~ZTUnitType` (`0x500a69`): tears the type down without freeing it. The vtable is reset first, the trick
/// list and the three vectors go back to the allocators they came from, the list image member is deleted through its
/// own virtual destructor (slot 0), the two image-name strings are destroyed, and `BFUnitType`'s destructor finishes.
pub(crate) unsafe fn destroy(this: u32) {
    unsafe {
        write(this, module_address(VTABLE_ZTUNITTYPE_RVA));
        destroy_trick_list(read(this + TRICK_LIST));
        for vector in VECTORS.into_iter().rev() {
            let vector = this + vector;
            let begin = destroy_vector_strings(vector);
            let capacity = (read(vector + 8).wrapping_sub(begin) as i32) / VECTOR_ELEMENT_SIZE as i32;
            DEALLOCATE_N_20.original()(begin as *const u32, capacity);
        }

        write(this + LIST_IMAGE_VTABLE, module_address(VTABLE_LIST_IMAGE_RVA));
        let image = read(this + LIST_IMAGE);
        if image != 0 {
            let delete_image: unsafe extern "thiscall" fn(u32, u32) = virtual_method(image, 0);
            delete_image(image, 1);
            write(this + LIST_IMAGE, 0);
        }
        write(this + LIST_IMAGE_VTABLE, module_address(VTABLE_LIST_IMAGE_BASE_RVA));

        destroy_string(this + LIST_IMAGE_NAME);
        destroy_string(this + INFO_IMAGE_NAME);
        crate::bfunittype::destroy(this);
    }
}

/// `ZTUnitType::~ZTUnitType` scalar-deleting form (`0x615195`): destroys, then frees the object when bit 0 of `flags` is
/// set. Returns `this`.
pub(crate) unsafe fn destroy_and_delete(this: u32, flags: u8) -> u32 {
    unsafe {
        destroy(this);
        if flags & 1 != 0 {
            OPERATOR_DELETE.original()(this);
        }
    }
    this
}

/// `ZTUnitType::loadData` (`0x4bb628`): empties the three vectors (destroying each element's string, keeping the
/// buffers), then runs `BFEntityType::loadData`.
///
/// Vanilla returns `BFEntityType::loadData`'s result in `EAX`; the generated entry has no return, so the detour leaves
/// `EAX` undefined. Every caller found (`BFWorldMgr::addType`, `BFEntity::morph`, `BFEntity`'s type switch) is a vtable
/// call that ignores it.
pub(crate) unsafe fn load_data(this: u32) {
    for vector in VECTORS {
        let vector = this + vector;
        let begin = unsafe { destroy_vector_strings(vector) };
        write(vector + 4, begin);
    }
    unsafe { ENTITY_LOAD_DATA.hooked()(this as *const u32) };
}

/// `ZTUnitType::createEntity` (`0x6151b3`): a `ZTUnit` of this type, in vanilla's allocator. Null when the allocation
/// fails.
pub(crate) unsafe fn create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(UNIT_SIZE) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { ZTUNIT_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

/// The type's vtable slot `setIdleAnimationWater`.
const VTABLE_SET_IDLE_ANIMATION_WATER: u32 = 0xd0;

/// `ZTUnitType::setIdleAnimation` (`0x4b54ea`): `BFUnitType`'s step, then the water step through the type's vtable.
/// Both always run; the answer is the AND of their low bytes.
pub(crate) unsafe fn set_idle_animation(this: u32) -> bool {
    let base = unsafe { bfunit_set_idle_animation(this) };
    let set_water: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_SET_IDLE_ANIMATION_WATER) };
    let water = low_byte_bool(unsafe { set_water(this) });
    base & water
}

/// `ZTUnitType`'s own `"trot"` (medium), `"water_idle"` and `"swim"` (water move) strings. The idle, slow and fast
/// getters are `jmp`s to `BFUnitType`'s.
const MEDIUM_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0025_4b08, string_rva: 0x0025_4af8, text_rva: 0x0023_b11c, destructor: 0x0061_5294 };
const WATER_IDLE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_facc, string_rva: 0x0023_fac0, text_rva: 0x0024_1584, destructor: 0x0057_e8b7 };
const WATER_MOVE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_b0e8, string_rva: 0x0023_b0d8, text_rva: 0x0023_ba88, destructor: 0x0050_70ea };

/// `ZTUnitType`'s six static tank animation symbols: `"swimsurf"`, `"subidle"`, `"surfidle"`, `"swimsub"`, `"dive"`
/// and `"rise"`.
pub(crate) const SURF_SWIM_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_ae54, string_rva: 0x0023_ae48, text_rva: 0x0023_b8fc, destructor: 0x0058_8774 };
pub(crate) const SUB_IDLE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_aefc, string_rva: 0x0023_aef0, text_rva: 0x0023_ba80, destructor: 0x0058_8873 };
pub(crate) const SURF_IDLE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_aee8, string_rva: 0x0023_aed8, text_rva: 0x0023_b908, destructor: 0x0058_880d };
pub(crate) const SUB_SWIM_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_ae64, string_rva: 0x0023_ae58, text_rva: 0x0023_b914, destructor: 0x0058_87a7 };
pub(crate) const DIVE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_aeac, string_rva: 0x0023_aea0, text_rva: 0x0023_ae70, destructor: 0x0058_8840 };
pub(crate) const RISE_SYMBOL: LazySymbol = LazySymbol { guard_rva: 0x0023_aed0, string_rva: 0x0023_aec0, text_rva: 0x0023_ae78, destructor: 0x0058_87da };

/// `ZTUnitType::getMediumAnimSymbol` (`0x6151da`): the address of the symbol's string.
pub(crate) fn get_medium_anim_symbol() -> u32 {
    lazy_symbol(MEDIUM_SYMBOL)
}

/// `ZTUnitType::getIdleAnimSymbolWater` (`0x4b6365`).
pub(crate) fn get_idle_anim_symbol_water() -> u32 {
    lazy_symbol(WATER_IDLE_SYMBOL)
}

/// `ZTUnitType::getMoveAnimSymbolWater` (`0x412563`).
pub(crate) fn get_move_anim_symbol_water() -> u32 {
    lazy_symbol(WATER_MOVE_SYMBOL)
}

/// `ZTUnitType::getSurfSwimAnimSymbol` (`0x00492b83`).
pub(crate) fn get_surf_swim_anim_symbol() -> u32 {
    lazy_symbol(SURF_SWIM_SYMBOL)
}

/// `ZTUnitType::getSubIdleAnimSymbol` (`0x004930f9`).
pub(crate) fn get_sub_idle_anim_symbol() -> u32 {
    lazy_symbol(SUB_IDLE_SYMBOL)
}

/// `ZTUnitType::getSurfIdleAnimSymbol` (`0x004931a3`).
pub(crate) fn get_surf_idle_anim_symbol() -> u32 {
    lazy_symbol(SURF_IDLE_SYMBOL)
}

/// `ZTUnitType::getSubSwimAnimSymbol` (`0x00497323`).
pub(crate) fn get_sub_swim_anim_symbol() -> u32 {
    lazy_symbol(SUB_SWIM_SYMBOL)
}

/// `ZTUnitType::getDiveAnimSymbol` (`0x00497388`).
pub(crate) fn get_dive_anim_symbol() -> u32 {
    lazy_symbol(DIVE_SYMBOL)
}

/// `ZTUnitType::getRiseAnimSymbol` (`0x004973b5`).
pub(crate) fn get_rise_anim_symbol() -> u32 {
    lazy_symbol(RISE_SYMBOL)
}

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_IDLE_ANIM_SYMBOL_WATER: u32 = 0xb4;

/// `ZTUnitType::setIdleAnimationWater` (`0x4b5504`): a type that swims stores the animation named by its own water idle
/// symbol (vtable `+0xb4`). True for a type that does not swim; a failed lookup calls `getClass`, as vanilla does.
pub(crate) unsafe fn set_idle_animation_water(this: u32) -> bool {
    if swims(this) == 0 {
        return true;
    }
    let idle_symbol: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_IDLE_ANIM_SYMBOL_WATER) };
    let symbol = unsafe { idle_symbol(this) };
    let name = if symbol == 0 { 0 } else { read(symbol) };
    let anim = if name == 0 { 0 } else { unsafe { crate::bfentitytype::find_anim(this, name) } };
    if anim == 0 {
        let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
        unsafe { get_class(this) };
        return false;
    }
    write(this + WATER_IDLE_ANIM, anim);
    true
}

/// `ZTUnitType::setAvailable` (`0x40d3ac`): `BFEntityType`'s, then the object lists on screen are rebuilt.
pub(crate) unsafe fn set_available(this: u32, available: bool) {
    unsafe {
        crate::bfentitytype::set_available(this, available);
        crate::ztmapview::placement_preview::clear_unavailable_temp_entity();
        // `.hooked()` so that whatever is installed at the address runs.
        UPDATE_DISPLAY_LISTS.hooked()(this as *const u32);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, type_name: *const u32, subtype: *const i32, config_path: *const u8) -> *const u32 {
        unsafe { construct(this as u32, type_name as u32, subtype as u32, config_path as u32) as *const u32 }
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy_and_delete(this as u32, flags) as *const u32 }
    }

    #[detour(LOAD_DATA)]
    unsafe extern "thiscall" fn load_data_detour(this: *const u32) {
        unsafe { load_data(this as u32) }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(this as u32) as *const u32 }
    }

    #[detour(GET_NAME_ID)]
    unsafe extern "thiscall" fn get_name_id_detour(this: *const u32) -> u32 {
        name_id(this as u32)
    }

    #[detour(GET_HELP_ID)]
    unsafe extern "thiscall" fn get_help_id_detour(this: *const u32) -> u32 {
        help_id(this as u32)
    }

    #[detour(GET_SWIMS)]
    unsafe extern "thiscall" fn get_swims_detour(this: *const u32) -> u8 {
        swims(this as u32)
    }

    #[detour(GET_SURFACE)]
    unsafe extern "thiscall" fn get_surface_detour(this: *const u32) -> u8 {
        surface(this as u32)
    }

    #[detour(GET_UNDERWATER)]
    unsafe extern "thiscall" fn get_underwater_detour(this: *const u32) -> u8 {
        underwater(this as u32)
    }

    #[detour(GET_ONLY_UNDERWATER)]
    unsafe extern "thiscall" fn get_only_underwater_detour(this: *const u32) -> u8 {
        only_underwater(this as u32)
    }

    #[detour(IS_AMPHIBIOUS)]
    unsafe extern "thiscall" fn is_amphibious_detour(this: *const u32) -> u32 {
        is_amphibious(this as u32) as u32
    }

    #[detour(GET_PURCHASE_COST)]
    unsafe extern "thiscall" fn get_purchase_cost_detour(this: *const u32) -> f32 {
        purchase_cost(this as u32)
    }

    #[detour(GET_SOUND_ROOT)]
    unsafe extern "thiscall" fn get_sound_root_detour(this: *const u32, out: *const c_void) -> *const u32 {
        unsafe { get_sound_root(this as u32, out as u32) as *const u32 }
    }

    #[detour(IS_CLASS)]
    unsafe extern "thiscall" fn is_class_detour(this: *const u32, name: *const i8) -> u32 {
        unsafe { is_class(this as u32, name as u32) as u32 }
    }

    #[detour(IS_CAST_CLASS)]
    unsafe extern "thiscall" fn is_cast_class_detour(this: *const u32, class: *const i8) -> u32 {
        unsafe { is_cast_class(this as u32, class as u32) as u32 }
    }

    #[detour(GET_TRICK)]
    unsafe extern "thiscall" fn get_trick_detour(this: *const u32, id: u32) -> *const u32 {
        get_trick(this as u32, id) as *const u32
    }

    #[detour(SET_IDLE_ANIMATION)]
    unsafe extern "thiscall" fn set_idle_animation_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation(this as u32) as u32 }
    }

    #[detour(SET_TRICK_AVAILABLE)]
    unsafe extern "thiscall" fn set_trick_available_detour(this: *const u32, id: u32, available: bool) {
        unsafe { set_trick_available(this as u32, id, available) }
    }

    #[detour(GET_SHOW_ITEM)]
    unsafe extern "stdcall" fn get_show_item_detour(trick: u16, script: u32) -> u32 {
        show_item(trick, script)
    }

    #[detour(GET_DIRT_TYPE)]
    unsafe extern "stdcall" fn get_dirt_type_detour() -> i32 {
        dirt_type()
    }

    #[detour(GET_DINO_DIRT_TYPE)]
    unsafe extern "stdcall" fn get_dino_dirt_type_detour() -> i32 {
        dino_dirt_type()
    }

    #[detour(GET_TRASH_TYPE)]
    unsafe extern "stdcall" fn get_trash_type_detour() -> i32 {
        trash_type()
    }

    #[detour(SET_AVAILABLE)]
    unsafe extern "thiscall" fn set_available_detour(this: *const u32, available: bool) {
        unsafe { set_available(this as u32, available) }
    }

    #[detour(SET_IDLE_ANIMATION_WATER)]
    unsafe extern "thiscall" fn set_idle_animation_water_detour(this: *const u32) -> u32 {
        unsafe { set_idle_animation_water(this as u32) as u32 }
    }

    #[detour(GET_IDLE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SLOW_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_slow_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_slow_anim_symbol() as *const u32
    }

    #[detour(GET_MEDIUM_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_medium_anim_symbol_detour(_this: *const u32) -> *const u32 {
        get_medium_anim_symbol() as *const u32
    }

    #[detour(GET_FAST_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_fast_anim_symbol_detour(_this: *const u32) -> *const u32 {
        crate::bfunittype::get_fast_anim_symbol() as *const u32
    }

    #[detour(GET_IDLE_ANIM_SYMBOL_WATER)]
    unsafe extern "thiscall" fn get_idle_anim_symbol_water_detour(_this: *const u32) -> *const u32 {
        get_idle_anim_symbol_water() as *const u32
    }

    #[detour(GET_MOVE_ANIM_SYMBOL_WATER)]
    unsafe extern "thiscall" fn get_move_anim_symbol_water_detour(_this: *const u32) -> *const u32 {
        get_move_anim_symbol_water() as *const u32
    }

    #[detour(GET_SURF_SWIM_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_surf_swim_anim_symbol_detour() -> *const u32 {
        get_surf_swim_anim_symbol() as *const u32
    }

    #[detour(GET_SUB_IDLE_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_sub_idle_anim_symbol_detour() -> *const u32 {
        get_sub_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SURF_IDLE_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_surf_idle_anim_symbol_detour() -> *const u32 {
        get_surf_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SUB_SWIM_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_sub_swim_anim_symbol_detour() -> *const u32 {
        get_sub_swim_anim_symbol() as *const u32
    }

    #[detour(GET_DIVE_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_dive_anim_symbol_detour() -> *const u32 {
        get_dive_anim_symbol() as *const u32
    }

    #[detour(GET_RISE_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_rise_anim_symbol_detour() -> *const u32 {
        get_rise_anim_symbol() as *const u32
    }

    #[detour(LOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn load_animations_detour(this: *const u32) -> bool {
        unsafe { crate::bfunittype::load_animations(this as u32) }
    }

    #[detour(LOAD_BSFUNCTIONS)]
    unsafe extern "thiscall" fn load_bs_functions_detour(this: *const u32, out: *const u32, name: *const u32) -> bool {
        unsafe { crate::bfunittype::load_bs_functions(this as u32, out as u32, name as u32) }
    }

    #[detour(LOAD_ICONS_NOARGS)]
    unsafe extern "thiscall" fn load_icons_noargs_detour(this: *const u32) -> bool {
        unsafe { crate::bfunittype::load_icons_noargs(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, type_name: u32, subtype: u32, config_path: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, type_name as *const u32, subtype as *const i32, config_path as *const u8) as u32 }
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        /// Runs `body` with the constructor and non-deleting destructor detours switched off, so that vanilla's derived
        /// constructors, destructors and deleting forms chain into vanilla's.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable ZTUnitType constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable ZTUnitType destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable ZTUnitType constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable ZTUnitType destructor detour");
            }
            result
        }
        pub(crate) fn deleting_destructor(this: u32, flags: u8) -> u32 {
            unsafe { super::DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) as u32 }
        }
        pub(crate) fn load_data(this: u32) {
            unsafe { super::LOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_name_id(this: u32) -> u32 {
            unsafe { super::GET_NAME_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_help_id(this: u32) -> u32 {
            unsafe { super::GET_HELP_ID_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_swims(this: u32) -> u8 {
            unsafe { super::GET_SWIMS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_surface(this: u32) -> u8 {
            unsafe { super::GET_SURFACE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_underwater(this: u32) -> u8 {
            unsafe { super::GET_UNDERWATER_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_only_underwater(this: u32) -> u8 {
            unsafe { super::GET_ONLY_UNDERWATER_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_amphibious(this: u32) -> u32 {
            unsafe { super::IS_AMPHIBIOUS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_purchase_cost(this: u32) -> f32 {
            unsafe { super::GET_PURCHASE_COST_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sound_root(this: u32, out: u32) -> u32 {
            unsafe { super::GET_SOUND_ROOT_DETOUR.call(this as *const u32, out as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn is_class(this: u32, name: u32) -> u32 {
            unsafe { super::IS_CLASS_DETOUR.call(this as *const u32, name as *const i8) }
        }
        pub(crate) fn is_cast_class(this: u32, class: u32) -> u32 {
            unsafe { super::IS_CAST_CLASS_DETOUR.call(this as *const u32, class as *const i8) }
        }
        pub(crate) fn get_trick(this: u32, id: u32) -> u32 {
            unsafe { super::GET_TRICK_DETOUR.call(this as *const u32, id) as u32 }
        }
        pub(crate) fn set_idle_animation(this: u32) -> u32 {
            unsafe { super::SET_IDLE_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_trick_available(this: u32, id: u32, available: bool) {
            unsafe { super::SET_TRICK_AVAILABLE_DETOUR.call(this as *const u32, id, available) }
        }
        pub(crate) fn get_show_item(trick: u16, script: u32) -> u32 {
            unsafe { super::GET_SHOW_ITEM_DETOUR.call(trick, script) }
        }
        pub(crate) fn get_dirt_type() -> i32 {
            unsafe { super::GET_DIRT_TYPE_DETOUR.call() }
        }
        pub(crate) fn get_dino_dirt_type() -> i32 {
            unsafe { super::GET_DINO_DIRT_TYPE_DETOUR.call() }
        }
        pub(crate) fn get_trash_type() -> i32 {
            unsafe { super::GET_TRASH_TYPE_DETOUR.call() }
        }
    }
}

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztunittype detours: {e:?}");
    }
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::{
        ztanimaltype::{CONSTRUCTOR as ANIMAL_CONSTRUCTOR, DESTRUCTOR_0 as ANIMAL_DESTRUCTOR},
        ztguesttype::{CONSTRUCTOR as GUEST_CONSTRUCTOR, DESTRUCTOR_0 as GUEST_DESTRUCTOR},
        ztstafftype::{CONSTRUCTOR as STAFF_CONSTRUCTOR, DESTRUCTOR_0 as STAFF_DESTRUCTOR},
    };

    use crate::globals::get_module_base;
    use crate::vanilla_string::VanillaString;

    pub(crate) use super::detours::test_real as real;

    /// The addresses of the three cache globals, in `getDirtType`/`getDinoDirtType`/`getTrashType` order.
    pub(crate) fn cache_addresses() -> [u32; 3] {
        let base = get_module_base("zoo.exe") as u32;
        [base + super::DIRT_CACHE_RVA, base + super::DINO_DIRT_CACHE_RVA, base + super::TRASH_CACHE_RVA]
    }

    /// Whether [`init`] has run: a second check on the `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        super::INITIALISED.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    /// Words filled with this value follow the type's extent; a constructor or destructor that writes past it clobbers them.
    pub(crate) const GUARD_WORD: u32 = 0xc0de_c0de;
    const GUARD_WORDS: usize = 16;

    /// Which constructor a standalone type is built by.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum UnitTypeKind {
        Unit,
        Animal,
        Guest,
        Staff,
    }

    impl UnitTypeKind {
        pub(crate) const ALL: [UnitTypeKind; 4] = [UnitTypeKind::Unit, UnitTypeKind::Animal, UnitTypeKind::Guest, UnitTypeKind::Staff];

        /// Vtable RVA the kind's constructor installs.
        pub(crate) fn vtable_rva(self) -> u32 {
            match self {
                UnitTypeKind::Unit => 0x0022_e404,
                UnitTypeKind::Animal => 0x0023_0268,
                UnitTypeKind::Guest => 0x0022_e330,
                UnitTypeKind::Staff => 0x0022_e630,
            }
        }

        /// Bytes the constructor can write: the end of its last store, rounded up to a word. `ZTAnimalType` is allocated
        /// with `operator_new(0x49c)`; `ZTGuestType`'s last store is `+0x2e4`, `ZTStaffType`'s a `u16` at `+0x1f0`.
        pub(crate) fn extent(self) -> u32 {
            match self {
                UnitTypeKind::Unit => 0x1b4,
                UnitTypeKind::Animal => 0x49c,
                UnitTypeKind::Guest => 0x2e8,
                UnitTypeKind::Staff => 0x1f4,
            }
        }

        pub(crate) fn vtable(self) -> u32 {
            get_module_base("zoo.exe") as u32 + self.vtable_rva()
        }
    }

    /// A type built by its real constructor over Rust-owned memory of [`UnitTypeKind::extent`] bytes followed by guard words.
    pub(crate) struct StandaloneUnitType {
        kind: UnitTypeKind,
        words: Box<[u32]>,
    }

    impl StandaloneUnitType {
        pub(crate) fn kind(&self) -> UnitTypeKind {
            self.kind
        }

        pub(crate) fn address(&self) -> u32 {
            self.words.as_ptr() as u32
        }

        /// Whether every guard word past the extent still holds [`GUARD_WORD`].
        pub(crate) fn guard_intact(&self) -> bool {
            self.words[self.kind.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
        }
    }

    /// Rust-owned memory of `kind`'s extent set to `fill`, followed by guard words, with no constructor run over it.
    pub(crate) fn unbuilt_standalone_unit_type(kind: UnitTypeKind, fill: u32) -> StandaloneUnitType {
        let extent_words = kind.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        StandaloneUnitType { kind, words: words.into_boxed_slice() }
    }

    /// Builds a type of `kind` with vanilla's constructor, every word of its extent first set to `fill`. The derived
    /// kinds' constructors call the port of `ZTUnitType`'s own constructor for their base step.
    pub(crate) fn build_standalone_unit_type(kind: UnitTypeKind, fill: u32, type_name: &str, subtype: &str) -> StandaloneUnitType {
        let fixture = unbuilt_standalone_unit_type(kind, fill);

        let this = fixture.address() as *const u32;
        let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
        let path = [0u8];
        let (type_ptr, subtype_ptr) = (type_string.as_ptr(), subtype_string.as_ptr() as *const i32);
        let returned = unsafe {
            match kind {
                UnitTypeKind::Unit => real::constructor(this as u32, type_ptr as u32, subtype_ptr as u32, path.as_ptr() as u32) as *const u32,
                UnitTypeKind::Animal => ANIMAL_CONSTRUCTOR.vanilla()(this, type_ptr, subtype_ptr, path.as_ptr()),
                UnitTypeKind::Guest => GUEST_CONSTRUCTOR.vanilla()(this, type_ptr, subtype_ptr, path.as_ptr()),
                UnitTypeKind::Staff => STAFF_CONSTRUCTOR.vanilla()(this, type_ptr, subtype_ptr, path.as_ptr()),
            }
        };
        debug_assert_eq!(returned, this);
        fixture
    }

    /// Runs the kind's own vanilla destructor, which returns every pool buffer the constructor and any vanilla loader
    /// took, then frees the Rust-owned memory. Only types whose pool-owned parts were all allocated by vanilla qualify.
    /// Returns whether the guard words survived the destructor.
    pub(crate) fn destroy_standalone_unit_type(fixture: StandaloneUnitType) -> bool {
        let this = fixture.address() as *const u32;
        unsafe {
            match fixture.kind {
                UnitTypeKind::Unit => {
                    real::destructor(this as u32);
                    this
                }
                UnitTypeKind::Animal => ANIMAL_DESTRUCTOR.vanilla()(this),
                UnitTypeKind::Guest => GUEST_DESTRUCTOR.vanilla()(this),
                UnitTypeKind::Staff => STAFF_DESTRUCTOR.vanilla()(this),
            };
        }
        fixture.guard_intact()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_result_means_exactly_one_four_byte_element() {
        assert!(!has_single_result(0, 0));
        assert!(!has_single_result(0x1000, 0x1000));
        assert!(has_single_result(0x1000, 0x1004));
        assert!(has_single_result(0x1000, 0x1007));
        assert!(!has_single_result(0x1000, 0x1008));
    }
}
