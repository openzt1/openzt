//! Real-vs-port comparisons for `openzt/src/sound.rs`. Each case runs three poles: vanilla's own body through
//! `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the detour glue). Nothing is
//! played.
//!
//! - `SOUND_DETOURS_ENABLED`: every detour is installed.
//! - `SOUND_FIXTURE`: the `SNDSound` methods over handles whose inner sound records every virtual call (and with no
//!   inner sound), `attempt` loading a real `DX8Sound` through a fake manager, the two manager methods and
//!   `SoundGroup::play` over fake groups with vanilla's random seed set for every pole.
//! - `SOUND_LIVE`: `getScreenCenter`, `computeVolumeAndPan` over positions around the view, and a real sound object
//!   loaded, adjusted, stopped and released through the game's sound manager.

use std::{
    ffi::CStr,
    fmt::Debug,
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};

use glam::IVec3;
use openzt_detour::generated::{
    bfsndmgr::GET_SCREEN_CENTER,
    dx8sndmgr::ATTEMPT as MANAGER_ATTEMPT,
    sndsound::{ATTEMPT, DESTRUCTOR_1, IS_PLAYING, PLAY_LOOPED_1, RELEASE, SET_BASE_ATTENUATION, SET_FADE_ATTENUATION, SET_VOLUME, STOP, VALID},
    sndutil::COMPUTE_VOLUME_AND_PAN,
    soundgroup::PLAY,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use crate::{
    globals::get_module_base,
    leaf_queries::{APP_LAZY_WORD_OFFSET, APP_RVA},
    reimplementation_tests::{
        fake_object::{class, FakeObject},
        harness::finish_test,
    },
    sound::{self, live_support, sndsound, Sound, ACQUIRE},
    util::{function_at, get_from_memory, low_byte_bool, save_to_memory},
};

const MAX_FAILURES: usize = 20;
const SNDSOUND_VTABLE_RVA: u32 = 0x0023_0bc0;
const DX8SNDMGR_RVA: u32 = 0x0023_80a8;
const SEED_RVA: u32 = 0x0023_8060;
const DELTA_LOG_RVA: u32 = 0x0023_8054;

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

fn compare_poles<T: PartialEq + Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) -> T {
    let vanilla = case(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let other = case(pole);
        if other != vanilla && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: {pole:?} {other:x?} != vanilla {vanilla:x?}"));
        }
    }
    vanilla
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// `(slot, this, first argument, second argument)` of every virtual call into a fake.
static CALLS: Mutex<Vec<(u32, u32, u32, u32)>> = Mutex::new(Vec::new());
static ANSWER: AtomicU32 = AtomicU32::new(0);

const ALT_SOUND_SLOT: u32 = 0x28;
const IN_PLAY_LIST_SLOT: u32 = 0x24;

fn record(slot: u32, this: u32, first: u32, second: u32) -> u32 {
    CALLS.lock().unwrap().push((slot, this, first, second));
    ANSWER.load(Ordering::SeqCst)
}

fn take_calls() -> Vec<(u32, u32, u32, u32)> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

unsafe extern "thiscall" fn slot_0<const SLOT: u32>(this: u32) -> u32 {
    record(SLOT, this, 0, 0)
}

unsafe extern "thiscall" fn slot_1<const SLOT: u32>(this: u32, first: u32) -> u32 {
    record(SLOT, this, first, 0)
}

unsafe extern "thiscall" fn slot_2<const SLOT: u32>(this: u32, first: u32, second: u32) -> u32 {
    record(SLOT, this, first, second)
}

/// The manager's `isInPlayList`, asked by `DX8Sound`'s destructor.
unsafe extern "thiscall" fn not_in_play_list(_this: u32, _sound: u32) -> u32 {
    0
}

