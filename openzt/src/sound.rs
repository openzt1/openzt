//! Vanilla's sound objects and the functions that drive them.
//!
//! - `SNDSound` (vtable `0x630bc0`) is an 8-byte handle, `{vtable, inner}`. `inner` is a `DX8Sound` once `attempt`
//!   has loaded a file into the handle, and every other method forwards to it (or does nothing without one).
//! - [`Sound`] calls any sound object, handle or `DX8Sound`, through its vtable, as vanilla's callers do.
//!   [`sndsound`] holds the handle's own method bodies, which the detours run.
//! - [`SoundManager`] calls the `DX8SndMgr` singleton through its vtable.
//! - [`get_screen_center`] and [`compute_volume_and_pan`] place a sound relative to the view.
//! - [`sound_group_play`] is `SoundGroup::play`: a timed random pick from a weighted list of sounds.
//!
//! A sound is allocated with `operator new` and freed with `operator delete`, as vanilla does: either side may free
//! the other's.

use std::{arch::asm, ffi::CStr};

use glam::IVec3;
use openzt_detour::{
    generated::{
        bflog::LOG_MESSAGE,
        bfsndmgr::{ACQUIRE, ATTEMPT_0, GET_SCREEN_CENTER},
        sndsound::{
            ATTEMPT, DESTRUCTOR_1, IS_PLAYING, PLAY_LOOPED_1, RELEASE, SET_BASE_ATTENUATION, SET_FADE_ATTENUATION, SET_VOLUME, STOP,
            VALID,
        },
        sndutil::COMPUTE_VOLUME_AND_PAN,
        soundgroup::PLAY,
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    dx8sound, game_rand,
    globals::get_module_base,
    leaf_queries,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
};

const SNDSOUND_VTABLE_RVA: u32 = 0x0063_0bc0 - 0x40_0000;
/// The base class's vtable, which the destructor leaves behind.
const SNDSOUNDBASE_VTABLE_RVA: u32 = 0x0063_5268 - 0x40_0000;

const INNER_OFFSET: u32 = 0x4;
const DX8SOUND_SIZE: u32 = 0x24;

/// Byte offsets of the vtable slots `SNDSound` and `DX8Sound` share.
mod slots {
    pub const DELETE: u32 = 0x0;
    pub const ATTEMPT: u32 = 0x8;
    pub const RELEASE: u32 = 0x10;
    pub const VALID: u32 = 0x14;
    pub const PLAY: u32 = 0x24;
    pub const PLAY_LOOPED: u32 = 0x3c;
    pub const SET_VOLUME: u32 = 0x40;
    pub const SET_BASE_ATTENUATION: u32 = 0x48;
    pub const SET_FADE_ATTENUATION: u32 = 0x4c;
    pub const IS_PLAYING: u32 = 0x50;
    pub const STOP: u32 = 0x60;
}

/// Byte offsets of the sound manager's vtable slots.
mod manager_slots {
    pub const ACQUIRE: u32 = 0x10;
    pub const ATTEMPT: u32 = 0x14;
}

/// `DX8SndMgr`'s DirectSound device, null when there is no sound.
const MANAGER_DEVICE_OFFSET: u32 = 0x1c;

/// The app's vtable slot answering the world position at the middle of the screen.
const APP_SCREEN_CENTER_SLOT: u32 = 0x3c;

/// `sndutil::computeVolumeAndPan`'s constants: volume units per world unit of distance (the float at `0x6353f0`) and
/// the DirectSound attenuation range.
const VOLUME_PER_DISTANCE: f32 = 2.75;
const ATTENUATION_LIMIT: i32 = 10000;
const PAN_PER_DISTANCE: i32 = 6;

const GROUP_CHANCE_OFFSET: u32 = 0x0;
const GROUP_ELAPSED_OFFSET: u32 = 0x4;
const GROUP_ENTRIES_BEGIN_OFFSET: u32 = 0x8;
const GROUP_ENTRIES_END_OFFSET: u32 = 0xc;
/// A group entry is `{sound, weight}`.
const ENTRY_WEIGHT_OFFSET: u32 = 0x4;
/// A group rolls for a sound once more than this many ticks have passed.
const GROUP_PERIOD: u32 = 1000;

/// The source file name and message `SoundGroup::play` logs when its weights do not cover the roll, and the log
/// setting it passes along.
const SOUND_GROUP_SOURCE_RVA: u32 = 0x0065_3454 - 0x40_0000;
const SOUND_NOT_FOUND_RVA: u32 = 0x0065_3474 - 0x40_0000;
const DELTA_LOG_RVA: u32 = 0x0063_8054 - 0x40_0000;

/// `BFSndMgr::acquire` answers what `attempt` answers; the `generated.rs` entry is `void`.
pub(crate) const ACQUIRE_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i8) -> u32> =
    FunctionDef::new(ACQUIRE.address);

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn call(object: u32, slot: u32) -> u32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(object, slot) };
    unsafe { method(object) }
}

