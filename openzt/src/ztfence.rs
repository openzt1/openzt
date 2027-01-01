//! `ZTFence`, the `ZTScenery` subclass behind fences and gates. An instance is `0x178` bytes: a `ZTScenery` (`0x158`
//! bytes) plus the fields below. It is still read and written by un-ported vanilla code, so it keeps vanilla's layout.
//!
//! ## Entity fields
//! `+0x128` type; `+0x12c` rotation; `+0x158` gate is open; `+0x159` gate is animating; `+0x15c` strength; `+0x160`
//! condition (counts down one per deterioration step, `0` is broken); `+0x164` broken; `+0x168` deterioration
//! interval; `+0x16c` deterioration timer; `+0x170` break sound; `+0x174` sound is playing.
//!
//! ## Type fields (`ZTFenceType`)
//! `+0x64` height; `+0x154` esthetic category; `+0x16c` life (the full condition); `+0x170` decayed life (the condition
//! at or below which the fence counts as worn); `+0x190` zoo wall (the animation set lists a `zoowall` member);
//! `+0x191` neither a habitat fence nor a zoo wall; `+0x192` habitat fence (the animation set lists `HabitatFence` or
//! `TankFence`); `+0x193` tank fence; `+0x197` indestructible; `+0x198` electrified.
//!
//! ## Behaviour
//! - A fence is placed `setHealthy` (full strength and condition, a random deterioration interval from the game RNG),
//!   which marks the habitats on both sides dirty (`dirtyHabitatEscapability`) and revalidates the position.
//! - `setAnimation` picks one of nine named animations (`idle`, then the worn and broken variants, each for the three
//!   slopes) by the tile slope under the fence, the condition and whether the type is a gate (its name starts with `g`),
//!   and makes it the whole base of the mixer. A gate opens and closes through `openGate`/`closeGate`, which pass the
//!   type's open or close `SNDSound` (made by vanilla) as the link's sound; `updateAnimation` clears the animating flag
//!   once the gate's animation has run to its end.
//! - `setBroken` zeroes the condition, announces event `0x2732` at the tile a keeper repairs from (`getMWTile`) and starts
//!   the break sound once.
//! - `+0x170` break sound is a `DX8Sound` made with vanilla's `operator_new` and deleted by the destructor through its vtable.
//!
//! ## Differences from vanilla
//! - A missing entity type, or a type that is not a fence type, is read as "not a fence": the queries answer `0`,
//!   `false` or the type-less default where vanilla dereferences null. Vanilla's `getHeight` already answers `1`.
//! - `getDeterioration` answers `0` for a type whose life is `0`, where vanilla divides by zero.
//! - `hasEdgeNeighbor` answers `false` without a world or tile, where vanilla dereferences null.
//! - `setAnimation` does nothing for a type that has no animation of the name it wants, and for a missing or non-fence type, `setHealthy` copies `0` for strength and condition from
//!   one, `openGate`/`closeGate` pass no sound for one; vanilla faults in all three.
//! - `dirtyHabitatEscapability` and `getMWTile` treat a missing tile or habitat record as "nothing to mark" and "not
//!   clear to walk"; vanilla dereferences it.

use crate::game_rand::next as game_rand;
use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentitytype::FIND_ANIM,
        bfmap::TILE_TO_WORLD,
        standalone::{FIX_FENCE_ON_TILE, IS_ZOO_GATE, IS_ZOO_WALL, OPERATOR_DELETE, OPERATOR_NEW},
        zthabitat::GET_GATE as HABITAT_GET_GATE,
        zthabitatmgr::{FENCE_PLACED, FENCE_REMOVED, RECALCULATE_DETERIORATION, REPLACE_GATE},
        ztfence::{
            ADD_TO_MAP, CAN_DETERIORATE, CLOSE_GATE, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, DIRTY_HABITAT_ESCAPABILITY, GET_DETERIORATION, GET_DOES_NOT_DETERIORATE, GET_ESTHETIC_BONUS, GET_HEIGHT,
            GET_MWTILE, GET_SELL_PRICE, HAS_EDGE_NEIGHBOR, IS_ELECTRIFIED, IS_WORTH_FIXING, JUMP_TILE_EDGE, LOAD, MAKE_FENCE, MAKE_GATE, INIT_AFTER_LOAD, MORPH, OPEN_GATE, REMOVE_FROM_MAP, SAVE, SET_ANIMATION, SET_BROKEN,
            SET_HEALTHY, UPDATE, UPDATE_ANIMATION, VALIDATE_POSITION,
        },
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfmap;
use crate::{
    bftile::{is_clear_for_walk, is_clear_for_walk_by},
    bfentity::{
        geometry::{get_tile, tile_at, world_map},
        orientation, ENTITY_TYPE, POSITION, ROTATION,
    },
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    dx8sound,
    globals::{get_module_base, globals},
    gxmixer,
    pool_vec::PoolVec,
    type_setters::is_cast_class,
    util::{ftol_low32, get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method, world_to_tile},
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    zthabitat::ZTHabitat,
    ztbuilding::tick::with_link_entry,
    ztscenery, ztscenerytype,
};

pub(crate) const VTABLE_ZTFENCE: u32 = 0x0062_d808;
pub(crate) const ZTFENCE_SIZE: usize = 0x178;

/// The vanilla layout of a `ZTFence`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTFenceLayout {
    scenery: crate::ztscenery::ZTSceneryLayout,
    pub gate_open: u8,
    pub gate_animating: u8,
    _gap_15a: [u8; 0x2],
    pub strength: i32,
    /// 0 when broken; 500 never deteriorates.
    pub condition: i32,
    pub broken: u8,
    _gap_165: [u8; 0x3],
    /// Deterioration interval.
    pub interval: i32,
    /// Time left until the next condition step.
    pub timer: i32,
    pub break_sound: u32,
    pub sound_playing: u8,
    _gap_175: [u8; 0x3],
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTFenceLayout>() == 0x178);
    assert!(std::mem::offset_of!(ZTFenceLayout, gate_open) == 0x158);
    assert!(std::mem::offset_of!(ZTFenceLayout, gate_animating) == 0x159);
    assert!(std::mem::offset_of!(ZTFenceLayout, strength) == 0x15c);
    assert!(std::mem::offset_of!(ZTFenceLayout, condition) == 0x160);
    assert!(std::mem::offset_of!(ZTFenceLayout, broken) == 0x164);
    assert!(std::mem::offset_of!(ZTFenceLayout, interval) == 0x168);
    assert!(std::mem::offset_of!(ZTFenceLayout, timer) == 0x16c);
    assert!(std::mem::offset_of!(ZTFenceLayout, break_sound) == 0x170);
    assert!(std::mem::offset_of!(ZTFenceLayout, sound_playing) == 0x174);
};

pub(crate) const GATE_OPEN: u32 = std::mem::offset_of!(ZTFenceLayout, gate_open) as u32;
pub(crate) const GATE_ANIMATING: u32 = std::mem::offset_of!(ZTFenceLayout, gate_animating) as u32;
pub(crate) const STRENGTH: u32 = std::mem::offset_of!(ZTFenceLayout, strength) as u32;
pub(crate) const CONDITION: u32 = std::mem::offset_of!(ZTFenceLayout, condition) as u32;
pub(crate) const BROKEN: u32 = std::mem::offset_of!(ZTFenceLayout, broken) as u32;
pub(crate) const INTERVAL: u32 = std::mem::offset_of!(ZTFenceLayout, interval) as u32;
pub(crate) const TIMER: u32 = std::mem::offset_of!(ZTFenceLayout, timer) as u32;
pub(crate) const BREAK_SOUND: u32 = std::mem::offset_of!(ZTFenceLayout, break_sound) as u32;
pub(crate) const SOUND_PLAYING: u32 = std::mem::offset_of!(ZTFenceLayout, sound_playing) as u32;
const MIXER: u32 = 0x74;
/// The mixer's "animation ended" flag.
const ANIMATION_ENDED: u32 = 0xd5;
/// The entity's virtual (screen) position, where a sound plays.
const VIRTUAL_POSITION: u32 = 0xb4;

