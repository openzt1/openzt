use core::fmt;
use num_enum::FromPrimitive;
use openzt_detour_macro::detour_mod;
use tracing::info;

use crate::bfentity::geometry;
use crate::globals::{get_module_base, globals};
use crate::util::{get_from_memory, low_byte_bool, ref_from_memory, virtual_method, MemAddr};
use crate::zthabitatmgr::ZTHabitat;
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
    removal::init();
}

/// The player's removal, `ZTMapView::removeEntity` (`0x0050a432`): the bulldozer, the delete key, the panels' sell and
/// fire buttons, a tank merge and the cheats which clear things all go through it.
pub(crate) mod removal {
    use openzt_detour::generated::ztmapview::{REMOVE_ENTITY, REMOVE_ENTITY_FROM_MAP};
    use openzt_detour_macro::detour_mod;

    use crate::{
        globals::get_module_base,
        type_setters::{is_cast_class, UNIT_TAG_RVA},
        util::{get_from_memory, virtual_method},
    };

    const ENTITY_TYPE: u32 = 0x128;
    const SCENERY_TAG_RVA: u32 = 0x0023_8670;
    /// Set where removals neither pay nor ask for confirmation.
    pub(crate) const NO_REFUNDS_RVA: u32 = 0x0023_b954;
    const SCENERY_SLOT_SELL_VALUE: u32 = 0x120;
    const UNIT_SLOT_SELL_VALUE: u32 = 0x2a4;

    fn sell_value(entity: u32) -> f32 {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        let slot = if entity_type == 0 {
            return 0.0;
        } else if is_cast_class(entity_type, SCENERY_TAG_RVA) {
            SCENERY_SLOT_SELL_VALUE
        } else if is_cast_class(entity_type, UNIT_TAG_RVA) {
            UNIT_SLOT_SELL_VALUE
        } else {
            return 0.0;
        };
        // SAFETY: the entity is live and its class has the slot.
        let value = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> f32>(entity, slot) };
        unsafe { value(entity) }
    }

    /// Removes `entity` for what it sells for. `delete` destroys it at once; without it the removal can be undone.
    pub(crate) fn remove_entity(map_view: u32, entity: u32, delete: i8) {
        if entity == 0 {
            return;
        }
        let value = sell_value(entity);
        let free = get_from_memory::<u8>(get_module_base("zoo.exe") as u32 + NO_REFUNDS_RVA) != 0;
        let value = if free { 0.0 } else { value };
        // A flag in a pointer-sized argument: whether to ask the player first.
        let ask = u32::from(!free) as *const i32;
        crate::scripting::sources::player_removing(entity, || {
            // SAFETY: the view and the entity are live.
            unsafe { REMOVE_ENTITY_FROM_MAP.original()(map_view as *const u32, entity as *const i32, value, delete, ask, 0) };
        });
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(REMOVE_ENTITY)]
        unsafe extern "thiscall" fn remove_entity_detour(this: *const u32, entity: *const i32, delete: i8) {
            remove_entity(this as u32, entity as u32, delete);
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise the removal detour: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

/// The map view's undo buffer: `ZTMapView::checkUndoBuffer` (`0x004fa68c`) and `ZTUndoBuffer::removeAction`
/// (`0x004fa670`).
pub(crate) mod undo_buffer {
    use openzt_detour::generated::{ztmapview::CHECK_UNDO_BUFFER, ztundobuffer::REMOVE_ACTION};
    use openzt_detour_macro::detour_mod;

    use crate::{
        bfuimgr::get_element,
        globals::get_module_base,
        util::{get_from_memory, save_to_memory, virtual_method},
        vanilla_pool, vanilla_string,
    };

    /// The undo buffer in the map view, and the list of actions in the buffer.
    const MAPVIEW_UNDO_BUFFER: u32 = 0x374;
    const BUFFER_ACTIONS: u32 = 0x8;
    /// An action's list node: its links, kind, entity and vector, and the node's size.
    const ACTION_PREVIOUS: u32 = 0x4;
    const ACTION_KIND: u32 = 0x8;
    const ACTION_ENTITY: u32 = 0xc;
    const ACTION_VECTOR: u32 = 0x38;
    const ACTION_VECTOR_CAPACITY: u32 = 0x40;
    const ACTION_NODE_BYTES: u32 = 0x48;
    /// The kind of action `checkUndoBuffer` drops for a removed entity.
    const PLACEMENT_ACTION: u32 = 1;
    const UNDO_BUTTON_ELEMENT: i32 = 0x433;
    /// The undo button's description string and the word cleared with it.
    const BUTTON_TEXT: u32 = 0xc;
    const BUTTON_WORD: u32 = 0x54;
    const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
    const ELEMENT_VT_DISABLE: u32 = 0x6c;

    /// Unlinks the action at `node` and frees its vector and itself.
    fn erase_action(node: u32) {
        let next: u32 = get_from_memory(node);
        let previous: u32 = get_from_memory(node + ACTION_PREVIOUS);
        save_to_memory(previous, next);
        save_to_memory(next + ACTION_PREVIOUS, previous);
        let vector: u32 = get_from_memory(node + ACTION_VECTOR);
        vanilla_pool::free(vector, get_from_memory::<u32>(node + ACTION_VECTOR_CAPACITY).wrapping_sub(vector));
        vanilla_pool::free(node, ACTION_NODE_BYTES);
    }

    /// `ZTUndoBuffer::removeAction`: erases every action of `kind` on `entity`, answering whether there was one.
    pub(crate) fn remove_action(buffer: u32, kind: u32, entity: u32) -> bool {
        let actions = buffer + BUFFER_ACTIONS;
        let mut node: u32 = get_from_memory(get_from_memory::<u32>(actions));
        let mut removed = false;
        while node != get_from_memory::<u32>(actions) {
            let next: u32 = get_from_memory(node);
            if get_from_memory::<u32>(node + ACTION_KIND) == kind && get_from_memory::<u32>(node + ACTION_ENTITY) == entity {
                erase_action(node);
                removed = true;
            }
            node = next;
        }
        removed
    }

    /// `ZTMapView::checkUndoBuffer`: forgets the placement of `entity`, and empties and disables the undo button when
    /// nothing is left to undo.
    pub(crate) fn check_undo_buffer(map_view: u32, entity: u32) {
        #[cfg(feature = "reimplementation-tests")]
        {
            let intercept = *live_support::CHECK_UNDO_BUFFER.lock().unwrap();
            if intercept.is_some_and(|intercept| intercept(entity)) {
                return;
            }
        }
        remove_action(map_view + MAPVIEW_UNDO_BUFFER, PLACEMENT_ACTION, entity);
        let sentinel: u32 = get_from_memory(map_view + MAPVIEW_UNDO_BUFFER + BUFFER_ACTIONS);
        if get_from_memory::<u32>(sentinel) != sentinel {
            return;
        }
        let button = get_element(UNDO_BUTTON_ELEMENT);
        if button == 0 {
            return;
        }
        save_to_memory(button + BUTTON_WORD, 0u32);
        let empty = get_module_base("zoo.exe") as u32 + EMPTY_TEXT_RVA;
        let length = vanilla_string::c_string_bytes(empty).len() as u32;
        vanilla_string::assign_range(button + BUTTON_TEXT, empty, empty + length);
        let disable: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(button, ELEMENT_VT_DISABLE) };
        unsafe { disable(button) };
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(CHECK_UNDO_BUFFER)]
        unsafe extern "thiscall" fn check_undo_buffer_detour(this: *const u32, entity: *const i32) {
            check_undo_buffer(this as u32, entity as u32);
        }

        #[detour(REMOVE_ACTION)]
        unsafe extern "thiscall" fn remove_action_detour(this: *const u32, kind: *const i32, entity: *const i32) -> u32 {
            u32::from(remove_action(this as u32, kind as u32, entity as u32))
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            tracing::error!("Failed to initialise undo buffer detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        /// Answers `true` to stand in for `checkUndoBuffer`, given the entity.
        pub(crate) static CHECK_UNDO_BUFFER: std::sync::Mutex<Option<fn(u32) -> bool>> = std::sync::Mutex::new(None);

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            super::detours::status()
        }
    }
}