fn call_1(object: u32, slot: u32, argument: u32) -> u32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(object, slot) };
    unsafe { method(object, argument) }
}

fn call_2(object: u32, slot: u32, first: u32, second: u32) -> u32 {
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(object, slot) };
    unsafe { method(object, first, second) }
}

/// A sound object, called through its vtable.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sound(pub u32);

impl Sound {
    /// The scalar deleting destructor, freeing the object.
    pub(crate) fn delete(self) {
        call_1(self.0, slots::DELETE, 1);
    }

    pub(crate) fn attempt(self, manager: u32, name: *const i8) -> bool {
        low_byte_bool(call_2(self.0, slots::ATTEMPT, manager, name as u32))
    }

    pub(crate) fn release(self) {
        call(self.0, slots::RELEASE);
    }

    pub(crate) fn valid(self) -> bool {
        low_byte_bool(call(self.0, slots::VALID))
    }

    /// Plays at a world position.
    pub(crate) fn play(self, position: u32) {
        call_1(self.0, slots::PLAY, position);
    }

    pub(crate) fn play_looped(self) {
        call(self.0, slots::PLAY_LOOPED);
    }

    pub(crate) fn set_volume(self, volume: i32) {
        call_1(self.0, slots::SET_VOLUME, volume as u32);
    }

    pub(crate) fn set_base_attenuation(self, attenuation: i32) {
        call_1(self.0, slots::SET_BASE_ATTENUATION, attenuation as u32);
    }

    pub(crate) fn set_fade_attenuation(self, attenuation: i32) {
        call_1(self.0, slots::SET_FADE_ATTENUATION, attenuation as u32);
    }

    pub(crate) fn is_playing(self) -> bool {
        low_byte_bool(call(self.0, slots::IS_PLAYING))
    }

    pub(crate) fn stop(self) {
        call(self.0, slots::STOP);
    }
}

/// The sound manager, called through its vtable.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SoundManager(pub u32);

impl SoundManager {
    pub(crate) fn acquire(self, sound: u32, name: *const i8) {
        call_2(self.0, manager_slots::ACQUIRE, sound, name as u32);
    }

    pub(crate) fn attempt(self, sound: u32, name: *const i8) -> bool {
        low_byte_bool(call_2(self.0, manager_slots::ATTEMPT, sound, name as u32))
    }
}

/// `SNDSound`'s methods.
pub(crate) mod sndsound {
    use super::*;

    fn inner(sound: u32) -> Option<Sound> {
        let inner: u32 = get_from_memory(sound + INNER_OFFSET);
        (inner != 0).then_some(Sound(inner))
    }

    /// Makes the 8 bytes at `sound` an empty handle.
    pub(crate) fn construct(sound: u32) {
        save_to_memory(sound + INNER_OFFSET, 0u32);
        save_to_memory(sound, base() + SNDSOUND_VTABLE_RVA);
    }

    /// `SNDSound::release` (`0x00402876`).
    pub(crate) fn release(sound: u32) {
        if let Some(inner) = inner(sound) {
            inner.delete();
            save_to_memory(sound + INNER_OFFSET, 0u32);
        }
    }

