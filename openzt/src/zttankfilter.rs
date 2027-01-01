//! `ZTTankFilter`, the `ZTScenery` subclass that cleans a tank's water. An instance is `0x1a8` bytes: a `ZTScenery` plus
//! the condition, timers, upkeep totals, dates and sounds below. It is still read and written by un-ported vanilla code,
//! so it keeps vanilla's layout and is built in place.
//!
//! ## Fields (past `ZTScenery`'s `0x158`)
//! - `+0x158`: the tank-side `BFTile*` the filter faces (`0` when unplaced).
//! - `+0x15c`: health; `0` is broken, a value at or below the type's decayed health is decayed.
//! - `+0x160`/`+0x164`: the decay and filter timers in milliseconds, seeded from the type's seconds times `1000`.
//! - `+0x168`/`+0x16c`/`+0x170`: upkeep paid last month, this month and in total.
//! - `+0x178`/`+0x180`: the purchase and last service dates (`FILETIME`s, low then high word).
//! - `+0x188`: age in months, from `1`. `+0x18c`: the date check timer, `3000` ms.
//! - `+0x190`: switched off (no water or no tank), a byte.
//! - `+0x194`/`+0x198`: the healthy and decayed `SNDSound*` (`8` bytes, `operator_new`), `0` when the type names no
//!   sound. The destructor stops and deletes them through their vtables.
//! - `+0x19c`: the bubbles entity type, the first `findTypes("objects", "other", "tankbub1")` result (`0` if none).
//! - `+0x1a0`: the bubbles entity id (`0` for none). `+0x1a4`: the bubbles timer, `0` until `addBubbles` sets `3000`.
//!
//! The other half of the link is `ZTTankExhibit+0x1b0`, the attached filter's entity id (`-1` for none).
//!
//! ## Type fields read here (`ZTTankFilterType`)
//! `+0x168` starting health, `+0x16c` decayed health, `+0x170` decay seconds, `+0x174` filter delay seconds, `+0x178`
//! upkeep, `+0x17c`/`+0x180` the healthy and decayed clean amounts, `+0x184` the healthy sound name, `+0x190` the decayed
//! sound name (`{begin, end, capacity}` strings), `+0x19c`/`+0x1a0` their attenuations.
//!
//! ## Differences from vanilla
//! Where vanilla faults the port does nothing or answers the safe way:
//! - a missing entity type, game manager or world manager is skipped (a missing game manager reads as the zero date);
//! - `isStillAttached` with a null filter, a tile with no habitat, or a missing habitat answers `false`;
//! - `checkCanPlace` with no tile or no world answers "no direction" (`-1`); a tile with no habitat is not a tank.
//!
//! - `update` with a tank whose recorded filter id names no entity, or a filter that sits in no habitat table cell, treats
//!   the cell as "not a tank" (vanilla reads through null);
//! - `setCurrentAnimation` leaves the mixer alone when the type has no animation of the wanted name (vanilla reads
//!   through null);
//! - `chargeUpkeep` with no game manager or type pays nothing; `updateSoundVolumes` with no type does nothing.
//!

use openzt_detour::generated::{
    bfentitytype::FIND_ANIM,
    bfmap::{TILE_TO_WORLD},
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    zoostatus::SPEND_BUILDING_UPKEEP,
    zttankexhibit::{CLEAN_WATER_AMOUNT, VALIDATE_FILTER_POSITION},
    zttankfilter::{
        ADD_BUBBLES, ADD_TO_MAP, CHARGE_UPKEEP, CHECK_CAN_PLACE, CONSTRUCTOR, DECAY, DESTRUCTOR_0, DESTRUCTOR_1, FILTER, GET_SELL_PRICE, IS_STILL_ATTACHED, LOAD, REMOVE_BUBBLES,
        INIT_AFTER_LOAD, REMOVE_FROM_MAP, RESET_INFO, SAVE, SERVICE, SET_BROKEN, SET_CURRENT_ANIMATION, SET_DECAYED, SET_HEALTHY, START_APPROPRIATE_SOUND, START_DECAYED_SOUND, START_HEALTHY_SOUND, STOP_ALL_SOUNDS, UPDATE,
        UPDATE_SOUND_VOLUMES, VERIFY_BUBBLES_POSITION,
    },
    ztgamemgr::{GET_DATE, SUBTRACT_CASH},
    ztmapview::{ADD_UNDO_ACTION, PREPARE_TO_DELETE_ENTITY},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfmap;
use crate::{
    bfentity::{
        geometry::{get_tile, world_manager, world_map},
        orientation, ENTITY_TYPE,
    },
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    globals::{get_module_base, globals},
    pool_vec::PoolVec,
    util::{ftol_low32, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    ztbuilding::lifecycle::app_byte,
    ztscenery::{self, habitat_at},
};

pub(crate) const VTABLE_ZTTANKFILTER: u32 = 0x0062_de40;
pub(crate) const ZTTANKFILTER_SIZE: usize = 0x1a8;
/// Class tag (RVA) the entity type's `isCastClass` takes to test for a tank filter type.
pub const TANK_FILTER_TYPE_TAG_RVA: u32 = 0x0023_87a0;

/// The vanilla layout of a `ZTTankFilter`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTTankFilterLayout {
    scenery: crate::ztscenery::ZTSceneryLayout,
    pub facing_tile: u32,
    pub health: i32,
    pub decay_timer: i32,
    pub filter_timer: i32,
    pub upkeep_last_month: i32,
    pub upkeep_this_month: i32,
    pub upkeep_total: i32,
    _gap_174: [u8; 0x4],
    pub purchase_date: [u32; 2],
    pub service_date: [u32; 2],
    pub age_months: i32,
    pub date_timer: i32,
    pub switched_off: u8,
    _gap_191: [u8; 0x3],
    pub healthy_sound: u32,
    pub decayed_sound: u32,
    pub bubbles_type: u32,
    pub bubbles_id: u32,
    pub bubbles_timer: i32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTTankFilterLayout>() == 0x1a8);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, facing_tile) == 0x158);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, health) == 0x15c);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, decay_timer) == 0x160);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, filter_timer) == 0x164);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, upkeep_last_month) == 0x168);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, upkeep_this_month) == 0x16c);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, upkeep_total) == 0x170);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, purchase_date) == 0x178);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, service_date) == 0x180);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, age_months) == 0x188);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, date_timer) == 0x18c);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, switched_off) == 0x190);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, healthy_sound) == 0x194);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, decayed_sound) == 0x198);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, bubbles_type) == 0x19c);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, bubbles_id) == 0x1a0);
    assert!(std::mem::offset_of!(ZTTankFilterLayout, bubbles_timer) == 0x1a4);
};