const VTABLE_SEND_EVENT: u32 = 0x0;
const VTABLE_SET_NAME: u32 = 0x1c;
const VTABLE_CREATE_NAME: u32 = 0x20;
const VTABLE_ADD_TO_MAP: u32 = 0x74;
const VTABLE_REMOVE_FROM_MAP: u32 = 0x78;
const VTABLE_VALIDATE_POSITION: u32 = 0x84;
const VTABLE_SET_STOP_AT_END: u32 = 0xdc;

const EVENT_FENCE_WORN: u32 = 0x2731;
const EVENT_FENCE_BROKEN: u32 = 0x2732;
const EVENT_TAG: u32 = 0x4d;

const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
/// The tile's corner heights, two bits each, one per rotation.
const TILE_CORNERS: u32 = 0x81;

/// `ZTHabitat`: `+0x2c` a show exhibit (never marked dirty), `+0x30` escapability is dirty, `+0x13c`/`+0x140` the
/// begin and end of the surrounding species list, each entry an animal type whose `+0x3b4` is its fence strength.
const HABITAT_IS_SHOW: u32 = 0x2c;
const HABITAT_ESCAPABILITY_DIRTY: u32 = 0x30;
const HABITAT_SPECIES_BEGIN: u32 = 0x13c;
const HABITAT_SPECIES_END: u32 = 0x140;
const SPECIES_FENCE_STRENGTH: u32 = 0x3b4;

const TYPE_STRENGTH: u32 = 0x168;
/// The type strength at which a fence never ages.
const MAX_STRENGTH: i32 = 500;
const TYPE_NAME: u32 = 0xa4;
const TYPE_BREAK_SOUND_NAME: u32 = 0x184;
const TYPE_BREAK_SOUND_ATTENUATION: u32 = 0x178;

const SOUND_SIZE: u32 = 0x24;
const SOUND_SLOT_DELETE: u32 = 0x0;
const SOUND_SLOT_PREPARE: u32 = 0x8;
const SOUND_SLOT_VALID: u32 = 0x14;
const SOUND_SLOT_IS_PLAYING: u32 = 0x54;
const SOUND_SLOT_PLAY: u32 = 0x24;
const SOUND_SLOT_SET_VOLUME: u32 = 0x40;
const SOUND_SLOT_SET_ATTENUATION: u32 = 0x48;
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;

/// The nine animation names `setAnimation` indexes: `slope + 3 * wear` where wear is intact, worn or broken.
const ANIM_NAME_TABLE_RVA: u32 = 0x0023_87b0;
/// The shortest and longest deterioration interval (in ticks) `setHealthy` draws between.
const INTERVAL_MIN_RVA: u32 = 0x0023_883c;
const INTERVAL_MAX_RVA: u32 = 0x0023_8840;
/// `1 / 32768`, scaling the 15-bit random value to a fraction.
const RAND_SCALE_RVA: u32 = 0x0023_22ac;
const GATE_NAME_MARK: u8 = b'g';
const SET_ANIMATION_JITTER: u32 = 2000;
const SAVE_VERSION_HAS_CONDITION: u32 = 0x37;

const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const TYPE_VTABLE_PURCHASE_COST: u32 = 0xa4;

const TYPE_HEIGHT: u32 = 0x64;
const TYPE_LIST_NAME: u32 = 0x98;
const TYPE_STRENGTH_LOSS: u32 = 0x174;
const TYPE_ESTHETIC: u32 = 0x154;
const TYPE_LIFE: u32 = 0x16c;
const TYPE_DECAYED_LIFE: u32 = 0x170;
const TYPE_ZOO_WALL: u32 = 0x190;
const TYPE_PLAIN: u32 = 0x191;
const TYPE_HABITAT_FENCE: u32 = 0x192;
const TYPE_TANK_FENCE: u32 = 0x193;
const TYPE_INDESTRUCTIBLE: u32 = 0x197;
const TYPE_ELECTRIFIED: u32 = 0x198;

/// `CAST_ZTFence`, the tag argument of `isCastClass`.
const FENCE_TAG_RVA: u32 = 0x0023_8660;
/// The sell price of a fence with no condition left.
const WORN_OUT_PRICE_RVA: u32 = 0x0023_0d5c;
/// The fraction of the purchase cost a fence sells for.
const SELL_PRICE_FACTOR_RVA: u32 = 0x0023_4eb8;
/// The further fraction applied once the fence is at or below its decayed life.
const WORN_PRICE_FACTOR_RVA: u32 = 0x0023_0d54;

/// The string a fence's name is compared with before `createName` replaces it: a vanilla global at this address.
const DEFAULT_NAME_RVA: u32 = 0x0023_8084;
/// The NUL-terminated strings `findTypes` is given when `makeFence` / `makeGate` look up the paired type.
const FENCE_FIND_TYPES_RVA: u32 = 0x0023_9014;
const GATE_FIND_TYPES_RVA: u32 = 0x0023_b95c;
const FENCE_NAME_MARK: u8 = b'f';
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
/// The entity's name string.
const ENTITY_NAME: u32 = crate::bfentity::NAME;
/// The tile's flag byte whose bit `2` marks it for a redraw, and the byte whose low two bits mark water.
const TILE_REDRAW: u32 = 0x85;
const TILE_REDRAW_BIT: u8 = 0x2;
const TILE_WATER: u32 = 0x83;
/// `ZTHabitat`: `+0x8c` the gate's tile, `+0x90` the direction the gate faces.
const HABITAT_GATE_TILE: u32 = 0x8c;
const HABITAT_GATE_ROTATION: u32 = 0x90;
const NO_ROTATION: u32 = u32::MAX;

/// What a broken fence reports as its deterioration, in hundredths of a percent.
const BROKEN_DETERIORATION: i32 = 5000;
/// The condition at which a fence does not deteriorate further.
const MAX_CONDITION: i32 = 500;
const BROKEN_ESTHETIC_PENALTY: i32 = 0x2d;
const WORN_ESTHETIC_PENALTY: i32 = 0xb;
/// The slot in a tile's neighbour table that lists the fence on an edge.
const TILE_FENCES: u32 = 0x14;
/// `CAST_ZTSceneryType`.
const SCENERY_TAG_RVA: u32 = 0x0023_8670;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn condition(this: u32) -> i32 {
    word(this + CONDITION) as i32
}

/// The entity's type when it is a `ZTFenceType` (vanilla's `BFEntityTypeCastConst<ZTFenceType>`), else `None`.
fn fence_type(this: u32) -> Option<u32> {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return None;
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type, base() + FENCE_TAG_RVA) }).then_some(entity_type)
}

fn type_flag(entity_type: u32, offset: u32) -> bool {
    byte(entity_type + offset) != 0
}

fn type_int(entity_type: u32, offset: u32) -> i32 {
    word(entity_type + offset) as i32
}

/// `ZTFence::getHeight` (`0x5997fa`): the type's height, or `1` for an entity whose type is not a fence type.
pub(crate) unsafe fn get_height(this: u32) -> u32 {
    fence_type(this).map_or(1, |entity_type| word(entity_type + TYPE_HEIGHT))
}

/// `ZTFence::getSellPrice` (`0x4f945b`): `0` for a fence with no condition left, else the type's purchase cost times a
/// fixed fraction, and times a second fraction once the fence is worn.
pub(crate) unsafe fn get_sell_price(this: u32) -> f32 {
    if condition(this) < 1 {
        return get_from_memory::<f32>(base() + WORN_OUT_PRICE_RVA);
    }
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return 0.0;
    }
    let cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_PURCHASE_COST) };
    let mut price = unsafe { cost(entity_type) } * get_from_memory::<f32>(base() + SELL_PRICE_FACTOR_RVA);
    if condition(this) <= type_int(entity_type, TYPE_DECAYED_LIFE) {
        price *= get_from_memory::<f32>(base() + WORN_PRICE_FACTOR_RVA);
    }
    price
}