/// A sound object's vtable with every slot the ports call.
fn sound_vtable() -> [u32; 25] {
    let mut vtable = [slot_0::<0xff> as *const () as u32; 25];
    let slots: [(usize, *const ()); 11] = [
        (0x0, slot_1::<0x0> as *const ()),
        (0x8, slot_2::<0x8> as *const ()),
        (0x10, slot_0::<0x10> as *const ()),
        (0x14, slot_0::<0x14> as *const ()),
        (0x24, slot_1::<0x24> as *const ()),
        (0x3c, slot_0::<0x3c> as *const ()),
        (0x40, slot_1::<0x40> as *const ()),
        (0x48, slot_1::<0x48> as *const ()),
        (0x4c, slot_1::<0x4c> as *const ()),
        (0x50, slot_0::<0x50> as *const ()),
        (0x60, slot_0::<0x60> as *const ()),
    ];
    for (offset, function) in slots {
        vtable[offset / 4] = function as u32;
    }
    vtable
}

fn manager_vtable() -> [u32; 18] {
    let mut vtable = [slot_0::<0xff> as *const () as u32; 18];
    vtable[0x10 / 4] = slot_2::<0x10> as *const () as u32;
    vtable[0x14 / 4] = slot_2::<0x14> as *const () as u32;
    vtable[IN_PLAY_LIST_SLOT as usize / 4] = not_in_play_list as *const () as u32;
    vtable[ALT_SOUND_SLOT as usize / 4] = slot_0::<ALT_SOUND_SLOT> as *const () as u32;
    vtable
}

fn c_string(address: u32) -> Vec<u8> {
    if address == 0 {
        return Vec::new();
    }
    unsafe { CStr::from_ptr(address as *const i8) }.to_bytes().to_vec()
}

/// A `DX8Sound`'s words, with its three pointers reduced to what two loads of the same file share.
#[derive(Debug, PartialEq)]
struct Loaded {
    vtable: u32,
    path: Vec<u8>,
    has_resource: bool,
    has_buffer: bool,
    manager: u32,
    attenuations: (u32, u32),
    flag: u8,
    last: u32,
}

fn loaded(sound: u32) -> Option<Loaded> {
    (sound != 0).then(|| Loaded {
        vtable: get_from_memory(sound),
        path: c_string(get_from_memory(sound + 0x4)),
        has_resource: get_from_memory::<u32>(sound + 0x8) != 0,
        has_buffer: get_from_memory::<u32>(sound + 0xc) != 0,
        manager: get_from_memory(sound + 0x10),
        attenuations: (get_from_memory(sound + 0x14), get_from_memory(sound + 0x18)),
        flag: get_from_memory(sound + 0x1c),
        last: get_from_memory(sound + 0x20),
    })
}

fn attempt(pole: Pole, sound: u32, manager: u32, name: *const i8) -> bool {
    match pole {
        Pole::Vanilla => unsafe { ATTEMPT.vanilla()(sound as *const u32, manager as *const u32, name) },
        Pole::Port => sndsound::attempt(sound, manager, name),
        Pole::Hooked => unsafe { ATTEMPT.hooked()(sound as *const u32, manager as *const u32, name) },
    }
}

#[derive(Clone, Copy, Debug)]
enum Method {
    Valid,
    IsPlaying,
    Stop,
    PlayLooped,
    SetVolume(i32),
    SetBase(i32),
    SetFade(i32),
    Release,
    Destruct(u8),
}

/// The function at `address` read as answering all of `EAX`.
unsafe fn as_word_getter(address: u32) -> unsafe extern "thiscall" fn(*const u32) -> u32 {
    unsafe { function_at(address) }
}