pub(crate) const FACING_TILE: u32 = std::mem::offset_of!(ZTTankFilterLayout, facing_tile) as u32;
pub(crate) const HEALTH: u32 = std::mem::offset_of!(ZTTankFilterLayout, health) as u32;
pub(crate) const DECAY_TIMER: u32 = std::mem::offset_of!(ZTTankFilterLayout, decay_timer) as u32;
pub(crate) const FILTER_TIMER: u32 = std::mem::offset_of!(ZTTankFilterLayout, filter_timer) as u32;
pub(crate) const UPKEEP_LAST_MONTH: u32 = std::mem::offset_of!(ZTTankFilterLayout, upkeep_last_month) as u32;
pub(crate) const UPKEEP_THIS_MONTH: u32 = std::mem::offset_of!(ZTTankFilterLayout, upkeep_this_month) as u32;
pub(crate) const UPKEEP_TOTAL: u32 = std::mem::offset_of!(ZTTankFilterLayout, upkeep_total) as u32;
pub(crate) const PURCHASE_DATE: u32 = std::mem::offset_of!(ZTTankFilterLayout, purchase_date) as u32;
pub(crate) const SERVICE_DATE: u32 = std::mem::offset_of!(ZTTankFilterLayout, service_date) as u32;
pub(crate) const AGE_MONTHS: u32 = std::mem::offset_of!(ZTTankFilterLayout, age_months) as u32;
pub(crate) const DATE_TIMER: u32 = std::mem::offset_of!(ZTTankFilterLayout, date_timer) as u32;
pub(crate) const SWITCHED_OFF: u32 = std::mem::offset_of!(ZTTankFilterLayout, switched_off) as u32;
pub(crate) const HEALTHY_SOUND: u32 = std::mem::offset_of!(ZTTankFilterLayout, healthy_sound) as u32;
pub(crate) const DECAYED_SOUND: u32 = std::mem::offset_of!(ZTTankFilterLayout, decayed_sound) as u32;
pub(crate) const BUBBLES_TYPE: u32 = std::mem::offset_of!(ZTTankFilterLayout, bubbles_type) as u32;
pub(crate) const BUBBLES_ID: u32 = std::mem::offset_of!(ZTTankFilterLayout, bubbles_id) as u32;
pub(crate) const BUBBLES_TIMER: u32 = std::mem::offset_of!(ZTTankFilterLayout, bubbles_timer) as u32;

const TYPE_STARTING_HEALTH: u32 = 0x168;
const TYPE_DECAYED_HEALTH: u32 = 0x16c;
const TYPE_DECAY_SECONDS: u32 = 0x170;
const TYPE_FILTER_SECONDS: u32 = 0x174;
const TYPE_HEALTHY_SOUND_NAME: u32 = 0x184;
const TYPE_DECAYED_SOUND_NAME: u32 = 0x190;
const TYPE_UPKEEP: u32 = 0x178;
const TYPE_CLEAN_HEALTHY: u32 = 0x17c;
const TYPE_CLEAN_DECAYED: u32 = 0x180;
const TYPE_HEALTHY_ATTENUATION: u32 = 0x19c;
const TYPE_DECAYED_ATTENUATION: u32 = 0x1a0;
const TYPE_VTABLE_PURCHASE_COST: u32 = 0xa4;
const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const TYPE_VTABLE_CREATE_ENTITY: u32 = 0x24;

/// `BFEntity` fields: the screen position (three words), the world position, the id and the rotation.
const VIRTUAL_POSITION: u32 = 0xb4;
const POSITION: u32 = crate::bfentity::POSITION;
const ENTITY_ID: u32 = crate::bfentity::ID;
const ROTATION: u32 = crate::bfentity::ROTATION;
const ENTITY_VTABLE_VALIDATE_POSITION: u32 = 0x84;
const ENTITY_VTABLE_SET_IS_REMOVED: u32 = 0xa8;

/// `ZTTankExhibit` fields: the owned tile list's sentinel, and the water level.
const TANK_OWNED_TILES: u32 = 0x40;
const TANK_WATER_LEVEL: u32 = crate::zthabitat::tank_exhibit::tank_offsets::WATER_LEVEL;
/// A tile list node's payload, and a tile's height.
const TILE_LIST_PAYLOAD: u32 = 0x8;
const TILE_HEIGHT: u32 = 0x3c;
const TILE_X: u32 = 0x34;
/// The bubbles rest this far (world units) below the water's surface height `level * 16`.
const SURFACE_OFFSET: i32 = 0x30;
/// The centre of a tile, in world units.
const TILE_CENTRE: i32 = 0x20;

const GAME_MGR_ZOO_STATUS: u32 = 0x10;
/// The habitat manager's "something changed" byte.
const HABITAT_MGR_DIRTY: u32 = 0x6d;
/// The app byte that is set while a game loads.
const APP_LOAD_IN_PROGRESS: u32 = 0x441;

/// RVAs: the animation names, the sound manager's cell, and the float a month count adds before truncating.
const ANIM_OFF_RVA: u32 = 0x0023_cd74;
const ANIM_BROKEN_RVA: u32 = 0x0024_3ce0;
const ANIM_DECAYED_RVA: u32 = 0x0023_af5c;
const ANIM_IDLE_RVA: u32 = 0x0023_87d4;
const SOUND_MGR_RVA: u32 = 0x0023_80a8;
const MONTH_ROUNDING_RVA: u32 = 0x0023_51a8;

/// One day in 100 ns `FILETIME` ticks, and the days a filter counts a month as.
const TICKS_PER_DAY: u64 = 864_000_000_000;
const DAYS_PER_MONTH: i32 = 30;

/// `ZTTankExhibit`: the attached filter's entity id.
const TANK_FILTER_ID: u32 = 0x1b0;
const NO_FILTER: u32 = 0xffff_ffff;

const TILE_EDGES: u32 = 0x14;
const NO_DIRECTION: u32 = 0xffff_ffff;

const SOUND_SIZE: u32 = 8;
/// `SNDSound`'s vtable.
const SOUND_VTABLE_RVA: u32 = 0x0023_0bc0;
const SOUND_SLOT_DELETE: u32 = 0x0;
const SOUND_SLOT_VALID: u32 = 0x14;
const SOUND_SLOT_UPDATE_POSITION: u32 = 0x30;
const SOUND_SLOT_PLAY_AT: u32 = 0x34;
const SOUND_SLOT_SET_VOLUME: u32 = 0x40;
const SOUND_SLOT_SET_ATTENUATION: u32 = 0x48;
const SOUND_SLOT_IS_PLAYING: u32 = 0x50;
const SOUND_SLOT_STOP: u32 = 0x60;
/// The sound manager's `acquire(sound, name)`.
const SOUND_MGR_SLOT_ACQUIRE: u32 = 0x10;

const VTABLE_SEND_EVENT: u32 = 0x0;
const HABITAT_VTABLE_IS_TANK: u32 = 0x20;
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
const WORLD_VTABLE_GET_ENTITY: u32 = 0x24;
const WORLD_VTABLE_ADD_TRANSIENT: u32 = 0x30;

const EVENT_TAG: u32 = 0x4d;
const EVENT_FILTER_DECAYED: u32 = 0x2733;
const EVENT_FILTER_BROKEN: u32 = 0x2734;

const INITIAL_TIMER_MS: u32 = 3000;
const MS_PER_SECOND: u32 = 1000;

/// What `findTypes` is asked for to find the bubbles type.
const BUBBLES_CLASS: &[u8] = b"objects";
const BUBBLES_CATEGORY: &[u8] = b"other";
const BUBBLES_NAME: &[u8] = b"tankbub1";

/// The empty string a sound name is compared with.
const EMPTY_TEXT_RVA: u32 = 0x0023_8084;
/// The sell price factors: every filter, the decayed filter's extra factor, and the broken filter's price.
const SELL_FACTOR_RVA: u32 = 0x0023_4eb8;
const SELL_DECAYED_FACTOR_RVA: u32 = 0x0023_0d54;
const SELL_BROKEN_RVA: u32 = 0x0023_0d5c;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn put(address: u32, value: u32) {
    save_to_memory(address, value);
}