/// `ZTFence::getEstheticBonus` (`0x41fb50`): `0` for a zoo wall, else the type's value for `category`, less `0x2d` when
/// broken and less `0xb` when worn.
pub(crate) unsafe fn get_esthetic_bonus(this: u32, category: i32) -> i32 {
    let Some(entity_type) = fence_type(this) else { return 0 };
    if type_flag(entity_type, TYPE_ZOO_WALL) {
        return 0;
    }
    let mut bonus = crate::bfcategory::get_value(entity_type + TYPE_ESTHETIC, category);
    if byte(this + BROKEN) != 0 {
        bonus = bonus.wrapping_sub(BROKEN_ESTHETIC_PENALTY);
    }
    if condition(this) <= type_int(entity_type, TYPE_DECAYED_LIFE) {
        bonus = bonus.wrapping_sub(WORN_ESTHETIC_PENALTY);
    }
    bonus
}

pub(crate) unsafe fn is_broken(this: u32) -> bool {
    byte(this + BROKEN) != 0
}

/// `(condition, life)`: the condition counts down from the type's life to `0`, one per deterioration step.
pub(crate) unsafe fn condition_and_life(this: u32) -> Option<(i32, i32)> {
    fence_type(this).map(|entity_type| (condition(this), type_int(entity_type, TYPE_LIFE)))
}

/// Whether the fence's type is a habitat fence, which alone is ever worth fixing.
pub(crate) unsafe fn is_habitat_fence(this: u32) -> bool {
    fence_type(this).is_some_and(|entity_type| type_flag(entity_type, TYPE_HABITAT_FENCE))
}

/// `ZTFence::getDeterioration` (`0x606787`): `5000` when broken, else the condition as a percentage of the type's life.
pub(crate) unsafe fn get_deterioration(this: u32) -> i32 {
    if byte(this + BROKEN) != 0 {
        return BROKEN_DETERIORATION;
    }
    let Some(entity_type) = fence_type(this) else { return 0 };
    condition(this).wrapping_mul(100).checked_div(type_int(entity_type, TYPE_LIFE)).unwrap_or(0)
}

/// `ZTFence::getDoesNotDeteriorate` (`0x48578e`): the type's indestructible flag.
pub(crate) unsafe fn get_does_not_deteriorate(this: u32) -> bool {
    fence_type(this).is_some_and(|entity_type| type_flag(entity_type, TYPE_INDESTRUCTIBLE))
}

/// `ZTFence::canDeteriorate` (`0x4857b9`): a plain fence or a zoo gate, a zoo wall, a fence at full condition, an
/// indestructible fence and a tank fence never deteriorate.
pub(crate) unsafe fn can_deteriorate(this: u32) -> bool {
    let Some(entity_type) = fence_type(this) else { return false };
    if type_flag(entity_type, TYPE_PLAIN) {
        return false;
    }
    if unsafe { crate::ztscenerytype::is_zoo_gate(entity_type) } {
        return false;
    }
    !type_flag(entity_type, TYPE_ZOO_WALL) && condition(this) != MAX_CONDITION && !type_flag(entity_type, TYPE_INDESTRUCTIBLE) && !type_flag(entity_type, TYPE_TANK_FENCE)
}

/// `ZTFence::isWorthFixing` (`0x4498d7`): a habitat fence that has worn to its decayed life or below.
pub(crate) unsafe fn is_worth_fixing(this: u32) -> bool {
    fence_type(this).is_some_and(|entity_type| type_flag(entity_type, TYPE_HABITAT_FENCE) && condition(this) <= type_int(entity_type, TYPE_DECAYED_LIFE))
}

/// `ZTFence::isElectrified` (`0x4a44a0`): an electrified type that is not broken and whose condition is above its
/// decayed life.
pub(crate) unsafe fn is_electrified(this: u32) -> bool {
    let Some(entity_type) = fence_type(this) else { return false };
    type_flag(entity_type, TYPE_ELECTRIFIED) && byte(this + BROKEN) == 0 && condition(this) > type_int(entity_type, TYPE_DECAYED_LIFE)
}

/// `ZTFence::hasEdgeNeighbor` (`0x48f043`): whether the tile across the fence's own edge lists a fence on the edge facing
/// back.
pub(crate) unsafe fn has_edge_neighbor(this: u32) -> bool {
    let Some(map) = world_map() else { return false };
    let tile = unsafe { get_tile(this) };
    if tile == 0 {
        return false;
    }
    let rotation = word(this + ROTATION);
    let neighbour = bfmap::get_neighbor(map, tile, rotation);
    if neighbour == 0 || rotation == u32::MAX {
        return false;
    }
    let facing = rotation.wrapping_sub(4) & 7;
    word(neighbour + TILE_FENCES + (facing / 2) * 4) != 0
}

unsafe fn call_slot_u32(this: u32, offset: u32, argument: u32) {
    let slot: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(this, offset) };
    unsafe { slot(this, argument) };
}

/// Sends event `kind` (with `ZTFence`'s tag `0x4d`) from the fence about `tile`, through the entity's own `sendEvent`.
unsafe fn send_event(this: u32, kind: u32, tile: u32) {
    let send: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32) = unsafe { virtual_method(this, VTABLE_SEND_EVENT) };
    unsafe { send(this, kind, 0, EVENT_TAG, tile, 0, 1) };
}

/// Whether a type's name begins with `g`: the type is a gate.
pub(crate) fn is_gate_type(entity_type: u32) -> bool {
    let (begin, end) = (word(entity_type + TYPE_NAME), word(entity_type + TYPE_NAME + 4));
    begin != 0 && end != begin && byte(begin) == GATE_NAME_MARK
}

/// Which of the three slope animations a fence uses: `0` flat, `1` rising, `2` falling along its rotation, from the
/// corner heights of the tile under it.
fn slope_index(this: u32) -> u32 {
    let corners = world_map()
        .map(|map| tile_at(map, world_to_tile(word(this + POSITION) as i32), world_to_tile(word(this + POSITION + 4) as i32)))
        .filter(|&tile| tile != 0)
        .map_or(0, |tile| byte(tile + TILE_CORNERS));
    let corner = |shift: u32| i32::from((corners >> shift) & 3);
    let difference = match word(this + ROTATION) {
        0 => i32::from(corners >> 6) - corner(0),
        2 => corner(4) - i32::from(corners >> 6),
        4 => corner(2) - corner(4),
        6 => corner(0) - corner(2),
        _ => 0,
    };
    match difference {
        0 => 0,
        1.. => 1,
        _ => 2,
    }
}

/// `ZTFence::setAnimation` (`0x416ee8`): makes the animation for the slope, the wear and the gate state the whole base of
/// the mixer, clears the mixer, and starts a fence (not a gate) at a random point of the loop. `flag` and `sound` are the
/// link's flag byte and sound.
pub(crate) unsafe fn set_animation(this: u32, flag: u8, sound: u32) {
    let Some(entity_type) = fence_type(this) else { return };
    let gate = is_gate_type(entity_type);
    let mut index = slope_index(this);
    if !gate {
        if condition(this) < 1 {
            index += 6;
        } else if condition(this) <= type_int(entity_type, TYPE_DECAYED_LIFE) {
            index += 3;
        }
    }
    unsafe {
        let name = word(base() + ANIM_NAME_TABLE_RVA + index * 4);
        let anim = FIND_ANIM.hooked()(entity_type as *const u32, name as *const i8) as u32;
        if anim == 0 {
            return;
        }
        with_link_entry([anim, sound, u32::from(flag)], |links| {
            gxmixer::set_base(this + MIXER, links, true);
            gxmixer::total_clear(this + MIXER);
            if !gate {
                gxmixer::update(this + MIXER, (game_rand() % SET_ANIMATION_JITTER) as i32, 0);
            }
        });
    }
}