    /// `SNDSound::~SNDSound` (`0x0041ee06`), freeing the handle when bit 0 of `flags` is set. Returns `sound`.
    pub(crate) fn destruct(sound: u32, flags: u8) -> u32 {
        save_to_memory(sound, base() + SNDSOUND_VTABLE_RVA);
        release(sound);
        save_to_memory(sound, base() + SNDSOUNDBASE_VTABLE_RVA);
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(sound) };
        }
        sound
    }

    /// `SNDSound::attempt` (`0x00407033`): replaces the loaded sound with `name`, which must end in `v` or `V`
    /// (`.wav`). Vanilla reads the byte before an empty name and faults when the allocation fails; both answer
    /// `false` here.
    pub(crate) fn attempt(sound: u32, manager: u32, name: *const i8) -> bool {
        Sound(sound).release();
        if !names_a_wave(unsafe { CStr::from_ptr(name) }.to_bytes()) {
            return false;
        }
        let mut loaded = unsafe { OPERATOR_NEW.original()(DX8SOUND_SIZE) } as u32;
        if loaded != 0 {
            loaded = dx8sound::construct(loaded);
        }
        save_to_memory(sound + INNER_OFFSET, loaded);
        if loaded == 0 {
            return false;
        }
        if !Sound(loaded).attempt(manager, name) {
            release(sound);
            return false;
        }
        true
    }

    /// `SNDSound::valid` (`0x004074b5`).
    pub(crate) fn valid(sound: u32) -> bool {
        inner(sound).is_some_and(Sound::valid)
    }

    /// `SNDSound::isPlaying` (`0x004074a5`).
    pub(crate) fn is_playing(sound: u32) -> bool {
        inner(sound).is_some_and(Sound::is_playing)
    }

    /// `SNDSound::stop` (`0x0041eda7`).
    pub(crate) fn stop(sound: u32) {
        if let Some(inner) = inner(sound) {
            inner.stop();
        }
    }

    /// `SNDSound::playLooped` (`0x004fc607`).
    pub(crate) fn play_looped(sound: u32) {
        if let Some(inner) = inner(sound) {
            inner.play_looped();
        }
    }

    /// `SNDSound::setVolume` (`0x004075ca`).
    pub(crate) fn set_volume(sound: u32, volume: i32) {
        if let Some(inner) = inner(sound) {
            inner.set_volume(volume);
        }
    }

    /// `SNDSound::setBaseAttenuation` (`0x0040752d`).
    pub(crate) fn set_base_attenuation(sound: u32, attenuation: i32) {
        if let Some(inner) = inner(sound) {
            inner.set_base_attenuation(attenuation);
        }
    }

    /// `SNDSound::setFadeAttenuation` (`0x00407541`).
    pub(crate) fn set_fade_attenuation(sound: u32, attenuation: i32) {
        if let Some(inner) = inner(sound) {
            inner.set_fade_attenuation(attenuation);
        }
    }
}

fn names_a_wave(name: &[u8]) -> bool {
    matches!(name.last(), Some(b'v' | b'V'))
}

/// `BFSndMgr::acquire` (`0x005fed6a`): `attempt` through the manager's vtable.
pub(crate) fn base_manager_acquire(manager: u32, sound: u32, name: *const i8) -> u32 {
    call_2(manager, manager_slots::ATTEMPT, sound, name as u32)
}

/// `DX8SndMgr::attempt` (`0x004070b0`): loads `name` into `sound`, unless there is no DirectSound device.
pub(crate) fn dx8_manager_attempt(manager: u32, sound: u32, name: *const i8) -> bool {
    get_from_memory::<u32>(manager + MANAGER_DEVICE_OFFSET) != 0 && Sound(sound).attempt(manager, name)
}