fn type_of(this: u32) -> u32 {
    word(this + ENTITY_TYPE)
}

fn type_word(entity_type: u32, offset: u32) -> u32 {
    if entity_type == 0 {
        0
    } else {
        word(entity_type + offset)
    }
}

/// `ZTGameMgr::getDate`'s `FILETIME` as `[low, high]`; the zero date without a game manager.
fn game_date() -> [u32; 2] {
    let manager = globals().ztgamemgr_ptr() as u32;
    if manager == 0 {
        return [0, 0];
    }
    let mut out = [0u32; 2];
    let stamp = unsafe { GET_DATE.hooked()(manager as *const u32, out.as_mut_ptr() as *const _) } as u32;
    if stamp == 0 {
        [0, 0]
    } else {
        [word(stamp), word(stamp + 4)]
    }
}

fn store_date(this: u32, offset: u32, date: [u32; 2]) {
    put(this + offset, date[0]);
    put(this + offset + 4, date[1]);
}

unsafe fn call_slot(this: u32, offset: u32) -> u32 {
    let slot: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, offset) };
    unsafe { slot(this) }
}

/// Whether the habitat is a tank: a virtual call, so a `ZTTankExhibit` answers yes and the base habitat no.
unsafe fn is_tank(habitat: u32) -> bool {
    low_byte_bool(unsafe { call_slot(habitat, HABITAT_VTABLE_IS_TANK) })
}

/// The entity `id` names, or `0`.
unsafe fn get_entity(world: u32, id: u32) -> u32 {
    let get: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { virtual_method(world, WORLD_VTABLE_GET_ENTITY) };
    unsafe { get(world, id, 1) }
}

/// A new, unloaded `SNDSound`, or `0` when there is no memory.
unsafe fn new_sound() -> u32 {
    let sound = unsafe { OPERATOR_NEW.original()(SOUND_SIZE) } as u32;
    if sound != 0 {
        put(sound + 4, 0);
        put(sound, base() + SOUND_VTABLE_RVA);
    }
    sound
}

/// Whether the type's sound name at `name_offset` is not the empty string, i.e. the filter needs that sound.
fn type_names_sound(entity_type: u32, name_offset: u32) -> bool {
    entity_type != 0 && object_bytes(entity_type + name_offset) != c_string_bytes(base() + EMPTY_TEXT_RVA)
}

/// The first bubbles type `findTypes` knows, or `0`.
unsafe fn find_bubbles_type() -> u32 {
    let world = world_manager();
    if world == 0 {
        return 0;
    }
    type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], *const u32, *const u32, *const u32);
    let (class, category, name) = (VanillaString::from_bytes(BUBBLES_CLASS), VanillaString::from_bytes(BUBBLES_CATEGORY), VanillaString::from_bytes(BUBBLES_NAME));
    let mut found = PoolVec::four_byte_elements();
    unsafe {
        let find_types: FindTypes = virtual_method(world, WORLD_VTABLE_FIND_TYPES);
        find_types(world, found.out_pointer(), class.as_ptr(), category.as_ptr(), name.as_ptr());
    }
    if found.is_empty() {
        0
    } else {
        word(found.begin())
    }
}

/// `ZTTankFilter::ZTTankFilter` (`0x45d55f`): the `ZTScenery` constructor, the `ZTTankFilter` vtable, the type's health
/// and timers, the purchase and service dates, and a sound for each sound name the type has.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { ztscenery::construct(this, entity_type) };
    save_to_memory(this + SWITCHED_OFF, 0u8);
    for field in [FACING_TILE, DECAYED_SOUND, HEALTHY_SOUND, BUBBLES_TYPE, BUBBLES_ID, BUBBLES_TIMER] {
        put(this + field, 0);
    }
    put(this, VTABLE_ZTTANKFILTER);
    put(this + HEALTH, type_word(entity_type, TYPE_STARTING_HEALTH));
    put(this + DECAY_TIMER, type_word(entity_type, TYPE_DECAY_SECONDS).wrapping_mul(MS_PER_SECOND));
    put(this + FILTER_TIMER, type_word(entity_type, TYPE_FILTER_SECONDS).wrapping_mul(MS_PER_SECOND));
    store_date(this, PURCHASE_DATE, game_date());
    store_date(this, SERVICE_DATE, game_date());
    put(this + AGE_MONTHS, 1);
    put(this + DATE_TIMER, INITIAL_TIMER_MS);
    for field in [UPKEEP_LAST_MONTH, UPKEEP_THIS_MONTH, UPKEEP_TOTAL] {
        put(this + field, 0);
    }
    if type_names_sound(entity_type, TYPE_HEALTHY_SOUND_NAME) {
        put(this + HEALTHY_SOUND, unsafe { new_sound() });
    }
    if type_names_sound(entity_type, TYPE_DECAYED_SOUND_NAME) {
        put(this + DECAYED_SOUND, unsafe { new_sound() });
    }
    let bubbles = unsafe { find_bubbles_type() };
    if bubbles != 0 {
        put(this + BUBBLES_TYPE, bubbles);
    }
}

/// Stops the sound at `field` if it is playing, deletes it through its vtable and clears the field.
unsafe fn release_sound(this: u32, field: u32) {
    let sound = word(this + field);
    if sound != 0 {
        unsafe {
            if low_byte_bool(call_slot(sound, SOUND_SLOT_IS_PLAYING)) {
                call_slot(sound, SOUND_SLOT_STOP);
            }
            let delete: unsafe extern "thiscall" fn(u32, u32) = virtual_method(sound, SOUND_SLOT_DELETE);
            delete(sound, 1);
        }
    }
    put(this + field, 0);
}

/// `ZTTankFilter::~ZTTankFilter` (`0x505425`): restores the vtable, stops and deletes both sounds, removes the bubbles,
/// then runs the `ZTScenery` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    put(this, VTABLE_ZTTANKFILTER);
    unsafe {
        release_sound(this, HEALTHY_SOUND);
        release_sound(this, DECAYED_SOUND);
        remove_bubbles(this);
        ztscenery::destroy(this);
    }
}

unsafe fn write_field(this: u32, offset: u32, size: u32, file: *const i8) -> bool {
    unsafe { write_file_bytes((this + offset) as *const u8, size, file) }
}

unsafe fn read_field(this: u32, offset: u32, size: u32, file: *const u8) -> bool {
    unsafe { read_file_bytes((this + offset) as *mut u8, size, file) }
}

/// `ZTTankFilter::save` (`0x615b31`): the `ZTScenery` data, then health, the three upkeep totals, both dates and the age.
/// Every write is attempted; the result is whether all succeeded.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe {
        let mut ok = ztscenery::save(this, file);
        for (offset, size) in [(HEALTH, 4), (UPKEEP_LAST_MONTH, 4), (UPKEEP_THIS_MONTH, 4), (UPKEEP_TOTAL, 4), (PURCHASE_DATE, 8), (SERVICE_DATE, 8), (AGE_MONTHS, 4)] {
            ok &= write_field(this, offset, size, file);
        }
        ok
    }
}

/// The versions before this did not save the upkeep totals, dates or age.
const VERSION_HAS_UPKEEP: u32 = 0x5f;

