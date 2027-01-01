//! `ZTScenery`, the direct subclass of `BFEntity` that every placed object other than a unit (buildings, fences, food,
//! paths, rubble, tank filters) derives from. An instance is `0x158` bytes: a `BFEntity` plus the food unit count at
//! `+0x154`. It is still read and written by un-ported vanilla code, so it keeps vanilla's layout and is built in place.
//!
//! ## Entity fields used here
//! `+0x11` dead-animation flag (set by `forceDeadAnim`, cleared by `forceIdleAnim`); `+0x114..+0x120` position;
//! `+0x120` height above the terrain; `+0x128` type; `+0x12c` rotation; `+0x154` food units.
//!
//! ## Type fields used here
//! `+0x64`/`+0x124` the height standing and dead; `+0x6d` transient (not saved); `+0x6f` has show tricks; `+0xa4` the
//! type's name string; `+0x118` initial food units; `+0x11c`/`+0x12c` marks a type that needs a habitat; `+0x120`
//! gawk value (types above `0` are on the gawk list); `+0x128` selectable; `+0x12a` foliage, which the view can hide;
//! `+0x131` must be in water at a depth below the tank level, `+0x132` follows the tank level; `+0x135` gawk only from the facing side; `+0x136` must be on
//! land or a tank; `+0x137` dies on a water tile; `+0x138` dies in a tank with water; `+0x154` the esthetic category.
//!
//! ## Animation
//! Every state change makes one named animation the whole base of the entity's mixer (`+0x74`): `setBase` with a
//! one-link vector, then `totalClear` (`ztbuilding::tick::with_link_vector` builds the vector the way vanilla does).
//! Dino poo piles (types named `dinopoo` or the string at `0x638838`) swap between the `idle`, `small` and `giant`
//! animations as their unit count changes, and are renamed.
//!
//! ## Differences from vanilla
//! - A missing entity type, tile, world manager or habitat manager is skipped where vanilla faults.
//! - `getGawkTile` keeps its candidate tiles in Rust vectors; vanilla's pool vectors never leave the function.

use crate::game_rand::next as game_rand;
use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfapp::LOAD_STRING,
        bfentitytype::{FIND_ANIM as TYPE_FIND_ANIM, GET_BASE_ANIM},
        standalone::{LISTABLE_OBJECT, OPERATOR_DELETE},
        ztrubble::{PLAY_EXPLOSION_ANIMATION, PLAY_EXPLOSION_SOUND},
        ztfood::CHANGED_FOOD_VALUE,
        zthabitat::GET_NUM_ANIMALS_0,
        zthabitatmgr::SCENERY_ENTITY_CHANGE,
        ztscenery::{
            ADD_TO_MAP, CHECK_DEAD_STATE, CONSTRUCTOR, CREATE_NAME, DESTRUCTOR_0, DESTRUCTOR_1, DRAW, FORCE_DEAD_ANIM, FORCE_IDLE_ANIM, GET_ESTHETIC_BONUS, GET_GAWK_TILE, GET_HABITAT, GET_HEIGHT, GET_SELL_PRICE,
            GET_TANK, INIT, INIT_AFTER_LOAD, IS_SELECTABLE, LOAD, MORPH, REMOVE_FROM_MAP, SAVE, SET_AMOUNT_FOOD_UNITS_DELTA, SET_FOOD_UNITS, SET_NAME, TURN_TO_RUBBLE, UPDATE, VALIDATE_POSITION,
        },
        ztthoughtmgr::REMOVE_THOUGHTS_BY_OBJECT,
        ztui_showpanel::{UPDATE_SHOW_TRICK_LIST},
        ztworldmgr::{ADD_TO_GAWK_SCENERY_LIST, ADD_TO_OBJECT_LIST, CREATE_SCENERY, REMOVE_FROM_GAWK_SCENERY_LIST, REMOVE_FROM_OBJECT_LIST},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        self, construct_entity, destroy_entity,
        geometry::{footprint_of, get_origin, get_tile, get_tiles, tile_at, world_manager, world_map},
        lifecycle,
        load_entity, orientation, save_entity, set_name as entity_set_name, tick, APP, APP_GUARD, APP_GUARD_INIT, ENTITY_TYPE, POSITION, ROTATION,
    },
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    bfuimgr,
    globals::{get_module_base, globals},
    gxmixer,
    pool_vec::PoolVec,
    type_setters::{class_name, type_id},
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method, world_to_tile},
    vanilla_string::{self, c_string_bytes, object_bytes, VanillaString},
    ztbuilding::{
        lifecycle::offset_in_tile,
        rubble::{group_push, new_group, piece_positions, rubble_name, rubble_types},
        tick::with_link_vector,
    },
    ztmegatilemgr::entity_type_matches,
};

pub(crate) const VTABLE_ZTSCENERY: u32 = 0x0062_d950;
pub(crate) const ZTSCENERY_SIZE: usize = 0x158;

/// The vanilla layout of a `ZTScenery`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTSceneryLayout {
    entity: crate::ztworld::entity::BFEntity,
    pub food_units: i32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTSceneryLayout>() == 0x158);
    assert!(std::mem::offset_of!(ZTSceneryLayout, food_units) == 0x154);
};

pub(crate) const FOOD_UNITS: u32 = std::mem::offset_of!(ZTSceneryLayout, food_units) as u32;
const DEAD_ANIM: u32 = 0x11;
const HEIGHT_ABOVE_TERRAIN: u32 = 0x120;
const VIRTUAL_Z: u32 = 0xbc;
const MIXER: u32 = 0x74;
const NAME: u32 = crate::bfentity::NAME;
const ID_BUCKET_RESERVED: u32 = 0x14c;

const VTABLE_SEND_EVENT: u32 = 0x0;
const VTABLE_SET_NAME: u32 = 0x1c;
const VTABLE_REMOVE_FROM_MAP: u32 = 0x78;
const VTABLE_VALIDATE_POSITION: u32 = 0x84;
const VTABLE_SET_IS_REMOVED: u32 = 0xa8;
const VTABLE_SET_VISIBLE: u32 = 0xcc;
const VTABLE_GET_TANK: u32 = 0x12c;
const VTABLE_FORCE_DEAD_ANIM: u32 = 0x130;

const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const TYPE_VTABLE_GET_CLASS: u32 = 0x14;
const TYPE_VTABLE_TYPE_ID: u32 = 0x20;
const TYPE_VTABLE_CREATE_ENTITY: u32 = 0x24;
const TYPE_VTABLE_PURCHASE_COST: u32 = 0xa4;
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
const WORLD_VTABLE_ADD_ENTITY: u32 = 0x18;
const HABITAT_VTABLE_IS_TANK: u32 = 0x20;

