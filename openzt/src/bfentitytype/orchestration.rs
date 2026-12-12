//! `BFEntityType`'s orchestration methods: `loadData`, `unloadData`, `unloadAnimations`, `unloadSounds`, `create` and
//! `createEntity`.
//!
//! Each calls overridable substeps through the type's vtable (subclasses such as `ZTStaffType`, `BFUnit` and
//! `ZTAnimalType` override the slots), so every substep here is real vtable dispatch rather than a fixed
//! `FunctionDef` address. The type is read and written in place at its vanilla offsets (style 1).
//!
//! The user-data block at `+0x78` is `operator_new(0x14)` from vanilla `loadUserData` and is freed with vanilla's
//! `operator_delete`; the entity from `createEntity` is allocated with vanilla's `operator_new` and later freed by
//! vanilla's deleting destructor.
//!
//! ## Differences from vanilla
//! - `create`: a null result from `createEntity` returns null without calling `init` (vanilla dereferences null). The
//!   entity serial counter is still incremented.
//! - `loadData`: the upper three bytes of the return are zero (vanilla leaves them undefined; every caller tests `AL`
//!   only).

use openzt_detour::generated::{
    bfentity::CONSTRUCTOR as BFENTITY_CONSTRUCTOR,
    bfentitytype::{CREATE, CREATE_ENTITY, LOAD_DATA, LOAD_USER_DATA, UNLOAD_ANIMATIONS, UNLOAD_DATA, UNLOAD_SOUNDS},
    msvc_std_basic_string::BASIC_STRING_0,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::base::BFEntityType;
use super::leaves::is_user_type;
use crate::bfentity::BFENTITY_SIZE;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{rb_tree_clear, walk_nodes, MAP_NODE_SIZE};

const ANIM_TABLE: u32 = std::mem::offset_of!(BFEntityType, anim_table) as u32;
const SOUND_TABLE: u32 = std::mem::offset_of!(BFEntityType, sound_table) as u32;
/// The `SNDSound*` value of a sound-table node.
const SOUND_NODE_VALUE: u32 = 0x14;
/// `SNDSound`'s unload slot; slot `+0x0` is its scalar-deleting destructor.
const SOUND_VTABLE_UNLOAD: u32 = 0x10;
const ELEMENTS: u32 = std::mem::offset_of!(BFEntityType, elements) as u32;
const USER_DATA: u32 = std::mem::offset_of!(BFEntityType, user_data) as u32;
const CONFIG_FILE: u32 = std::mem::offset_of!(BFEntityType, type_config_file) as u32;

const ELEMENT_STRIDE: u32 = 0x14;
const ELEMENT_STRING: u32 = 8;

/// `DAT_00638738`: the serial counter `BFEntity::init` copies into the entity.
const ENTITY_SERIAL_RVA: u32 = 0x0023_8738;

/// The load substeps in the order vanilla calls them (loadGlobalCharacteristics, loadCharacteristics, two base-class
/// `return true` stubs, loadAnimations, another stub, loadIcons, loadSounds).
const VTABLE_LOAD_STEPS: [u32; 8] = [0x70, 0x64, 0x6c, 0x74, 0x7c, 0x80, 0x88, 0x8c];
/// unloadAnimations, unloadIcons, unloadSounds.
const VTABLE_UNLOAD_STEPS: [u32; 3] = [0x94, 0x98, 0x9c];
const VTABLE_CREATE_ENTITY: u32 = 0x5c;
const VTABLE_ENTITY_INIT: u32 = 0x108;

unsafe fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// `BFEntityType::loadData` (`0x4b456c`): clears the element vector, then runs every load substep (none is skipped
/// when an earlier one fails), then loads the user data of a user type from the type's own config file.
pub(crate) unsafe fn load_data(this: u32) -> u32 {
    let begin = unsafe { read_u32(this + ELEMENTS) };
    let end = unsafe { read_u32(this + ELEMENTS + 4) };
    let mut element = begin;
    while element != end {
        unsafe { BASIC_STRING_0.original()((element + ELEMENT_STRING) as *const std::ffi::c_void) };
        element = element.wrapping_add(ELEMENT_STRIDE);
    }
    save_to_memory::<u32>(this + ELEMENTS + 4, begin);

    let mut result = 0xffu8;
    for offset in VTABLE_LOAD_STEPS {
        let step: unsafe extern "thiscall" fn(u32) -> u8 = unsafe { virtual_method(this, offset) };
        result &= unsafe { step(this) };
    }
    if unsafe { is_user_type(this) } {
        result &= unsafe { LOAD_USER_DATA.hooked()(this as *const u32, (this + CONFIG_FILE) as *const i32) } as u8;
    }
    result as u32
}

/// `BFEntityType::unloadData` (`0x5008bb`): runs the unload substeps, then frees the user-data block.
pub(crate) unsafe fn unload_data(this: u32) {
    for offset in VTABLE_UNLOAD_STEPS {
        let step: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(this, offset) };
        unsafe { step(this) };
    }
    let user_data = unsafe { read_u32(this + USER_DATA) };
    if user_data != 0 {
        unsafe { OPERATOR_DELETE.original()(user_data) };
        save_to_memory::<u32>(this + USER_DATA, 0);
    }
}