/// `BFSndMgr::getScreenCenter` (`0x0043f35f`): writes the world position at the middle of the screen to the three
/// dwords at `out` and returns `out`. It reads nothing from the manager it is a method of.
pub(crate) fn get_screen_center(out: u32) -> u32 {
    let app = leaf_queries::app();
    let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut IVec3) -> u32>(app, APP_SCREEN_CENTER_SLOT) };
    let mut scratch = IVec3::ZERO;
    let center = unsafe { method(app, &mut scratch) };
    for offset in [0, 4, 8] {
        save_to_memory(out + offset, get_from_memory::<i32>(center + offset));
    }
    out
}

/// `sqrt(squared) * 2.75` truncated, on the x87 so it rounds as vanilla does. A negative `squared` (an overflowed
/// sum) gives `0`.
fn scaled_distance(squared: i32) -> i32 {
    let mut result: i64 = 0;
    let scale = VOLUME_PER_DISTANCE;
    unsafe {
        asm!(
            "fild dword ptr [{squared}]",
            "fsqrt",
            "fmul dword ptr [{scale}]",
            "fisttp qword ptr [{result}]",
            squared = in(reg) &squared,
            scale = in(reg) &scale,
            result = in(reg) &mut result,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    result as i32
}

/// `sndutil::computeVolumeAndPan` (`0x0043f5ba`): the attenuation and pan of a sound at the world position `position`,
/// written to the dwords at `volume` and `pan`.
pub(crate) fn compute_volume_and_pan(position: u32, volume: u32, pan: u32) {
    let mut center = IVec3::ZERO;
    get_screen_center(&mut center as *mut IVec3 as u32);
    let dx = get_from_memory::<i32>(position).wrapping_sub(center.x);
    let dy = get_from_memory::<i32>(position + 4).wrapping_sub(center.y);
    let distance = scaled_distance(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)));
    save_to_memory(volume, distance.min(ATTENUATION_LIMIT));
    let offset = get_from_memory::<i32>(position).wrapping_sub(center.x).wrapping_mul(PAN_PER_DISTANCE);
    save_to_memory(pan, offset.clamp(-ATTENUATION_LIMIT, ATTENUATION_LIMIT));
}

/// What is left of `elapsed` after taking whole periods off it until no more than one remains.
fn last_period(elapsed: u32) -> u32 {
    (elapsed - 1) % GROUP_PERIOD + 1
}

