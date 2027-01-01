//! `ZTRubble`, the `ZTScenery` subclass for the rubble left by a destroyed building or tree. An instance is `0x164` bytes: a
//! `ZTScenery` plus three fields. It is still read and written by un-ported vanilla code, so it keeps vanilla's layout and
//! is built in place.
//!
//! ## Fields
//! - `+0x158`: the group, a pointer to a Rust `Vec<u32>` of entity ids shared by every piece of one rubble group (or `0`).
//!   It is not vanilla's `vector<uint>`: only the methods here read it. `ZTBuilding::turnToRubble` and
//!   `ZTScenery::turnToRubble` build it (`ztbuilding/rubble.rs`), `load` builds it from a save and `removeFromMap` frees it.
//!   A piece destroyed without `removeFromMap` leaks the group, as in vanilla.
//! - `+0x15c`: the type id of the object that became rubble.
//! - `+0x160`: the explosion `DX8Sound*` (`0x24` bytes, `operator_new`), owned: the destructor deletes it through its
//!   vtable.
//!
//! ## Behaviour
//! - `init` is shared with `ZTTankWall` (the linker merged the two bodies): `BFEntity::init`, then the type's `idle`
//!   animation as the whole base of the mixer.
//! - `removeFromMap` removes every other piece of the group from the world (clearing that piece's group pointer first, so
//!   its own `removeFromMap` skips the group), frees the group, then runs `ZTScenery::removeFromMap`.
//! - `setDrawDithered` sets the dither flag (`+0x144`) and colour (`+0x134`) of every piece, itself included.
//! - `playExplosionAnimation` queues the type's `explode` animation on the mixer's chain deque; `playExplosionSound`
//!   creates the sound and plays it at the entity's position.
//!
//! ## Differences from vanilla
//! Where vanilla faults the port does nothing: no entity type, no world, no memory for the sound.

use openzt_detour::generated::{
    bfentitytype::FIND_ANIM,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztrubble::{CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, GET_SELL_PRICE, INIT, LOAD, PLAY_EXPLOSION_ANIMATION, PLAY_EXPLOSION_SOUND, REMOVE_FROM_MAP, SAVE, SET_DRAW_DITHERED},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{geometry::world_manager, lifecycle, ENTITY_TYPE},
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    globals::get_module_base,
    gxmixer,
    save_trailer,
    util::{get_from_memory, save_to_memory, virtual_method},
    ztbuilding::{
        rubble::{free_group, group_push},
        tick::{with_link_entry, with_link_vector},
        ZTBuilding,
    },
    ztscenery,
};

pub(crate) const VTABLE_ZTRUBBLE: u32 = 0x0062_df78;
pub(crate) const ZTRUBBLE_SIZE: usize = 0x164;
/// The vanilla layout of a `ZTRubble`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTRubbleLayout {
    scenery: crate::ztscenery::ZTSceneryLayout,
    /// Pointer to the vector of the ids of one demolition's pieces, 0 for none.
    pub pieces: u32,
    pub demolished_type: u32,
    pub sound: u32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTRubbleLayout>() == 0x164);
    assert!(std::mem::offset_of!(ZTRubbleLayout, pieces) == 0x158);
    assert!(std::mem::offset_of!(ZTRubbleLayout, demolished_type) == 0x15c);
    assert!(std::mem::offset_of!(ZTRubbleLayout, sound) == 0x160);
};

pub(crate) const PIECES: u32 = std::mem::offset_of!(ZTRubbleLayout, pieces) as u32;
pub(crate) const DEMOLISHED_TYPE: u32 = std::mem::offset_of!(ZTRubbleLayout, demolished_type) as u32;
pub(crate) const SOUND: u32 = std::mem::offset_of!(ZTRubbleLayout, sound) as u32;
const MIXER: u32 = 0x74;
const DITHER_COLOR: u32 = 0x134;
const DITHER_FLAG: u32 = 0x144;
const POSITION: u32 = 0xb4;

const SOUND_SIZE: u32 = 0x24;
/// `DX8Sound`'s vtable.
const SOUND_VTABLE_RVA: u32 = 0x0023_506c;
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;
const SOUND_SLOT_PREPARE: u32 = 0x8;
const SOUND_SLOT_VALID: u32 = 0x14;
const SOUND_SLOT_PLAY: u32 = 0x24;
const SOUND_SLOT_SET_VOLUME: u32 = 0x40;
const SOUND_SLOT_SET_ATTENUATION: u32 = 0x48;
const SOUND_SLOT_DELETE: u32 = 0x0;