/// `ZTFence::updateAnimation` (`0x434ad7`): a gate that is not animating does nothing; an animating gate runs its
/// animation stopping at the end, and when it has ended the gate stops animating and takes the animation for its state.
pub(crate) unsafe fn update_animation(this: u32, step: u32) {
    unsafe {
        call_slot_u32(this, VTABLE_SET_STOP_AT_END, 0);
        let mut animating_gate = false;
        let entity_type = word(this + ENTITY_TYPE);
        if entity_type != 0 && is_gate_type(entity_type) {
            if byte(this + GATE_ANIMATING) == 0 {
                return;
            }
            call_slot_u32(this, VTABLE_SET_STOP_AT_END, 1);
            animating_gate = true;
        }
        orientation::update_animation(this, step);
        if animating_gate && byte(this + ANIMATION_ENDED) != 0 {
            save_to_memory(this + ANIMATION_ENDED, 0u8);
            save_to_memory(this + GATE_ANIMATING, 0u8);
            set_animation(this, byte(this + GATE_OPEN), 0);
        }
    }
}

/// `ZTFence::openGate` (`0x426948`): marks the gate open and animating, and plays its opening animation with the type's
/// open sound.
pub(crate) unsafe fn open_gate(this: u32) {
    save_to_memory(this + GATE_OPEN, 1u8);
    save_to_memory(this + GATE_ANIMATING, 1u8);
    let sound = fence_type(this).map_or(0, |entity_type| unsafe { crate::ztscenerysubtypes::fence_get_open_sound(entity_type) as u32 });
    unsafe { set_animation(this, 0, sound) };
}

/// `ZTFence::closeGate` (`0x4268da`): marks the gate closed and animating, and plays its closing animation with the
/// type's close sound.
pub(crate) unsafe fn close_gate(this: u32) {
    save_to_memory(this + GATE_OPEN, 0u8);
    save_to_memory(this + GATE_ANIMATING, 1u8);
    let sound = fence_type(this).map_or(0, |entity_type| unsafe { crate::ztscenerysubtypes::fence_get_close_sound(entity_type) as u32 });
    unsafe { set_animation(this, 1, sound) };
}

/// The habitat record of the tile `this` stands on or across from; marks it dirty when it is not a show exhibit and the
/// fence is broken or an animal type next to it can break fences.
fn mark_escapability_dirty(this: u32, habitat: u32) {
    if habitat == 0 || byte(habitat + HABITAT_IS_SHOW) != 0 {
        return;
    }
    let bashed = byte(this + BROKEN) != 0 || (word(habitat + HABITAT_SPECIES_BEGIN)..word(habitat + HABITAT_SPECIES_END)).step_by(4).any(|entry| word(word(entry) + SPECIES_FENCE_STRENGTH) != 0);
    if bashed {
        save_to_memory(habitat + HABITAT_ESCAPABILITY_DIRTY, 1u8);
    }
}

/// `ZTFence::dirtyHabitatEscapability` (`0x449ab4`): has the habitat manager recalculate its deterioration, then marks the
/// escapability of the habitat the fence stands in, and of the one across the edge it sits on, for recalculation.
pub(crate) unsafe fn dirty_habitat_escapability(this: u32) {
    let manager = globals().zthabitatmgr_ptr() as u32;
    if manager == 0 {
        return;
    }
    unsafe { RECALCULATE_DETERIORATION.hooked()(manager as *const u32) };
    let tile = unsafe { get_tile(this) };
    if tile == 0 {
        return;
    }
    mark_escapability_dirty(this, ztscenery::habitat_at(tile));
    let Some(map) = world_map() else { return };
    let edge = [0u32, 2, 4, 6].into_iter().find(|rotation| word(tile + TILE_FENCES + (rotation / 2) * 4) == this);
    if let Some(rotation) = edge {
        let neighbour = bfmap::get_neighbor(map, tile, rotation);
        if neighbour != 0 {
            mark_escapability_dirty(this, ztscenery::habitat_at(neighbour));
        }
    }
}

/// `ZTFence::setHealthy` (`0x5b391c`): the type's strength and condition, no break, a deterioration interval drawn
/// uniformly between the two global limits (in the x87's 24-bit arithmetic: a single-precision product), then the habitat
/// bookkeeping and a revalidated position.
pub(crate) unsafe fn set_healthy(this: u32) {
    let entity_type = fence_type(this);
    save_to_memory(this + STRENGTH, entity_type.map_or(0, |entity_type| word(entity_type + TYPE_STRENGTH)));
    save_to_memory(this + CONDITION, entity_type.map_or(0, |entity_type| word(entity_type + TYPE_LIFE)));
    let shortest = word(base() + INTERVAL_MIN_RVA) as i32;
    let span = (word(base() + INTERVAL_MAX_RVA) as i32).wrapping_sub(shortest);
    let draw = game_rand();
    let scaled = (draw as f32) * get_from_memory::<f32>(base() + RAND_SCALE_RVA) * (span as f32);
    let interval = ftol_low32(scaled).wrapping_add(shortest);
    save_to_memory(this + BROKEN, 0u8);
    save_to_memory(this + INTERVAL, interval as u32);
    save_to_memory(this + TIMER, interval as u32);
    unsafe {
        dirty_habitat_escapability(this);
        call_slot_u32(this, VTABLE_VALIDATE_POSITION, 1);
    }
}

/// Gives the fence the condition `target`, out of its type's life, as though it had worn to it: `0` breaks it, and a
/// broken fence given more is repaired first. Its strength follows, and passing the type's decayed life announces it as
/// wear does. The caller has checked that it can wear.
pub(crate) unsafe fn set_condition(this: u32, target: i32) {
    unsafe {
        let Some(entity_type) = fence_type(this) else { return };
        let life = type_int(entity_type, TYPE_LIFE);
        if target <= 0 {
            set_broken(this, true);
            return;
        }
        let decayed = type_int(entity_type, TYPE_DECAYED_LIFE);
        let broken = is_broken(this);
        let was_worn = !broken && condition(this) <= decayed;
        if broken {
            set_healthy(this);
        }
        // A fence at `MAX_CONDITION` never deteriorates, which only a type with that much life is meant to have.
        let target = if target == MAX_CONDITION && life != MAX_CONDITION { target - 1 } else { target.min(life) };
        let lost = type_int(entity_type, TYPE_STRENGTH_LOSS).saturating_mul(life.saturating_sub(target));
        save_to_memory(this + CONDITION, target as u32);
        save_to_memory(this + STRENGTH, type_int(entity_type, TYPE_STRENGTH).saturating_sub(lost).max(1) as u32);
        dirty_habitat_escapability(this);
        call_slot_u32(this, VTABLE_VALIDATE_POSITION, 1);
        if !was_worn && target <= decayed {
            let worn = !type_flag(entity_type, TYPE_ELECTRIFIED) || is_electrified(this);
            send_event(this, if worn { EVENT_FENCE_WORN } else { EVENT_FENCE_BROKEN }, get_mw_tile(this, 0));
        }
    }
}

/// Starts the break sound: a new `DX8Sound` of the type's break sound, played at the fence's position. A sound that does
/// not become valid is deleted.
unsafe fn start_break_sound(this: u32, entity_type: u32) {
    unsafe {
        let sound = OPERATOR_NEW.original()(SOUND_SIZE) as u32;
        let sound = if sound == 0 { 0 } else { dx8sound::construct(sound) };
        save_to_memory(this + BREAK_SOUND, sound);
        if sound == 0 {
            return;
        }
        let prepare: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(sound, SOUND_SLOT_PREPARE);
        prepare(sound, word(base() + SOUND_MANAGER_RVA), word(entity_type + TYPE_BREAK_SOUND_NAME));
        let valid: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(sound, SOUND_SLOT_VALID);
        if !low_byte_bool(valid(sound)) {
            call_slot_u32(sound, SOUND_SLOT_DELETE, 1);
            save_to_memory(this + BREAK_SOUND, 0u32);
            return;
        }
        call_slot_u32(sound, SOUND_SLOT_SET_ATTENUATION, word(entity_type + TYPE_BREAK_SOUND_ATTENUATION));
        call_slot_u32(sound, SOUND_SLOT_SET_VOLUME, 0);
        call_slot_u32(sound, SOUND_SLOT_PLAY, this + VIRTUAL_POSITION);
        save_to_memory(this + SOUND_PLAYING, 1u8);
    }
}

