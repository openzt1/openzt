use core::fmt;
use openzt_detour_macro::detour_mod;
use tracing::info;

use crate::globals::get_module_base;
use crate::util::{get_from_memory, low_byte_bool, virtual_method};
use glam::i32::IVec3;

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

            0x5 => scale_and_divide(-x),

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

            0x41 => scale_and_divide(-y),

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
                    scale_and_divide(-x) - scale_and_divide(y) + 16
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
    use crate::util::get_from_memory;
    use crate::ztmapview::BFTile;
    use glam::i32::IVec3;
    use openzt_detour::generated::bftile::GET_LOCAL_ELEVATION;

    // use crate::{
    //     bfregistry::{add_to_registry, get_from_registry},
    //     util::{get_from_memory, get_string_from_memory},
    // };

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
    tank_placement::init();
    undo_buffer::init();
    temp_entities::init();
    selection::init();
    removal::init();
    placement_checks::init();
    placement_preview::init();
    fences_and_habitats::init();
    place_entity::init();
    undo_last_action::init();
    map_clicks::init();
    terraform_mode::init();
    bulldozer_mode::init();
    assign_habitat_mode::init();
    tank_height_mode::init();
    tank_modify::init();
}

pub(crate) mod assign_habitat_mode;
pub(crate) mod bulldozer_mode;
pub(crate) mod fences_and_habitats;
pub(crate) mod map_clicks;
pub(crate) mod place_entity;
pub(crate) mod placement_checks;
pub(crate) mod placement_preview;
pub(crate) mod removal;
pub(crate) mod selection;
pub(crate) mod tank_height_mode;
pub(crate) mod tank_modify;
pub(crate) mod tank_placement;
pub(crate) mod temp_entities;
pub(crate) mod terraform_mode;
pub(crate) mod undo_buffer;
pub(crate) mod undo_last_action;

pub use tank_placement::{ErrorStringId, ZTMapView};

// Shared low-level helpers used across `ztmapview` submodules.
const SHARED_ENTITY_TYPE: u32 = 0x128;
const SHARED_HABITAT_MGR_RVA: u32 = 0x0023_805c;
const SHARED_TILE_POSITION: u32 = 0x34;
const SHARED_MAP_WIDTH: u32 = 0x2c;
const SHARED_MAP_HEIGHT: u32 = 0x30;
const SHARED_MAP_TILES: u32 = 0x38;
const SHARED_TILE_SIZE: u32 = 0x8c;
const SHARED_HABITAT_VT_IS_TANK: u32 = 0x20;

pub(crate) fn is_cast_class(entity_type: u32, tag_rva: u32) -> bool {
    entity_type != 0 && crate::type_setters::is_cast_class(entity_type, tag_rva)
}

pub(crate) fn entity_is(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type: u32 = get_from_memory(entity + SHARED_ENTITY_TYPE);
    is_cast_class(entity_type, tag_rva)
}

pub(crate) fn empty_pool_string() -> (u32, u32, u32) {
    let begin = crate::std_vectors::allocate(1);
    crate::util::save_to_memory::<u8>(begin, 0);
    (begin, begin, begin + 1)
}

pub(crate) fn tile_habitat(tile: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let hab_mgr: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + SHARED_HABITAT_MGR_RVA);
    if hab_mgr == 0 {
        return 0;
    }
    let tx: u32 = get_from_memory(tile + SHARED_TILE_POSITION);
    let ty: u32 = get_from_memory(tile + SHARED_TILE_POSITION + 4);
    let col_base: u32 = get_from_memory(hab_mgr + 0x28);
    let row_base: u32 = get_from_memory(col_base + tx * 0xc);
    get_from_memory(row_base + ty * 0x28)
}

pub(crate) fn map_tile_ptr(map: u32, tx: i32, ty: i32) -> u32 {
    let width: i32 = get_from_memory(map + SHARED_MAP_WIDTH);
    let height: i32 = get_from_memory(map + SHARED_MAP_HEIGHT);
    if tx < 0 || ty < 0 || tx >= width || ty >= height {
        return 0;
    }
    let tiles: u32 = get_from_memory(map + SHARED_MAP_TILES);
    tiles.wrapping_add(((width * ty + tx) as u32).wrapping_mul(SHARED_TILE_SIZE))
}

pub(crate) fn is_tank_habitat(habitat: u32) -> bool {
    if habitat == 0 {
        return false;
    }
    let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(habitat, SHARED_HABITAT_VT_IS_TANK) };
    low_byte_bool(unsafe { is_tank(habitat) })
}
