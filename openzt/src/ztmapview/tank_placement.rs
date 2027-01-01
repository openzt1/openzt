//! `ZTMapView::checkTankPlacement` (`0x004df688`) and `ErrorStringId`.

use num_enum::FromPrimitive;

use crate::bfentity::geometry;
use crate::globals::globals;
use crate::util::{get_from_memory, low_byte_bool, ref_from_memory, virtual_method, MemAddr};
use crate::zthabitatmgr::ZTHabitat;
use crate::ztmapview::{is_cast_class, is_tank_habitat, BFTile};

use openzt_detour_macro::detour_mod;

#[detour_mod]
mod detours {
    use openzt_detour::generated::ztmapview::CHECK_TANK_PLACEMENT;

    use crate::util::save_to_memory;
    use crate::ztmapview::{ErrorStringId, ZTMapView};

    #[detour(CHECK_TANK_PLACEMENT)]
    unsafe extern "stdcall" fn check_tank_placement(entity: *const u32, tile: *const u32, response_ptr: *mut u32) -> bool {
        match ZTMapView::check_tank_placement(entity as u32, tile as u32) {
            Ok(()) => true,
            Err(reason) => {
                // Vanilla leaves the caller's value alone for a refusal with no message
                if !response_ptr.is_null() && reason != ErrorStringId::UnknownError {
                    save_to_memory(response_ptr, reason as u32);
                }
                false
            }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Error initialising checkTankPlacement detour: {e}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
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

/// The `isCastClass` tags, as RVAs.
const RVA_CAST_SCENERY_TYPE: u32 = 0x0023_8670;
const RVA_CAST_ANIMAL: u32 = 0x0023_8690;
const RVA_CAST_UNIT: u32 = 0x0023_86b0;
const RVA_CAST_STAFF: u32 = 0x0023_8710;
const RVA_CAST_KEEPER: u32 = 0x0023_8760;

const ENTITY_TYPE: u32 = 0x128;
/// `BFEntityType` fields: the depth a surface object needs, and the show, underwater and surface flags.
const TYPE_DEPTH: u32 = 0x68;
const TYPE_SHOW: u32 = 0x6f;
const TYPE_UNDERWATER: u32 = 0x130;
const TYPE_SURFACE: u32 = 0x131;
/// `ZTTankExhibit` fields: the water level and whether the tank is filled.
const TANK_WATER_LEVEL: u32 = crate::zthabitat::tank_exhibit::tank_offsets::WATER_LEVEL;
const TANK_FILLED: u32 = crate::zthabitat::tank_exhibit::tank_offsets::FILLED;

/// `ZTUnitType`: whether the unit lives in water.
const TYPE_VT_IS_UNDERWATER: u32 = 0xc4;
/// `BFEntity::getDepth(tile)`.
const ENTITY_VT_GET_DEPTH: u32 = 0xe8;

impl ZTMapView {
    /// `ZTMapView::checkTankPlacement` (`0x004df688`): whether the entity may be placed on the tile, as far as
    /// tank exhibits care. `Err(UnknownError)` is a refusal for which vanilla gives no message. A null entity
    /// over a tank is refused, where vanilla reads through it.
    pub fn check_tank_placement(entity: impl MemAddr, tile_ptr: u32) -> Result<(), ErrorStringId> {
        let entity = entity.as_u32();
        if tile_ptr == 0 {
            return Ok(());
        }
        let pos = get_from_memory::<BFTile>(tile_ptr).pos;
        let habitat = globals().zthabitatmgr().get_habitat_ptr(pos.x, pos.y);
        if habitat == 0 {
            return Ok(());
        }
        if !is_tank_habitat(habitat) {
            return Ok(());
        }
        if entity == 0 {
            return Err(ErrorStringId::UnknownError);
        }

        let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
        let is = |tag| is_cast_class(entity_type, tag);
        // By reference: the gate tile lookup compares the habitat's own address
        let habitat_ref = unsafe { ref_from_memory::<ZTHabitat>(habitat) };
        if !is(RVA_CAST_KEEPER) && unsafe { geometry::is_on_tile(entity, habitat_ref.gate_tile_in_ptr()) } {
            return Err(ErrorStringId::ObjectTooCloseToLadderOrPlatform);
        }

        let water_level = || get_from_memory::<i32>(habitat + TANK_WATER_LEVEL);
        let is_scenery = is(RVA_CAST_SCENERY_TYPE);
        if is_scenery {
            let underwater = get_from_memory::<u8>(entity_type + TYPE_UNDERWATER) != 0;
            let surface = get_from_memory::<u8>(entity_type + TYPE_SURFACE) != 0;
            if !underwater && !surface {
                return Err(ErrorStringId::ObjectCannotBePlacedInTank);
            }
            if surface && water_level() < get_from_memory::<i32>(entity_type + TYPE_DEPTH) {
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }

        let is_unit = is(RVA_CAST_UNIT);
        let is_underwater_unit = || {
            let underwater: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_IS_UNDERWATER) };
            low_byte_bool(unsafe { underwater(entity_type) })
        };
        if is(RVA_CAST_ANIMAL) {
            if get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::EGG) != 0 {
                return Err(ErrorStringId::EggsMustBePlacedOnLand);
            }
            if is_unit
                && is_underwater_unit()
                && get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::BOXED) == 0
                && (get_from_memory::<u8>(habitat + TANK_FILLED) == 0 || water_level() < 1)
            {
                return Err(ErrorStringId::AnimalMustBePlacedInATankWithWater);
            }
            let get_depth: unsafe extern "thiscall" fn(u32, u32) -> i32 = unsafe { virtual_method(entity, ENTITY_VT_GET_DEPTH) };
            if water_level() < unsafe { get_depth(entity, tile_ptr) } {
                return Err(ErrorStringId::ObjectMustBePlacedInADeeperTank);
            }
        }
        if is_unit && !is_underwater_unit() {
            return Err(if is(RVA_CAST_STAFF) { ErrorStringId::StaffCannotBePlacedInTank } else { ErrorStringId::AnimalMustBePlacedOnLand });
        }

        // Only show scenery (the toys and props) is kept out of normal tanks; show animals are not
        let show_tank = habitat_ref.is_show_tank_dispatched();
        let shows = entity_type != 0 && get_from_memory::<u8>(entity_type + TYPE_SHOW) != 0;
        if show_tank && !shows {
            return Err(ErrorStringId::ObjectCannotBePlacedInShowTank);
        }
        if is_scenery && !show_tank && shows {
            return Err(ErrorStringId::ShowObjectMustBePlacedInShowTank);
        }

        if unsafe { geometry::check_avoid_edges(entity, tile_ptr) } {
            return Err(if is_scenery { ErrorStringId::ObjectCannotBePlacedAgainstTankWall } else { ErrorStringId::UnknownError });
        }

        // A unit cannot be placed on a tile with a surface object
        if is_unit {
            let occupant = get_from_memory::<BFTile>(tile_ptr).entity_ptr;
            if occupant != 0 {
                let occupant_type = get_from_memory::<u32>(occupant + ENTITY_TYPE);
                if is_cast_class(occupant_type, RVA_CAST_SCENERY_TYPE) && get_from_memory::<u8>(occupant_type + TYPE_SURFACE) != 0 {
                    return Err(ErrorStringId::UnknownError);
                }
            }
        }
        Ok(())
    }
}