/// `ZTFence::setBroken` (`0x4858a4`): a fence that can deteriorate and is not yet broken loses all its condition and
/// strength, takes its broken animation, announces event `0x2732`, and, when `play_sound`, starts the break sound unless
/// one already exists.
pub(crate) unsafe fn set_broken(this: u32, play_sound: bool) {
    unsafe {
        if !can_deteriorate(this) || byte(this + BROKEN) != 0 {
            return;
        }
        save_to_memory(this + CONDITION, 0u32);
        save_to_memory(this + STRENGTH, 0u32);
        save_to_memory(this + BROKEN, 1u8);
        set_animation(this, 0, 0);
        dirty_habitat_escapability(this);
        call_slot_u32(this, VTABLE_VALIDATE_POSITION, 1);
        send_event(this, EVENT_FENCE_BROKEN, get_mw_tile(this, 0));
        crate::scripting::sources::fence_broke(this);
        let entity_type = word(this + ENTITY_TYPE);
        if play_sound && word(this + BREAK_SOUND) == 0 && entity_type != 0 && word(entity_type + TYPE_BREAK_SOUND_NAME) != 0 {
            start_break_sound(this, entity_type);
        }
    }
}

/// `ZTFence::getMWTile` (`0x49e3e2`): the tile a maintenance worker repairs this fence from: one of the two tiles the
/// fence separates. For a given worker (`maint`) the tile in the worker's own habitat that is clear for it to stand on;
/// otherwise (or when there is none) a tile in a show exhibit that is clear to walk on; otherwise any clear one, the
/// fence's own tile being the answer when neither is.
pub(crate) unsafe fn get_mw_tile(this: u32, maint: u32) -> u32 {
    let Some(map) = world_map() else { return 0 };
    unsafe {
        let own = get_tile(this);
        let across = if own == 0 { 0 } else { bfmap::get_neighbor(map, own, word(this + ROTATION)) };
        let (own_habitat, across_habitat) = (ztscenery::habitat_at(own), ztscenery::habitat_at(across));
        if maint != 0 {
            let maint_habitat = ztscenery::habitat_at(get_tile(maint));
            if own_habitat == maint_habitat && is_clear_for_walk_by(own, maint) {
                return own;
            }
            if across_habitat == maint_habitat && is_clear_for_walk_by(across, maint) {
                return across;
            }
        }
        let is_show = |habitat: u32| habitat != 0 && byte(habitat + HABITAT_IS_SHOW) != 0;
        if is_show(own_habitat) && is_clear_for_walk(own) {
            return own;
        }
        if is_show(across_habitat) && is_clear_for_walk(across) {
            return across;
        }
        if is_clear_for_walk(own) || !is_clear_for_walk(across) {
            return own;
        }
        across
    }
}

/// `ZTFence::ZTFence` (`0x5b3a04`): the `ZTScenery` constructor, no gate state, no break and no sound, the `ZTFence`
/// vtable, then `setHealthy`.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { ztscenery::construct(this, entity_type) };
    save_to_memory(this + GATE_OPEN, 0u8);
    save_to_memory(this + GATE_ANIMATING, 0u8);
    save_to_memory(this + BROKEN, 0u8);
    save_to_memory(this + BREAK_SOUND, 0u32);
    save_to_memory(this + SOUND_PLAYING, 0u8);
    save_to_memory(this, VTABLE_ZTFENCE);
    unsafe { set_healthy(this) };
}

/// `ZTFence::~ZTFence` (`0x443f37`): restores the `ZTFence` vtable, deletes the break sound through its vtable, then runs
/// the `ZTScenery` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTFENCE);
    let sound = word(this + BREAK_SOUND);
    if sound != 0 {
        unsafe { call_slot_u32(sound, SOUND_SLOT_DELETE, 1) };
    }
    unsafe { ztscenery::destroy(this) };
}

/// `ZTFence::save` (`0x477e25`): the `ZTScenery` data, then strength, condition, interval and timer; all four are written
/// whatever the earlier ones returned, but none after a failed `ZTScenery` save.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe {
        if !ztscenery::save(this, file) {
            return false;
        }
        let mut all_written = true;
        for field in [STRENGTH, CONDITION, INTERVAL, TIMER] {
            all_written &= write_file_bytes((this + field) as *const u8, 4, file);
        }
        all_written
    }
}

/// `ZTFence::load` (`0x44ff2d`): the `ZTScenery` data; from version `0x37` strength, condition, interval and timer (all
/// four are read whatever the earlier ones returned), earlier saves and a failed `ZTScenery` load use `setHealthy`
/// instead. A successful load revalidates the position.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe {
        let mut ok = ztscenery::load(this, file, version);
        if ok && version >= SAVE_VERSION_HAS_CONDITION {
            for field in [STRENGTH, CONDITION, INTERVAL, TIMER] {
                ok &= read_file_bytes((this + field) as *mut u8, 4, file);
            }
        } else {
            set_healthy(this);
        }
        if !ok {
            return false;
        }
        call_slot_u32(this, VTABLE_VALIDATE_POSITION, 1);
        true
    }
}

/// `ZTFence::initAfterLoad` (`0x594060`): a fence with no condition left is broken without a sound; one at or below its
/// decayed life announces itself (`0x2732` for an electrified type, `0x2731` for any other). Then the `ZTScenery` work.
pub(crate) unsafe fn init_after_load(this: u32) -> bool {
    unsafe {
        if condition(this) < 1 {
            set_broken(this, false);
        } else if let Some(entity_type) = fence_type(this) {
            if condition(this) <= type_int(entity_type, TYPE_DECAYED_LIFE) {
                let worn_out = !type_flag(entity_type, TYPE_ELECTRIFIED) || is_electrified(this);
                send_event(this, if worn_out { EVENT_FENCE_WORN } else { EVENT_FENCE_BROKEN }, get_mw_tile(this, 0));
            }
        }
        ztscenery::init_after_load(this)
    }
}

unsafe fn call_slot(this: u32, offset: u32) -> u32 {
    let slot: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, offset) };
    unsafe { slot(this) }
}

fn mark_tile_redraw(tile: u32) {
    save_to_memory(tile + TILE_REDRAW, byte(tile + TILE_REDRAW) | TILE_REDRAW_BIT);
}

/// `ZTHabitat::recreateOAs`, which vanilla inlines here for every habitat but the world's.
fn recreate_viewing_areas(habitat: u32) {
    if habitat == 0 {
        return;
    }
    let habitat = unsafe { ref_from_memory::<ZTHabitat>(habitat as *const u32) };
    if habitat.unknown_flag_0x2c == 0 {
        habitat.recreate_oas();
    }
}

/// What `addToMap` and `removeFromMap` do about the tile a fence stands on once its edge changed: the tile and all its
/// neighbours are marked for a redraw, the habitat manager is told, and the habitat of the tile has its viewing areas
/// marked for recreation. (Vanilla repeats the last step for the neighbour across the edge but passes the same tile
/// again, which changes nothing, so the repeat is left out.)
unsafe fn refresh_around_edge(map: u32, tile: u32, rotation: u32, placed: bool) {
    mark_tile_redraw(tile);
    let mut neighbours = PoolVec::sized(4);
    bfmap::write_all_neighbors(map, neighbours.out_pointer() as u32, tile);
    for slot in (neighbours.begin()..neighbours.end()).step_by(4) {
        let neighbour = word(slot);
        if neighbour != 0 {
            mark_tile_redraw(neighbour);
        }
    }
    let manager = globals().zthabitatmgr_ptr() as u32;
    if manager != 0 {
        unsafe {
            if placed {
                FENCE_PLACED.hooked()(manager as *const u32, tile as *const u32, rotation);
            } else {
                FENCE_REMOVED.hooked()(manager as *const u32, tile as *const u32, rotation as usize as *const i32);
            }
        }
        recreate_viewing_areas(ztscenery::habitat_at(tile));
    }
}