/// `ZTTankFilter::load` (`0x45d468`): the `ZTScenery` data (a failure ends the load), then health. From version `0x5f` the
/// upkeep totals, dates and age follow, each read attempted; earlier saves start them fresh (no upkeep, age `1`, both dates
/// today). The animation is then set from the loaded health.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe {
        if !ztscenery::load(this, file, version) {
            return false;
        }
        let mut ok = read_field(this, HEALTH, 4, file);
        if version < VERSION_HAS_UPKEEP {
            reset_info(this);
        } else {
            for (offset, size) in [(UPKEEP_LAST_MONTH, 4), (UPKEEP_THIS_MONTH, 4), (UPKEEP_TOTAL, 4), (PURCHASE_DATE, 8), (SERVICE_DATE, 8), (AGE_MONTHS, 4)] {
                ok &= read_field(this, offset, size, file);
            }
        }
        set_current_animation(this);
        ok
    }
}

/// `ZTTankFilter::initAfterLoad` (`0x5afba6`): announces a broken filter (health `0` or less) or a decayed one (health
/// above `0` and at most the type's decayed health), then runs `ZTScenery::initAfterLoad` and returns its result.
pub(crate) unsafe fn init_after_load(this: u32) -> bool {
    let health = word(this + HEALTH) as i32;
    let event = if health < 1 {
        Some(EVENT_FILTER_BROKEN)
    } else if type_of(this) != 0 && health <= type_word(type_of(this), TYPE_DECAYED_HEALTH) as i32 {
        Some(EVENT_FILTER_DECAYED)
    } else {
        None
    };
    unsafe {
        if let Some(event) = event {
            let tile = get_tile(this);
            let send: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32) = virtual_method(this, VTABLE_SEND_EVENT);
            send(this, event, 0, EVENT_TAG, tile, 0, 1);
        }
        ztscenery::init_after_load(this)
    }
}

/// `ZTTankFilter::resetInfo` (`0x47e864`): no upkeep, age `1`, and the purchase and service dates both today.
pub(crate) unsafe fn reset_info(this: u32) {
    for field in [UPKEEP_LAST_MONTH, UPKEEP_THIS_MONTH, UPKEEP_TOTAL] {
        put(this + field, 0);
    }
    put(this + AGE_MONTHS, 1);
    store_date(this, PURCHASE_DATE, game_date());
    store_date(this, SERVICE_DATE, game_date());
}

/// `ZTTankFilter::getSellPrice` (`0x50c961`): a constant when broken; otherwise the type's purchase cost times a factor,
/// times a second factor while decayed. Single precision throughout, as the game's x87 runs at 24 bits.
pub(crate) unsafe fn get_sell_price(this: u32) -> f32 {
    let float = |rva: u32| get_from_memory::<f32>(base() + rva);
    let health = word(this + HEALTH) as i32;
    if health < 1 {
        return float(SELL_BROKEN_RVA);
    }
    let entity_type = type_of(this);
    if entity_type == 0 {
        return 0.0;
    }
    let cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_PURCHASE_COST) };
    let mut price = unsafe { cost(entity_type) } * float(SELL_FACTOR_RVA);
    if health <= type_word(entity_type, TYPE_DECAYED_HEALTH) as i32 {
        price *= float(SELL_DECAYED_FACTOR_RVA);
    }
    price
}

/// The habitat at the tile when it is a tank, else `0`.
unsafe fn tank_at(tile: u32) -> u32 {
    let habitat = habitat_at(tile);
    if habitat != 0 && unsafe { is_tank(habitat) } {
        habitat
    } else {
        0
    }
}

/// `ZTTankFilter::isStillAttached` (`0x49805c`): whether the filter's tile lies in the tank `tank`.
pub(crate) unsafe fn is_still_attached(this: u32, tank: u32) -> bool {
    if this == 0 {
        return false;
    }
    let tile = word(this + FACING_TILE);
    tile != 0 && {
        let found = unsafe { tank_at(tile) };
        found != 0 && found == tank
    }
}

/// `ZTTankFilter::checkCanPlace` (`0x5054f6`, `stdcall`): `-1` when `tile` is itself in a tank. Otherwise, over the four
/// directions `0, 2, 4, 6`, the last direction whose neighbour is a tank across an open edge that has no working filter, or
/// `direction` as soon as that one qualifies. A tank whose recorded filter is gone or no longer attached is cleared to no
/// filter on the way.
pub(crate) unsafe fn check_can_place(tile: u32, direction: u32) -> u32 {
    let (Some(map), true) = (world_map(), tile != 0) else {
        return NO_DIRECTION;
    };
    unsafe {
        if tank_at(tile) != 0 {
            return NO_DIRECTION;
        }
        let world = world_manager();
        let mut found = NO_DIRECTION;
        for step in [0u32, 2, 4, 6] {
            let neighbour = bfmap::get_neighbor(map, tile, step);
            if neighbour == 0 {
                continue;
            }
            let tank = tank_at(neighbour);
            if tank == 0 || word(tile + TILE_EDGES + (step / 2) * 4) != 0 {
                continue;
            }
            let filter_id = word(tank + TANK_FILTER_ID);
            if filter_id != NO_FILTER {
                let filter = get_entity(world, filter_id);
                if filter != 0 && is_still_attached(filter, tank) {
                    continue;
                }
                put(tank + TANK_FILTER_ID, NO_FILTER);
            }
            found = step;
            if step == direction {
                return step;
            }
        }
        found
    }
}

/// The animation named by the NUL-terminated string at `name_rva` in the filter's type, or `0`.
unsafe fn type_animation(entity_type: u32, name_rva: u32) -> u32 {
    unsafe { FIND_ANIM.hooked()(entity_type as *const u32, (base() + name_rva) as *const i8) as u32 }
}

/// `ZTTankFilter::setCurrentAnimation` (`0x45d234`): makes the animation that fits the state the whole base of the mixer:
/// `off` while switched off, else `broken`, `decayed` or `idle` by health. A type with no such animation leaves the
/// mixer alone.
pub(crate) unsafe fn set_current_animation(this: u32) {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return;
    }
    let health = word(this + HEALTH) as i32;
    let name_rva = if get_from_memory::<u8>(this + SWITCHED_OFF) != 0 {
        ANIM_OFF_RVA
    } else if health < 1 {
        ANIM_BROKEN_RVA
    } else if health > word(entity_type + TYPE_DECAYED_HEALTH) as i32 {
        ANIM_IDLE_RVA
    } else {
        ANIM_DECAYED_RVA
    };
    let anim = unsafe { type_animation(entity_type, name_rva) };
    if anim != 0 {
        ztscenery::set_base_animation(this, anim);
    }
}

/// `ZTTankFilter::setHealthy` (`0x595c8e`): full health, and the matching animation.
pub(crate) unsafe fn set_healthy(this: u32) {
    let entity_type = type_of(this);
    if entity_type != 0 {
        put(this + HEALTH, word(entity_type + TYPE_STARTING_HEALTH));
        unsafe { set_current_animation(this) };
    }
}

/// `ZTTankFilter::setDecayed` (`0x615c00`): only the animation; health is the caller's business.
pub(crate) unsafe fn set_decayed(this: u32) {
    if type_of(this) != 0 {
        unsafe { set_current_animation(this) };
    }
}

/// `ZTTankFilter::setBroken` (`0x615c0f`): no health, and the matching animation.
pub(crate) unsafe fn set_broken(this: u32) {
    if type_of(this) != 0 {
        put(this + HEALTH, 0);
        unsafe { set_current_animation(this) };
    }
}

/// `ZTTankFilter::service` (`0x595cad`): back to full health, with today as the last service date.
pub(crate) unsafe fn service(this: u32) {
    unsafe { set_healthy(this) };
    store_date(this, SERVICE_DATE, game_date());
}