const TYPE_HEIGHT: u32 = 0x64;
const TYPE_TRANSIENT: u32 = 0x6d;
const TYPE_HAS_TRICKS: u32 = 0x6f;
const TYPE_GROUP_NAME: u32 = 0x98;
const TYPE_NAME: u32 = 0xa4;
/// The entity type ids `listableObject` lists.
const LISTABLE_TYPE_IDS: [i32; 4] = [0x17ae, 0x17ce, 0x18a6, 0x1779];
const TYPE_INITIAL_FOOD: u32 = 0x118;
const TYPE_NEEDS_HABITAT: u32 = 0x11c;
const TYPE_GAWK_VALUE: u32 = 0x120;
const TYPE_DEAD_HEIGHT: u32 = 0x124;
const TYPE_NEEDS_HABITAT_FLAG: u32 = 0x12c;
const TYPE_SELECTABLE: u32 = 0x128;
const TYPE_WATER_DEPTH_MODE: u32 = 0x131;
const TYPE_FOLLOWS_TANK_LEVEL: u32 = 0x132;
const TYPE_GAWK_FACING: u32 = 0x135;
const TYPE_MUST_BE_WET: u32 = 0x136;
const TYPE_DIES_ON_WATER: u32 = 0x137;
const TYPE_DIES_IN_TANK: u32 = 0x138;
const TYPE_FOLIAGE: u32 = 0x12a;
const TYPE_VTABLE_GET_SWIMS: u32 = 0x44;
const TYPE_VTABLE_GET_ONLY_SWIMS: u32 = 0x48;
const DRAWN: u32 = 0x13e;
const VIEW_FLAGS: u32 = 0x3e;
const SHOW_FOLIAGE: u8 = 0x1;
const TYPE_ESTHETIC: u32 = 0x154;
/// The type leaves a stump (`bstump1`) rather than a small rubble pile (`brubls1`).
const TYPE_LEAVES_STUMP: u32 = 0x139;
const VTABLE_GET_FOOTPRINT: u32 = 0x94;
const ENTITY_ID: u32 = crate::bfentity::ID;
const ENTITY_NAME_POINTER: u32 = crate::bfentity::NAME;
const RUBBLE_SKIP_ONE_IN: u32 = 100;
const RUBBLE_NAME: &[u8] = b"brubls1";
const STUMP_NAME: &[u8] = b"bstump1";

const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const FOOD_TAG_RVA: u32 = 0x0023_86c0;
/// The NUL-terminated names the poo logic and `update` use.
const DINO_POO_NAME_RVA: u32 = 0x0023_8830;
const POO_NAME_RVA: u32 = 0x0023_8838;
const ANIM_IDLE_RVA: u32 = 0x0023_87d4;
const ANIM_SMALL_RVA: u32 = 0x0023_8dc4;
const ANIM_GIANT_RVA: u32 = 0x0023_cf60;
const ANIM_IDLE_DEAD_RVA: u32 = 0x0023_af44;
const NAME_ANIMALS_RVA: u32 = 0x0024_a854;
const NAME_MERMAID_RVA: u32 = 0x0025_1ec4;
const NAME_MERMAID_CLASS_RVA: u32 = 0x0023_9014;
const SELL_PRICE_FACTOR_RVA: u32 = 0x0023_4eb8;
const PAUSED_FLAG_RVA: u32 = 0x0023_8589;
const FOOD_NAME: u32 = 0x0023_8844;

const HABITAT_MGR_TABLE: u32 = 0x28;
const HABITAT_COLUMN_STRIDE: u32 = 12;
const HABITAT_CELL_STRIDE: u32 = 0x28;
const HABITAT_MGR_ZOO_ENTRANCE: u32 = 0x10;
const HABITAT_FLAG_2C: u32 = 0x2c;
const TANK_WATER_LEVEL: u32 = crate::zthabitat::tank_exhibit::tank_offsets::WATER_LEVEL;
const TANK_MERMAID_FLAG: u32 = 0x198;

const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_FLAGS: u32 = 0x83;
const TILE_WATER_BITS: u8 = 0x3;
const TILE_PATH_BIT: u8 = 0x8;

const TYPE_ID_TANK_FILTER_MERMAID: u32 = 0x1943;
const TYPE_ID_GRAVE_MARKER: u32 = 0x18a6;
const ZOO_ENTRANCE_TYPE_IDS: [u32; 3] = [0x1772, 0x191e, 0x1953];
const EVENT_SCENERY_PLACED: u32 = 0x272f;
const EVENT_SCENERY_UNHOUSED: u32 = 0x2730;
const EVENT_TAG: u32 = 0x4d;
const STRING_POO_SMALL: u32 = 0x17cd;
const STRING_POO_SMALL_LARGE_TYPE: u32 = 0x17d0;
const STRING_POO_GIANT: u32 = 0x17cf;
const POO_LARGE_TYPE_ID: u32 = 0x17ce;
const RESPAWN_COUNTDOWN: u32 = 5000;
const NAME_BUFFER_SIZE: usize = 2048;
/// Save versions the food unit count and the transient test depend on.
const VERSION_HAS_FOOD_UNITS: u32 = 10;
const VERSION_TRANSIENT_SKIPPED: u32 = 0x5d;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn type_of(this: u32) -> u32 {
    word(this + ENTITY_TYPE)
}

fn type_flag(entity_type: u32, offset: u32) -> bool {
    byte(entity_type + offset) != 0
}

unsafe fn call_slot(this: u32, offset: u32) -> u32 {
    let slot: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, offset) };
    unsafe { slot(this) }
}

/// Whether the type's `isCastClass` slot accepts the tag at `rva`.
unsafe fn type_is(this: u32, tag_rva: u32) -> bool {
    unsafe { entity_type_matches(this, tag_rva) }
}

/// The habitat record in the habitat manager's table at `tile`, or `0`.
pub(crate) fn habitat_at(tile: u32) -> u32 {
    if tile == 0 {
        return 0;
    }
    let manager = globals().zthabitatmgr_ptr() as u32;
    if manager == 0 {
        return 0;
    }
    let column = word(word(manager + HABITAT_MGR_TABLE).wrapping_add(word(tile + TILE_X).wrapping_mul(HABITAT_COLUMN_STRIDE)));
    word(column.wrapping_add(word(tile + TILE_Y).wrapping_mul(HABITAT_CELL_STRIDE)))
}

/// Makes `anim` the whole base of the entity's mixer and clears the mixer's state.
pub(crate) fn set_base_animation(this: u32, anim: u32) {
    with_link_vector(anim, 0, |links| unsafe {
        gxmixer::set_base(this + MIXER, links, true);
        gxmixer::total_clear(this + MIXER);
    });
}

/// The type's animation named by the NUL-terminated string at `name_rva`, or `0`.
unsafe fn type_anim(this: u32, name_rva: u32) -> u32 {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return 0;
    }
    unsafe { TYPE_FIND_ANIM.hooked()(entity_type as *const u32, (base() + name_rva) as *const i8) as u32 }
}

fn reset_to_base_animation(this: u32) {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return;
    }
    let anim = unsafe { GET_BASE_ANIM.hooked()(entity_type as *const u32) } as u32;
    if anim != 0 {
        set_base_animation(this, anim);
    }
}