fn run_method(pole: Pole, method: Method, sound: u32) -> u32 {
    let this = sound as *const u32;
    match method {
        Method::Valid => match pole {
            Pole::Vanilla => unsafe { VALID.vanilla()(this) },
            Pole::Port => u32::from(sndsound::valid(sound)),
            Pole::Hooked => unsafe { VALID.hooked()(this) },
        },
        Method::IsPlaying => u32::from(match pole {
            // Vanilla leaves whatever the inner sound put in `AL`, which its callers test for non-zero.
            Pole::Vanilla => low_byte_bool(unsafe { as_word_getter(IS_PLAYING.vanilla() as *const () as u32)(this) }),
            Pole::Port => sndsound::is_playing(sound),
            Pole::Hooked => unsafe { IS_PLAYING.hooked()(this) },
        }),
        Method::Stop => {
            match pole {
                Pole::Vanilla => unsafe { STOP.vanilla()(this) },
                Pole::Port => sndsound::stop(sound),
                Pole::Hooked => unsafe { STOP.hooked()(this) },
            }
            0
        }
        Method::PlayLooped => {
            match pole {
                Pole::Vanilla => unsafe { PLAY_LOOPED_1.vanilla()(this) },
                Pole::Port => sndsound::play_looped(sound),
                Pole::Hooked => unsafe { PLAY_LOOPED_1.hooked()(this) },
            }
            0
        }
        Method::SetVolume(value) => {
            match pole {
                Pole::Vanilla => unsafe { SET_VOLUME.vanilla()(this, value) },
                Pole::Port => sndsound::set_volume(sound, value),
                Pole::Hooked => unsafe { SET_VOLUME.hooked()(this, value) },
            }
            0
        }
        Method::SetBase(value) => {
            match pole {
                Pole::Vanilla => unsafe { SET_BASE_ATTENUATION.vanilla()(this, value) },
                Pole::Port => sndsound::set_base_attenuation(sound, value),
                Pole::Hooked => unsafe { SET_BASE_ATTENUATION.hooked()(this, value) },
            }
            0
        }
        Method::SetFade(value) => {
            match pole {
                Pole::Vanilla => unsafe { SET_FADE_ATTENUATION.vanilla()(this, value) },
                Pole::Port => sndsound::set_fade_attenuation(sound, value),
                Pole::Hooked => unsafe { SET_FADE_ATTENUATION.hooked()(this, value) },
            }
            0
        }
        Method::Release => {
            match pole {
                Pole::Vanilla => unsafe { RELEASE.vanilla()(this) },
                Pole::Port => sndsound::release(sound),
                Pole::Hooked => unsafe { RELEASE.hooked()(this) },
            }
            0
        }
        Method::Destruct(flags) => {
            let answer = match pole {
                Pole::Vanilla => unsafe { DESTRUCTOR_1.vanilla()(this, flags) as u32 },
                Pole::Port => sndsound::destruct(sound, flags),
                Pole::Hooked => unsafe { DESTRUCTOR_1.hooked()(this, flags) as u32 },
            };
            u32::from(answer == sound)
        }
    }
}

fn check_handle_methods(failures: &mut Vec<String>) {
    let vtable = sound_vtable();
    let mut inner = FakeObject::<class::Dx8Sound>::new();
    inner[0] = vtable.as_ptr() as u32;
    let mut handle = FakeObject::<class::SndSound>::new();
    let handle_vtable = base() + SNDSOUND_VTABLE_RVA;
    let methods = [
        Method::Valid,
        Method::IsPlaying,
        Method::Stop,
        Method::PlayLooped,
        Method::SetVolume(0),
        Method::SetVolume(-4321),
        Method::SetBase(1500),
        Method::SetFade(i32::MIN),
        Method::Release,
        Method::Destruct(0),
        Method::Destruct(2),
    ];
    for method in methods {
        for inner_address in [0, inner.addr()] {
            for answer in [0, 1, 0x100, 0xffff_ff01, 0x1234_5678] {
                ANSWER.store(answer, Ordering::SeqCst);
                compare_poles(failures, &format!("{method:?} inner={inner_address:#x} answer={answer:#x}"), |pole| {
                    handle[0] = handle_vtable;
                    handle[1] = inner_address;
                    take_calls();
                    let result = run_method(pole, method, handle.addr());
                    (result, take_calls(), handle[0], handle[1])
                });
            }
        }
    }

    // The deleting form frees the handle, so each pole gets its own.
    for inner_address in [0, inner.addr()] {
        compare_poles(failures, &format!("Destruct(1) inner={inner_address:#x}"), |pole| {
            let sound = unsafe { OPERATOR_NEW.original()(8) } as u32;
            sndsound::construct(sound);
            save_to_memory(sound + 4, inner_address);
            take_calls();
            let result = run_method(pole, Method::Destruct(1), sound);
            (result, take_calls())
        });
    }
}