/// Announces a change of condition to the filter's listeners.
unsafe fn send_condition_event(this: u32, event: u32) {
    unsafe {
        let tile = get_tile(this);
        let send: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32, u32, u32) = virtual_method(this, VTABLE_SEND_EVENT);
        send(this, event, 0, EVENT_TAG, tile, 0, 1);
    }
}

/// `ZTTankFilter::decay` (`0x615c29`): one point of health lost. Crossing into decayed or reaching `0` changes the
/// animation and announces it (`0x2733`, `0x2734`). The decay timer restarts every time.
pub(crate) unsafe fn decay(this: u32) {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return;
    }
    let health = word(this + HEALTH) as i32;
    if health < 1 {
        return;
    }
    let decayed_health = word(entity_type + TYPE_DECAYED_HEALTH) as i32;
    let remaining = health.wrapping_sub(1);
    put(this + HEALTH, remaining as u32);
    let event = if remaining == 0 {
        Some((EVENT_FILTER_BROKEN, true))
    } else if health > decayed_health && remaining <= decayed_health {
        Some((EVENT_FILTER_DECAYED, false))
    } else {
        None
    };
    if let Some((event, broken)) = event {
        unsafe {
            if broken {
                set_broken(this);
            } else {
                set_decayed(this);
            }
            send_condition_event(this, event);
        }
    }
    put(this + DECAY_TIMER, word(entity_type + TYPE_DECAY_SECONDS).wrapping_mul(MS_PER_SECOND));
}

unsafe fn sound_is_true(sound: u32, slot: u32) -> bool {
    low_byte_bool(unsafe { call_slot(sound, slot) })
}

unsafe fn sound_set(sound: u32, slot: u32, value: u32) {
    let set: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(sound, slot) };
    unsafe { set(sound, value) };
}

/// Stops the sound at `field` if there is one and it is playing.
unsafe fn stop_if_playing(this: u32, field: u32) {
    let sound = word(this + field);
    if sound != 0 && unsafe { sound_is_true(sound, SOUND_SLOT_IS_PLAYING) } {
        unsafe { call_slot(sound, SOUND_SLOT_STOP) };
    }
}

/// `ZTTankFilter::stopAllSounds` (`0x498270`).
pub(crate) unsafe fn stop_all_sounds(this: u32) {
    unsafe {
        stop_if_playing(this, HEALTHY_SOUND);
        stop_if_playing(this, DECAYED_SOUND);
    }
}

/// Starts the sound in `own` at the filter's position, first stopping the one in `other`. The sound loads from the type's
/// `name_offset` name when it holds nothing, and plays at the type's `attenuation_offset`. Nothing starts while `own` is
/// already playing, or without a type or sound manager.
unsafe fn start_sound(this: u32, own: u32, other: u32, name_offset: u32, attenuation_offset: u32) {
    unsafe {
        let sound = word(this + own);
        if sound == 0 || sound_is_true(sound, SOUND_SLOT_IS_PLAYING) {
            return;
        }
        stop_if_playing(this, other);
        let entity_type = type_of(this);
        let manager = word(base() + SOUND_MGR_RVA);
        if entity_type == 0 || manager == 0 {
            return;
        }
        if !sound_is_true(sound, SOUND_SLOT_VALID) {
            let acquire: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(manager, SOUND_MGR_SLOT_ACQUIRE);
            acquire(manager, sound, word(entity_type + name_offset));
        }
        if sound_is_true(sound, SOUND_SLOT_VALID) {
            sound_set(sound, SOUND_SLOT_SET_ATTENUATION, word(entity_type + attenuation_offset));
            sound_set(sound, SOUND_SLOT_SET_VOLUME, 0);
            sound_set(sound, SOUND_SLOT_PLAY_AT, this + VIRTUAL_POSITION);
        }
    }
}

/// `ZTTankFilter::startHealthySound` (`0x4980be`): the healthy sound, which the type names with its `+0x184` name and
/// `+0x19c` attenuation.
pub(crate) unsafe fn start_healthy_sound(this: u32) {
    unsafe { start_sound(this, HEALTHY_SOUND, DECAYED_SOUND, TYPE_HEALTHY_SOUND_NAME, TYPE_HEALTHY_ATTENUATION) };
}

/// `ZTTankFilter::startDecayedSound` (`0x4a7a38`): the decayed sound, with the `+0x190` name and `+0x1a0` attenuation.
pub(crate) unsafe fn start_decayed_sound(this: u32) {
    unsafe { start_sound(this, DECAYED_SOUND, HEALTHY_SOUND, TYPE_DECAYED_SOUND_NAME, TYPE_DECAYED_ATTENUATION) };
}

/// `ZTTankFilter::startAppropriateSound` (`0x497f5c`): silence while broken or switched off, else the sound of the
/// condition.
pub(crate) unsafe fn start_appropriate_sound(this: u32) {
    let health = word(this + HEALTH) as i32;
    unsafe {
        if health < 1 || get_from_memory::<u8>(this + SWITCHED_OFF) != 0 {
            stop_all_sounds(this);
        } else if health > type_word(type_of(this), TYPE_DECAYED_HEALTH) as i32 {
            start_healthy_sound(this);
        } else {
            start_decayed_sound(this);
        }
    }
}

/// `ZTTankFilter::updateSoundVolumes` (`0x497fb2`): re-applies attenuation and position to the playing sound, the
/// healthy one first. (The original also asks `sndutil::computeVolumeAndPan` for a volume and pan it never uses.)
pub(crate) unsafe fn update_sound_volumes(this: u32) {
    let entity_type = type_of(this);
    if entity_type == 0 {
        return;
    }
    unsafe {
        for (field, attenuation_offset) in [(HEALTHY_SOUND, TYPE_HEALTHY_ATTENUATION), (DECAYED_SOUND, TYPE_DECAYED_ATTENUATION)] {
            let sound = word(this + field);
            if sound != 0 && sound_is_true(sound, SOUND_SLOT_IS_PLAYING) {
                sound_set(sound, SOUND_SLOT_SET_ATTENUATION, word(entity_type + attenuation_offset));
                sound_set(sound, SOUND_SLOT_SET_VOLUME, 0);
                sound_set(sound, SOUND_SLOT_UPDATE_POSITION, this + VIRTUAL_POSITION);
                return;
            }
        }
    }
}

/// The tank the filter faces, or `0` when it faces no tile or the tile holds no tank.
unsafe fn facing_tank(this: u32) -> u32 {
    unsafe { tank_at(word(this + FACING_TILE)) }
}

/// The entity `id` names in the world, or `0`.
unsafe fn world_entity(id: u32) -> u32 {
    let world = world_manager();
    if world == 0 {
        0
    } else {
        unsafe { get_entity(world, id) }
    }
}

/// `ZTTankFilter::chargeUpkeep` (`0x49bec7`): the type's upkeep leaves the cash and goes on this month's and the total
/// upkeep. A filter with no type or no game manager pays nothing.
pub(crate) unsafe fn charge_upkeep(this: u32) {
    let manager = globals().ztgamemgr_ptr() as u32;
    let entity_type = type_of(this);
    if manager == 0 || entity_type == 0 {
        return;
    }
    let upkeep = word(entity_type + TYPE_UPKEEP) as i32;
    let amount = upkeep as f32;
    unsafe {
        SPEND_BUILDING_UPKEEP.hooked()((manager + GAME_MGR_ZOO_STATUS) as *const u32, amount);
        SUBTRACT_CASH.hooked()(manager as *const u32, amount, false);
    }
    put(this + UPKEEP_THIS_MONTH, word(this + UPKEEP_THIS_MONTH).wrapping_add(upkeep as u32));
    put(this + UPKEEP_TOTAL, word(this + UPKEEP_TOTAL).wrapping_add(upkeep as u32));
}