/// `BFEntityType::unloadAnimations` (`0x5008e7`): clears the animation table. Its keys and values are interned
/// pointers the table does not own, so only the nodes go back to `PoolAlloc`'s freelist.
pub(crate) unsafe fn unload_animations(this: u32) {
    rb_tree_clear(this + ANIM_TABLE, MAP_NODE_SIZE);
}

/// `BFEntityType::unloadSounds` (`0x5008fe`): every `SNDSound` in the sound table is unloaded (vtable `+0x10`) and
/// deleted through its own deleting destructor (vtable `+0x0`, flag 1), in key order, then the nodes are cleared.
/// The sounds are vanilla objects, so vanilla's own destructor frees them.
pub(crate) unsafe fn unload_sounds(this: u32) {
    let head = unsafe { read_u32(this + SOUND_TABLE) };
    let sounds: Vec<u32> = walk_nodes(head).map(|node| unsafe { read_u32(node + SOUND_NODE_VALUE) }).filter(|&sound| sound != 0).collect();
    for sound in sounds {
        let unload: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(sound, SOUND_VTABLE_UNLOAD) };
        let delete: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(sound, 0) };
        unsafe {
            unload(sound);
            delete(sound, 1);
        }
    }
    rb_tree_clear(this + SOUND_TABLE, MAP_NODE_SIZE);
}

/// `BFEntityType::create` (`0x412669`): bumps the entity serial counter, makes the entity through the type's own
/// `createEntity` (vtable `+0x5c`) and initialises it through the entity's own `init` (vtable `+0x108`).
pub(crate) unsafe fn create(this: u32, flag: bool) -> u32 {
    let counter = get_module_base("zoo.exe") as u32 + ENTITY_SERIAL_RVA;
    save_to_memory::<u32>(counter, get_from_memory::<u32>(counter).wrapping_add(1));

    let create_entity: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_CREATE_ENTITY) };
    let entity = unsafe { create_entity(this) };
    if entity == 0 {
        return 0;
    }
    let init: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(entity, VTABLE_ENTITY_INIT) };
    unsafe { init(entity, flag as u32) };
    entity
}

/// `BFEntityType::createEntity` (`0x5fe1c8`): a `BFEntity` built through the ported constructor.
pub(crate) unsafe fn create_entity(this: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(BFENTITY_SIZE as u32) } as u32;
    if memory == 0 {
        return 0;
    }
    unsafe { BFENTITY_CONSTRUCTOR.hooked()(memory as *const u32, this) as u32 }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(LOAD_DATA)]
    unsafe extern "thiscall" fn load_data_detour(this: *const u32) -> u32 {
        unsafe { load_data(this as u32) }
    }

    #[detour(UNLOAD_DATA)]
    unsafe extern "thiscall" fn unload_data_detour(this: *const u32) {
        unsafe { unload_data(this as u32) }
    }

    #[detour(UNLOAD_ANIMATIONS)]
    unsafe extern "thiscall" fn unload_animations_detour(this: *const u32) {
        unsafe { unload_animations(this as u32) }
    }

    #[detour(UNLOAD_SOUNDS)]
    unsafe extern "thiscall" fn unload_sounds_detour(this: *const u32) {
        unsafe { unload_sounds(this as u32) }
    }

    #[detour(CREATE)]
    unsafe extern "thiscall" fn create_detour(this: *const u32, flag: bool) -> *const i32 {
        unsafe { create(this as u32, flag) as *const i32 }
    }

    #[detour(CREATE_ENTITY)]
    unsafe extern "thiscall" fn create_entity_detour(this: *const u32) -> *const u32 {
        unsafe { create_entity(this as u32) as *const u32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn load_data(this: u32) -> u32 {
            unsafe { super::LOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn unload_data(this: u32) {
            unsafe { super::UNLOAD_DATA_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn unload_animations(this: u32) {
            unsafe { super::UNLOAD_ANIMATIONS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn unload_sounds(this: u32) {
            unsafe { super::UNLOAD_SOUNDS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn create(this: u32, flag: bool) -> u32 {
            unsafe { super::CREATE_DETOUR.call(this as *const u32, flag) as u32 }
        }
        pub(crate) fn create_entity(this: u32) -> u32 {
            unsafe { super::CREATE_ENTITY_DETOUR.call(this as *const u32) as u32 }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentitytype orchestration detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