fn check_attempt(failures: &mut Vec<String>) {
    let vtable = sound_vtable();
    let manager_table = manager_vtable();
    let mut manager = FakeObject::<class::DxSndMgr>::new();
    manager[0] = manager_table.as_ptr() as u32;
    let mut inner = FakeObject::<class::Dx8Sound>::new();
    inner[0] = vtable.as_ptr() as u32;
    let mut handle = FakeObject::<class::SndSound>::new();
    let handle_vtable = base() + SNDSOUND_VTABLE_RVA;

    // The empty name points one past an `x`, which vanilla reads as the name's last byte.
    let names: [(&[u8], usize); 7] =
        [(b"x\0", 1), (b"a.txt\0", 0), (b"sounds/nothing.wav\0", 0), (b"NOTHING.WAV\0", 0), (b"v\0", 0), (b"nov\0", 0), (b"wav.\0", 0)];
    for (name, start) in names {
        for previous in [0, inner.addr()] {
            for alternate in [0, 1] {
                ANSWER.store(alternate, Ordering::SeqCst);
                let label = format!("attempt {:?} previous={previous:#x} alternate={alternate}", String::from_utf8_lossy(&name[start..]));
                compare_poles(failures, &label, |pole| {
                    handle[0] = handle_vtable;
                    handle[1] = previous;
                    take_calls();
                    let name = unsafe { name.as_ptr().add(start) } as *const i8;
                    let result = attempt(pole, handle.addr(), manager.addr(), name);
                    let calls = take_calls();
                    let new_inner = if result { handle[1] } else { 0 };
                    let state = loaded(new_inner);
                    let handle_has_inner = handle[1] != 0;
                    if new_inner != 0 {
                        Sound(new_inner).delete();
                    }
                    (result, calls, state, handle_has_inner)
                });
            }
        }
    }
}

fn check_managers(failures: &mut Vec<String>) {
    let manager_table = manager_vtable();
    let mut manager = FakeObject::<class::DxSndMgr>::new();
    manager[0] = manager_table.as_ptr() as u32;
    let vtable = sound_vtable();
    let mut sound = FakeObject::<class::Dx8Sound>::new();
    sound[0] = vtable.as_ptr() as u32;
    let name = b"a.wav\0".as_ptr() as *const i8;

    for answer in [0, 1, 0x100, 0x1234_5601] {
        ANSWER.store(answer, Ordering::SeqCst);
        compare_poles(failures, &format!("BFSndMgr::acquire answer={answer:#x}"), |pole| {
            take_calls();
            let (this, target) = (manager.addr() as *const u32, sound.addr() as *const u32);
            let result = match pole {
                Pole::Vanilla => unsafe { ACQUIRE.vanilla()(this, target, name) },
                Pole::Port => sound::base_manager_acquire(manager.addr(), sound.addr(), name),
                Pole::Hooked => unsafe { ACQUIRE.hooked()(this, target, name) },
            };
            (result, take_calls())
        });

        for device in [0, 1, 0x100] {
            manager[0x1c / 4] = device;
            compare_poles(failures, &format!("DX8SndMgr::attempt device={device:#x} answer={answer:#x}"), |pole| {
                take_calls();
                let (this, target) = (manager.addr() as *const u32, sound.addr() as *const u32);
                let result = match pole {
                    Pole::Vanilla => unsafe { MANAGER_ATTEMPT.vanilla()(this, target, name) },
                    Pole::Port => sound::dx8_manager_attempt(manager.addr(), sound.addr(), name),
                    Pole::Hooked => unsafe { MANAGER_ATTEMPT.hooked()(this, target, name) },
                };
                (result, take_calls())
            });
        }
    }
}

#[repr(C)]
struct Entry {
    sound: u32,
    weight: u32,
}

struct Lcg(u32);

impl Lcg {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self.0.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (self.0 >> 8) % bound
    }

    fn pick(&mut self, values: &[u32]) -> u32 {
        values[self.below(values.len() as u32) as usize]
    }
}