/// `ZTFence::addToMap` (`0x44cb57`): adds the fence to the map's edge lists; when that worked, gives a fence still named
/// like the default name a new name, marks its tile and the tiles around it for a redraw, tells the habitat manager and
/// flags the draw order for recalculation. A fence whose position is off the map is not refreshed (vanilla faults).
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    let Some(map) = world_map() else { return false };
    unsafe {
        if !bfmap::add_edge(map, this, word(this + ROTATION)) {
            return false;
        }
        if object_bytes(this + ENTITY_NAME) == c_string_bytes(base() + DEFAULT_NAME_RVA) {
            call_slot(this, VTABLE_CREATE_NAME);
        }
        let tile = get_tile(this);
        if tile != 0 {
            refresh_around_edge(map, tile, word(this + ROTATION), true);
        }
        crate::leaf_queries::set_needs_order_recalculate(1);
    }
    true
}

/// `ZTFence::removeFromMap` (`0x4ffd6e`): takes the fence out of the map's edge lists; unless `keep_contents`, refreshes
/// the tile and the habitat manager as `addToMap` does (for a removal). The draw order is flagged for recalculation
/// either way.
pub(crate) unsafe fn remove_from_map(this: u32, keep_contents: bool) {
    let Some(map) = world_map() else { return };
    unsafe {
        let rotation = word(this + ROTATION);
        crate::bfmap::remove_edge(map, this);
        if !keep_contents {
            let tile = get_tile(this);
            if tile != 0 {
                refresh_around_edge(map, tile, rotation, false);
            }
        }
        crate::leaf_queries::set_needs_order_recalculate(1);
    }
}

/// `ZTFence::validatePosition` (`0x449fb2`): `ZTScenery::validatePosition`, then the animation for the gate state. For a
/// gate that is not animating that is the state it is in (`1` open); for one that is, the state it is heading to.
pub(crate) unsafe fn validate_position(this: u32, snap: bool) {
    unsafe {
        ztscenery::validate_position(this, snap);
        let mut flag = 0u8;
        let entity_type = word(this + ENTITY_TYPE);
        if entity_type != 0 && is_gate_type(entity_type) {
            flag = byte(this + GATE_OPEN);
            if byte(this + GATE_ANIMATING) != 0 {
                flag = u8::from(flag == 0);
            }
        }
        set_animation(this, flag, 0);
    }
}

/// `ZTFence::morph` (`0x48676c`): does nothing unless `new_type` is a fence type. A habitat fence that becomes another
/// kind of fence is a removal (and, from a gate, a replacement of the habitat's gate); a fence that becomes a habitat fence
/// from another kind is a placement; the habitat manager is told after the type and the condition are reset. A gate keeps
/// its name.
pub(crate) unsafe fn morph(this: u32, new_type: u32, replace: bool) {
    unsafe {
        let is_fence_type = new_type != 0 && {
            let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(new_type, TYPE_VTABLE_IS_CAST_CLASS);
            low_byte_bool(is_cast_class(new_type, base() + FENCE_TAG_RVA))
        };
        if !is_fence_type {
            return;
        }
        let current = fence_type(this);
        let current_is_habitat_fence = current.is_some_and(|entity_type| type_flag(entity_type, TYPE_HABITAT_FENCE));
        let (mut placed, mut removed, mut replace) = (false, false, replace);
        if type_flag(new_type, TYPE_HABITAT_FENCE) {
            placed = !current_is_habitat_fence;
        } else if current_is_habitat_fence {
            removed = true;
            replace |= current.is_some_and(is_gate_type);
        }
        let name = VanillaString::from_bytes(&object_bytes(this + ENTITY_NAME));
        ztscenery::morph(this, new_type, replace);
        let entity_type = word(this + ENTITY_TYPE);
        if entity_type != 0 && is_gate_type(entity_type) {
            call_slot_u32(this, VTABLE_SET_NAME, name.as_ptr() as u32);
        }
        set_healthy(this);
        let manager = globals().zthabitatmgr_ptr() as u32;
        if manager != 0 {
            let tile = get_tile(this);
            let rotation = word(this + ROTATION);
            if placed {
                if tile != 0 {
                    FENCE_PLACED.hooked()(manager as *const u32, tile as *const u32, rotation);
                }
            } else if removed {
                if tile != 0 {
                    FENCE_REMOVED.hooked()(manager as *const u32, tile as *const u32, rotation as usize as *const i32);
                }
                REPLACE_GATE.hooked()(manager as *const u32);
            }
        }
        crate::leaf_queries::set_needs_order_recalculate(1);
    }
}

/// The last type the world's `findTypes` returns for the fence type's list name and the string at `class_rva`, or `None`
/// when there is none.
unsafe fn find_paired_type(entity_type: u32, class_rva: u32) -> Option<u32> {
    let world = crate::bfentity::geometry::world_manager();
    if world == 0 {
        return None;
    }
    let fence_tag = VanillaString::from_bytes(&object_bytes(base() + FENCE_TAG_RVA));
    let list_name = VanillaString::from_bytes(&object_bytes(entity_type + TYPE_LIST_NAME));
    let class = VanillaString::from_bytes(&c_string_bytes(base() + class_rva));
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32) -> *const [u32; 3];
    let mut found = PoolVec::four_byte_elements();
    unsafe {
        let find_types: FindTypes = virtual_method(world, WORLD_VTABLE_FIND_TYPES);
        find_types(world, found.out_pointer(), fence_tag.as_ptr(), list_name.as_ptr(), class.as_ptr());
    }
    let count = found.end().wrapping_sub(found.begin()) >> 2;
    (count != 0).then(|| word(found.begin() + (count - 1) * 4))
}

/// The first byte of the type's name, or `None` for an empty name.
fn type_name_mark(entity_type: u32) -> Option<u8> {
    let (begin, end) = (word(entity_type + TYPE_NAME), word(entity_type + TYPE_NAME + 4));
    (begin != 0 && end != begin).then(|| byte(begin))
}

/// `ZTFence::makeFence` (`0x4f93da`): a gate takes the last fence type the world lists for its name.
pub(crate) unsafe fn make_fence(this: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 || type_name_mark(entity_type) != Some(GATE_NAME_MARK) {
        return;
    }
    if let Some(fence) = unsafe { find_paired_type(entity_type, FENCE_FIND_TYPES_RVA) } {
        save_to_memory(this + ENTITY_TYPE, fence);
    }
}

/// `ZTFence::makeGate` (`0x46600c`): a fence whose type name starts with `f` takes the last gate type the world lists for
/// its name and starts healthy.
pub(crate) unsafe fn make_gate(this: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 || type_name_mark(entity_type) != Some(FENCE_NAME_MARK) {
        return;
    }
    if let Some(gate) = unsafe { find_paired_type(entity_type, GATE_FIND_TYPES_RVA) } {
        save_to_memory(this + ENTITY_TYPE, gate);
        unsafe { set_healthy(this) };
    }
}

