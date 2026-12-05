// Auto-generated typed vtable layouts for Zoo Tycoon (rust_struct_exporter.py)
// Generated from Ghidra memory + confirmed vtable structs; do not edit manually.

#![allow(clippy::type_complexity)]
#![allow(unused_imports)]

use std::mem::{offset_of, size_of};
use core::ffi::c_void;
use windows::Win32::Foundation::FILETIME;
use glam::i32::IVec3;

/// BFEntityType, 41 slots.
#[repr(C)]
pub struct BFEntityTypeVtable {
    pub num_icons: unsafe extern "thiscall" fn(*const u32) -> i32,   // +0x00
    pub slot_0x04: u32,   // unresolved
    pub slot_0x08: u32,   // unresolved
    pub destructor: unsafe extern "thiscall" fn(*const u32, u8) -> *const i32,   // +0x0c
    pub slot_0x10: u32,   // unresolved
    pub slot_0x14: u32,   // unresolved
    pub slot_0x18: u32,   // unresolved
    pub is_cast_class: unsafe extern "thiscall" fn(*const u32, *const i8) -> u32,   // +0x1c
    pub slot_0x20: u32,   // unresolved
    pub create: unsafe extern "thiscall" fn(*const u32, bool) -> *const i32,   // +0x24
    pub slot_0x28: u32,   // unresolved
    pub slot_0x2c: u32,   // unresolved
    pub get_animations_ai_file: unsafe extern "thiscall" fn(*const u32) -> *const u32,   // +0x30
    pub slot_0x34: u32,   // unresolved
    pub load_bs_functions: unsafe extern "thiscall" fn(*const u32, *const u32, *const u32) -> u32,   // +0x38
    pub set_available: unsafe extern "thiscall" fn(*const u32, bool),   // +0x3c
    pub is_walkable_by: unsafe extern "thiscall" fn(*const u32, *const u32) -> u32,   // +0x40
    pub slot_0x44: u32,   // unresolved
    pub slot_0x48: u32,   // unresolved
    pub change_characteristic: unsafe extern "thiscall" fn(*const u32, i32, i32, u32),   // +0x4c
    pub get_num_thoughts: unsafe extern "thiscall" fn(*const u32) -> i32,   // +0x50
    pub get_random_thought: unsafe extern "thiscall" fn(*const u32) -> u32,   // +0x54
    pub slot_0x58: u32,   // unresolved
    pub slot_0x5c: u32,   // unresolved
    pub slot_0x60: u32,   // unresolved
    pub slot_0x64: u32,   // unresolved
    pub slot_0x68: u32,   // unresolved
    pub slot_0x6c: u32,   // unresolved
    pub slot_0x70: u32,   // unresolved
    pub load_ai_prefs: unsafe extern "thiscall" fn(*const u32) -> u32,   // +0x74
    pub validate_ai_file: unsafe extern "thiscall" fn(*const u32) -> u32,   // +0x78
    pub slot_0x7c: u32,   // unresolved
    pub set_idle_animation: unsafe extern "thiscall" fn(*const u32) -> u32,   // +0x80
    pub load_icons: unsafe extern "thiscall" fn(*const u32, *const u32) -> u32,   // +0x84
    pub slot_0x88: u32,   // unresolved
    pub slot_0x8c: u32,   // unresolved
    pub unload_data: unsafe extern "thiscall" fn(*const u32),   // +0x90
    pub unload_animations: unsafe extern "thiscall" fn(*const u32),   // +0x94
    pub slot_0x98: u32,   // unresolved
    pub unload_sounds: unsafe extern "thiscall" fn(*const u32),   // +0x9c
    pub slot_0xa0: u32,   // unresolved
}
const _: () = assert!(size_of::<BFEntityTypeVtable>() == 0xa4);
const _: () = assert!(offset_of!(BFEntityTypeVtable, num_icons) == 0x0);
const _: () = assert!(offset_of!(BFEntityTypeVtable, destructor) == 0xc);
const _: () = assert!(offset_of!(BFEntityTypeVtable, is_cast_class) == 0x1c);
const _: () = assert!(offset_of!(BFEntityTypeVtable, create) == 0x24);
const _: () = assert!(offset_of!(BFEntityTypeVtable, get_animations_ai_file) == 0x30);
const _: () = assert!(offset_of!(BFEntityTypeVtable, load_bs_functions) == 0x38);
const _: () = assert!(offset_of!(BFEntityTypeVtable, set_available) == 0x3c);
const _: () = assert!(offset_of!(BFEntityTypeVtable, is_walkable_by) == 0x40);
const _: () = assert!(offset_of!(BFEntityTypeVtable, change_characteristic) == 0x4c);
const _: () = assert!(offset_of!(BFEntityTypeVtable, get_num_thoughts) == 0x50);
const _: () = assert!(offset_of!(BFEntityTypeVtable, get_random_thought) == 0x54);
const _: () = assert!(offset_of!(BFEntityTypeVtable, load_ai_prefs) == 0x74);
const _: () = assert!(offset_of!(BFEntityTypeVtable, validate_ai_file) == 0x78);
const _: () = assert!(offset_of!(BFEntityTypeVtable, set_idle_animation) == 0x80);
const _: () = assert!(offset_of!(BFEntityTypeVtable, load_icons) == 0x84);
const _: () = assert!(offset_of!(BFEntityTypeVtable, unload_data) == 0x90);
const _: () = assert!(offset_of!(BFEntityTypeVtable, unload_animations) == 0x94);
const _: () = assert!(offset_of!(BFEntityTypeVtable, unload_sounds) == 0x9c);
pub const BF_ENTITY_TYPE_VTABLE: u32 = 0x0062e28c;