/// `SoundGroup::play` (`0x0043f513`): adds `delta` ticks to the group and, once a period has passed, rolls one in
/// `chance` to play one of its sounds at `position`, picked by weight out of 100. Returns whether one was played.
pub(crate) fn sound_group_play(group: u32, delta: i32, position: u32) -> bool {
    let elapsed = get_from_memory::<u32>(group + GROUP_ELAPSED_OFFSET).wrapping_add(delta as u32);
    save_to_memory(group + GROUP_ELAPSED_OFFSET, elapsed);
    if elapsed <= GROUP_PERIOD {
        return false;
    }
    let chance: u32 = get_from_memory(group + GROUP_CHANCE_OFFSET);
    save_to_memory(group + GROUP_ELAPSED_OFFSET, last_period(elapsed));
    if chance == 0 || !game_rand::next().is_multiple_of(chance) {
        return false;
    }
    let roll = game_rand::next() % 100;
    let end: u32 = get_from_memory(group + GROUP_ENTRIES_END_OFFSET);
    let mut slot: u32 = get_from_memory(group + GROUP_ENTRIES_BEGIN_OFFSET);
    let mut total = 0u32;
    while slot != end {
        let entry: u32 = get_from_memory(slot);
        total = total.wrapping_add(get_from_memory(entry + ENTRY_WEIGHT_OFFSET));
        if roll < total {
            Sound(get_from_memory(entry)).play(position);
            return true;
        }
        slot += 4;
    }
    let base = base();
    unsafe {
        LOG_MESSAGE.hooked()(
            (base + SOUND_GROUP_SOURCE_RVA) as *const i8,
            0x3c,
            0xc,
            0,
            get_from_memory(base + DELTA_LOG_RVA),
            0,
            (base + SOUND_NOT_FOUND_RVA) as *const u8,
        )
    };
    false
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ATTEMPT)]
    unsafe extern "thiscall" fn attempt_detour(this: *const u32, manager: *const u32, name: *const i8) -> bool {
        sndsound::attempt(this as u32, manager as u32, name)
    }

    #[detour(RELEASE)]
    unsafe extern "thiscall" fn release_detour(this: *const u32) {
        sndsound::release(this as u32);
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        sndsound::destruct(this as u32, flags) as *const u32
    }

    #[detour(VALID)]
    unsafe extern "thiscall" fn valid_detour(this: *const u32) -> u32 {
        u32::from(sndsound::valid(this as u32))
    }

    #[detour(IS_PLAYING)]
    unsafe extern "thiscall" fn is_playing_detour(this: *const u32) -> bool {
        sndsound::is_playing(this as u32)
    }

    #[detour(STOP)]
    unsafe extern "thiscall" fn stop_detour(this: *const u32) {
        sndsound::stop(this as u32);
    }

    #[detour(PLAY_LOOPED_1)]
    unsafe extern "thiscall" fn play_looped_detour(this: *const u32) {
        sndsound::play_looped(this as u32);
    }

    #[detour(SET_VOLUME)]
    unsafe extern "thiscall" fn set_volume_detour(this: *const u32, volume: i32) {
        sndsound::set_volume(this as u32, volume);
    }

    #[detour(SET_BASE_ATTENUATION)]
    unsafe extern "thiscall" fn set_base_attenuation_detour(this: *const u32, attenuation: i32) {
        sndsound::set_base_attenuation(this as u32, attenuation);
    }

    #[detour(SET_FADE_ATTENUATION)]
    unsafe extern "thiscall" fn set_fade_attenuation_detour(this: *const u32, attenuation: i32) {
        sndsound::set_fade_attenuation(this as u32, attenuation);
    }

    #[detour(ACQUIRE_WITH_RESULT)]
    unsafe extern "thiscall" fn acquire_detour(this: *const u32, sound: *const u32, name: *const i8) -> u32 {
        base_manager_acquire(this as u32, sound as u32, name)
    }

    #[detour(ATTEMPT_0)]
    unsafe extern "thiscall" fn manager_attempt_detour(this: *const u32, sound: *const u32, name: *const i8) -> bool {
        dx8_manager_attempt(this as u32, sound as u32, name)
    }

    #[detour(GET_SCREEN_CENTER)]
    unsafe extern "thiscall" fn get_screen_center_detour(_this: *const u32, out: *const IVec3) -> *const IVec3 {
        get_screen_center(out as u32) as *const IVec3
    }

    #[detour(COMPUTE_VOLUME_AND_PAN)]
    unsafe extern "cdecl" fn compute_volume_and_pan_detour(position: *const IVec3, volume: *const i32, pan: *const i32) {
        compute_volume_and_pan(position as u32, volume as u32, pan as u32);
    }

    #[detour(PLAY)]
    unsafe extern "thiscall" fn sound_group_play_detour(this: *const u32, delta: i32, position: u32) -> bool {
        sound_group_play(this as u32, delta, position)
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise sound detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::{last_period, names_a_wave, scaled_distance};

    #[test]
    fn only_names_ending_in_v_are_waves() {
        assert!(names_a_wave(b"sounds/a.wav"));
        assert!(names_a_wave(b"A.WAV"));
        assert!(!names_a_wave(b"sounds/a.txt"));
        assert!(!names_a_wave(b""));
    }

    #[test]
    fn last_period_keeps_a_whole_period() {
        assert_eq!(last_period(1001), 1);
        assert_eq!(last_period(2000), 1000);
        assert_eq!(last_period(2001), 1);
        assert_eq!(last_period(u32::MAX), (u32::MAX - 1) % 1000 + 1);
    }

    #[test]
    fn scaled_distance_truncates_and_zeroes_overflow() {
        assert_eq!(scaled_distance(0), 0);
        assert_eq!(scaled_distance(16), 11);
        assert_eq!(scaled_distance(25), 13);
        assert_eq!(scaled_distance(-1), 0);
    }
}