/// `ZTTankFilter::filter` (`0x49be17`): while the filter works, charges upkeep and cleans the tank it faces by the
/// healthy or decayed amount; then restarts the filter timer and adds bubbles. A broken filter does nothing.
pub(crate) unsafe fn filter(this: u32) {
    let entity_type = type_of(this);
    let health = word(this + HEALTH) as i32;
    if entity_type == 0 || health < 1 {
        return;
    }
    unsafe {
        let tank = facing_tank(this);
        if tank != 0 {
            charge_upkeep(this);
            let amount = if health > word(entity_type + TYPE_DECAYED_HEALTH) as i32 { TYPE_CLEAN_HEALTHY } else { TYPE_CLEAN_DECAYED };
            CLEAN_WATER_AMOUNT.hooked()(tank as *const u32, word(entity_type + amount) as i32);
        }
        put(this + FILTER_TIMER, word(entity_type + TYPE_FILTER_SECONDS).wrapping_mul(MS_PER_SECOND));
        add_bubbles(this);
    }
}

/// `ZTTankFilter::removeBubbles` (`0x4fb151`): retires the bubbles entity, if any. When the id no longer names an entity
/// only the id is cleared.
pub(crate) unsafe fn remove_bubbles(this: u32) {
    let id = word(this + BUBBLES_ID);
    if id == 0 {
        return;
    }
    unsafe {
        let bubbles = world_entity(id);
        if bubbles == 0 {
            put(this + BUBBLES_ID, 0);
            return;
        }
        let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(bubbles, ENTITY_VTABLE_SET_IS_REMOVED);
        set_is_removed(bubbles, 1, 0);
    }
    put(this + BUBBLES_ID, 0);
    put(this + BUBBLES_TIMER, 0);
}

/// Where the bubbles sit: the fence entity on the tank side of the filter's tile when there is one, else the tile's centre.
unsafe fn bubbles_position(tile: u32, rotation: u32) -> [i32; 3] {
    if rotation != NO_DIRECTION {
        let fence = word(tile + TILE_EDGES + (rotation / 2) * 4);
        if fence != 0 {
            return get_from_memory::<[i32; 3]>(fence + POSITION);
        }
    }
    let map = world_map().unwrap_or(0);
    let centre = [TILE_CENTRE, TILE_CENTRE, 0];
    let mut world = [0i32; 3];
    unsafe { TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), (tile + TILE_X) as *const i32, centre.as_ptr()) };
    // Volatile: vanilla filled it.
    get_from_memory::<[i32; 3]>(world.as_ptr() as u32)
}

unsafe fn set_habitat_manager_dirty() {
    let manager = globals().zthabitatmgr_ptr() as u32;
    if manager != 0 {
        save_to_memory(manager + HABITAT_MGR_DIRTY, 1u8);
    }
}

/// `ZTTankFilter::addBubbles` (`0x49bf25`): a filter facing a tile that has no bubbles yet makes the bubbles entity,
/// turned to face away from the tank and placed on the tank side of its tile, and adds it to the world. Whether or not
/// it did, a facing filter restarts the bubbles timer at `3000` ms.
pub(crate) unsafe fn add_bubbles(this: u32) {
    let tile = word(this + FACING_TILE);
    if tile == 0 {
        return;
    }
    let world = world_manager();
    let bubbles_type = word(this + BUBBLES_TYPE);
    if world != 0 && word(this + BUBBLES_ID) == 0 && bubbles_type != 0 {
        unsafe {
            let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(bubbles_type, TYPE_VTABLE_CREATE_ENTITY);
            let bubbles = create(bubbles_type, 0);
            if bubbles != 0 {
                let rotation = word(this + ROTATION);
                let facing_away = if rotation == NO_DIRECTION { NO_DIRECTION } else { rotation.wrapping_sub(4) & 7 };
                put(bubbles + ROTATION, facing_away);
                let position = bubbles_position(tile, facing_away);
                orientation::set_world_pos(bubbles, position.as_ptr() as u32);
                set_habitat_manager_dirty();
                let add: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = virtual_method(world, WORLD_VTABLE_ADD_TRANSIENT);
                add(world, bubbles, tile);
                let validate: unsafe extern "thiscall" fn(u32, u32) = virtual_method(bubbles, ENTITY_VTABLE_VALIDATE_POSITION);
                validate(bubbles, 1);
                put(this + BUBBLES_ID, word(bubbles + ENTITY_ID));
                set_habitat_manager_dirty();
                verify_bubbles_position(this);
            }
        }
    }
    put(this + BUBBLES_TIMER, INITIAL_TIMER_MS);
}

/// `ZTTankFilter::verifyBubblesPosition` (`0x49bbe7`): the bubbles stay at the filter's height, but no higher than the
/// surface of the tank's water (`(water level + the first owned tile's height) * 16 - 0x30`).
pub(crate) unsafe fn verify_bubbles_position(this: u32) {
    let id = word(this + BUBBLES_ID);
    if id == 0 {
        return;
    }
    unsafe {
        let bubbles = world_entity(id);
        if bubbles == 0 {
            return;
        }
        let [x, y, bubbles_z] = get_from_memory::<[i32; 3]>(bubbles + POSITION);
        let filter_z = word(this + POSITION + 8) as i32;
        if bubbles_z == filter_z {
            return;
        }
        let mut z = filter_z;
        let tank = facing_tank(this);
        if tank != 0 {
            let first_node = word(word(tank + TANK_OWNED_TILES));
            let first_tile = word(first_node + TILE_LIST_PAYLOAD);
            let tile_height = if first_tile == 0 { 0 } else { word(first_tile + TILE_HEIGHT) as i32 };
            let surface = (word(tank + TANK_WATER_LEVEL) as i32).wrapping_add(tile_height).wrapping_shl(4).wrapping_sub(SURFACE_OFFSET);
            if z > surface {
                z = surface;
            }
        }
        if z == bubbles_z {
            return;
        }
        let position = [x, y, z];
        orientation::set_world_pos(bubbles, position.as_ptr() as u32);
        let Some(map) = world_map() else { return };
        let [vx, vy, vz] = crate::bfmap::world_to_virtual(map, position);
        put(bubbles + VIRTUAL_POSITION, vx as u32);
        put(bubbles + VIRTUAL_POSITION + 4, vy as u32);
        put(bubbles + VIRTUAL_POSITION + 8, vz as u32);
    }
}

/// Whether `entity_type` is a tank filter type.
unsafe fn is_tank_filter_type(entity_type: u32) -> bool {
    if entity_type == 0 {
        return false;
    }
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VTABLE_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type, base() + TANK_FILTER_TYPE_TAG_RVA) })
}

