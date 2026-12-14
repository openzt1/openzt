use core::fmt;
use num_enum::FromPrimitive;
use openzt_detour_macro::detour_mod;
use tracing::info;

use crate::bfentity::geometry;
use crate::bfentitytype::{BFEntityType, ZTAnimalType, ZTEntityTypeClass, ZTSceneryType, ZTUnitType, zt_entity_type_class_is};
use crate::globals::globals;
use crate::util::{get_from_memory, ref_from_memory, MemAddr};
use crate::zthabitatmgr::ZTTankExhibit;
use glam::i32::IVec3;
use crate::ztworldmgr::{BFEntity, ZTAnimal};
// use crate::{
//     util::get_from_memory,
// };

// 0049ccc3
// void __thiscall BFUIMgr::displayMessage(void *this,uint param_1,int param_2,BFTile *param_3,BFEntity *param_4,bool param_5, bool param_6)

// #[derive(Debug, PartialEq, Eq, FromPrimitive, Clone)]
// #[repr(u32)]
// pub enum ZTEntityTypeClass {
//     Animal = 0x630268,
//     Ambient = 0x62e1e8,
//     Guest = 0x62e330,
//     Fences = 0x63034c,
//     TourGuide = 0x62e8ac,
//     Building = 0x6307e4,
//     Scenery = 0x6303f4,
//     Food = 0x630544,
//     TankFilter = 0x630694,
//     Path = 0x63049c,
//     Rubble = 0x63073c,
//     TankWall = 0x6305ec,
//     Keeper = 0x62e7d8,
//     MaintenanceWorker = 0x62e704,
//     Drt = 0x62e980,
//     #[num_enum(default)]
//     Unknown = 0x0,
// }

// TODO: Impl Store for this, create own macro that ignores the padding OR type alias for the padding with a nop impl of Store
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct BFTile {
    /// Pointer to the sentinel node of this tile's own occupant list - the exact same
    /// [`crate::zthabitatmgr::TileListNode`] shape/pool `ZTHabitat::owned_tiles_ptr` (`+0x40`) uses, one
    /// level more nested ("everything currently standing on this tile" vs. "every tile a habitat owns").
    /// Confirmed directly against `ZTHabitat_resetUnitAI.asm` (`MOV EAX, dword ptr [EDI]` where `EDI` is
    /// the tile pointer, then walked identically to `owned_tiles_ptr`, calling vtable slot `+0x100` on
    /// each occupant's own payload) - see `ZTHabitat::reset_unit_ai`.
    pub(crate) unit_list_ptr: u32,
    /// The first three of the tile's four entity slots (`0x4..0x10`): the entities standing on its quadrants, one word
    /// each; the fourth is [`Self::entity_ptr`].
    pub(crate) quadrant_entities: [u32; 3],
    pub entity_ptr: u32, // 0x10 Pointer to the entity on this tile, if any
    pub north_fence: u32, // 0x14 Change to &ZTFence when that type exists
    pub east_fence: u32,  // 0x18
    pub south_fence: u32, // 0x1c
    pub west_fence: u32,  // 0x20
    padding_2: [u8; 0x34 - 0x24],
    pub pos: IVec3, // 0x034 + 0xc
    padding_3: [u8; 0x40],
    unknown_byte_1: u8,     // 0x080
    pub unknown_byte_2: u8, // 0x081
    /// `0x082`: two bits per edge direction, the cliff state the unit methods test.
    pub(crate) cliff_bits: u8,
    /// `0x083`: bits `0x3` mark water, bit `0x8` a walkable tile.
    pub(crate) terrain_flags: u8,
    unknown_byte_5: u8,     // 0x084
    /// `0x085`: bit `0x20` marks a ramp / tank tile.
    pub(crate) habitat_flags: u8,
    padding_4: [u8; 0x6],   // Full size 0x8c
}

const _: () = assert!(std::mem::size_of::<BFTile>() == 0x8c);
const _: () = assert!(std::mem::offset_of!(BFTile, entity_ptr) == 0x10);
const _: () = assert!(std::mem::offset_of!(BFTile, north_fence) == 0x14);
const _: () = assert!(std::mem::offset_of!(BFTile, pos) == 0x34);
const _: () = assert!(std::mem::offset_of!(BFTile, cliff_bits) == 0x82);
const _: () = assert!(std::mem::offset_of!(BFTile, terrain_flags) == 0x83);
const _: () = assert!(std::mem::offset_of!(BFTile, habitat_flags) == 0x85);

impl PartialEq for BFTile {
    fn eq(&self, other: &Self) -> bool {
        self.pos.x == other.pos.x && self.pos.y == other.pos.y
    }
}

impl fmt::Display for BFTile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BFTile {{ x: {}, y: {} }}", self.pos.x, self.pos.y)
    }
}