/// `ZTScenery::ZTScenery` (`0x41294b`): the `BFEntity` constructor, the `ZTScenery` vtable, and the type's initial food
/// units.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { construct_entity(this, entity_type) };
    save_to_memory(this, VTABLE_ZTSCENERY);
    save_to_memory(this + FOOD_UNITS, if entity_type == 0 { 0 } else { word(entity_type + TYPE_INITIAL_FOOD) });
}

/// `ZTScenery::~ZTScenery` (`0x41e075`): restores the `ZTScenery` vtable and runs the `BFEntity` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTSCENERY);
    unsafe { destroy_entity(this) };
}

/// `ZTScenery::init` (`0x412999`): `BFEntity::init`, then the type's base animation.
pub(crate) unsafe fn init_scenery(this: u32) {
    unsafe { lifecycle::init(this) };
    reset_to_base_animation(this);
}

/// `ZTScenery::morph` (`0x48663a`): `BFEntity::morph`, then the type's base animation.
pub(crate) unsafe fn morph(this: u32, new_type: u32, replace: bool) {
    unsafe { lifecycle::morph(this, new_type, replace) };
    reset_to_base_animation(this);
}

/// `ZTScenery::setName` (`0x449515`): lets the cheat code rename the entity (it records the old name), then sets it.
pub(crate) unsafe fn set_name(this: u32, name: u32) {
    crate::ztcheat::rename_entity(this, this + NAME, name);
    unsafe { entity_set_name(this, name) };
}

/// `ZTScenery::createName` (`0x427340`, a jump to `BFEntity::createName`).
pub(crate) unsafe fn create_name(this: u32) {
    unsafe { lifecycle::create_name(this) };
}

/// `ZTScenery::getHeight` (`0x4937a4`): the type's standing height, or its dead height once the dead animation is set.
pub(crate) unsafe fn get_height(this: u32) -> u32 {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return 0;
    }
    word(entity_type + if byte(this + DEAD_ANIM) == 0 { TYPE_HEIGHT } else { TYPE_DEAD_HEIGHT })
}

/// `ZTScenery::isSelectable` (`0x4fb59e`): the type's selectable byte.
pub(crate) unsafe fn is_selectable(this: u32) -> bool {
    let entity_type = type_of(this);
    entity_type != 0 && type_flag(entity_type, TYPE_SELECTABLE)
}

/// `ZTScenery::getSellPrice` (`0x41ec7f`): the type's purchase cost (its slot `+0xa4`) times a fixed fraction.
pub(crate) unsafe fn get_sell_price(this: u32) -> f32 {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return 0.0;
    }
    let cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_PURCHASE_COST) };
    unsafe { cost(entity_type) * get_from_memory::<f32>(base() + SELL_PRICE_FACTOR_RVA) }
}

/// `ZTScenery::getEstheticBonus` (`0x41f05c`): the value of the type's esthetic category for `category`.
pub(crate) unsafe fn get_esthetic_bonus(this: u32, category: u32) -> i32 {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return 0;
    }
    crate::bfcategory::get_value(entity_type + TYPE_ESTHETIC, category as i32)
}

/// Whether the entity's type is one of the dino poo piles that grow and shrink with their unit count.
fn is_poo(entity_type: u32) -> bool {
    let name = object_bytes(entity_type + TYPE_NAME);
    name == c_string_bytes(base() + POO_NAME_RVA) || name == c_string_bytes(base() + DINO_POO_NAME_RVA)
}

fn changed_food_value(this: u32) {
    if unsafe { type_is(this, FOOD_TAG_RVA) } {
        unsafe { CHANGED_FOOD_VALUE.hooked()(this as *const u32) };
    }
}

/// `ZTScenery::setAmountFoodUnitsDelta` (`0x4fdc63`): adds `delta` to the food units (never below `0`) and lets a food
/// entity refresh itself.
pub(crate) unsafe fn set_amount_food_units_delta(this: u32, delta: i32) {
    let units = (word(this + FOOD_UNITS) as i32).wrapping_add(delta);
    save_to_memory(this + FOOD_UNITS, units.max(0) as u32);
    changed_food_value(this);
}

/// Loads game string `id` and gives it to the entity's own `setName` slot.
unsafe fn rename_from_string(this: u32, id: u32) {
    unsafe {
        if word(APP_GUARD) == 0 {
            save_to_memory(APP_GUARD, APP_GUARD_INIT);
        }
        let mut buffer = [0u8; NAME_BUFFER_SIZE];
        LOAD_STRING.hooked()(APP as *const u32, id as *const u32, buffer.as_mut_ptr());
        let length = buffer.iter().position(|&byte| byte == 0).unwrap_or(NAME_BUFFER_SIZE - 1);
        let name = VanillaString::from_bytes(&buffer[..length]);
        let set_name: unsafe extern "thiscall" fn(u32, *const u32) = virtual_method(this, VTABLE_SET_NAME);
        set_name(this, name.as_ptr());
    }
}

/// `ZTScenery::setFoodUnits` (`0x4f429d`): stores the unit count and lets a food entity refresh itself. A dino poo pile
/// then takes the animation for its size (`small` for one unit, `giant` for two, `idle` otherwise) and, for one or two
/// units, the matching name.
pub(crate) unsafe fn set_food_units(this: u32, units: i32) {
    save_to_memory(this + FOOD_UNITS, units as u32);
    changed_food_value(this);
    let entity_type = type_of(this);
    if entity_type == 0 || !is_poo(entity_type) {
        return;
    }
    unsafe {
        let (anim_rva, name_id) = match units {
            1 => (ANIM_SMALL_RVA, Some(if call_slot(entity_type, TYPE_VTABLE_TYPE_ID) == POO_LARGE_TYPE_ID { STRING_POO_SMALL_LARGE_TYPE } else { STRING_POO_SMALL })),
            2 => (ANIM_GIANT_RVA, Some(STRING_POO_GIANT)),
            _ => (ANIM_IDLE_RVA, None),
        };
        let anim = type_anim(this, anim_rva);
        if anim != 0 {
            set_base_animation(this, anim);
        }
        if let Some(id) = name_id {
            rename_from_string(this, id);
        }
    }
}

/// `ZTScenery::save` (`0x477b03`): a transient type saves nothing. Otherwise the food units, then the `BFEntity` data;
/// both are written whatever the first returned.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    let entity_type = type_of(this);
    if entity_type != 0 && type_flag(entity_type, TYPE_TRANSIENT) {
        return true;
    }
    unsafe {
        let wrote = write_file_bytes((this + FOOD_UNITS) as *const u8, 4, file);
        save_entity(this, file) && wrote
    }
}

/// Whether `load` keeps the food units it read for an entity of this type: food types (class string `food`) and dino poo
/// do; every other type has them reset to `0`.
pub(crate) unsafe fn keeps_food_units_on_load(entity_type: u32) -> bool {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_GET_CLASS) };
    let class = unsafe { get_class(entity_type) };
    object_bytes(class) == c_string_bytes(base() + FOOD_NAME) || is_poo(entity_type)
}