/// BFOverlayType, 41 slots. Adds no slots over BFEntityType; reuses its layout.
pub type BFOverlayTypeVtable = BFEntityTypeVtable;
pub const BF_OVERLAY_TYPE_VTABLE: u32 = 0x0062e58c;

/// BFUnitType, 45 slots.
#[repr(C)]
pub struct BFUnitTypeVtable {
    pub base: BFEntityTypeVtable,   // +0x00
    pub slot_0xa4: u32,   // unresolved
    pub slot_0xa8: u32,   // unresolved
    pub slot_0xac: u32,   // unresolved
    pub slot_0xb0: u32,   // unresolved
}
const _: () = assert!(size_of::<BFUnitTypeVtable>() == 0xb4);
pub const BF_UNIT_TYPE_VTABLE: u32 = 0x0062e4d8;

/// ZTSceneryType, 42 slots.
#[repr(C)]
pub struct ZTSceneryTypeVtable {
    pub base: BFEntityTypeVtable,   // +0x00
    pub get_purchase_cost: unsafe extern "thiscall" fn(*const u32) -> f32,   // +0xa4
}
const _: () = assert!(size_of::<ZTSceneryTypeVtable>() == 0xa8);
const _: () = assert!(offset_of!(ZTSceneryTypeVtable, get_purchase_cost) == 0xa4);
pub const ZT_SCENERY_TYPE_VTABLE: u32 = 0x006303f4;

/// ZTAmbientType, 41 slots. Adds no slots over BFOverlayType; reuses its layout.
pub type ZTAmbientTypeVtable = BFOverlayTypeVtable;
pub const ZT_AMBIENT_TYPE_VTABLE: u32 = 0x0062e1e8;

/// ZTUnitType, 53 slots.
#[repr(C)]
pub struct ZTUnitTypeVtable {
    pub base: BFUnitTypeVtable,   // +0x00
    pub slot_0xb4: u32,   // unresolved
    pub slot_0xb8: u32,   // unresolved
    pub get_purchase_cost: unsafe extern "thiscall" fn(*const u32) -> f32,   // +0xbc
    pub slot_0xc0: u32,   // unresolved
    pub slot_0xc4: u32,   // unresolved
    pub slot_0xc8: u32,   // unresolved
    pub slot_0xcc: u32,   // unresolved
    pub slot_0xd0: u32,   // unresolved
}
const _: () = assert!(size_of::<ZTUnitTypeVtable>() == 0xd4);
const _: () = assert!(offset_of!(ZTUnitTypeVtable, get_purchase_cost) == 0xbc);
pub const ZT_UNIT_TYPE_VTABLE: u32 = 0x0062e404;