impl BFTile {
    pub fn new(pos: IVec3, unknown_byte_2: u8) -> Self {
        BFTile {
            unit_list_ptr: 0,
            quadrant_entities: [0; 3],
            entity_ptr: 0,
            north_fence: 0,
            east_fence: 0,
            south_fence: 0,
            west_fence: 0,
            padding_2: [0; 0x10],
            pos,
            padding_3: [0; 0x40],
            unknown_byte_1: 0,
            unknown_byte_2,
            cliff_bits: 0,
            terrain_flags: 0,
            unknown_byte_5: 0,
            habitat_flags: 0,
            padding_4: [0; 0x6],
        }
    }

    pub fn get_local_elevation(&self, pos: IVec3) -> i32 {
        // Helper function to perform integer division by 64
        // Equivalent to: 16 * val / 64
        fn scale_and_divide(val: i32) -> i32 {
            16 * val / 64
        }

        // Helper function for negative scaling with proper rounding
        // Equivalent to: ((((-16 * val) >> 31) & 0x3F) - 16 * val) >> 6
        fn negative_scale_and_divide(val: i32) -> i32 {
            let neg_scaled = -16 * val;
            ((neg_scaled >> 31) & (0x3f + neg_scaled)) >> 6
        }

        let x = pos.x;
        let y = pos.y;

        match self.unknown_byte_2 {
            0x1 => {
                if 64 - x > y {
                    // LABEL_12: return 16 * (-x) / 64 - 16 * y / 64
                    scale_and_divide(-x) - scale_and_divide(y)
                } else {
                    -16
                }
            }

            0x4 => {
                if x >= y {
                    0
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x5 => negative_scale_and_divide(x),

            0x10 => {
                if 64 - x >= y {
                    0
                } else {
                    scale_and_divide(y) + scale_and_divide(x) - 16
                }
            }

            0x11 => {
                if 64 - x <= y {
                    scale_and_divide(y) + scale_and_divide(x) - 32
                } else {
                    // LABEL_12: return 16 * (-x) / 64 - 16 * y / 64
                    scale_and_divide(-x) - scale_and_divide(y)
                }
            }

            0x14 => scale_and_divide(y),

            0x15 => {
                if x <= y {
                    0
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x19 => scale_and_divide(y) - scale_and_divide(x),

            0x40 => {
                if x <= y {
                    0
                } else {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                }
            }

            0x41 => negative_scale_and_divide(y),

            0x44 => {
                if x >= y {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                } else {
                    scale_and_divide(y) - scale_and_divide(x)
                }
            }

            0x45 => {
                if 64 - x >= y {
                    0
                } else {
                    negative_scale_and_divide(x) - scale_and_divide(y) + 16
                }
            }

            0x46 => scale_and_divide(-x) - scale_and_divide(y),

            0x50 => scale_and_divide(x),

            0x51 => {
                if x >= y {
                    0
                } else {
                    // LABEL_17: return 16 * x / 64 - 16 * y / 64
                    scale_and_divide(x) - scale_and_divide(y)
                }
            }

            0x54 => {
                if 64 - x > y {
                    scale_and_divide(x) + scale_and_divide(y)
                } else {
                    16
                }
            }

            0x64 => scale_and_divide(x) + scale_and_divide(y), // Note: was 100 in original, but 0x64 = 100

            0x91 => scale_and_divide(x) - scale_and_divide(y),

            _ => 0,
        }
    }
}

#[detour_mod]
pub mod zoo_ztmapview {
    use tracing::error;

    use crate::util::{get_from_memory, save_to_memory};
    use crate::ztmapview::{BFTile, ZTMapView};
    use glam::i32::IVec3;
    use openzt_detour::generated::bftile::GET_LOCAL_ELEVATION;
    use openzt_detour::generated::ztmapview::CHECK_TANK_PLACEMENT;

    // use crate::{
    //     bfregistry::{add_to_registry, get_from_registry},
    //     util::{get_from_memory, get_string_from_memory},
    // };

    //004df688
    #[detour(CHECK_TANK_PLACEMENT)]
    // fn check_tank_placement(ZTMapView *other_this, BFEntity *param_2, BFTile *param_3, int *param_4)
    unsafe extern "stdcall" fn check_tank_placement(temp_entity_ptr: *const u32, tile: *const u32, response_ptr: *mut u32) -> bool {
        let _result = unsafe { CHECK_TANK_PLACEMENT_DETOUR.call(temp_entity_ptr, tile, response_ptr) };

        // let entity = get_from_memory(temp_entity);

        if tile.is_null() {
            return true;
        }

        // let zt_map_view = get_from_memory::<ZTMapView>(_this);

        let zt_result = if response_ptr.is_null() { 0 } else { get_from_memory::<u32>(response_ptr) };
        match ZTMapView::check_tank_placement(temp_entity_ptr, tile as u32) {
            Err(reimplemented_result) => {
                if zt_result != reimplemented_result.clone() as u32 {
                    error!("ZTMapView::checkTankPlacement mismatch between reimplementation and game result! Reimplementation: {:?}, Game: {:#x}", reimplemented_result, zt_result);
                }

                // Vanilla leaves the caller's value alone for a refusal with no message
                if !response_ptr.is_null() && reimplemented_result != crate::ztmapview::ErrorStringId::UnknownError {
                    save_to_memory(response_ptr, reimplemented_result as u32);
                }
                false
            }
            Ok(()) => {
                if zt_result != 0 {
                    error!("ZTMapView::checkTankPlacement mismatch: reimplementation returned Ok but game returned {:#x}", zt_result);
                }
                true
            }
        }
    }

    // #[hook(unsafe extern "thiscall" BFUIMgr_display_message, offset = 0x0009ccc3)]
    // fn prt_get(_this_prt: u32, param_1: u32, param_2: i32, param_3: u32, param_4: u32, param_5: bool, param_6: bool) {
    //     info!("BFUIMgr::displayMessage called with params: {}, {}, {}, {}, {}, {}", param_1, param_2, param_3, param_4, param_5, param_6);
    //     unsafe { BFUIMgr_display_message.call(_this_prt, param_1, param_2, param_3, param_4, param_5, param_6) };
    // }

    // 0040f24d int __thiscall OOAnalyzer::BFTile::getLocalElevation(BFTile *this,BFPos *param_1)
    #[detour(GET_LOCAL_ELEVATION)]
    unsafe extern "thiscall" fn get_local_elevation(_this: *const u32, pos: *const IVec3) -> i32 {
        let tile = get_from_memory::<BFTile>(_this);
        let pos_vec = get_from_memory::<IVec3>(pos as u32);
        tile.get_local_elevation(pos_vec)
    }
}

pub fn init() {
    if let Err(e) = unsafe { zoo_ztmapview::init_detours() } {
        info!("Error initialising zoo_ztmapview detours: {}", e);
    };
}

pub struct ZTMapView {
    pad: [u8; 0x5ec], // Not currently using this struct, so just padding it out to the size of the class
}

#[derive(Debug, PartialEq, Eq, FromPrimitive, Clone)]
#[repr(u32)]
pub enum ErrorStringId {
    #[default]
    UnknownError = 0x0000, // Unknown error
    ObjectTooCloseToLadderOrPlatform = 0x2942,    // Objects cannot be placed too close to the ladder or platform of the tank.
    ObjectCannotBePlacedInTank = 0x293f,          // This object can not be placed in a tank.
    ObjectMustBePlacedInADeeperTank = 0x2940,     // This object must be placed in a deeper tank.
    EggsMustBePlacedOnLand = 0x294a,              // Eggs must be placed on land.
    AnimalMustBePlacedInATankWithWater = 0x293a,  // This animal must be placed in a tank with water in it.
    AnimalMustBePlacedOnLand = 0x2939,            // This animal doesn't swim in tanks and must be placed in a land exhibit.
    StaffCannotBePlacedInTank = 0x2943,           // This staff member can not be placed in a tank.
    ShowObjectMustBePlacedInShowTank = 0x293e,    // Show objects can only be placed in show exhibits.
    ObjectCannotBePlacedAgainstTankWall = 0x2967, // This object cannot be placed next to a tank wall.
    ObjectCannotBePlacedInShowTank = 0x2941,      // Only show toys and animals that can do tricks can be placed in show tanks.
}

impl ZTMapView {
    /// Whether the entity may be placed on the tile at `tile_ptr`, as far as tank exhibits care.
    /// `Err(UnknownError)` is a refusal for which vanilla gives no message.
    pub fn check_tank_placement(temp_entity_ptr: impl MemAddr, tile_ptr: u32) -> Result<(), ErrorStringId> {
        let temp_entity_ptr = temp_entity_ptr.as_u32();
        let tile = get_from_memory::<BFTile>(tile_ptr);
        // info!("Entity Ptr {:#x} -> {:#x}", Addr::of(temp_entity_ptr), get_from_memory::<u32>(temp_entity_ptr));
        let temp_entity = unsafe { ref_from_memory::<BFEntity>(temp_entity_ptr) };
        let habitat_mgr = globals().zthabitatmgr();
        let habitat_ptr = habitat_mgr.get_habitat_ptr(tile.pos.x, tile.pos.y);
        if habitat_ptr == 0 {
            info!("No habitat found at tile position: {:?}", tile.pos);
            return Ok(());
        }
        // By reference: the gate tile lookup compares the habitat's own address
        let habitat = unsafe { ref_from_memory::<crate::zthabitatmgr::ZTHabitat>(habitat_ptr) };
        // info!("Found habitat: {}", habitat.exhibit_name().to_string());
        if !habitat.is_tank(){
            return Ok(());
        }
        // Safe only because `is_tank()` above confirmed this pointer is a real `ZTTankExhibit`
        // (0x1e8 bytes) - see ZTTankExhibit's own doc comment for why a blind `ZTTankExhibit` read
        // off an arbitrary, possibly-plain-`ZTHabitat` (0x178 bytes) pointer would over-read.
        let tank = get_from_memory::<ZTTankExhibit>(habitat_ptr);
        let entity_type_class = temp_entity.entity_type_class();
        if !zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Keeper)
            && unsafe { geometry::is_on_tile(temp_entity_ptr, habitat.gate_tile_in_ptr()) }
        {
            return Err(ErrorStringId::ObjectTooCloseToLadderOrPlatform);
        }
        if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Scenery) {
            let scenery_entity_type = unsafe { ref_from_memory::<ZTSceneryType>(*temp_entity.inner_class_ptr()) };

            if !scenery_entity_type.underwater && !scenery_entity_type.surface {
                return Err(ErrorStringId::ObjectCannotBePlacedInTank);
            }

            if scenery_entity_type.surface && *tank.water_level() < scenery_entity_type.depth {
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }

        if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Animal) {
            let animal_entity = unsafe { ref_from_memory::<ZTAnimal>(temp_entity_ptr) };
            let animal_entity_type = unsafe { ref_from_memory::<ZTAnimalType>(*temp_entity.inner_class_ptr()) };
            // TODO: underwater or only underwater? Assume 'only' as I suspect otherwise they'll get weird animations when spawning in water, under the surface but would need to test
            // Or potentially underwater and !surface - No onlyUnderwater
            if *animal_entity.is_egg() && !animal_entity_type.underwater {
                return Err(ErrorStringId::EggsMustBePlacedOnLand);
            }
            // TankWithWater check; onlyUnderwater?
            if animal_entity_type.underwater
                && !animal_entity.is_boxed()
                && (!tank.is_filled() || *tank.water_level() < 1)
            {
                return Err(ErrorStringId::AnimalMustBePlacedInATankWithWater);
            }
            if *tank.water_level() < animal_entity_type.ztunit_type.bfunit_type.depth {
                // TODO: Add an extra message for animals rather than objects
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }

        if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::ZTUnit) {
            let ztunit_entity_type = unsafe { ref_from_memory::<ZTUnitType>(*temp_entity.inner_class_ptr()) };
            if !ztunit_entity_type.underwater {
                // info!("type: {}, subtype: {}, underwater: {}, surface: {}", ztunit_entity_type.bfunit_type.zt_type.to_string(), ztunit_entity_type.bfunit_type.zt_sub_type.to_string(), ztunit_entity_type.underwater, ztunit_entity_type.surface);
                if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Staff) {
                    return Err(ErrorStringId::StaffCannotBePlacedInTank);
                } else {
                    return Err(ErrorStringId::AnimalMustBePlacedOnLand);
                }
            }
        }

        let bfentity_entity_type = unsafe { ref_from_memory::<BFEntityType>(*temp_entity.inner_class_ptr()) };
        // Only show scenery (the toys and props) is kept out of normal tanks; show animals are not
        if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Scenery)
            && bfentity_entity_type.show
            && !habitat.is_show_tank()
        {
            return Err(ErrorStringId::ShowObjectMustBePlacedInShowTank);
        }

        if habitat.is_show_tank() && !bfentity_entity_type.show {
            return Err(ErrorStringId::ObjectCannotBePlacedInShowTank);
        }

        if unsafe { geometry::check_avoid_edges(temp_entity_ptr, tile_ptr) } {
            return Err(if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::Scenery) {
                ErrorStringId::ObjectCannotBePlacedAgainstTankWall
            } else {
                ErrorStringId::UnknownError
            });
        }

        // A unit cannot be placed on a tile with a surface object
        if zt_entity_type_class_is(&entity_type_class, &ZTEntityTypeClass::ZTUnit) && tile.entity_ptr != 0 {
            let tile_entity = unsafe { ref_from_memory::<BFEntity>(tile.entity_ptr) };
            if zt_entity_type_class_is(&tile_entity.entity_type_class(), &ZTEntityTypeClass::Scenery) {
                let tile_scenery_type = unsafe { ref_from_memory::<ZTSceneryType>(*tile_entity.inner_class_ptr()) };
                if tile_scenery_type.surface {
                    return Err(ErrorStringId::UnknownError);
                }
            }
        }

        Ok(())
    }
}