/// `ZTScenery::load` (`0x44f625`): from version `0x5e` a transient type loads nothing. From version `10`, reads the food
/// units; they are reset to `0` unless the type is food, dino poo, or is named like one; `setFoodUnits` then applies them.
/// The `BFEntity` data follows.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    let entity_type = type_of(this);
    if version > VERSION_TRANSIENT_SKIPPED && entity_type != 0 && type_flag(entity_type, TYPE_TRANSIENT) {
        return true;
    }
    let mut read_units = true;
    if version >= VERSION_HAS_FOOD_UNITS {
        unsafe {
            read_units = read_file_bytes((this + FOOD_UNITS) as *mut u8, 4, file);
            if entity_type != 0 {
                if !keeps_food_units_on_load(entity_type) {
                    save_to_memory(this + FOOD_UNITS, 0u32);
                }
            }
            set_food_units(this, word(this + FOOD_UNITS) as i32);
        }
    }
    unsafe { load_entity(this, file, version) && read_units }
}

/// `ZTScenery::initAfterLoad` (`0x593f72`): a grave marker announces itself, and a type that needs a habitat announces
/// when its tile has none or its habitat holds no animals. Always true.
pub(crate) unsafe fn init_after_load(this: u32) -> bool {
    let send_event = |kind: u32| unsafe {
        let send: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32) = virtual_method(this, VTABLE_SEND_EVENT);
        send(this, kind, 0, EVENT_TAG, get_tile(this), 0, 1);
    };
    let entity_type = type_of(this);
    if entity_type == 0 {
        return true;
    }
    unsafe {
        if call_slot(entity_type, TYPE_VTABLE_TYPE_ID) == TYPE_ID_GRAVE_MARKER {
            send_event(EVENT_SCENERY_PLACED);
        }
        if type_is(this, SCENERY_TAG_RVA) && (word(entity_type + TYPE_NEEDS_HABITAT) != 0 || type_flag(entity_type, TYPE_NEEDS_HABITAT_FLAG)) {
            let habitat = habitat_at(get_tile(this));
            if habitat != 0 {
                if byte(habitat + HABITAT_FLAG_2C) == 0 && GET_NUM_ANIMALS_0.hooked()(habitat as *const u32, true) != 0 {
                    return true;
                }
                send_event(EVENT_SCENERY_UNHOUSED);
            }
        }
    }
    true
}

/// `ZTScenery::getHabitat` (`0x6067d1`): the habitat record at the entity's tile, `0` without one.
pub(crate) unsafe fn get_habitat(this: u32) -> u32 {
    habitat_at(unsafe { get_tile(this) })
}

/// `ZTScenery::getTank` (`0x410460`): the habitat at the entity's tile when it is a tank.
pub(crate) unsafe fn get_tank(this: u32) -> u32 {
    get_tank_of_tile(unsafe { get_tile(this) })
}

/// The tiles the entity covers.
unsafe fn occupied_tiles(this: u32) -> Vec<u32> {
    let mut tiles = PoolVec::four_byte_elements();
    unsafe { get_tiles(this, tiles.out_pointer() as u32) };
    (tiles.begin()..tiles.end()).step_by(4).map(|slot| word(slot)).collect()
}

/// `ZTScenery::isOnALandTile` (`0x44a5eb`): whether any covered tile has no water bits.
unsafe fn is_on_land_tile(this: u32) -> bool {
    unsafe { occupied_tiles(this) }.into_iter().any(|tile| byte(tile + TILE_FLAGS) & TILE_WATER_BITS == 0)
}

/// `ZTScenery::isOnAWaterTile` (`0x4f2ad3`): whether any covered tile has water bits.
unsafe fn is_on_water_tile(this: u32) -> bool {
    unsafe { occupied_tiles(this) }.into_iter().any(|tile| byte(tile + TILE_FLAGS) & TILE_WATER_BITS != 0)
}

/// `ZTScenery::checkDeadState` (`0x41038b`): whether the entity's placement kills it. A type that must be wet dies on
/// dry land outside a tank, or in a tank whose water is too low (or, for a depth-mode type, too high); a type that dies
/// on water dies on any water tile; a type that dies in a tank dies in one that holds water.
pub(crate) unsafe fn check_dead_state(this: u32) -> bool {
    let entity_type = type_of(this);
    if entity_type == 0 || !unsafe { type_is(this, SCENERY_TAG_RVA) } {
        return false;
    }
    let tank = get_tank_of_tile(unsafe { get_tile(this) });
    let water_level = |tank: u32| word(tank + TANK_WATER_LEVEL) as i32;
    if type_flag(entity_type, TYPE_MUST_BE_WET) {
        let on_land = unsafe { is_on_land_tile(this) };
        if on_land && tank == 0 {
            return true;
        }
        if tank != 0 {
            let depth_mode = type_flag(entity_type, TYPE_WATER_DEPTH_MODE);
            if depth_mode && water_level(tank) < 1 {
                return true;
            }
            if !depth_mode && water_level(tank) <= word(entity_type + TYPE_HEIGHT) as i32 {
                return true;
            }
        }
    }
    if type_flag(entity_type, TYPE_DIES_ON_WATER) && unsafe { is_on_water_tile(this) } {
        return true;
    }
    type_flag(entity_type, TYPE_DIES_IN_TANK) && tank != 0 && water_level(tank) >= 1
}

/// The habitat at `tile` when it is a tank, else `0`.
pub(crate) fn get_tank_of_tile(tile: u32) -> u32 {
    let habitat = habitat_at(tile);
    if habitat != 0 && low_byte_bool(unsafe { call_slot(habitat, HABITAT_VTABLE_IS_TANK) }) {
        habitat
    } else {
        0
    }
}

/// `ZTScenery::forceDeadAnim` (`0x44a6ae`): once, switches to the type's `idledead` animation.
pub(crate) unsafe fn force_dead_anim(this: u32) {
    if byte(this + DEAD_ANIM) != 0 {
        return;
    }
    let anim = unsafe { type_anim(this, ANIM_IDLE_DEAD_RVA) };
    if anim != 0 {
        set_base_animation(this, anim);
    }
    save_to_memory(this + DEAD_ANIM, 1u8);
}

/// `ZTScenery::forceIdleAnim` (`0x410540`): if the dead animation is set, switches back to the type's `idle` animation.
pub(crate) unsafe fn force_idle_anim(this: u32) {
    if byte(this + DEAD_ANIM) == 0 {
        return;
    }
    let anim = unsafe { type_anim(this, ANIM_IDLE_RVA) };
    if anim != 0 {
        set_base_animation(this, anim);
    }
    save_to_memory(this + DEAD_ANIM, 0u8);
}