/// ZTBuildingType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTBuildingTypeVtable = ZTSceneryTypeVtable;
pub const ZT_BUILDING_TYPE_VTABLE: u32 = 0x006307e4;

/// ZTFenceType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTFenceTypeVtable = ZTSceneryTypeVtable;
pub const ZT_FENCE_TYPE_VTABLE: u32 = 0x0063034c;

/// ZTFoodType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTFoodTypeVtable = ZTSceneryTypeVtable;
pub const ZT_FOOD_TYPE_VTABLE: u32 = 0x00630544;

/// ZTPathType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTPathTypeVtable = ZTSceneryTypeVtable;
pub const ZT_PATH_TYPE_VTABLE: u32 = 0x0063049c;

/// ZTRubbleType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTRubbleTypeVtable = ZTSceneryTypeVtable;
pub const ZT_RUBBLE_TYPE_VTABLE: u32 = 0x0063073c;

/// ZTTankFilterType, 42 slots. Adds no slots over ZTSceneryType; reuses its layout.
pub type ZTTankFilterTypeVtable = ZTSceneryTypeVtable;
pub const ZT_TANK_FILTER_TYPE_VTABLE: u32 = 0x00630694;

/// ZTAnimalType, 57 slots.
#[repr(C)]
pub struct ZTAnimalTypeVtable {
    pub base: ZTUnitTypeVtable,   // +0x00
    pub slot_0xd4: u32,   // unresolved
    pub slot_0xd8: u32,   // unresolved
    pub slot_0xdc: u32,   // unresolved
    pub slot_0xe0: u32,   // unresolved
}
const _: () = assert!(size_of::<ZTAnimalTypeVtable>() == 0xe4);
pub const ZT_ANIMAL_TYPE_VTABLE: u32 = 0x00630268;

/// ZTGuestType, 53 slots. Adds no slots over ZTUnitType; reuses its layout.
pub type ZTGuestTypeVtable = ZTUnitTypeVtable;
pub const ZT_GUEST_TYPE_VTABLE: u32 = 0x0062e330;

/// ZTStaffType, 53 slots. Adds no slots over ZTUnitType; reuses its layout.
pub type ZTStaffTypeVtable = ZTUnitTypeVtable;
pub const ZT_STAFF_TYPE_VTABLE: u32 = 0x0062e630;

/// ZTTankWallType, 42 slots. Adds no slots over ZTFenceType; reuses its layout.
pub type ZTTankWallTypeVtable = ZTFenceTypeVtable;
pub const ZT_TANK_WALL_TYPE_VTABLE: u32 = 0x006305ec;

/// ZTGuideType, 53 slots. Adds no slots over ZTStaffType; reuses its layout.
pub type ZTGuideTypeVtable = ZTStaffTypeVtable;
pub const ZT_GUIDE_TYPE_VTABLE: u32 = 0x0062e8ac;

/// ZTHelicopterType, 53 slots. Adds no slots over ZTStaffType; reuses its layout.
pub type ZTHelicopterTypeVtable = ZTStaffTypeVtable;
pub const ZT_HELICOPTER_TYPE_VTABLE: u32 = 0x0062e980;

/// ZTKeeperType, 53 slots. Adds no slots over ZTStaffType; reuses its layout.
pub type ZTKeeperTypeVtable = ZTStaffTypeVtable;
pub const ZT_KEEPER_TYPE_VTABLE: u32 = 0x0062e7d8;

/// ZTMaintType, 53 slots. Adds no slots over ZTStaffType; reuses its layout.
pub type ZTMaintTypeVtable = ZTStaffTypeVtable;
pub const ZT_MAINT_TYPE_VTABLE: u32 = 0x0062e704;