fn check_sound_group(failures: &mut Vec<String>) {
    let vtable = sound_vtable();
    let sounds: Vec<FakeObject<class::Dx8Sound>> = (0..4)
        .map(|_| {
            let mut sound = FakeObject::<class::Dx8Sound>::new();
            sound[0] = vtable.as_ptr() as u32;
            sound
        })
        .collect();
    let mut group = FakeObject::<class::SoundGroup>::new();
    let seed_address = base() + SEED_RVA;
    let delta_log_address = base() + DELTA_LOG_RVA;
    let saved_seed: u32 = get_from_memory(seed_address);
    let saved_delta_log: u32 = get_from_memory(delta_log_address);
    // Keeps the "didn't find sound in list" message under the log threshold.
    save_to_memory(delta_log_address, 0x1000_0000u32);

    let mut rng = Lcg(0x5eed);
    let mut played = 0;
    let mut missed_list = 0;
    for case in 0..600 {
        let count = rng.below(5) as usize;
        let entries: Vec<Entry> =
            (0..count).map(|index| Entry { sound: sounds[index].addr(), weight: rng.pick(&[0, 1, 25, 50, 99, 100, u32::MAX]) }).collect();
        let slots: Vec<u32> = entries.iter().map(|entry| entry as *const Entry as u32).collect();
        let chance = rng.pick(&[0, 1, 1, 1, 2, 3, 100, u32::MAX]);
        let elapsed = rng.pick(&[0, 1, 999, 1000, 1001, 2000, 2001]);
        let delta = rng.pick(&[0, 1, 2, 500, 1000, 1001, 100_000]) as i32;
        let delta = if case % 100 == 99 { -1 } else { delta };
        let seed = rng.below(u32::MAX);
        let position = rng.below(u32::MAX);

        let outcome = compare_poles(failures, &format!("SoundGroup::play case {case} chance={chance} elapsed={elapsed} delta={delta}"), |pole| {
            group[0] = chance;
            group[1] = elapsed;
            group[2] = slots.as_ptr() as u32;
            group[3] = slots.as_ptr() as u32 + slots.len() as u32 * 4;
            save_to_memory(seed_address, seed);
            take_calls();
            let this = group.addr() as *const u32;
            let result = match pole {
                Pole::Vanilla => unsafe { PLAY.vanilla()(this, delta, position) },
                Pole::Port => sound::sound_group_play(group.addr(), delta, position),
                Pole::Hooked => unsafe { PLAY.hooked()(this, delta, position) },
            };
            (result, group[1], get_from_memory::<u32>(seed_address), take_calls())
        });
        if outcome.0 {
            played += 1;
        } else if outcome.2 != seed && chance == 1 {
            missed_list += 1;
        }
    }

    save_to_memory(seed_address, saved_seed);
    save_to_memory(delta_log_address, saved_delta_log);
    if played == 0 || missed_list == 0 {
        failures.push(format!("SoundGroup::play coverage: {played} cases played a sound, {missed_list} rolled past the list"));
    }
}

pub(crate) fn run_sound_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} not enabled"));
    finish_test("SOUND_DETOURS_ENABLED", disabled.collect(), failure_log)
}

pub(crate) fn run_sound_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    check_handle_methods(&mut failures);
    check_attempt(&mut failures);
    check_managers(&mut failures);
    check_sound_group(&mut failures);
    take_calls();
    finish_test("SOUND_FIXTURE", failures, failure_log)
}

fn screen_center(pole: Pole, manager: u32) -> (IVec3, bool) {
    let mut out = IVec3::ZERO;
    let address = &mut out as *mut IVec3 as u32;
    let answer = match pole {
        Pole::Vanilla => unsafe { GET_SCREEN_CENTER.vanilla()(manager as *const u32, address as *const IVec3) as u32 },
        Pole::Port => sound::get_screen_center(address),
        Pole::Hooked => unsafe { GET_SCREEN_CENTER.hooked()(manager as *const u32, address as *const IVec3) as u32 },
    };
    (out, answer == address)
}

fn volume_and_pan(pole: Pole, position: IVec3) -> (i32, i32) {
    let (mut volume, mut pan) = (0x5555_5555i32, 0x5555_5555i32);
    let (volume_address, pan_address) = (&mut volume as *mut i32, &mut pan as *mut i32);
    match pole {
        Pole::Vanilla => unsafe { COMPUTE_VOLUME_AND_PAN.vanilla()(&position, volume_address, pan_address) },
        Pole::Port => sound::compute_volume_and_pan(&position as *const IVec3 as u32, volume_address as u32, pan_address as u32),
        Pole::Hooked => unsafe { COMPUTE_VOLUME_AND_PAN.hooked()(&position, volume_address, pan_address) },
    }
    (get_from_memory(volume_address as u32), get_from_memory(pan_address as u32))
}