/// `ZTScenery::validatePosition` (`0x4104cd`): on a tank tile the entity follows the water: a type tied to the level
/// (`+0x131`) sits at the water surface, a type that follows the tank level (`+0x132`) is removed and hidden when the tank
/// is empty (outside a paused game) or sunk to the surface. Then `BFEntity::validatePosition`, dirt types unset their
/// cached depth, and the dead or idle animation follows `checkDeadState`.
pub(crate) unsafe fn validate_position(this: u32, snap: bool) {
    let entity_type = type_of(this);
    if snap && entity_type != 0 {
        let tank = unsafe { call_slot(this, VTABLE_GET_TANK) };
        if tank != 0 {
            let level = word(tank + TANK_WATER_LEVEL) as i32;
            if !type_flag(entity_type, TYPE_WATER_DEPTH_MODE) {
                if type_flag(entity_type, TYPE_FOLLOWS_TANK_LEVEL) {
                    if level < 1 {
                        if word(APP_GUARD) == 0 {
                            save_to_memory(APP_GUARD, APP_GUARD_INIT);
                        }
                        if byte(base() + PAUSED_FLAG_RVA) == 0 {
                            unsafe {
                                let set_visible: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_SET_VISIBLE);
                                set_visible(this, 0);
                                let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_SET_IS_REMOVED);
                                set_is_removed(this, 1, 0);
                            }
                        }
                    } else {
                        let surface = level.wrapping_mul(16).wrapping_sub(16);
                        if surface < word(this + HEIGHT_ABOVE_TERRAIN) as i32 {
                            save_to_memory(this + HEIGHT_ABOVE_TERRAIN, surface as u32);
                        }
                    }
                }
            } else {
                save_to_memory(this + HEIGHT_ABOVE_TERRAIN, (level << 4) as u32);
            }
        }
    }
    unsafe { orientation::validate_position(this, snap) };
    let entity_type = type_of(this);
    let dirt = crate::ztunittype::dirt_type() as u32;
    let dino_dirt = crate::ztunittype::dino_dirt_type() as u32;
    if entity_type != 0 && (entity_type == dirt || entity_type == dino_dirt) {
        save_to_memory(this + VIRTUAL_Z, u32::MAX);
    }
    if unsafe { check_dead_state(this) } {
        unsafe { call_slot(this, VTABLE_FORCE_DEAD_ANIM) };
    } else {
        unsafe { force_idle_anim(this) };
    }
}

/// The tile the entity's position falls on, `0` outside the map.
fn position_tile(this: u32) -> u32 {
    let Some(map) = world_map() else { return 0 };
    tile_at(map, world_to_tile(word(this + POSITION) as i32), world_to_tile(word(this + POSITION + 4) as i32))
}

/// An empty name string for `listableObject` to fill.
fn empty_name() -> VanillaString {
    VanillaString::from_bytes(b"")
}

/// `listableObject` (`0x004172e3`): whether `entity` belongs on one of the world's named object lists. If so, assigns
/// the list's name to the string object at `name`: the type's class, group name and name, with `dinopoo` read as `poo`.
pub(crate) fn listable_object(entity: u32, name: u32) -> bool {
    let entity_type = type_of(entity);
    if entity_type == 0 || !LISTABLE_TYPE_IDS.contains(&type_id(entity_type)) {
        return false;
    }
    let mut list_name = object_bytes(class_name(entity_type));
    list_name.extend(object_bytes(entity_type + TYPE_GROUP_NAME));
    let type_name = object_bytes(entity_type + TYPE_NAME);
    list_name.extend_from_slice(if type_name == b"dinopoo" { b"poo" } else { &type_name });
    let list_name = VanillaString::from_bytes(&list_name);
    vanilla_string::assign(name, list_name.as_ptr() as u32);
    true
}

/// `ZTScenery::addToMap` (`0x4f40af`): `BFEntity::addToMap`; for an entity that was added, tells the habitat manager its
/// tile changed (a zoo entrance type also sets the zoo entrance), joins the gawk list when the type has a gawk value, joins
/// the named object list when listable, and takes the dead animation when its placement is fatal.
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(result) = live_support::intercept::add_to_map(this) {
        return result;
    }
    let added = unsafe { lifecycle::add_to_map(this) };
    if !added {
        return false;
    }
    let tile = position_tile(this);
    let entity_type = type_of(this);
    let manager = globals().zthabitatmgr_ptr() as u32;
    unsafe {
        if entity_type != 0 && tile != 0 && manager != 0 && ZOO_ENTRANCE_TYPE_IDS.contains(&call_slot(entity_type, TYPE_VTABLE_TYPE_ID)) {
            save_to_memory(manager + HABITAT_MGR_ZOO_ENTRANCE, word(tile + TILE_X));
            save_to_memory(manager + HABITAT_MGR_ZOO_ENTRANCE + 4, word(tile + TILE_Y));
        }
        if manager != 0 {
            SCENERY_ENTITY_CHANGE.hooked()(manager as *const u32, tile as i32);
        }
        let name = empty_name();
        if entity_type != 0 && word(entity_type + TYPE_GAWK_VALUE) as i32 > 0 {
            ADD_TO_GAWK_SCENERY_LIST.hooked()(this as i32);
        }
        if listable_object(this, name.as_ptr() as u32) {
            ADD_TO_OBJECT_LIST.hooked()(name.as_ptr() as *const u8, this);
        }
        if check_dead_state(this) {
            call_slot(this, VTABLE_FORCE_DEAD_ANIM);
        }
    }
    true
}

/// `ZTScenery::removeFromMap` (`0x4fe778`): forgets the thoughts about the entity, leaves the gawk and named object lists,
/// refreshes the show trick lists when the type has tricks (unless `keep_contents`), removes the entity from the map and
/// tells the habitat manager the tile it stood on changed.
pub(crate) unsafe fn remove_from_map(this: u32, keep_contents: bool) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::intercept::remove_from_map(this, keep_contents) {
        return;
    }
    unsafe {
        let thoughts = globals().ztthoughtmgr_ptr() as u32;
        if thoughts != 0 {
            REMOVE_THOUGHTS_BY_OBJECT.hooked()(thoughts as *const u32, this as *const u32);
        }
        let name = empty_name();
        let entity_type = type_of(this);
        let before = position_tile(this);
        // Whatever the type's gawk value is now: a script may have changed it, and a zoo load reads it from the type's
        // configuration again once the entities are on the map. An entry left behind would outlive its entity.
        REMOVE_FROM_GAWK_SCENERY_LIST.hooked()(this as *const i32);
        if listable_object(this, name.as_ptr() as u32) {
            REMOVE_FROM_OBJECT_LIST.hooked()(name.as_ptr() as *const u8, this as i32);
        }
        if !keep_contents && entity_type != 0 && type_flag(entity_type, TYPE_HAS_TRICKS) {
            crate::ztui_panels::update_available_trick_list(0);
            UPDATE_SHOW_TRICK_LIST.hooked()();
        }
        if let Some(map) = world_map() {
            crate::bfmap::occupancy::remove_entity(map, this);
        }
        let manager = globals().zthabitatmgr_ptr() as u32;
        if manager != 0 {
            SCENERY_ENTITY_CHANGE.hooked()(manager as *const u32, before as i32);
        }
    }
}

