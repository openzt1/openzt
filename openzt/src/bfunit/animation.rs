//! `BFUnit`'s animation names, speeds and playback.
//!
//! The symbol getters answer a `std::string` of the unit type; the speed getters the type's `u16` fields. Vanilla
//! faults on an entity type that is not a unit type, where the port answers an empty string and a speed of `0`.
//!
//! Vanilla copies a type's animation name into a temporary string before `BFEntity::findAnim`, which only reads it,
//! so the port passes the type's own string. It also builds a `BFBSCall` around an ambient behavior-set name; that
//! object is the name and a flag byte, which `setBS` takes as its by-value argument.
//!
//! `idle` and the two `reset*Anim` methods hand the `GXMixer` a one-link vector. `setBase` only reads the vector and
//! copies the links, so the port's vector lives in Rust; the animation reference counts move as vanilla's do.

use openzt_detour::generated::{
    bfentity::{FIND_ANIM as BFENTITY_FIND_ANIM, SET_BS as BFENTITY_SET_BS, UPDATE_ANIMATION as BFENTITY_UPDATE_ANIMATION},
    bfunit::{
        DO_AMBIENT_ANIMS, GET_FAST_ANIM_SPEED, GET_FAST_ANIM_SYMBOL, GET_ICON_ANIM, GET_IDLE_ANIM, GET_IDLE_ANIM_SYMBOL, GET_MEDIUM_ANIM_SPEED, GET_MEDIUM_ANIM_SYMBOL,
        GET_MOVE_ANIM_0, GET_MOVE_ANIM_1, GET_SLOW_ANIM_SPEED, GET_SLOW_ANIM_SYMBOL, IDLE, RESET_IDLE_ANIM, RESET_MOVE_ANIM, SET_ANIM_SPEED, UPDATE_ANIMATION,
    },
    gxmixer::SET_BASE_0 as GXMIXER_SET_BASE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::{bfunit_offsets, BFUnit, ENTITY_TYPE, ROTATION};
use crate::{
    bfentity::new_owned_name,
    util::{get_from_memory, virtual_method},
    vanilla_string::object_bytes,
    ztaimgr::{make_link, release_anim, LinkVector},
};

/// The entity's embedded `GXMixer`.
const MIXER: u32 = 0x74;
/// A byte the `reset*Anim` methods set before they replace the mixer's base.
const ANIM_RESET_FLAG: u32 = 0xd6;
/// A byte of the embedded behavior set; no ambient animation starts while it is set.
const AMBIENT_BLOCK_FLAG: u32 = 0x6d;
/// The begin and end of the queued call's name; no ambient animation starts while there is one.
const QUEUED_NAME_BEGIN: u32 = 0xdc;
const QUEUED_NAME_END: u32 = 0xe0;
/// An animation's frame range; `idle` does nothing for an empty one.
const ANIM_FRAMES_BEGIN: u32 = 0x10;
const ANIM_FRAMES_END: u32 = 0x14;
/// The unit type's idle animation.
const TYPE_IDLE_ANIM: u32 = 0xb0;
/// The entity type's ambient-animation list, used when the caller names none.
const TYPE_AMBIENT_LIST: u32 = 0x4;
/// The unit type's walking speeds (`u16`).
const TYPE_SLOW_SPEED: u32 = 0x10c;
const TYPE_MEDIUM_SPEED: u32 = 0x10e;
const TYPE_FAST_SPEED: u32 = 0x110;
/// An ambient entry is `{minimum level, maximum level, behavior-set name}`.
const AMBIENT_ENTRY_SIZE: i32 = 0x14;
const AMBIENT_NAME: u32 = 0x8;
/// `setBS`'s call flag and clear mode for an ambient set.
const AMBIENT_CALL_FLAG: i8 = 1;
const AMBIENT_CLEAR_MODE: i32 = 2;

const TYPE_SLOT_AMBIENT: u32 = 0x14;
const TYPE_SLOT_IDLE_SYMBOL: u32 = 0xa4;
const TYPE_SLOT_SLOW_SYMBOL: u32 = 0xa8;
const TYPE_SLOT_MEDIUM_SYMBOL: u32 = 0xac;
const TYPE_SLOT_FAST_SYMBOL: u32 = 0xb0;
const SLOT_DIR_TO_SET: u32 = 0x80;
const SLOT_GET_IDLE_ANIM: u32 = 0x8c;
const SLOT_GET_IDLE_ANIM_SYMBOL: u32 = 0x11c;
const SLOT_GET_MOVE_ANIM_SYMBOL: u32 = 0x12c;
const SLOT_GET_MOVE_ANIM: u32 = 0x134;
const SLOT_GET_MOVE_ANIM_SPEED: u32 = 0x14c;
const SLOT_GET_AMBIENT_KEY: u32 = 0x1bc;
const SLOT_SET_ANIM_SPEED: u32 = 0x1c4;

/// The string a symbol getter answers for an entity type that is not a unit type.
static NO_SYMBOL: [u32; 3] = [0; 3];

/// `percent` of `elapsed`, in the 32-bit unsigned arithmetic vanilla uses.
fn scaled_time(elapsed: u32, percent: u16) -> u32 {
    u32::from(percent).wrapping_mul(elapsed) / 100
}

/// Whether the animation `symbol` (a `std::string`) names anything.
fn has_name(symbol: u32) -> bool {
    get_from_memory::<u32>(symbol) != get_from_memory::<u32>(symbol + 4)
}

impl BFUnit {
    fn call0(self, slot: u32) -> u32 {
        let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.0, slot) };
        unsafe { method(self.0) }
    }

    fn type_symbol(self, slot: u32) -> u32 {
        match self.unit_type_checked() {
            Some(unit_type) => {
                let symbol = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(unit_type, slot) };
                unsafe { symbol(unit_type) }
            }
            None => NO_SYMBOL.as_ptr() as u32,
        }
    }

    fn type_speed(self, offset: u32) -> u16 {
        self.unit_type_checked().map_or(0, |unit_type| get_from_memory(unit_type + offset))
    }

    fn type_idle_anim(self) -> i32 {
        let entity_type: u32 = self.read(ENTITY_TYPE);
        if entity_type == 0 {
            return 0;
        }
        get_from_memory(entity_type + TYPE_IDLE_ANIM)
    }

    fn find_anim(self, name: u32) -> u32 {
        unsafe { BFENTITY_FIND_ANIM.hooked()(self.0 as *const u32, name as *const std::ffi::c_void) as u32 }
    }

    /// `BFUnit::getIdleAnimSymbol` (`0x00413553`).
    pub fn get_idle_anim_symbol(self) -> u32 {
        self.type_symbol(TYPE_SLOT_IDLE_SYMBOL)
    }

    /// `BFUnit::getSlowAnimSymbol` (`0x00413763`).
    pub fn get_slow_anim_symbol(self) -> u32 {
        self.type_symbol(TYPE_SLOT_SLOW_SYMBOL)
    }

    /// `BFUnit::getMediumAnimSymbol` (`0x004a357b`).
    pub fn get_medium_anim_symbol(self) -> u32 {
        self.type_symbol(TYPE_SLOT_MEDIUM_SYMBOL)
    }

    /// `BFUnit::getFastAnimSymbol` (`0x004a52b0`).
    pub fn get_fast_anim_symbol(self) -> u32 {
        self.type_symbol(TYPE_SLOT_FAST_SYMBOL)
    }

    /// `BFUnit::getSlowAnimSpeed` (`0x004137ae`).
    pub fn get_slow_anim_speed(self) -> u16 {
        self.type_speed(TYPE_SLOW_SPEED)
    }

    /// `BFUnit::getMediumAnimSpeed` (`0x004a354f`).
    pub fn get_medium_anim_speed(self) -> u16 {
        self.type_speed(TYPE_MEDIUM_SPEED)
    }

    /// `BFUnit::getFastAnimSpeed` (`0x004a52df`).
    pub fn get_fast_anim_speed(self) -> u16 {
        self.type_speed(TYPE_FAST_SPEED)
    }

    /// `BFUnit::setAnimSpeed` (`0x00413754`).
    pub fn set_anim_speed(self, percent: u16) {
        self.write(bfunit_offsets::ANIM_SPEED_PERCENT, percent);
    }

    /// `BFUnit::updateAnimation` (`0x00435bbe`): `BFEntity`'s, with the elapsed time scaled by the animation speed
    /// while the unit moves.
    pub fn update_animation(self, elapsed: u32) {
        let elapsed = if self.read::<u8>(bfunit_offsets::MOVING) != 0 { scaled_time(elapsed, self.read(bfunit_offsets::ANIM_SPEED_PERCENT)) } else { elapsed };
        unsafe { BFENTITY_UPDATE_ANIMATION.hooked()(self.0 as *const u32, elapsed) };
    }

    /// `BFUnit::getMoveAnim(name)` (`0x00436c86`): the entity type's animation of that name.
    pub fn find_move_anim(self, name: u32) -> u32 {
        self.find_anim(name)
    }

    /// `BFUnit::getMoveAnim()` (`0x004a9871`): the animation of the current movement symbol, or null.
    pub fn get_move_anim(self) -> u32 {
        let symbol = self.call0(SLOT_GET_MOVE_ANIM_SYMBOL);
        if has_name(symbol) {
            self.find_anim(symbol)
        } else {
            0
        }
    }

    /// `BFUnit::getIdleAnim(force)` (`0x004133d6`): the unit type's idle animation when `force` is set or the idle
    /// symbol names an animation that is not found; null for an empty symbol.
    pub fn get_idle_anim(self, force: bool) -> i32 {
        if force {
            return self.type_idle_anim();
        }
        let symbol = self.call0(SLOT_GET_IDLE_ANIM_SYMBOL);
        if !has_name(symbol) {
            return 0;
        }
        match self.find_anim(symbol) {
            0 => self.type_idle_anim(),
            anim => anim as i32,
        }
    }

    /// `BFUnit::getIconAnim` (`0x006021dc`): the idle symbol's animation, or the `getIdleAnim` slot's answer when the
    /// symbol names one that is not found.
    pub fn get_icon_anim(self) -> i32 {
        let symbol = self.call0(SLOT_GET_IDLE_ANIM_SYMBOL);
        if !has_name(symbol) {
            return 0;
        }
        match self.find_anim(symbol) {
            0 => {
                let idle = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> i32>(self.0, SLOT_GET_IDLE_ANIM) };
                unsafe { idle(self.0, 0) }
            }
            anim => anim as i32,
        }
    }

    fn virtual_idle_anim(self) -> u32 {
        let idle = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(self.0, SLOT_GET_IDLE_ANIM) };
        unsafe { idle(self.0, 0) }
    }

    /// Replaces the mixer's base with `anim` alone. `before_set` runs once the link holds its references, where
    /// vanilla writes its own flags.
    fn set_mixer_base(self, anim: u32, flag: u8, before_set: impl FnOnce()) {
        let link = make_link(anim, flag, 0);
        {
            let vector = LinkVector::with(&link);
            before_set();
            unsafe { GXMIXER_SET_BASE.hooked()((self.0 + MIXER) as *const u32, vector.ptr() as *const i32, 1) };
        }
        release_anim(link[0]);
    }

    /// `BFUnit::idle` (`0x00421eb7`): plays the idle animation, when there is one with frames.
    pub fn idle(self) {
        let anim = self.virtual_idle_anim();
        if anim != 0 && get_from_memory::<u32>(anim + ANIM_FRAMES_BEGIN) != get_from_memory::<u32>(anim + ANIM_FRAMES_END) {
            self.set_mixer_base(anim, 1, || {});
        }
    }

    /// `BFUnit::resetIdleAnim` (`0x00412d75`): restarts the idle animation facing the unit's rotation. Answers
    /// whether there is one.
    pub fn reset_idle_anim(self) -> bool {
        let anim = self.virtual_idle_anim();
        if anim == 0 {
            return false;
        }
        // Held across `setSet` and `totalClear`, as vanilla's local link is.
        let link = make_link(anim, 0, 0);
        {
            let vector = LinkVector::with(&link);
            self.write(ANIM_RESET_FLAG, 1u8);
            unsafe { GXMIXER_SET_BASE.hooked()((self.0 + MIXER) as *const u32, vector.ptr() as *const i32, 1) };
            let mut set_flag = 0u8;
            let dir_to_set = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, *mut u8, u32, u32) -> u32>(self.0, SLOT_DIR_TO_SET) };
            let set = unsafe { dir_to_set(self.0, self.read(ROTATION), &mut set_flag, anim, 0) };
            crate::gxmixer::set_set(self.0 + MIXER, set, set_flag);
            unsafe { crate::gxmixer::total_clear(self.0 + MIXER) };
        }
        release_anim(link[0]);
        true
    }

    /// `BFUnit::resetMoveAnim` (`0x004a9cc1`): restarts the movement animation and re-reads the animation speed.
    /// Answers whether there is an animation.
    pub fn reset_move_anim(self) -> bool {
        let anim = self.call0(SLOT_GET_MOVE_ANIM);
        if anim != 0 {
            let link = make_link(anim, 0, 0);
            {
                let vector = LinkVector::with(&link);
                self.write(ANIM_RESET_FLAG, 1u8);
                unsafe {
                    GXMIXER_SET_BASE.hooked()((self.0 + MIXER) as *const u32, vector.ptr() as *const i32, 1);
                    crate::gxmixer::total_clear(self.0 + MIXER);
                }
            }
            release_anim(link[0]);
        }
        let speed = self.call0(SLOT_GET_MOVE_ANIM_SPEED);
        let set_speed = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(self.0, SLOT_SET_ANIM_SPEED) };
        unsafe { set_speed(self.0, speed) };
        anim != 0
    }

    /// `BFUnit::doAmbientAnims(list)` (`0x0043cb33`): while no call is queued, starts the behavior set of the first
    /// entry of `list` (the entity type's own list when null) whose level range holds the unit's ambient key.
    pub fn do_ambient_anims(self, list: u32) {
        let entity_type: u32 = self.read(ENTITY_TYPE);
        if entity_type == 0 {
            return;
        }
        let list = if list == 0 { entity_type + TYPE_AMBIENT_LIST } else { list };
        if self.read::<u8>(AMBIENT_BLOCK_FLAG) != 0 || self.read::<u32>(QUEUED_NAME_BEGIN) != self.read::<u32>(QUEUED_NAME_END) {
            return;
        }
        let end = || get_from_memory::<u32>(list + 4);
        let mut entry: u32 = get_from_memory(list);
        // Vanilla calls this slot of the type for an empty list and before each start, and ignores the answer.
        let notify_type = || {
            let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, TYPE_SLOT_AMBIENT) };
            unsafe { method(entity_type) };
        };
        if (end().wrapping_sub(entry) as i32) / AMBIENT_ENTRY_SIZE == 0 {
            notify_type();
            return;
        }
        while entry != end() {
            let minimum: i32 = get_from_memory(entry);
            let maximum: i32 = get_from_memory(entry + 4);
            let name = object_bytes(entry + AMBIENT_NAME);
            if minimum <= self.call0(SLOT_GET_AMBIENT_KEY) as i32 && self.call0(SLOT_GET_AMBIENT_KEY) as i32 <= maximum {
                notify_type();
                unsafe {
                    let words = new_owned_name(&name);
                    BFENTITY_SET_BS.hooked()(
                        self.0 as *const u32,
                        words.begin as *const u32,
                        words.end as *const u32,
                        words.capacity as *const u32,
                        AMBIENT_CALL_FLAG,
                        0,
                        AMBIENT_CLEAR_MODE,
                    );
                }
                return;
            }
            entry += AMBIENT_ENTRY_SIZE as u32;
        }
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(GET_IDLE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_idle_anim_symbol(this: *const u32) -> *const u32 {
        BFUnit(this as u32).get_idle_anim_symbol() as *const u32
    }

    #[detour(GET_SLOW_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_slow_anim_symbol(this: *const u32) -> *const u32 {
        BFUnit(this as u32).get_slow_anim_symbol() as *const u32
    }

    #[detour(GET_MEDIUM_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_medium_anim_symbol(this: *const u32) -> *const u32 {
        BFUnit(this as u32).get_medium_anim_symbol() as *const u32
    }

    #[detour(GET_FAST_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_fast_anim_symbol(this: *const u32) -> *const u32 {
        BFUnit(this as u32).get_fast_anim_symbol() as *const u32
    }

    #[detour(GET_SLOW_ANIM_SPEED)]
    unsafe extern "thiscall" fn get_slow_anim_speed(this: *const u32) -> u16 {
        BFUnit(this as u32).get_slow_anim_speed()
    }

    #[detour(GET_MEDIUM_ANIM_SPEED)]
    unsafe extern "thiscall" fn get_medium_anim_speed(this: *const u32) -> u16 {
        BFUnit(this as u32).get_medium_anim_speed()
    }

    #[detour(GET_FAST_ANIM_SPEED)]
    unsafe extern "thiscall" fn get_fast_anim_speed(this: *const u32) -> u16 {
        BFUnit(this as u32).get_fast_anim_speed()
    }

    #[detour(SET_ANIM_SPEED)]
    unsafe extern "thiscall" fn set_anim_speed(this: *const u32, percent: u16) {
        BFUnit(this as u32).set_anim_speed(percent)
    }

    #[detour(UPDATE_ANIMATION)]
    unsafe extern "thiscall" fn update_animation(this: *const u32, elapsed: u32) {
        BFUnit(this as u32).update_animation(elapsed)
    }

    #[detour(GET_MOVE_ANIM_0)]
    unsafe extern "thiscall" fn find_move_anim(this: *const u32, name: *const i8) -> *const i8 {
        BFUnit(this as u32).find_move_anim(name as u32) as *const i8
    }

    #[detour(GET_MOVE_ANIM_1)]
    unsafe extern "thiscall" fn get_move_anim(this: *const u32) -> u32 {
        BFUnit(this as u32).get_move_anim()
    }

    #[detour(GET_IDLE_ANIM)]
    unsafe extern "thiscall" fn get_idle_anim(this: *const u32, force: bool) -> i32 {
        BFUnit(this as u32).get_idle_anim(force)
    }

    #[detour(GET_ICON_ANIM)]
    unsafe extern "thiscall" fn get_icon_anim(this: *const u32) -> i32 {
        BFUnit(this as u32).get_icon_anim()
    }

    #[detour(IDLE)]
    unsafe extern "thiscall" fn idle(this: *const u32) {
        BFUnit(this as u32).idle()
    }

    #[detour(RESET_IDLE_ANIM)]
    unsafe extern "thiscall" fn reset_idle_anim(this: *const u32) -> u8 {
        u8::from(BFUnit(this as u32).reset_idle_anim())
    }

    #[detour(RESET_MOVE_ANIM)]
    unsafe extern "thiscall" fn reset_move_anim(this: *const u32) -> u8 {
        u8::from(BFUnit(this as u32).reset_move_anim())
    }

    #[detour(DO_AMBIENT_ANIMS)]
    unsafe extern "thiscall" fn do_ambient_anims(this: *const u32, list: *const u32) {
        BFUnit(this as u32).do_ambient_anims(list as u32)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn get_idle_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_IDLE_ANIM_SYMBOL_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_slow_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_SLOW_ANIM_SYMBOL_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_medium_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_MEDIUM_ANIM_SYMBOL_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_fast_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_FAST_ANIM_SYMBOL_DETOUR.call(this as *const u32) as u32 }
        }
        pub(crate) fn get_slow_anim_speed(this: u32) -> u16 {
            unsafe { super::GET_SLOW_ANIM_SPEED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_medium_anim_speed(this: u32) -> u16 {
            unsafe { super::GET_MEDIUM_ANIM_SPEED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_fast_anim_speed(this: u32) -> u16 {
            unsafe { super::GET_FAST_ANIM_SPEED_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_anim_speed(this: u32, percent: u16) {
            unsafe { super::SET_ANIM_SPEED_DETOUR.call(this as *const u32, percent) }
        }
        pub(crate) fn update_animation(this: u32, elapsed: u32) {
            unsafe { super::UPDATE_ANIMATION_DETOUR.call(this as *const u32, elapsed) }
        }
        pub(crate) fn find_move_anim(this: u32, name: u32) -> u32 {
            unsafe { super::GET_MOVE_ANIM_0_DETOUR.call(this as *const u32, name as *const i8) as u32 }
        }
        pub(crate) fn get_move_anim(this: u32) -> u32 {
            unsafe { super::GET_MOVE_ANIM_1_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_idle_anim(this: u32, force: bool) -> i32 {
            unsafe { super::GET_IDLE_ANIM_DETOUR.call(this as *const u32, force) }
        }
        pub(crate) fn get_icon_anim(this: u32) -> i32 {
            unsafe { super::GET_ICON_ANIM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn idle(this: u32) {
            unsafe { super::IDLE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn reset_idle_anim(this: u32) -> u8 {
            unsafe { super::RESET_IDLE_ANIM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn reset_move_anim(this: u32) -> u8 {
            unsafe { super::RESET_MOVE_ANIM_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn do_ambient_anims(this: u32, list: u32) {
            unsafe { super::DO_AMBIENT_ANIMS_DETOUR.call(this as *const u32, list as *const u32) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit animation detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_time_scales_by_percent_with_wrapping() {
        assert_eq!(scaled_time(40, 100), 40);
        assert_eq!(scaled_time(40, 250), 100);
        assert_eq!(scaled_time(1, 50), 0);
        assert_eq!(scaled_time(0x8000_0000, 2), 0);
    }
}