fn check_placement(failures: &mut Vec<String>, manager: u32) {
    let lazy_word = base() + APP_RVA + APP_LAZY_WORD_OFFSET;
    let saved_lazy_word: u32 = get_from_memory(lazy_word);
    for initial in [0, saved_lazy_word] {
        compare_poles(failures, &format!("getScreenCenter lazy word {initial:#x}"), |pole| {
            save_to_memory(lazy_word, initial);
            let answer = screen_center(pole, manager);
            (answer, get_from_memory::<u32>(lazy_word))
        });
    }
    save_to_memory(lazy_word, saved_lazy_word);

    let center = screen_center(Pole::Vanilla, manager).0;
    let edges = [-20000, -5000, -3637, -3636, -1667, -1666, -100, -3, -1, 0, 1, 2, 3, 100, 1666, 1667, 3636, 3637, 5000, 20000];
    let mut offsets: Vec<(i32, i32)> = edges.iter().flat_map(|&x| edges.iter().map(move |&y| (x, y))).collect();
    let mut rng = Lcg(0x71e5);
    offsets.extend((0..4000).map(|_| (rng.below(9000) as i32 - 4500, rng.below(9000) as i32 - 4500)));
    let positions = offsets.iter().map(|&(x, y)| IVec3::new(center.x.wrapping_add(x), center.y.wrapping_add(y), 0));
    let extremes = [i32::MIN, -46341, 46341, i32::MAX];
    let positions = positions.chain(extremes.iter().flat_map(|&x| extremes.iter().map(move |&y| IVec3::new(x, y, 0))));
    for position in positions {
        compare_poles(failures, &format!("computeVolumeAndPan {position}"), |pole| volume_and_pan(pole, position));
    }
}

/// Loads a real file into a fresh handle, adjusts it without playing it, and releases it.
fn check_real_sound(failures: &mut Vec<String>, manager: u32) {
    let name = b"sounds/quiet.wav\0".as_ptr() as *const i8;
    for through_manager in [false, true] {
        let outcome = compare_poles(failures, &format!("real sound, through manager={through_manager}"), |pole| {
            let sound = unsafe { OPERATOR_NEW.original()(8) } as u32;
            sndsound::construct(sound);
            let attempted = if through_manager {
                let (this, target) = (manager as *const u32, sound as *const u32);
                match pole {
                    Pole::Vanilla => unsafe { MANAGER_ATTEMPT.vanilla()(this, target, name) },
                    Pole::Port => sound::dx8_manager_attempt(manager, sound, name),
                    Pole::Hooked => unsafe { MANAGER_ATTEMPT.hooked()(this, target, name) },
                }
            } else {
                attempt(pole, sound, manager, name)
            };
            let inner = |sound: u32| get_from_memory::<u32>(sound + 4);
            let after_attempt = loaded(inner(sound));
            let valid = low_byte_bool(run_method(pole, Method::Valid, sound));
            let playing = run_method(pole, Method::IsPlaying, sound);
            run_method(pole, Method::SetBase(500), sound);
            run_method(pole, Method::SetFade(100), sound);
            run_method(pole, Method::SetVolume(200), sound);
            let after_volume = loaded(inner(sound));
            run_method(pole, Method::Stop, sound);
            run_method(pole, Method::Release, sound);
            let released = inner(sound) == 0;
            unsafe { OPERATOR_DELETE.original()(sound) };
            (attempted, after_attempt, valid, playing, after_volume, released)
        });
        let device: u32 = get_from_memory(manager + 0x1c);
        if device != 0 && !(outcome.0 && outcome.2) && failures.len() < MAX_FAILURES {
            failures.push(format!("real sound, through manager={through_manager}: nothing was loaded: {outcome:x?}"));
        }
    }
}

pub(crate) fn run_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let manager: u32 = get_from_memory(base() + DX8SNDMGR_RVA);
    if manager == 0 {
        failures.push("no sound manager".to_string());
    } else {
        check_placement(&mut failures, manager);
        check_real_sound(&mut failures, manager);
    }
    finish_test("SOUND_LIVE", failures, failure_log)
}