/// `ZTScenery::update` (`0x434a75`): `BFEntity::update`; then a mermaid tank filter in a tank whose mermaid flag is set
/// replaces itself with the first `animals`/`mmaid` entity the world offers: placed at its position and rotation, the
/// filter removed and hidden, the new entity added to the world, validated and given a `5000` tick countdown.
pub(crate) unsafe fn update(this: u32, step: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::intercept::update(this, step) {
        return;
    }
    unsafe {
        tick::update(this, step);
        let entity_type = type_of(this);
        if entity_type == 0 || call_slot(entity_type, TYPE_VTABLE_TYPE_ID) != TYPE_ID_TANK_FILTER_MERMAID {
            return;
        }
        let tank = call_slot(this, VTABLE_GET_TANK);
        if tank == 0 || byte(tank + TANK_MERMAID_FLAG) == 0 {
            return;
        }
        let world = world_manager();
        if world == 0 {
            return;
        }
        let animals = VanillaString::from_bytes(&c_string_bytes(base() + NAME_ANIMALS_RVA));
        let mermaid = VanillaString::from_bytes(&c_string_bytes(base() + NAME_MERMAID_RVA));
        let class = VanillaString::from_bytes(&c_string_bytes(base() + NAME_MERMAID_CLASS_RVA));
        type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32) -> *const [u32; 3];
        let find_types: FindTypes = virtual_method(world, WORLD_VTABLE_FIND_TYPES);
        let mut found = PoolVec::four_byte_elements();
        find_types(world, found.out_pointer(), animals.as_ptr(), mermaid.as_ptr(), class.as_ptr());
        if found.end().wrapping_sub(found.begin()) >> 2 == 0 {
            return;
        }
        let first_type = word(found.begin());
        let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(first_type, TYPE_VTABLE_CREATE_ENTITY);
        let replacement = create(first_type, 0);
        if replacement == 0 {
            return;
        }
        orientation::set_world_pos(replacement, this + POSITION);
        save_to_memory(replacement + ROTATION, word(this + ROTATION));
        let remove: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_REMOVE_FROM_MAP);
        remove(this, 0);
        let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_SET_IS_REMOVED);
        set_is_removed(this, 1, 0);
        let set_visible: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_SET_VISIBLE);
        set_visible(this, 0);
        let add_entity: unsafe extern "thiscall" fn(u32, u32) = virtual_method(world, WORLD_VTABLE_ADD_ENTITY);
        add_entity(world, replacement);
        let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(replacement, VTABLE_VALIDATE_POSITION);
        validate(replacement, 1);
        save_to_memory(replacement + ID_BUCKET_RESERVED, RESPAWN_COUNTDOWN);
    }
}

/// The tile the entity's origin falls on (`FUN_00429760`, `BFEntity::getOriginTile`), `0` outside the map.
unsafe fn origin_tile(this: u32) -> u32 {
    let Some(map) = world_map() else { return 0 };
    let mut origin = [0i32; 3];
    unsafe { get_origin(this, origin.as_mut_ptr() as u32) };
    tile_at(map, world_to_tile(origin[0]), world_to_tile(origin[1]))
}

/// `ZTScenery::getGawkTile` (`0x4297dc`): where a guest stands to gawk at the entity. The candidates are the in-map tiles on
/// the one-tile ring around its footprint; a type gawked at from one side (`+0x135`) keeps only that side's tiles, chosen by
/// the entity's rotation. A random path tile of the ring is chosen, or a random other tile when the ring has none. One draw
/// from the game RNG when any candidate exists.
pub(crate) unsafe fn get_gawk_tile(this: u32) -> u32 {
    let Some(map) = world_map() else { return 0 };
    let origin = unsafe { origin_tile(this) };
    if origin == 0 {
        return 0;
    }
    let (origin_x, origin_y) = (word(origin + TILE_X) as i32, word(origin + TILE_Y) as i32);
    let footprint = unsafe { footprint_of(this) };
    let (max_x, max_y) = (origin_x + (footprint[0] + 1) / 2, origin_y + (footprint[1] + 1) / 2);
    let (min_x, min_y) = (origin_x - 1, origin_y - 1);
    let rotation = word(this + ROTATION) as i32;
    let one_sided = byte(type_of(this) + TYPE_GAWK_FACING) != 0;
    let (mut path_tiles, mut other_tiles) = (Vec::new(), Vec::new());
    for x in min_x..=max_x {
        for y in min_y..=max_y {
            let tile = tile_at(map, x, y);
            if tile == 0 {
                continue;
            }
            let on_ring = x == min_x || x == max_x || y == min_y || y == max_y;
            let on_gawk_side = !one_sided
                || ((rotation != 4 || y == max_y) && (rotation != 0 || y == min_y) && (rotation != 2 || x == max_x) && (rotation != 6 || x == min_x));
            if !on_ring || !on_gawk_side {
                continue;
            }
            if byte(tile + TILE_FLAGS) & TILE_PATH_BIT == 0 {
                other_tiles.push((x, y));
            } else {
                path_tiles.push((x, y));
            }
        }
    }
    let candidates = if path_tiles.is_empty() { other_tiles } else { path_tiles };
    if candidates.is_empty() {
        return 0;
    }
    let (x, y) = candidates[game_rand() as usize % candidates.len()];
    tile_at(map, x, y)
}