/// `ZTTankFilter::addToMap` (`0x45d384`): takes the tile it faces. A filter placed against a tank that already has a
/// working filter fails (unless the map view is undoing); otherwise it becomes the tank's filter. Then the timers and
/// animation are set and the `ZTScenery` map entry made. The filter timer starts at `0` (filter at once) except while a
/// load is in progress.
pub(crate) unsafe fn add_to_map(this: u32) -> bool {
    unsafe {
        let facing = match world_map() {
            Some(map) => bfmap::get_neighbor(map, get_tile(this), word(this + ROTATION)),
            None => 0,
        };
        put(this + FACING_TILE, facing);
        let tank = tank_at(facing);
        if tank != 0 {
            let id = word(tank + TANK_FILTER_ID);
            if id != NO_FILTER {
                let attached = world_entity(id);
                if attached != 0 && is_tank_filter_type(type_of(attached)) && is_still_attached(attached, tank) {
                    let map_view = crate::bfuimgr::map_view();
                    if map_view != 0 && crate::leaf_queries::is_undoing(map_view) == 0 {
                        return false;
                    }
                }
            }
            put(tank + TANK_FILTER_ID, word(this + ENTITY_ID));
        }
        let entity_type = type_of(this);
        if entity_type == 0 {
            return false;
        }
        put(this + DECAY_TIMER, word(entity_type + TYPE_DECAY_SECONDS).wrapping_mul(MS_PER_SECOND));
        let loading = app_byte(APP_LOAD_IN_PROGRESS) != 0;
        put(this + FILTER_TIMER, if loading { word(entity_type + TYPE_FILTER_SECONDS).wrapping_mul(MS_PER_SECOND) } else { 0 });
        set_current_animation(this);
        ztscenery::add_to_map(this)
    }
}

/// `ZTTankFilter::removeFromMap` (`0x50558c`): lets go of the tank's filter slot if it holds this filter, silences the
/// filter, removes its bubbles and runs the `ZTScenery` removal.
pub(crate) unsafe fn remove_from_map(this: u32, keep_contents: bool) {
    unsafe {
        let tank = facing_tank(this);
        if tank != 0 && word(tank + TANK_FILTER_ID) == word(this + ENTITY_ID) {
            put(tank + TANK_FILTER_ID, NO_FILTER);
        }
        stop_all_sounds(this);
        remove_bubbles(this);
        ztscenery::remove_from_map(this, keep_contents);
    }
}

/// Takes the filter off the map for good, leaving an undo action when the map view is up. The caller must not touch the
/// filter afterwards.
unsafe fn remove_self_with_undo(this: u32) {
    unsafe {
        let map_view = crate::bfuimgr::map_view();
        if map_view != 0 {
            PREPARE_TO_DELETE_ENTITY.hooked()(map_view as *const u32, this as *const u32);
            // The undo action owns its (empty) label.
            let label = POOLALLOC_ALLOCATE.hooked()(1) as u32;
            put_byte(label, 0);
            ADD_UNDO_ACTION.hooked()(map_view as *const u32, 2, this as i32, 0, std::ptr::null(), u32::MAX, 0, 0, 0, 0, std::ptr::null(), label as *const u32, label as i32, (label + 1) as i32);
        }
        let set_is_removed: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(this, ENTITY_VTABLE_SET_IS_REMOVED);
        set_is_removed(this, 1, 1);
    }
}

fn put_byte(address: u32, value: u8) {
    save_to_memory(address, value);
}

/// Months between the purchase date and `now`, as vanilla rounds them: whole days (the low 32 bits of the 100 ns tick
/// difference over one day), half a day more through a single-precision float, truncated, over `30`.
fn months_between(purchase: [u32; 2], now: [u32; 2]) -> i32 {
    let ticks = |date: [u32; 2]| (u64::from(date[1]) << 32) | u64::from(date[0]);
    let days = (ticks(now).wrapping_sub(ticks(purchase)) / TICKS_PER_DAY) as u32 as i32;
    let rounded = (f64::from(days) + f64::from(get_from_memory::<f32>(base() + MONTH_ROUNDING_RVA))) as f32;
    ftol_low32(rounded) / DAYS_PER_MONTH
}

/// `ZTTankFilter::update` (`0x497e0f`): a filter that ends up inside a tank, or whose tank already has another working
/// filter, removes itself (with an undo action). Otherwise it faces its tank, claims the tank's filter slot, follows the
/// water (off while the tank is dry or the habitat is no tank), runs the filter, decay, month and bubbles timers and keeps
/// the sound going. Nothing touches the filter after it removes itself.
pub(crate) unsafe fn update(this: u32, elapsed: u32) {
    unsafe {
        ztscenery::update(this, elapsed);
        let own_tile = get_tile(this);
        if tank_at(own_tile) != 0 {
            remove_self_with_undo(this);
            return;
        }
        if word(this + FACING_TILE) == 0 {
            if let Some(map) = world_map() {
                put(this + FACING_TILE, bfmap::get_neighbor(map, own_tile, word(this + ROTATION)));
            }
        }
        let facing = word(this + FACING_TILE);
        if facing != 0 {
            let tank = tank_at(facing);
            if tank == 0 {
                switch_off(this);
            } else {
                let own_id = word(this + ENTITY_ID);
                let claimed_by = word(tank + TANK_FILTER_ID);
                if claimed_by != own_id {
                    if claimed_by != NO_FILTER {
                        let other = world_entity(claimed_by);
                        if other != 0 && is_still_attached(other, tank) {
                            remove_self_with_undo(this);
                            return;
                        }
                    }
                    put(tank + TANK_FILTER_ID, own_id);
                }
                if word(tank + TANK_WATER_LEVEL) == 0 {
                    switch_off(this);
                } else if get_from_memory::<u8>(this + SWITCHED_OFF) != 0 {
                    put_byte(this + SWITCHED_OFF, 0);
                    set_current_animation(this);
                }
                VALIDATE_FILTER_POSITION.hooked()(tank as *const u32);
                if get_from_memory::<u8>(this + SWITCHED_OFF) == 0 {
                    let left = word(this + FILTER_TIMER).wrapping_sub(elapsed);
                    put(this + FILTER_TIMER, left);
                    if (left as i32) < 1 {
                        filter(this);
                    }
                }
            }
        }

        let left = word(this + DECAY_TIMER).wrapping_sub(elapsed);
        put(this + DECAY_TIMER, left);
        if (left as i32) < 1 {
            decay(this);
        }

        let left = word(this + DATE_TIMER).wrapping_sub(elapsed);
        put(this + DATE_TIMER, left);
        if (left as i32) < 1 {
            put(this + DATE_TIMER, INITIAL_TIMER_MS);
            let months = months_between([word(this + PURCHASE_DATE), word(this + PURCHASE_DATE + 4)], game_date());
            if months != 0 && months as u32 != word(this + AGE_MONTHS) {
                put(this + AGE_MONTHS, months as u32);
                put(this + UPKEEP_LAST_MONTH, word(this + UPKEEP_THIS_MONTH));
                put(this + UPKEEP_THIS_MONTH, 0);
            }
        }

        start_appropriate_sound(this);
        update_sound_volumes(this);
        let timer = word(this + BUBBLES_TIMER) as i32;
        if timer > 0 {
            let left = timer.wrapping_sub(elapsed as i32);
            put(this + BUBBLES_TIMER, left as u32);
            if left < 1 {
                remove_bubbles(this);
            }
        }
        if word(this + BUBBLES_ID) != 0 {
            verify_bubbles_position(this);
        }
    }
}