/// `ZTRubbleType`: the explosion sound's name and attenuation.
const TYPE_SOUND_NAME: u32 = 0x168;
const TYPE_SOUND_ATTENUATION: u32 = 0x16c;
const TYPE_VTABLE_PURCHASE_COST: u32 = 0xa4;

const WORLD_VTABLE_GET_TYPE: u32 = 0xc;
const WORLD_VTABLE_REMOVE_ENTITY: u32 = 0x1c;
const WORLD_VTABLE_GET_ENTITY: u32 = 0x24;

const ANIM_IDLE_RVA: u32 = 0x0023_87d4;
const ANIM_EXPLODE_RVA: u32 = 0x0024_6044;
/// The sell price: the original type's cost times the double, the float when that is zero, and the other float when the
/// type is gone.
const SELL_FACTOR_RVA: u32 = 0x0023_5420;
const SELL_ZERO_RVA: u32 = 0x0023_0d5c;
const SELL_WHEN_ZERO_RVA: u32 = 0x0023_553c;
const SELL_NO_TYPE_RVA: u32 = 0x0023_5490;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

pub(crate) use crate::ztbuilding::rubble::group_ids;

/// The entity `id` names, or `0`.
unsafe fn get_entity(world: u32, id: u32) -> u32 {
    let get: unsafe extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { virtual_method(world, WORLD_VTABLE_GET_ENTITY) };
    unsafe { get(world, id, 1) }
}

/// `ZTRubble::ZTRubble` (`0x48e343`): the `ZTScenery` constructor, the `ZTRubble` vtable and three zeroed fields.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { ztscenery::construct(this, entity_type) };
    save_to_memory(this, VTABLE_ZTRUBBLE);
    for field in [crate::ztrubble::PIECES, crate::ztrubble::DEMOLISHED_TYPE, SOUND] {
        save_to_memory(this + field, 0u32);
    }
}

/// `ZTRubble::~ZTRubble` (`0x48e52e`): restores the vtable, deletes the sound through its vtable, then runs the
/// `ZTScenery` destructor. The group is not freed.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTRUBBLE);
    let sound = word(this + SOUND);
    if sound != 0 {
        unsafe {
            let delete: unsafe extern "thiscall" fn(u32, u32) = virtual_method(sound, SOUND_SLOT_DELETE);
            delete(sound, 1);
        }
        save_to_memory(this + SOUND, 0u32);
    }
    unsafe { ztscenery::destroy(this) };
}

/// Makes the type's animation at `name_rva` the whole base of the entity's mixer, if the type has one.
unsafe fn set_base_animation(this: u32, name_rva: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let anim = FIND_ANIM.hooked()(entity_type as *const u32, (base() + name_rva) as *const i8) as u32;
        if anim == 0 {
            return;
        }
        with_link_vector(anim, 0, |links| {
            gxmixer::set_base(this + MIXER, links, true);
            gxmixer::total_clear(this + MIXER);
        });
    }
}

/// `ZTRubble::init` (`0x45cc3b`, shared with `ZTTankWall`): `BFEntity::init`, then the `idle` animation.
pub(crate) unsafe fn init_rubble(this: u32) {
    unsafe {
        lifecycle::init(this);
        set_base_animation(this, ANIM_IDLE_RVA);
    }
}

unsafe fn write_word(value: u32, file: *const i8) -> bool {
    unsafe { write_file_bytes(std::ptr::addr_of!(value).cast::<u8>(), 4, file) }
}

/// `ZTRubble::save` (`0x6159c0`): the `ZTScenery` data, the group's id count (`0` without a group) and ids, then the type
/// id. Every write is attempted; the result is whether all succeeded.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe {
        let mut ok = ztscenery::save(this, file);
        let group = word(this + crate::ztrubble::PIECES);
        if group == 0 {
            ok &= write_word(0, file);
        } else {
            let ids = group_ids(group);
            ok &= write_word(ids.len() as u32, file);
            for id in ids {
                ok &= write_word(id, file);
            }
        }
        save_trailer::note(word(this + crate::ztrubble::DEMOLISHED_TYPE));
        ok & write_file_bytes((this + crate::ztrubble::DEMOLISHED_TYPE) as *const u8, 4, file)
    }
}