/// `ZTScenery::turnToRubble` (`0x47c2ac`): the entity leaves the map and a field of small rubble (or a stump field, for a
/// type that leaves stumps) takes its footprint: one piece per half-tile cell, each skipped one time in a hundred (one draw
/// from the game RNG per cell), named from the string `0x2910` formatted with the entity's name. The first type `findTypes`
/// offers for the rubble name is used for every piece. All pieces share one vanilla-allocated `vector<uint>` of their entity
/// ids and carry the type id of what was destroyed; the first piece of each column plays the explosion sound. When the world
/// has no such type, the entity is still removed.
///
/// The id vector belongs to the pieces and is not freed here; it leaks when no piece is created, as in vanilla. Where
/// vanilla faults, the port stops after removing the entity (no type, no world), or creates the pieces without an id
/// vector (no memory for it).
pub(crate) unsafe fn turn_to_rubble(this: u32) {
    unsafe {
        let name = rubble_name(word(this + ENTITY_NAME_POINTER));
        let world = world_manager();
        let position: [i32; 3] = std::array::from_fn(|axis| get_from_memory(this + POSITION + axis as u32 * 4));
        let footprint = footprint_of(this);
        let entity_type = type_of(this);
        let source_type_id = if entity_type == 0 { 0 } else { call_slot(entity_type, TYPE_VTABLE_TYPE_ID) };

        let remove: unsafe extern "thiscall" fn(u32, u32) = virtual_method(this, VTABLE_REMOVE_FROM_MAP);
        remove(this, 0);
        let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, VTABLE_SET_IS_REMOVED);
        set_is_removed(this, 1, 0);
        let map_view = crate::bfuimgr::map_view();
        if map_view != 0 {
            crate::ztmapview::undo_buffer::check_undo_buffer(map_view, this);
        }
        let Some(map) = world_map().filter(|_| entity_type != 0 && world != 0) else { return };

        let rubble_type = match rubble_types(world, if type_flag(entity_type, TYPE_LEAVES_STUMP) { STUMP_NAME } else { RUBBLE_NAME }).first() {
            Some(&rubble_type) => rubble_type,
            None => return,
        };
        let group = new_group();
        for (piece, first_of_column) in piece_positions(position, footprint[0], footprint[1], false) {
            if game_rand() % RUBBLE_SKIP_ONE_IN == 0 {
                continue;
            }
            let tile = tile_at(map, world_to_tile(piece[0]), world_to_tile(piece[1]));
            if tile == 0 {
                continue;
            }
            let rubble = CREATE_SCENERY.hooked()(world as *const u32, rubble_type as *const u32, 0, tile as *const u32, offset_in_tile(piece)) as u32;
            if rubble == 0 {
                continue;
            }
            let set_name: unsafe extern "thiscall" fn(u32, *const u32) = virtual_method(rubble, VTABLE_SET_NAME);
            set_name(rubble, name.as_ptr());
            save_to_memory(rubble + crate::ztrubble::PIECES, group);
            save_to_memory(rubble + crate::ztrubble::DEMOLISHED_TYPE, source_type_id);
            PLAY_EXPLOSION_ANIMATION.hooked()(rubble as *const u32);
            group_push(group, word(rubble + ENTITY_ID));
            if first_of_column {
                PLAY_EXPLOSION_SOUND.hooked()(rubble as *const u32);
            }
        }
    }
}

/// `ZTScenery::draw(canvas, x, y, zoom, tint)` (`0x43306b`): `BFEntity::draw` unless the view hides foliage and this
/// is a foliage object other than the map view's first listed one.
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    let world = world_manager();
    if world == 0 {
        return;
    }
    if get_from_memory::<u8>(world + VIEW_FLAGS) & SHOW_FOLIAGE == 0
        && get_from_memory::<u8>(get_from_memory::<u32>(this + ENTITY_TYPE) + TYPE_FOLIAGE) != 0
        && this != bfuimgr::map_view_first_listed_object()
    {
        save_to_memory(this + DRAWN, 0u8);
        return;
    }
    save_to_memory(this + DRAWN, 1u8);
    unsafe { bfentity::draw::draw(this, canvas, x, y, zoom, tint) };
}

/// Answers the type's virtual at `offset`, whose result only defines `AL`.
unsafe fn type_answer(this: u32, offset: u32) -> u32 {
    let entity_type: u32 = get_from_memory(this + ENTITY_TYPE);
    let answer: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, offset) };
    unsafe { answer(entity_type) }
}

/// `ZTScenery::getOnlySwims` (`0x4f84b0`).
pub(crate) unsafe fn get_only_swims(this: u32) -> bool {
    low_byte_bool(unsafe { type_answer(this, TYPE_VTABLE_GET_ONLY_SWIMS) })
}

/// `ZTScenery::getSwims` (`0x4f84c2`).
pub(crate) unsafe fn get_swims(this: u32) -> bool {
    low_byte_bool(unsafe { type_answer(this, TYPE_VTABLE_GET_SWIMS) })
}

pub(crate) use openzt_detour::generated::ztscenery::GET_ONLY_SWIMS;
pub(crate) use openzt_detour::generated::ztscenery::GET_SWIMS;

#[detour_mod]
mod detours {
    use super::*;
    // The generated table files this entity virtual under the type class.
    use openzt_detour::generated::ztscenery::INIT_STATUS_VARS;

    /// `ZTScenery::initStatusVars` (`0x412972`): a jump to `BFEntity`'s. `BFUnit`'s vtable holds it too.
    #[detour(INIT_STATUS_VARS)]
    unsafe extern "thiscall" fn init_status_vars_detour(this: *const u32) {
        unsafe { crate::bfentity::lifecycle::init_status_vars(this as u32) }
    }

    #[detour(DRAW)]
    unsafe extern "thiscall" fn draw_detour(this: *const c_void, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(GET_ONLY_SWIMS)]
    unsafe extern "thiscall" fn get_only_swims_detour(this: *const c_void) -> bool {
        unsafe { get_only_swims(this as u32) }
    }

    #[detour(GET_SWIMS)]
    unsafe extern "thiscall" fn get_swims_detour(this: *const c_void) -> bool {
        unsafe { get_swims(this as u32) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: i32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
    }

    #[detour(LISTABLE_OBJECT)]
    unsafe extern "cdecl" fn listable_object_detour(entity: i32, name: *const u32) -> u32 {
        u32::from(listable_object(entity as u32, name as u32))
    }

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

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const c_void, _flag: u8) {
        unsafe { init_scenery(this as u32) }
    }

    #[detour(MORPH)]
    unsafe extern "thiscall" fn morph_detour(this: *const c_void, new_type: *const i32, replace: i8) {
        unsafe { morph(this as u32, new_type as u32, replace != 0) }
    }

    #[detour(SET_NAME)]
    unsafe extern "thiscall" fn set_name_detour(this: *const c_void, name: *const u8) {
        unsafe { set_name(this as u32, name as u32) }
    }

    #[detour(CREATE_NAME)]
    unsafe extern "thiscall" fn create_name_detour(this: *const c_void) {
        unsafe { create_name(this as u32) }
    }

    #[detour(GET_HEIGHT)]
    unsafe extern "thiscall" fn get_height_detour(this: *const c_void) -> u32 {
        unsafe { get_height(this as u32) }
    }

    #[detour(IS_SELECTABLE)]
    unsafe extern "thiscall" fn is_selectable_detour(this: *const c_void) -> bool {
        unsafe { is_selectable(this as u32) }
    }

    #[detour(GET_SELL_PRICE)]
    unsafe extern "thiscall" fn get_sell_price_detour(this: *const c_void) -> f32 {
        unsafe { get_sell_price(this as u32) }
    }

    #[detour(GET_ESTHETIC_BONUS)]
    unsafe extern "thiscall" fn get_esthetic_bonus_detour(this: *const c_void, category: i32) -> i32 {
        unsafe { get_esthetic_bonus(this as u32, category as u32) }
    }

    #[detour(SET_AMOUNT_FOOD_UNITS_DELTA)]
    unsafe extern "thiscall" fn set_amount_food_units_delta_detour(this: *const u32, delta: i32) {
        unsafe { set_amount_food_units_delta(this as u32, delta) }
    }