/// `ZTFence::jumpTileEdge` (`0x46723b`): moves the fence to the same edge of the tile across it, facing back. A gate that
/// is its habitat's gate updates the habitat's gate tile and direction first. The fence leaves the map and re-enters it
/// at the new position. A fence with no tile or no tile across it does not move (vanilla faults).
pub(crate) unsafe fn jump_tile_edge(this: u32) {
    let Some(map) = world_map() else { return };
    unsafe {
        let tile = get_tile(this);
        if tile == 0 {
            return;
        }
        let rotation = word(this + ROTATION);
        let neighbour = bfmap::get_neighbor(map, tile, rotation);
        if neighbour == 0 {
            return;
        }
        let facing = if rotation == NO_ROTATION { NO_ROTATION } else { rotation.wrapping_sub(4) & 7 };
        let snapped = crate::bftile::snap_to_edge(facing);
        let mut world = [0i32; 3];
        TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), (neighbour + TILE_X) as *const i32, snapped.as_ptr());
        let habitat = ztscenery::habitat_at(tile);
        let entity_type = word(this + ENTITY_TYPE);
        if entity_type != 0 && is_gate_type(entity_type) && habitat != 0 && HABITAT_GET_GATE.hooked()(habitat as *const u32) as u32 == this {
            save_to_memory(habitat + HABITAT_GATE_ROTATION, facing);
            save_to_memory(habitat + HABITAT_GATE_TILE, neighbour);
        }
        call_slot_u32(this, VTABLE_REMOVE_FROM_MAP, 0);
        let virtual_position = crate::bfmap::world_to_virtual(map, world);
        save_to_memory(this + VIRTUAL_POSITION, virtual_position);
        orientation::set_world_pos(this, world.as_ptr() as u32);
        save_to_memory(this + ROTATION, facing);
        call_slot(this, VTABLE_ADD_TO_MAP);
    }
}

/// Whether the habitat tile's flag byte marks water.
fn is_wet(tile: u32) -> bool {
    byte(tile + TILE_WATER) & 3 != 0
}

/// The deterioration step of `update`: `false` when vanilla returns without going on to the break sound.
///
/// A fence in the zoo that can wear (not a zoo wall, a gate, a fence of strength `500` or a broken one) ages only while
/// nothing keeps it from being reached: its own tile is clear to walk and dry, or the tile across it is, with no zoo wall
/// beside. Aging runs the timer down by `step`; when it runs out the condition drops one step, the strength by the
/// type's loss (never below `1`), a spent condition breaks the fence and the timer restarts. Reaching the type's decayed
/// life announces the fence worn (`0x2731`, or `0x2732` for an electrified type that no longer shocks).
unsafe fn tick_deterioration(this: u32, step: u32) -> bool {
    unsafe {
        let tile = get_tile(this);
        if tile == 0 || !crate::bftile::is_in_zoo(tile, true) {
            return true;
        }
        let Some(entity_type) = fence_type(this) else { return true };
        if type_flag(entity_type, TYPE_ZOO_WALL) || is_gate_type(entity_type) || type_int(entity_type, TYPE_STRENGTH) == MAX_STRENGTH || byte(this + BROKEN) != 0 {
            return true;
        }
        if !is_clear_for_walk(tile) || is_wet(tile) {
            let Some(map) = world_map() else { return true };
            let rotation = word(this + ROTATION);
            let across = bfmap::get_neighbor(map, tile, rotation);
            if across != 0 {
                if !is_clear_for_walk(across) || is_wet(across) {
                    return false;
                }
                if rotation != NO_ROTATION {
                    let beside = word(across + TILE_FENCES + (rotation.wrapping_sub(4) & 7) / 2 * 4);
                    if beside != 0 && fence_type(beside).is_some_and(|beside_type| type_flag(beside_type, TYPE_ZOO_WALL)) {
                        return false;
                    }
                }
            }
        }
        if type_flag(entity_type, TYPE_TANK_FENCE) {
            return false;
        }
        let timer = (word(this + TIMER) as i32).wrapping_sub(step as i32);
        save_to_memory(this + TIMER, timer as u32);
        if timer > 0 {
            return true;
        }
        let remaining = condition(this).wrapping_sub(1);
        save_to_memory(this + CONDITION, remaining as u32);
        let strength = (word(this + STRENGTH) as i32).wrapping_sub(type_int(entity_type, TYPE_STRENGTH_LOSS));
        save_to_memory(this + STRENGTH, strength.max(1) as u32);
        if remaining < 1 {
            set_broken(this, false);
        }
        save_to_memory(this + TIMER, word(this + INTERVAL));
        set_animation(this, 0, 0);
        if condition(this) == type_int(entity_type, TYPE_DECAYED_LIFE) {
            let worn = !type_flag(entity_type, TYPE_ELECTRIFIED) || is_electrified(this);
            send_event(this, if worn { EVENT_FENCE_WORN } else { EVENT_FENCE_BROKEN }, get_mw_tile(this, 0));
        }
        dirty_habitat_escapability(this);
        true
    }
}

/// Forgets the break sound once it has finished playing.
unsafe fn tick_break_sound(this: u32) {
    if byte(this + SOUND_PLAYING) == 0 {
        return;
    }
    let sound = word(this + BREAK_SOUND);
    if sound != 0 {
        unsafe {
            let is_playing: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(sound, SOUND_SLOT_IS_PLAYING);
            if low_byte_bool(is_playing(sound)) {
                return;
            }
            call_slot_u32(sound, SOUND_SLOT_DELETE, 1);
        }
        save_to_memory(this + BREAK_SOUND, 0u32);
    }
    save_to_memory(this + SOUND_PLAYING, 0u8);
}

/// `ZTFence::update` (`0x434b1d`): `ZTScenery::update`, the deterioration step, then the break sound's upkeep.
pub(crate) unsafe fn update(this: u32, step: u32) {
    unsafe {
        ztscenery::update(this, step);
        if tick_deterioration(this, step) {
            tick_break_sound(this);
        }
    }
}

/// `isZooWall` (`0x005947b2`): whether `entity` is a fence whose type is part of the zoo's outer wall.
pub(crate) fn is_zoo_wall(entity: u32) -> bool {
    entity != 0 && fence_type(entity).is_some_and(|entity_type| type_flag(entity_type, TYPE_ZOO_WALL))
}

/// `isZooGate` (`0x0059486c`): whether `entity` is scenery whose type is a zoo gate.
pub(crate) fn is_zoo_gate(entity: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = word(entity + ENTITY_TYPE);
    entity_type != 0 && is_cast_class(entity_type, SCENERY_TAG_RVA) && unsafe { ztscenerytype::is_zoo_gate(entity_type) }
}

/// Heals the fence on `tile`'s edge in `direction`, if there is one.
unsafe fn heal_edge(tile: u32, direction: i32) {
    if direction == -1 {
        return;
    }
    let fence = word(tile.wrapping_add(TILE_FENCES).wrapping_add(((direction / 2) * 4) as u32));
    if fence != 0 && fence_type(fence).is_some() {
        unsafe { set_healthy(fence) };
    }
}