pub(crate) mod tank_placement {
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
/// Animal flag bytes: boxed, and an egg.
const ANIMAL_BOXED: u32 = 0x394;
const ANIMAL_EGG: u32 = 0x395;
/// `BFEntityType` fields: the depth a surface object needs, and the show, underwater and surface flags.
const TYPE_DEPTH: u32 = 0x68;
const TYPE_SHOW: u32 = 0x6f;
const TYPE_UNDERWATER: u32 = 0x130;
const TYPE_SURFACE: u32 = 0x131;
/// `ZTTankExhibit` fields: the water level and whether the tank is filled.
const TANK_WATER_LEVEL: u32 = 0x188;
const TANK_FILLED: u32 = 0x198;

const HABITAT_VT_IS_TANK: u32 = 0x20;
const TYPE_VT_IS_CAST_CLASS: u32 = 0x1c;
/// `ZTUnitType`: whether the unit lives in water.
const TYPE_VT_IS_UNDERWATER: u32 = 0xc4;
/// `BFEntity::getDepth(tile)`.
const ENTITY_VT_GET_DEPTH: u32 = 0xe8;

unsafe fn is_cast_class(entity_type: u32, tag: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { cast(entity_type, get_module_base("zoo.exe") as u32 + tag) })
}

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
        let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(habitat, HABITAT_VT_IS_TANK) };
        if !low_byte_bool(unsafe { is_tank(habitat) }) {
            return Ok(());
        }
        if entity == 0 {
            return Err(ErrorStringId::UnknownError);
        }

        let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
        let is = |tag| unsafe { is_cast_class(entity_type, tag) };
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
            if get_from_memory::<u8>(entity + ANIMAL_EGG) != 0 {
                return Err(ErrorStringId::EggsMustBePlacedOnLand);
            }
            if is_unit
                && is_underwater_unit()
                && get_from_memory::<u8>(entity + ANIMAL_BOXED) == 0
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
                if unsafe { is_cast_class(occupant_type, RVA_CAST_SCENERY_TYPE) } && get_from_memory::<u8>(occupant_type + TYPE_SURFACE) != 0 {
                    return Err(ErrorStringId::UnknownError);
                }
            }
        }
        Ok(())
    }
}