    #[detour(SET_FOOD_UNITS)]
    unsafe extern "thiscall" fn set_food_units_detour(this: *const c_void, units: i32) {
        unsafe { set_food_units(this as u32, units) }
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const c_void, file: *const i8) -> bool {
        unsafe { save(this as u32, file) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const c_void, file: *const u8, version: u32) -> bool {
        unsafe { load(this as u32, file, version) }
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load_detour(this: *const c_void, _version: u32) -> bool {
        unsafe { init_after_load(this as u32) }
    }

    #[detour(GET_HABITAT)]
    unsafe extern "thiscall" fn get_habitat_detour(this: *const c_void) -> u32 {
        unsafe { get_habitat(this as u32) }
    }

    #[detour(GET_TANK)]
    unsafe extern "thiscall" fn get_tank_detour(this: *const c_void) -> *const i32 {
        unsafe { get_tank(this as u32) as *const i32 }
    }

    #[detour(CHECK_DEAD_STATE)]
    unsafe extern "thiscall" fn check_dead_state_detour(this: *const c_void) -> bool {
        unsafe { check_dead_state(this as u32) }
    }

    #[detour(FORCE_DEAD_ANIM)]
    unsafe extern "thiscall" fn force_dead_anim_detour(this: *const c_void) {
        unsafe { force_dead_anim(this as u32) }
    }

    #[detour(FORCE_IDLE_ANIM)]
    unsafe extern "thiscall" fn force_idle_anim_detour(this: *const u32) {
        unsafe { force_idle_anim(this as u32) }
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position_detour(this: *const c_void, snap: i8) {
        unsafe { validate_position(this as u32, snap != 0) }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const c_void, keep_contents: i8) {
        unsafe { remove_from_map(this as u32, keep_contents != 0) }
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const c_void, step: i32) {
        unsafe { update(this as u32, step as u32) }
    }

    #[detour(TURN_TO_RUBBLE)]
    unsafe extern "thiscall" fn turn_to_rubble_detour(this: *const c_void) {
        unsafe { turn_to_rubble(this as u32) }
    }

    #[detour(GET_GAWK_TILE)]
    unsafe extern "thiscall" fn get_gawk_tile_detour(this: *const c_void) -> i32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(tile) = live_support::intercept::get_gawk_tile(this as u32) {
            return tile as i32;
        }
        unsafe { get_gawk_tile(this as u32) as i32 }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as i32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor and destructors.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable ZTScenery destructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable ZTScenery destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable ZTScenery destructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable ZTScenery destructor detour");
            }
            result
        }
        pub(crate) fn init(this: u32) {
            unsafe { super::INIT_DETOUR.call(this as *const std::ffi::c_void, 0) }
        }
        pub(crate) fn morph(this: u32, new_type: u32, replace: bool) {
            unsafe { super::MORPH_DETOUR.call(this as *const std::ffi::c_void, new_type as *const i32, replace as i8) }
        }
        pub(crate) fn get_height(this: u32) -> u32 {
            unsafe { super::GET_HEIGHT_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn is_selectable(this: u32) -> bool {
            unsafe { super::IS_SELECTABLE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_sell_price(this: u32) -> f32 {
            unsafe { super::GET_SELL_PRICE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_esthetic_bonus(this: u32, category: u32) -> i32 {
            unsafe { super::GET_ESTHETIC_BONUS_DETOUR.call(this as *const std::ffi::c_void, category as i32) }
        }
        pub(crate) fn set_amount_food_units_delta(this: u32, delta: i32) {
            unsafe { super::SET_AMOUNT_FOOD_UNITS_DELTA_DETOUR.call(this as *const u32, delta) }
        }
        pub(crate) fn set_food_units(this: u32, units: i32) {
            unsafe { super::SET_FOOD_UNITS_DETOUR.call(this as *const std::ffi::c_void, units) }
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const std::ffi::c_void, file) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const std::ffi::c_void, file, version) }
        }
        pub(crate) fn init_after_load(this: u32) -> bool {
            unsafe { super::INIT_AFTER_LOAD_DETOUR.call(this as *const std::ffi::c_void, 0) }
        }
        pub(crate) fn get_habitat(this: u32) -> u32 {
            unsafe { super::GET_HABITAT_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_tank(this: u32) -> u32 {
            unsafe { super::GET_TANK_DETOUR.call(this as *const std::ffi::c_void) as u32 }
        }
        pub(crate) fn check_dead_state(this: u32) -> bool {
            unsafe { super::CHECK_DEAD_STATE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn force_dead_anim(this: u32) {
            unsafe { super::FORCE_DEAD_ANIM_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn force_idle_anim(this: u32) {
            unsafe { super::FORCE_IDLE_ANIM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const std::ffi::c_void, snap as i8) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { super::ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32, keep_contents: bool) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const std::ffi::c_void, keep_contents as i8) }
        }
        pub(crate) fn update(this: u32, step: u32) {
            unsafe { super::UPDATE_DETOUR.call(this as *const std::ffi::c_void, step as i32) }
        }
        pub(crate) fn turn_to_rubble(this: u32) {
            unsafe { super::TURN_TO_RUBBLE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_gawk_tile(this: u32) -> u32 {
            unsafe { super::GET_GAWK_TILE_DETOUR.call(this as *const std::ffi::c_void) as u32 }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztscenery detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    /// Test hooks that stand in for a method a live test wants recorded instead of run: each returns `true` when it
    /// handled the call.
    pub(crate) mod intercept {
        use std::sync::Mutex;

        /// `(entity, keep_contents)`.
        pub(crate) static REMOVE_FROM_MAP: Mutex<Option<fn(u32, bool) -> bool>> = Mutex::new(None);

        pub(in crate::ztscenery) fn remove_from_map(entity: u32, keep_contents: bool) -> bool {
            let hook = *REMOVE_FROM_MAP.lock().unwrap();
            hook.is_some_and(|hook| hook(entity, keep_contents))
        }

        /// `entity`: the result `addToMap` answers instead of running, or `None` to run.
        pub(crate) static ADD_TO_MAP: Mutex<Option<fn(u32) -> Option<bool>>> = Mutex::new(None);

        pub(in crate::ztscenery) fn add_to_map(entity: u32) -> Option<bool> {
            let hook = *ADD_TO_MAP.lock().unwrap();
            hook.and_then(|hook| hook(entity))
        }

        /// `(entity, step)`.
        pub(crate) static UPDATE: Mutex<Option<fn(u32, u32) -> bool>> = Mutex::new(None);

        pub(in crate::ztscenery) fn update(entity: u32, step: u32) -> bool {
            let hook = *UPDATE.lock().unwrap();
            hook.is_some_and(|hook| hook(entity, step))
        }

        /// `scenery -> Some(tile_ptr)`.
        pub(crate) static GET_GAWK_TILE: Mutex<Option<fn(u32) -> Option<u32>>> = Mutex::new(None);

        pub(in crate::ztscenery) fn get_gawk_tile(scenery: u32) -> Option<u32> {
            let hook = *GET_GAWK_TILE.lock().unwrap();
            hook.and_then(|hook| hook(scenery))
        }
    }
}
