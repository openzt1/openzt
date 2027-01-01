//! `BFOverlay`, the direct subclass of `BFEntity` for the things that sit on the map without occupying it (`ZTAmbient`
//! derives from it). An instance is `0x154` bytes: it adds no fields to `BFEntity`, so it keeps vanilla's layout and is
//! built in place.
//!
//! ## Behaviour
//! - The constructor and destructor are `BFEntity`'s plus the vtable (`0x62d5d0`).
//! - `save` and `load` run `BFEntity`'s and answer `true` whatever it returned.
//! - `init` is `0x412999`, shared with `ZTScenery` (the linker merged the bodies): `ztscenery::init_scenery`.
//! - `addToMap` names an entity that still carries the default name, then registers it with the map's shadow set
//!   (`BFMap::addShadow`) and overlay list (`BFMap::addOverlay`, `0x4fc42e`). `removeFromMap` ignores its argument and
//!   removes it from the overlay list (`0x420594`) and then the shadow set (`0x4204bd`).
//!
//! The map's overlay list (`+0x64`) and shadow set (`+0x68`) are `BFMap`'s; `bfmap.rs` edits them.
//!
//! ## Differences from vanilla
//! A missing world manager is skipped where vanilla faults.

use openzt_detour::generated::{
    bfoverlay::{ADD_TO_MAP, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, LOAD, REMOVE_FROM_MAP, SAVE},
    standalone::OPERATOR_DELETE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{construct_entity, destroy_entity, geometry::world_map, load_entity, save_entity},
    util::{save_to_memory, virtual_method},
    vanilla_string::{c_string_bytes, object_bytes},
};

pub(crate) const VTABLE_BFOVERLAY: u32 = 0x0062_d5d0;
pub(crate) const BFOVERLAY_SIZE: usize = 0x154;

/// The vanilla layout of a `BFOverlay`: no fields past `BFEntity`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct BFOverlayLayout {
    entity: crate::ztworld::entity::BFEntity,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<BFOverlayLayout>() == 0x154);
};

const NAME: u32 = crate::bfentity::NAME;
/// `DAT_00638084`: the default name `addToMap` replaces.
const DEFAULT_NAME: u32 = 0x0063_8084;
const VTABLE_CREATE_NAME: u32 = 0x20;

/// `BFOverlay::BFOverlay` (`0x4fc391`): the `BFEntity` constructor, then the `BFOverlay` vtable.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { construct_entity(this, entity_type) };
    save_to_memory(this, VTABLE_BFOVERLAY);
}

/// `BFOverlay::~BFOverlay` (`0x420589`): restores the `BFOverlay` vtable and runs the `BFEntity` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_BFOVERLAY);
    unsafe { destroy_entity(this) };
}

/// `BFOverlay::save` (`0x47a7ee`): `BFEntity::save`, whose result is ignored.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe { save_entity(this, file) };
    true
}

/// `BFOverlay::load` (`0x45024d`): `BFEntity::load`, whose result is ignored.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe { load_entity(this, file, version) };
    true
}

/// `BFOverlay::addToMap` (`0x4fc3cd`): gives an entity still carrying the default name a real one (`createName`), then adds
/// it to the map's shadow set and overlay list. False when either refuses it.
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    unsafe {
        if object_bytes(this + NAME) == c_string_bytes(DEFAULT_NAME) {
            let create_name: unsafe extern "thiscall" fn(u32) = virtual_method(this, VTABLE_CREATE_NAME);
            create_name(this);
        }
        let Some(map) = world_map() else { return false };
        crate::bfmap::add_shadow(map, this) && crate::bfmap::add_overlay(map, this)
    }
}

/// `BFOverlay::removeFromMap` (`0x420565`): removes the entity from the map's overlay list, then its shadow set.
pub(crate) unsafe fn remove_from_map(this: u32) {
    let Some(map) = world_map() else { return };
    crate::bfmap::remove_overlay(map, this);
    crate::bfmap::remove_shadow(map, this);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: u32) -> *const u32 {
        unsafe { construct(this as u32, entity_type) };
        this
    }

    /// Callers ignore `EAX`.
    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load(this as u32, file as *const u8, version) }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, _flag: bool) {
        unsafe { remove_from_map(this as u32) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { super::ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const u32, false) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfoverlay detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