/// Temporary placement-preview entities owned by `ZTMapView`: `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`),
/// `ZTMVTempEntityList::clear` (`0x00443e12`), and `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`).
pub(crate) mod temp_entities {
    use std::ffi::c_void;

    use openzt_detour::generated::{
        standalone::OPERATOR_DELETE,
        ztmvtempentity::DESTRUCTOR as TEMP_ENTITY_DESTRUCTOR,
        ztmvtempentitylist::{CLEAR as TEMP_ENTITY_LIST_CLEAR, DESTRUCTOR as TEMP_ENTITY_LIST_DESTRUCTOR},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use crate::{
        globals::get_module_base,
        util::{get_from_memory, save_to_memory, virtual_method},
        vanilla_pool,
    };

    const TEMP_ENTITY_VTABLE_RVA: u32 = 0x0023_51a0;
    const TEMP_ENTITY_LIST_VTABLE_RVA: u32 = 0x0023_58a8;
    const ENTITY_VT_DELETING_DTOR: u32 = 0x18;
    const LIST_NODE_BYTES: u32 = 12;

    /// `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`): deletes the owned entity (`+0x10`) via vtable `+0x18(1)`,
    /// zeroes `+0x10`, `+0x4`, and `+0x8..=+0xd`, and frees `this` via `operator_delete` when `flags & 1 != 0`.
    pub(crate) unsafe fn destroy_temp_entity(this: u32, flags: u32) -> u32 {
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory::<u32>(this, base + TEMP_ENTITY_VTABLE_RVA);
        let entity: u32 = get_from_memory(this + 0x10);
        if entity != 0 {
            let delete_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity, ENTITY_VT_DELETING_DTOR) };
            unsafe { delete_entity(entity, 1) };
        }
        save_to_memory::<u32>(this + 0x10, 0);
        save_to_memory::<u32>(this + 0x4, 0);
        save_to_memory::<[u8; 6]>(this + 0x8, [0; 6]);
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(this) };
        }
        this
    }

    /// `ZTMVTempEntityList::clear` (`0x00443e12`): invokes the virtual deleting destructor (slot `0`, arg `1`) on
    /// every non-null `ZTMVTempEntity*` in the `std::list` at `+0x4`, returns all list nodes to the 12-byte pool
    /// (`DAT_00638004`), and resets the sentinel links.
    pub(crate) unsafe fn clear_temp_entity_list(this: u32) {
        let head: u32 = get_from_memory(this + 4);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(this + 4) {
            let next: u32 = get_from_memory(node);
            let item: u32 = get_from_memory(node + 8);
            if item != 0 {
                let delete_item: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(item, 0) };
                unsafe { delete_item(item, 1) };
            }
            node = next;
        }
        let head: u32 = get_from_memory(this + 4);
        let mut node: u32 = get_from_memory(head);
        while node != get_from_memory::<u32>(this + 4) {
            let next: u32 = get_from_memory(node);
            if node != 0 {
                vanilla_pool::free(node, LIST_NODE_BYTES);
            }
            node = next;
        }
        let head: u32 = get_from_memory(this + 4);
        save_to_memory::<u32>(head, head);
        save_to_memory::<u32>(head + 4, head);
    }

    /// `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`): clears the list, returns the sentinel node to the
    /// 12-byte pool (`DAT_00638004`), and frees `this` via `operator_delete` when `flags & 1 != 0`.
    pub(crate) unsafe fn destroy_temp_entity_list(this: u32, flags: u8) -> u32 {
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory::<u32>(this, base + TEMP_ENTITY_LIST_VTABLE_RVA);
        unsafe { clear_temp_entity_list(this) };
        let head: u32 = get_from_memory(this + 4);
        if head != 0 {
            vanilla_pool::free(head, LIST_NODE_BYTES);
        }
        if (flags & 1) != 0 {
            unsafe { OPERATOR_DELETE.original()(this) };
        }
        this
    }

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(TEMP_ENTITY_DESTRUCTOR)]
        unsafe extern "thiscall" fn temp_entity_destructor_detour(this: *const u32, flags: u32) -> *const c_void {
            unsafe { destroy_temp_entity(this as u32, flags) as *const c_void }
        }

        #[detour(TEMP_ENTITY_LIST_CLEAR)]
        unsafe extern "thiscall" fn temp_entity_list_clear_detour(this: *const u32) {
            unsafe { clear_temp_entity_list(this as u32) };
        }

        #[detour(TEMP_ENTITY_LIST_DESTRUCTOR)]
        unsafe extern "thiscall" fn temp_entity_list_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_temp_entity_list(this as u32, flags) as *const u32 }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztmapview temp_entities detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}