/// `fixFenceOnTile` (`0x0059a4a4`): heals the fence on `tile`'s edge in `direction`, then the one on the facing edge of
/// the neighbour that way.
pub(crate) unsafe fn fix_fence_on_tile(tile: u32, direction: u32) {
    if tile == 0 {
        return;
    }
    unsafe { heal_edge(tile, direction as i32) };
    let Some(map) = world_map() else { return };
    if direction == NO_ROTATION {
        return;
    }
    let neighbour = bfmap::get_neighbor(map, tile, direction);
    if neighbour != 0 {
        unsafe { heal_edge(neighbour, (direction.wrapping_sub(4) & 7) as i32) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(IS_ZOO_WALL)]
    unsafe extern "cdecl" fn is_zoo_wall_detour(entity: *const u32) -> bool {
        is_zoo_wall(entity as u32)
    }

    #[detour(IS_ZOO_GATE)]
    unsafe extern "cdecl" fn is_zoo_gate_detour(entity: *const u32) -> bool {
        is_zoo_gate(entity as u32)
    }

    #[detour(FIX_FENCE_ON_TILE)]
    unsafe extern "cdecl" fn fix_fence_on_tile_detour(tile: *const u32, direction: u32) {
        unsafe { fix_fence_on_tile(tile as u32, direction) };
    }

    #[detour(GET_HEIGHT)]
    unsafe extern "thiscall" fn get_height_detour(this: *const u32) -> u32 {
        unsafe { get_height(this as u32) }
    }

    #[detour(GET_SELL_PRICE)]
    unsafe extern "thiscall" fn get_sell_price_detour(this: *const u32) -> f32 {
        unsafe { get_sell_price(this as u32) }
    }

    #[detour(GET_ESTHETIC_BONUS)]
    unsafe extern "thiscall" fn get_esthetic_bonus_detour(this: *const u32, category: i32) -> i32 {
        unsafe { get_esthetic_bonus(this as u32, category) }
    }

    #[detour(GET_DETERIORATION)]
    unsafe extern "thiscall" fn get_deterioration_detour(this: *const c_void) -> i32 {
        unsafe { get_deterioration(this as u32) }
    }

    #[detour(GET_DOES_NOT_DETERIORATE)]
    unsafe extern "fastcall" fn get_does_not_deteriorate_detour(this: *const u32) -> bool {
        unsafe { get_does_not_deteriorate(this as u32) }
    }

    #[detour(CAN_DETERIORATE)]
    unsafe extern "thiscall" fn can_deteriorate_detour(this: *const u32) -> bool {
        unsafe { can_deteriorate(this as u32) }
    }

    #[detour(IS_WORTH_FIXING)]
    unsafe extern "thiscall" fn is_worth_fixing_detour(this: *const u32) -> bool {
        unsafe { is_worth_fixing(this as u32) }
    }

    #[detour(IS_ELECTRIFIED)]
    unsafe extern "thiscall" fn is_electrified_detour(this: *const c_void) -> bool {
        unsafe { is_electrified(this as u32) }
    }

    #[detour(HAS_EDGE_NEIGHBOR)]
    unsafe extern "thiscall" fn has_edge_neighbor_detour(this: *const c_void) -> bool {
        unsafe { has_edge_neighbor(this as u32) }
    }

    #[detour(SET_ANIMATION)]
    unsafe extern "thiscall" fn set_animation_detour(this: *const u32, flag: u8, sound: u32) {
        unsafe { set_animation(this as u32, flag, sound) }
    }

    #[detour(UPDATE_ANIMATION)]
    unsafe extern "thiscall" fn update_animation_detour(this: *const u32, step: u32) {
        unsafe { update_animation(this as u32, step) }
    }

    #[detour(OPEN_GATE)]
    unsafe extern "thiscall" fn open_gate_detour(this: *const c_void) {
        unsafe { open_gate(this as u32) }
    }

    #[detour(CLOSE_GATE)]
    unsafe extern "thiscall" fn close_gate_detour(this: *const c_void) {
        unsafe { close_gate(this as u32) }
    }

    #[detour(DIRTY_HABITAT_ESCAPABILITY)]
    unsafe extern "thiscall" fn dirty_habitat_escapability_detour(this: *const u32) {
        unsafe { dirty_habitat_escapability(this as u32) }
    }

    #[detour(SET_HEALTHY)]
    unsafe extern "thiscall" fn set_healthy_detour(this: *const u32) {
        unsafe { set_healthy(this as u32) }
    }

    #[detour(SET_BROKEN)]
    unsafe extern "thiscall" fn set_broken_detour(this: *const u32, play_sound: bool) {
        unsafe { set_broken(this as u32, play_sound) }
    }

    #[detour(GET_MWTILE)]
    unsafe extern "thiscall" fn get_mw_tile_detour(this: *const u32, maint: i32) -> *const c_void {
        unsafe { get_mw_tile(this as u32, maint as u32) as usize as *const c_void }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: i32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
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

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load(this as u32, file as *const u8, version) }
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load_detour(this: *const u32, _version: u32) -> bool {
        unsafe { init_after_load(this as u32) }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, keep_contents: bool) {
        unsafe { remove_from_map(this as u32, keep_contents) }
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position_detour(this: *const u32, snap: bool) {
        unsafe { validate_position(this as u32, snap) }
    }

    #[detour(MORPH)]
    unsafe extern "thiscall" fn morph_detour(this: *const u32, new_type: *const u32, replace: bool) {
        unsafe { morph(this as u32, new_type as u32, replace) }
    }

    #[detour(MAKE_FENCE)]
    unsafe extern "thiscall" fn make_fence_detour(this: *const u32) {
        unsafe { make_fence(this as u32) }
    }

    #[detour(MAKE_GATE)]
    unsafe extern "thiscall" fn make_gate_detour(this: *const u32) {
        unsafe { make_gate(this as u32) }
    }

    #[detour(JUMP_TILE_EDGE)]
    unsafe extern "thiscall" fn jump_tile_edge_detour(this: *const u32) {
        unsafe { jump_tile_edge(this as u32) }
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const u32, step: u32) {
        unsafe { update(this as u32, step) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_height(this: u32) -> u32 {
            unsafe { super::GET_HEIGHT_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sell_price(this: u32) -> f32 {
            unsafe { super::GET_SELL_PRICE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_esthetic_bonus(this: u32, category: i32) -> i32 {
            unsafe { super::GET_ESTHETIC_BONUS_DETOUR.call(this as *const u32, category) }
        }
        pub(crate) fn get_deterioration(this: u32) -> i32 {
            unsafe { super::GET_DETERIORATION_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn get_does_not_deteriorate(this: u32) -> bool {
            unsafe { super::GET_DOES_NOT_DETERIORATE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn can_deteriorate(this: u32) -> bool {
            unsafe { super::CAN_DETERIORATE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_worth_fixing(this: u32) -> bool {
            unsafe { super::IS_WORTH_FIXING_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_electrified(this: u32) -> bool {
            unsafe { super::IS_ELECTRIFIED_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn has_edge_neighbor(this: u32) -> bool {
            unsafe { super::HAS_EDGE_NEIGHBOR_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn set_animation(this: u32, flag: u8, sound: u32) {
            unsafe { super::SET_ANIMATION_DETOUR.call(this as *const u32, flag, sound) }
        }
        pub(crate) fn update_animation(this: u32, step: u32) {
            unsafe { super::UPDATE_ANIMATION_DETOUR.call(this as *const u32, step) }
        }
        pub(crate) fn open_gate(this: u32) {
            unsafe { super::OPEN_GATE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn close_gate(this: u32) {
            unsafe { super::CLOSE_GATE_DETOUR.call(this as *const std::ffi::c_void) }
        }
        pub(crate) fn dirty_habitat_escapability(this: u32) {
            unsafe { super::DIRTY_HABITAT_ESCAPABILITY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_healthy(this: u32) {
            unsafe { super::SET_HEALTHY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_broken(this: u32, play_sound: bool) {
            unsafe { super::SET_BROKEN_DETOUR.call(this as *const u32, play_sound) }
        }
        pub(crate) fn get_mw_tile(this: u32, maint: u32) -> u32 {
            unsafe { super::GET_MWTILE_DETOUR.call(this as *const u32, maint as i32) as usize as u32 }
        }
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as i32) };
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
        pub(crate) fn init_after_load(this: u32) -> bool {
            unsafe { super::INIT_AFTER_LOAD_DETOUR.call(this as *const u32, 0) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { super::ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32, keep_contents: bool) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const u32, keep_contents) }
        }
        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const u32, snap) }
        }
        pub(crate) fn morph(this: u32, new_type: u32, replace: bool) {
            unsafe { super::MORPH_DETOUR.call(this as *const u32, new_type as *const u32, replace) }
        }
        pub(crate) fn make_fence(this: u32) {
            unsafe { super::MAKE_FENCE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn make_gate(this: u32) {
            unsafe { super::MAKE_GATE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn jump_tile_edge(this: u32) {
            unsafe { super::JUMP_TILE_EDGE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update(this: u32, step: u32) {
            unsafe { super::UPDATE_DETOUR.call(this as *const u32, step) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztfence detours: {e:?}");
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