/// Switches the filter off (no water, or no tank) if it is on: the `off` animation and no bubbles.
unsafe fn switch_off(this: u32) {
    if get_from_memory::<u8>(this + SWITCHED_OFF) == 0 {
        put_byte(this + SWITCHED_OFF, 1);
        unsafe {
            set_current_animation(this);
            remove_bubbles(this);
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, entity_type: *const u32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const u32, flags: u8) -> *const u32 {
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

    #[detour(RESET_INFO)]
    unsafe extern "thiscall" fn reset_info_detour(this: *const u32) {
        unsafe { reset_info(this as u32) }
    }

    #[detour(GET_SELL_PRICE)]
    unsafe extern "thiscall" fn get_sell_price_detour(this: *const u32) -> f32 {
        unsafe { get_sell_price(this as u32) }
    }

    #[detour(IS_STILL_ATTACHED)]
    unsafe extern "thiscall" fn is_still_attached_detour(this: *const u32, tank: *const u32) -> bool {
        unsafe { is_still_attached(this as u32, tank as u32) }
    }

    #[detour(CHECK_CAN_PLACE)]
    unsafe extern "stdcall" fn check_can_place_detour(tile: *const u32, direction: u32) -> u32 {
        unsafe { check_can_place(tile as u32, direction) }
    }

    #[detour(SET_CURRENT_ANIMATION)]
    unsafe extern "thiscall" fn set_current_animation_detour(this: *const u32) {
        unsafe { set_current_animation(this as u32) }
    }

    #[detour(SET_HEALTHY)]
    unsafe extern "thiscall" fn set_healthy_detour(this: *const u32) {
        unsafe { set_healthy(this as u32) }
    }

    #[detour(SET_DECAYED)]
    unsafe extern "thiscall" fn set_decayed_detour(this: *const u32) {
        unsafe { set_decayed(this as u32) }
    }

    #[detour(SET_BROKEN)]
    unsafe extern "thiscall" fn set_broken_detour(this: *const u32) {
        unsafe { set_broken(this as u32) }
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load_detour(this: *const u32, _version: u32) -> bool {
        unsafe { init_after_load(this as u32) }
    }

    #[detour(SERVICE)]
    unsafe extern "thiscall" fn service_detour(this: *const u32) {
        #[cfg(feature = "reimplementation-tests")]
        if super::intercept::service(this as u32) {
            return;
        }
        unsafe { service(this as u32) }
    }

    #[detour(DECAY)]
    unsafe extern "thiscall" fn decay_detour(this: *const u32) {
        unsafe { decay(this as u32) }
    }

    #[detour(START_APPROPRIATE_SOUND)]
    unsafe extern "thiscall" fn start_appropriate_sound_detour(this: *const u32) {
        unsafe { start_appropriate_sound(this as u32) }
    }

    #[detour(START_HEALTHY_SOUND)]
    unsafe extern "thiscall" fn start_healthy_sound_detour(this: *const u32) {
        unsafe { start_healthy_sound(this as u32) }
    }

    #[detour(START_DECAYED_SOUND)]
    unsafe extern "thiscall" fn start_decayed_sound_detour(this: *const u32) {
        unsafe { start_decayed_sound(this as u32) }
    }

    #[detour(STOP_ALL_SOUNDS)]
    unsafe extern "thiscall" fn stop_all_sounds_detour(this: *const u32) {
        unsafe { stop_all_sounds(this as u32) }
    }

    #[detour(UPDATE_SOUND_VOLUMES)]
    unsafe extern "thiscall" fn update_sound_volumes_detour(this: *const u32) {
        unsafe { update_sound_volumes(this as u32) }
    }

    #[detour(FILTER)]
    unsafe extern "thiscall" fn filter_detour(this: *const u32) {
        unsafe { filter(this as u32) }
    }

    #[detour(CHARGE_UPKEEP)]
    unsafe extern "thiscall" fn charge_upkeep_detour(this: *const u32) {
        unsafe { charge_upkeep(this as u32) }
    }

    #[detour(ADD_BUBBLES)]
    unsafe extern "thiscall" fn add_bubbles_detour(this: *const u32) {
        unsafe { add_bubbles(this as u32) }
    }

    #[detour(REMOVE_BUBBLES)]
    unsafe extern "thiscall" fn remove_bubbles_detour(this: *const u32) {
        unsafe { remove_bubbles(this as u32) }
    }

    #[detour(VERIFY_BUBBLES_POSITION)]
    unsafe extern "thiscall" fn verify_bubbles_position_detour(this: *const u32) {
        unsafe { verify_bubbles_position(this as u32) }
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const u32, elapsed: u32) {
        unsafe { update(this as u32, elapsed) }
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map_detour(this: *const u32) -> bool {
        unsafe { add_to_map(this as u32) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, keep_contents: bool) {
        unsafe { remove_from_map(this as u32, keep_contents) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as *const u32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
        pub(crate) fn reset_info(this: u32) {
            unsafe { RESET_INFO_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_sell_price(this: u32) -> f32 {
            unsafe { GET_SELL_PRICE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_still_attached(this: u32, tank: u32) -> bool {
            unsafe { IS_STILL_ATTACHED_DETOUR.call(this as *const u32, tank as *const u32) }
        }
        pub(crate) fn check_can_place(tile: u32, direction: u32) -> u32 {
            unsafe { CHECK_CAN_PLACE_DETOUR.call(tile as *const u32, direction) }
        }
        pub(crate) fn set_current_animation(this: u32) {
            unsafe { SET_CURRENT_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_healthy(this: u32) {
            unsafe { SET_HEALTHY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_decayed(this: u32) {
            unsafe { SET_DECAYED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_broken(this: u32) {
            unsafe { SET_BROKEN_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn init_after_load(this: u32) -> bool {
            unsafe { INIT_AFTER_LOAD_DETOUR.call(this as *const u32, 0) }
        }
        pub(crate) fn service(this: u32) {
            unsafe { SERVICE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn decay(this: u32) {
            unsafe { DECAY_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn start_appropriate_sound(this: u32) {
            unsafe { START_APPROPRIATE_SOUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn start_healthy_sound(this: u32) {
            unsafe { START_HEALTHY_SOUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn start_decayed_sound(this: u32) {
            unsafe { START_DECAYED_SOUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn stop_all_sounds(this: u32) {
            unsafe { STOP_ALL_SOUNDS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update_sound_volumes(this: u32) {
            unsafe { UPDATE_SOUND_VOLUMES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn filter(this: u32) {
            unsafe { FILTER_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn charge_upkeep(this: u32) {
            unsafe { CHARGE_UPKEEP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn add_bubbles(this: u32) {
            unsafe { ADD_BUBBLES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_bubbles(this: u32) {
            unsafe { REMOVE_BUBBLES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn verify_bubbles_position(this: u32) {
            unsafe { VERIFY_BUBBLES_POSITION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update(this: u32, elapsed: u32) {
            unsafe { UPDATE_DETOUR.call(this as *const u32, elapsed) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32, keep_contents: bool) {
            unsafe { REMOVE_FROM_MAP_DETOUR.call(this as *const u32, keep_contents) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise zttankfilter detours: {e:?}");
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

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod intercept {
    use std::sync::Mutex;

    /// `(filter)`: answers `ZTTankFilter::service` without touching the filter's type or animation mixer.
    pub(crate) static SERVICE: Mutex<Option<fn(u32)>> = Mutex::new(None);

    pub(super) fn service(filter: u32) -> bool {
        let hook = *SERVICE.lock().unwrap();
        hook.map(|hook| hook(filter)).is_some()
    }
}