/// `ZTRubble::load` (`0x48e392`): the `ZTScenery` data (a failure ends the load), the id count, a group of that many ids
/// when the count is not `0`, then the type id. Every read after the first is attempted; an id is only stored while all
/// reads so far succeeded.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe {
        if !ztscenery::load(this, file, version) {
            return false;
        }
        let mut count = 0i32;
        let mut ok = read_file_bytes(std::ptr::addr_of_mut!(count).cast::<u8>(), 4, file);
        if count != 0 {
            let group = crate::ztbuilding::rubble::new_group();
            save_to_memory(this + crate::ztrubble::PIECES, group);
            for _ in 0..count.max(0) {
                let mut id = 0u32;
                ok &= read_file_bytes(std::ptr::addr_of_mut!(id).cast::<u8>(), 4, file);
                if ok {
                    group_push(group, id);
                }
            }
        }
        ok &= read_file_bytes((this + crate::ztrubble::DEMOLISHED_TYPE) as *mut u8, 4, file);
        save_to_memory(this + crate::ztrubble::DEMOLISHED_TYPE, save_trailer::remap(word(this + crate::ztrubble::DEMOLISHED_TYPE)));
        ok
    }
}

/// `ZTRubble::removeFromMap` (`0x48e50d`): removes the other pieces of the group, frees the group, then runs
/// `ZTScenery::removeFromMap`.
pub(crate) unsafe fn remove_from_map(this: u32, keep_contents: bool) {
    unsafe {
        let group = word(this + crate::ztrubble::PIECES);
        if group != 0 {
            let world = world_manager();
            if world != 0 {
                for id in group_ids(group) {
                    let piece = get_entity(world, id);
                    if piece != 0 && piece != this {
                        save_to_memory(piece + crate::ztrubble::PIECES, 0u32);
                        let remove: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(world, WORLD_VTABLE_REMOVE_ENTITY);
                        remove(world, piece, 1);
                    }
                }
            }
            free_group(group);
            save_to_memory(this + crate::ztrubble::PIECES, 0u32);
        }
        ztscenery::remove_from_map(this, keep_contents);
    }
}

/// `ZTRubble::setDrawDitheredNoRecurse` (`0x615b1a`): the dither flag and colour of one piece.
pub(crate) unsafe fn set_draw_dithered_no_recurse(this: u32, flag: bool, color: u32) {
    save_to_memory(this + DITHER_FLAG, u8::from(flag));
    save_to_memory(this + DITHER_COLOR, color);
}

/// `ZTRubble::setDrawDithered` (`0x48e32c`): the dither flag and colour of every piece of the group, itself included.
pub(crate) unsafe fn set_draw_dithered(this: u32, flag: bool, color: u32) {
    let group = word(this + crate::ztrubble::PIECES);
    let world = world_manager();
    if group == 0 || world == 0 {
        return;
    }
    for id in group_ids(group) {
        let piece = unsafe { get_entity(world, id) };
        if piece != 0 {
            unsafe { set_draw_dithered_no_recurse(piece, flag, color) };
        }
    }
}

/// `ZTRubble::getSellPrice` (`0x615a89`): the original type's purchase cost times a fixed factor, a constant when that is
/// zero, and another constant when the type no longer exists.
pub(crate) unsafe fn get_sell_price(this: u32) -> f32 {
    let float = |rva: u32| get_from_memory::<f32>(base() + rva);
    let world = world_manager();
    let original_type = if world == 0 {
        0
    } else {
        unsafe {
            let get_type: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(world, WORLD_VTABLE_GET_TYPE);
            get_type(world, word(this + crate::ztrubble::DEMOLISHED_TYPE))
        }
    };
    if original_type == 0 {
        return float(SELL_NO_TYPE_RVA);
    }
    let cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(original_type, TYPE_VTABLE_PURCHASE_COST) };
    let price = f64::from(unsafe { cost(original_type) }) * get_from_memory::<f64>(base() + SELL_FACTOR_RVA);
    if price == f64::from(float(SELL_ZERO_RVA)) {
        float(SELL_WHEN_ZERO_RVA)
    } else {
        price as f32
    }
}

/// `ZTRubble::playExplosionAnimation` (`0x47c73d`): queues the type's `explode` animation on the mixer's chain deque.
pub(crate) unsafe fn play_explosion_animation(this: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::intercept::explosion_animation(this) {
        return;
    }
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let anim = FIND_ANIM.hooked()(entity_type as *const u32, (base() + ANIM_EXPLODE_RVA) as *const i8) as u32;
        if anim != 0 {
            with_link_entry([anim, 0, 0], |links| ZTBuilding(this).queue_chain(links));
        }
    }
}

/// `ZTRubble::playExplosionSound` (`0x47c863`): creates the sound (`+0x160`), loads the type's sound into it and, when it
/// holds one, plays it at the entity's position at the type's attenuation. A sound already in `+0x160` is not freed.
pub(crate) unsafe fn play_explosion_sound(this: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::intercept::explosion_sound(this) {
        return;
    }
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let sound = OPERATOR_NEW.original()(SOUND_SIZE) as u32;
        if sound == 0 {
            save_to_memory(this + SOUND, 0u32);
            return;
        }
        for offset in [4u32, 8, 0xc, 0x10, 0x14, 0x18, 0x20] {
            save_to_memory(sound + offset, 0u32);
        }
        save_to_memory(sound + 0x1c, 0u8);
        save_to_memory(sound, base() + SOUND_VTABLE_RVA);
        save_to_memory(this + SOUND, sound);

        let prepare: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(sound, SOUND_SLOT_PREPARE);
        prepare(sound, word(base() + SOUND_MANAGER_RVA), word(entity_type + TYPE_SOUND_NAME));
        let valid: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(sound, SOUND_SLOT_VALID);
        if valid(sound) & 0xff == 0 {
            return;
        }
        let set_attenuation: unsafe extern "thiscall" fn(u32, u32) = virtual_method(sound, SOUND_SLOT_SET_ATTENUATION);
        set_attenuation(sound, word(entity_type + TYPE_SOUND_ATTENUATION));
        let set_volume: unsafe extern "thiscall" fn(u32, u32) = virtual_method(sound, SOUND_SLOT_SET_VOLUME);
        set_volume(sound, 0);
        let play: unsafe extern "thiscall" fn(u32, u32) = virtual_method(sound, SOUND_SLOT_PLAY);
        play(sound, this + POSITION);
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

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32, _flag: bool) {
        unsafe { init_rubble(this as u32) }
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load(this as u32, file as *const u8, version) }
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map_detour(this: *const u32, keep_contents: bool) {
        unsafe { remove_from_map(this as u32, keep_contents) }
    }

    #[detour(SET_DRAW_DITHERED)]
    unsafe extern "thiscall" fn set_draw_dithered_detour(this: *const u32, flag: bool, color: *const u32) {
        unsafe { set_draw_dithered(this as u32, flag, color as u32) }
    }

    #[detour(GET_SELL_PRICE)]
    unsafe extern "thiscall" fn get_sell_price_detour(this: *const u32) -> f32 {
        unsafe { get_sell_price(this as u32) }
    }

    #[detour(PLAY_EXPLOSION_ANIMATION)]
    unsafe extern "thiscall" fn play_explosion_animation_detour(this: *const u32) {
        unsafe { play_explosion_animation(this as u32) }
    }

    #[detour(PLAY_EXPLOSION_SOUND)]
    unsafe extern "thiscall" fn play_explosion_sound_detour(this: *const u32) {
        unsafe { play_explosion_sound(this as u32) }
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
        pub(crate) fn init(this: u32) {
            unsafe { INIT_DETOUR.call(this as *const u32, false) }
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
        pub(crate) fn remove_from_map(this: u32, keep_contents: bool) {
            unsafe { REMOVE_FROM_MAP_DETOUR.call(this as *const u32, keep_contents) }
        }
        pub(crate) fn set_draw_dithered(this: u32, flag: bool, color: u32) {
            unsafe { SET_DRAW_DITHERED_DETOUR.call(this as *const u32, flag, color as *const u32) }
        }
        pub(crate) fn get_sell_price(this: u32) -> f32 {
            unsafe { GET_SELL_PRICE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn play_explosion_animation(this: u32) {
            unsafe { PLAY_EXPLOSION_ANIMATION_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn play_explosion_sound(this: u32) {
            unsafe { PLAY_EXPLOSION_SOUND_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztrubble detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    /// Test hooks that stand in for the explosion methods a live test wants recorded instead of run: each returns `true`
    /// when it handled the call.
    pub(crate) mod intercept {
        use std::sync::Mutex;

        /// `(rubble)`.
        pub(crate) static EXPLOSION_ANIMATION: Mutex<Option<fn(u32) -> bool>> = Mutex::new(None);
        /// `(rubble)`.
        pub(crate) static EXPLOSION_SOUND: Mutex<Option<fn(u32) -> bool>> = Mutex::new(None);

        pub(in crate::ztrubble) fn explosion_animation(rubble: u32) -> bool {
            let hook = *EXPLOSION_ANIMATION.lock().unwrap();
            hook.is_some_and(|hook| hook(rubble))
        }

        pub(in crate::ztrubble) fn explosion_sound(rubble: u32) -> bool {
            let hook = *EXPLOSION_SOUND.lock().unwrap();
            hook.is_some_and(|hook| hook(rubble))
        }
    }
}
