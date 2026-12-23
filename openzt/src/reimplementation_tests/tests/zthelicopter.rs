//! Live checks for `zthelicopter.rs`. Each comparison builds helicopters with the real vanilla constructor (one for the
//! real body, one for the Rust port), runs the real body on one and the port on the other, and compares return values
//! and the helicopters' whole memory (heap pointers may differ, shared pointers may not).

use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{
    globals::get_module_base,
    reimplementation_tests::{
        harness::{finish_test, write_success_line},
        io_redirect,
    },
    util::{get_from_memory, save_to_memory},
    zthelicopter::{
        heli_offsets,
        live_support::{self, real},
        ZTHelicopter, HELICOPTER_SIZE, HELICOPTER_VTABLE_RVA,
    },
    ztunit::unit_offsets,
};

/// The game's `rand` state (`DAT_00638060`), advanced by `ZTStaff::initStatusVars`.
const RNG_STATE_RVA: u32 = 0x0023_8060;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

pub(super) fn words(address: u32) -> Vec<u32> {
    (0..HELICOPTER_SIZE / 4).map(|i| get_from_memory::<u32>(address + i * 4)).collect()
}

/// Whether two words agree: equal, or both heap pointers neither of which is a shared pointer.
fn equivalent(real: u32, port: u32, shared: &[u32]) -> bool {
    real == port || (crate::reimplementation_tests::tests::load_equivalence::strict_pointer(real) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(port) && !shared.contains(&real) && !shared.contains(&port))
}

pub(super) fn compare_memory(label: &str, real: ZTHelicopter, port: ZTHelicopter, shared: &[u32], failures: &mut Vec<String>) {
    for (i, (r, p)) in words(real.0).into_iter().zip(words(port.0)).enumerate() {
        if !equivalent(r, p, shared) {
            failures.push(format!("{label}: +{:#x} real {r:#x}, port {p:#x}", i * 4));
        }
    }
}

fn pin_rng(seed: u32) {
    save_to_memory(base() + RNG_STATE_RVA, seed);
}

fn rng() -> u32 {
    get_from_memory(base() + RNG_STATE_RVA)
}

/// Tears a fixture down: the rotor sound pointer is cleared first so the destructor's `stopLoopSound` has nothing to
/// release.
pub(super) fn destroy(helicopter: ZTHelicopter) {
    save_to_memory(helicopter.0 + heli_offsets::SOUND, 0u32);
    live_support::destroy_standalone_helicopter(helicopter);
}

/// `ZTHELICOPTER_DETOURS_ENABLED`: every `ZTHelicopter` detour reports enabled, so the comparisons below exercise the
/// hooked path rather than silently running vanilla.
pub(crate) fn run_zthelicopter_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

/// `ZTHELICOPTER_LIFECYCLE_LIVE`: the real constructor and the port leave identical helicopters (helicopter vtable,
/// rotor state clear) and each adds exactly one entry to the world's shadow set; both destructors remove it again.
pub(crate) fn run_zthelicopter_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_LIFECYCLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shadows_before = live_support::shadow_count();
    let real_heli = live_support::build_standalone_helicopter(helicopter_type);
    let shadows_real = live_support::shadow_count();
    let port_heli = live_support::build_standalone_helicopter_port(helicopter_type);
    let shadows_port = live_support::shadow_count();
    if shadows_real != shadows_before + 1 {
        failures.push(format!("real constructor: shadow set {shadows_before} -> {shadows_real}"));
    }
    if shadows_port != shadows_real + 1 {
        failures.push(format!("port constructor: shadow set {shadows_real} -> {shadows_port}"));
    }
    let vtable: u32 = get_from_memory(port_heli.0);
    if vtable != base() + HELICOPTER_VTABLE_RVA {
        failures.push(format!("port vtable {vtable:#x}, expected {:#x}", base() + HELICOPTER_VTABLE_RVA));
    }
    compare_memory("constructor", real_heli, port_heli, &[helicopter_type], &mut failures);
    for offset in [heli_offsets::SOUND, heli_offsets::SOUND_FADING, heli_offsets::FADE_POSITION] {
        if get_from_memory::<u32>(port_heli.0 + offset) != 0 {
            failures.push(format!("port constructor left +{offset:#x} non-zero"));
        }
    }

    destroy(port_heli);
    let shadows_after_port = live_support::shadow_count();
    if shadows_after_port != shadows_real {
        failures.push(format!("destructor of the port-built helicopter: shadow set {shadows_port} -> {shadows_after_port}"));
    }
    destroy(real_heli);
    if live_support::shadow_count() != shadows_before {
        failures.push("destructor left the shadow set changed".to_string());
    }

    // The hooked address (the Rust destructor) on a real-built helicopter; the memory is freed through vanilla's
    // allocator by the detour's own delete.
    let heli = live_support::build_standalone_helicopter(helicopter_type);
    save_to_memory(heli.0 + heli_offsets::SOUND, 0u32);
    let returned = live_support::destroy_through_hook(heli);
    if returned != heli.0 {
        failures.push(format!("deleting destructor returned {returned:#x}, expected {:#x}", heli.0));
    }
    if live_support::shadow_count() != shadows_before {
        failures.push("port destructor left the shadow set changed".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTHELICOPTER_INIT_LIVE`: `init` and `initStatusVars`, real against port on dirtied helicopters, compare the whole
/// object (the shared RNG is pinned around each), and `init` sets `+0x1bc` to `1`, `initStatusVars` leaves the helibase at
/// `0`, the heading at `-1` and the mode at `0`.
pub(crate) fn run_zthelicopter_init_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_INIT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![helicopter_type, helicopter_type + 0x80];
    let seed = rng();

    for flag in [false, true] {
        let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
        for heli in [real_heli, port_heli] {
            save_to_memory(heli.0 + 0x1bc, 0x77u32);
        }
        // `ZTUnit::init` runs the virtual `initStatusVars`, which draws from the shared RNG.
        pin_rng(seed);
        real::init(real_heli.0, flag);
        pin_rng(seed);
        port_heli.init(flag);
        pin_rng(seed);
        compare_memory(&format!("init({flag})"), real_heli, port_heli, &shared, &mut failures);
        let value: u32 = get_from_memory(port_heli.0 + 0x1bc);
        if value != 1 {
            failures.push(format!("init({flag}) left +0x1bc at {value}"));
        }
        destroy(real_heli);
        destroy(port_heli);
    }

    for mode in [0u32, 1, 2] {
        let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
        for heli in [real_heli, port_heli] {
            save_to_memory(heli.0 + heli_offsets::HELIBASE, 0x1234u32);
            save_to_memory(heli.0 + heli_offsets::HEADING, 0x55i32);
            save_to_memory(heli.0 + unit_offsets::SELF_POINTER, 0xdead_beefu32);
            save_to_memory(heli.0 + unit_offsets::TYPE_BLOCK_POINTER, 0xdead_beefu32);
        }
        // A non-zero mode would have `setMode(0)` only record the change (it never starts a sound for `0`), so
        // the fixtures need no sound object.
        save_to_memory(real_heli.0 + heli_offsets::MODE, mode);
        save_to_memory(port_heli.0 + heli_offsets::MODE, mode);
        pin_rng(seed);
        real::init_status_vars(real_heli.0);
        pin_rng(seed);
        port_heli.init_status_vars();
        pin_rng(seed);
        compare_memory(&format!("initStatusVars (mode {mode})"), real_heli, port_heli, &shared, &mut failures);
        let (helibase, heading, new_mode): (u32, i32, u32) = (
            get_from_memory(port_heli.0 + heli_offsets::HELIBASE),
            get_from_memory(port_heli.0 + heli_offsets::HEADING),
            get_from_memory(port_heli.0 + heli_offsets::MODE),
        );
        if helibase != 0 || heading != -1 || new_mode != 0 {
            failures.push(format!("initStatusVars (mode {mode}): helibase {helibase:#x}, heading {heading}, mode {new_mode}"));
        }
        destroy(real_heli);
        destroy(port_heli);
    }
    finish_test(test_name, failures, failure_log)
}

/// Bytes of helicopter data `load` consumes before `ZTStaff::load` for save version `version`.
fn heli_load_bytes(version: u32) -> usize {
    if version > 0x4a {
        12
    } else {
        0
    }
}

fn run_load(heli: ZTHelicopter, bytes: Vec<u8>, version: u32, real_body: bool) -> (bool, usize) {
    io_redirect::begin_replay(bytes);
    let result = if real_body { real::load(heli.0, std::ptr::null(), version) } else { heli.load(std::ptr::null(), version) };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();
    (result, consumed)
}

/// `ZTHELICOPTER_SAVE_LOAD_LIVE`: `save` writes the same bytes and result as the real body for a dirtied helicopter (the
/// bytes are `+0x294`, `+0x298`, `+0x29c`, then the `ZTStaff` data); `load` is compared at versions `0x4a` and `0x4b`
/// with a stream holding exactly the helicopter's data and one byte short, comparing result, bytes consumed and the whole
/// object; a last round trip loads a real save.
pub(crate) fn run_zthelicopter_save_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![helicopter_type];
    let dirty = |heli: ZTHelicopter| {
        save_to_memory(heli.0 + heli_offsets::HELIBASE, 0x0102_0304u32);
        save_to_memory(heli.0 + heli_offsets::MODE, 0x1112_1314u32);
        save_to_memory(heli.0 + heli_offsets::HEADING, 0x2122_2324u32);
    };

    let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
    dirty(real_heli);
    dirty(port_heli);
    io_redirect::begin_capture();
    let real_ok = real::save(real_heli.0, std::ptr::null());
    let real_bytes = io_redirect::end_capture();
    io_redirect::begin_capture();
    let port_ok = port_heli.save(std::ptr::null());
    let port_bytes = io_redirect::end_capture();
    if real_ok != port_ok {
        failures.push(format!("save: real returned {real_ok}, port {port_ok}"));
    }
    if real_bytes != port_bytes {
        failures.push(format!("save: real wrote {} bytes, port {}, or the bytes differ", real_bytes.len(), port_bytes.len()));
    }
    let expected_prefix = [0x04u8, 0x03, 0x02, 0x01, 0x14, 0x13, 0x12, 0x11, 0x24, 0x23, 0x22, 0x21];
    if !port_bytes.starts_with(&expected_prefix) {
        failures.push(format!("save: leading bytes {:02x?}, expected {:02x?}", &port_bytes[..port_bytes.len().min(12)], expected_prefix));
    }
    destroy(real_heli);
    destroy(port_heli);

    for version in [0x4a_u32, 0x4b] {
        let length = heli_load_bytes(version);
        let mut stream: Vec<u8> = Vec::new();
        if version > 0x4a {
            for dword in [0x0a0b_0c0du32, 0x1112_1314, 0x2122_2324] {
                stream.extend_from_slice(&dword.to_le_bytes());
            }
        }
        debug_assert_eq!(stream.len(), length);
        let mut streams = vec![("exact", stream.clone())];
        if length > 0 {
            streams.push(("short", stream[..length - 1].to_vec()));
        }
        for (label, bytes) in streams {
            let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
            let (real_result, real_consumed) = run_load(real_heli, bytes.clone(), version, true);
            let (port_result, port_consumed) = run_load(port_heli, bytes, version, false);
            let case = format!("load v{version:#x} ({label})");
            if real_result != port_result {
                failures.push(format!("{case}: real returned {real_result}, port {port_result}"));
            }
            if real_consumed != port_consumed {
                failures.push(format!("{case}: real consumed {real_consumed} bytes, port {port_consumed}"));
            }
            compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
            destroy(real_heli);
            destroy(port_heli);
        }
    }

    let source = live_support::build_standalone_helicopter(helicopter_type);
    dirty(source);
    io_redirect::begin_capture();
    real::save(source.0, std::ptr::null());
    let saved = io_redirect::end_capture();
    destroy(source);
    let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
    let (real_result, real_consumed) = run_load(real_heli, saved.clone(), 0x5d, true);
    let (port_result, port_consumed) = run_load(port_heli, saved, 0x5d, false);
    if real_result != port_result || real_consumed != port_consumed {
        failures.push(format!("round trip: real {real_result}/{real_consumed}, port {port_result}/{port_consumed}"));
    }
    compare_memory("round trip", real_heli, port_heli, &shared, &mut failures);
    let restored: [u32; 3] = [
        get_from_memory(port_heli.0 + heli_offsets::HELIBASE),
        get_from_memory(port_heli.0 + heli_offsets::MODE),
        get_from_memory(port_heli.0 + heli_offsets::HEADING),
    ];
    if restored != [0x0102_0304, 0x1112_1314, 0x2122_2324] {
        failures.push(format!("round trip: the port restored {restored:x?}"));
    }
    destroy(real_heli);
    destroy(port_heli);
    finish_test(test_name, failures, failure_log)
}

static RESET_CALLS: AtomicU32 = AtomicU32::new(0);
static RESET_ARGUMENT: AtomicU32 = AtomicU32::new(u32::MAX);

extern "thiscall" fn fake_sound_reset(_this: u32, argument: u32) {
    RESET_CALLS.fetch_add(1, Ordering::SeqCst);
    RESET_ARGUMENT.store(argument, Ordering::SeqCst);
}

/// `ZTHELICOPTER_INIT_AFTER_LOAD_LIVE`: `initAfterLoad`, real against port, for a landed helicopter (the rotor is left
/// alone) and a flying one whose rotor sound is a fake already in place (`startLoopSound` returns at once for an existing
/// sound, so the fake's virtual `+0x4c` records the call): the result, the whole object, and for the flying case one
/// reset call with argument `0` and the fade state cleared.
pub(crate) fn run_zthelicopter_init_after_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_INIT_AFTER_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    // Vtable slots 0..=0x60/4: only `+0x4c` is meaningful; the rest stay null (the destructor path never reaches the
    // fake because each fixture's sound pointer is cleared first).
    let fake_vtable: &'static mut [u32; 0x20] = Box::leak(Box::new([0u32; 0x20]));
    fake_vtable[0x4c / 4] = fake_sound_reset as *const () as usize as u32;
    let fake_sound: u32 = { let mut o = FakeObject::<class::Dx8Sound>::new(); o[0] = fake_vtable.as_ptr() as u32; o.leak() };
    let fake_sound_address = fake_sound;
    let shared = vec![helicopter_type, fake_sound_address];

    for mode in [0u32, 1] {
        let (real_heli, port_heli) = (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type));
        for heli in [real_heli, port_heli] {
            save_to_memory(heli.0 + heli_offsets::MODE, mode);
            save_to_memory(heli.0 + heli_offsets::SOUND, if mode != 0 { fake_sound_address } else { 0 });
            save_to_memory(heli.0 + heli_offsets::SOUND_FADING, 1u8);
            save_to_memory(heli.0 + heli_offsets::FADE_POSITION, 1234u32);
        }
        RESET_CALLS.store(0, Ordering::SeqCst);
        RESET_ARGUMENT.store(u32::MAX, Ordering::SeqCst);
        let real_result = live_support::real_init_after_load(real_heli.0, 0);
        let real_calls = RESET_CALLS.load(Ordering::SeqCst);
        RESET_CALLS.store(0, Ordering::SeqCst);
        let port_result = port_heli.init_after_load(0);
        let port_calls = RESET_CALLS.load(Ordering::SeqCst);
        let case = format!("initAfterLoad (mode {mode})");
        if real_result != port_result {
            failures.push(format!("{case}: real returned {real_result}, port {port_result}"));
        }
        let expected_calls = (mode != 0) as u32;
        if real_calls != expected_calls || port_calls != expected_calls {
            failures.push(format!("{case}: reset called {real_calls} (real) / {port_calls} (port) times, expected {expected_calls}"));
        }
        if mode != 0 && RESET_ARGUMENT.load(Ordering::SeqCst) != 0 {
            failures.push(format!("{case}: reset argument {}", RESET_ARGUMENT.load(Ordering::SeqCst)));
        }
        let fading: u8 = get_from_memory(port_heli.0 + heli_offsets::SOUND_FADING);
        let position: u32 = get_from_memory(port_heli.0 + heli_offsets::FADE_POSITION);
        let expected_fade = if mode != 0 { (0u8, 0u32) } else { (1, 1234) };
        if (fading, position) != expected_fade {
            failures.push(format!("{case}: fade state ({fading}, {position}), expected {expected_fade:?}"));
        }
        compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
        destroy(real_heli);
        destroy(port_heli);
    }
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------------------------------
// Sound and tick (stage 2)
// ---------------------------------------------------------------------------------------------------------------------

use std::sync::Mutex;

use crate::globals::globals;

/// Calls the fake rotor sound receives: `(vtable offset, argument)`, positions as offsets from the helicopter.
static SOUND_LOG: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static SOUND_VALID: AtomicU32 = AtomicU32::new(1);
static SOUND_PLAYING: AtomicU32 = AtomicU32::new(1);
static SOUND_OWNER: AtomicU32 = AtomicU32::new(0);

fn log_sound(slot: u32, argument: u32) {
    SOUND_LOG.lock().unwrap().push((slot, argument));
}

extern "thiscall" fn fake_destructor(_this: u32, flag: u32) {
    log_sound(0x00, flag);
}
extern "thiscall" fn fake_valid(_this: u32) -> u32 {
    log_sound(0x14, 0);
    SOUND_VALID.load(Ordering::SeqCst)
}
extern "thiscall" fn fake_update_position(_this: u32, position: u32) {
    log_sound(0x30, position.wrapping_sub(SOUND_OWNER.load(Ordering::SeqCst)));
}
extern "thiscall" fn fake_play_looped(_this: u32, position: u32) {
    log_sound(0x34, position.wrapping_sub(SOUND_OWNER.load(Ordering::SeqCst)));
}
extern "thiscall" fn fake_set_volume(_this: u32, volume: u32) {
    log_sound(0x40, volume);
}
extern "thiscall" fn fake_set_fade_attenuation(_this: u32, attenuation: u32) {
    log_sound(0x4c, attenuation);
}
extern "thiscall" fn fake_is_playing(_this: u32) -> u32 {
    log_sound(0x50, 0);
    SOUND_PLAYING.load(Ordering::SeqCst)
}
extern "thiscall" fn fake_stop(_this: u32) {
    log_sound(0x60, 0);
}

/// A fake rotor sound that records the calls the helicopter makes on it.
pub(super) fn fake_sound() -> u32 {
    let vtable: &'static mut [u32; 0x20] = Box::leak(Box::new([0u32; 0x20]));
    vtable[0x00 / 4] = fake_destructor as *const () as usize as u32;
    vtable[0x14 / 4] = fake_valid as *const () as usize as u32;
    vtable[0x30 / 4] = fake_update_position as *const () as usize as u32;
    vtable[0x34 / 4] = fake_play_looped as *const () as usize as u32;
    vtable[0x40 / 4] = fake_set_volume as *const () as usize as u32;
    vtable[0x4c / 4] = fake_set_fade_attenuation as *const () as usize as u32;
    vtable[0x50 / 4] = fake_is_playing as *const () as usize as u32;
    vtable[0x60 / 4] = fake_stop as *const () as usize as u32;
    let sound: u32 = { let mut o = FakeObject::<class::Dx8Sound>::new(); o[0] = vtable.as_ptr() as u32; o.leak() };
    sound
}

fn take_log(owner: u32, body: impl FnOnce()) -> Vec<(u32, u32)> {
    SOUND_LOG.lock().unwrap().clear();
    SOUND_OWNER.store(owner, Ordering::SeqCst);
    body();
    std::mem::take(&mut *SOUND_LOG.lock().unwrap())
}

pub(super) fn pair(helicopter_type: u32) -> (ZTHelicopter, ZTHelicopter) {
    (live_support::build_standalone_helicopter(helicopter_type), live_support::build_standalone_helicopter(helicopter_type))
}

/// Sets `offset` on both helicopters of a pair.
pub(super) fn set_both<T: Copy>(pair: (ZTHelicopter, ZTHelicopter), offset: u32, value: T) {
    save_to_memory(pair.0 .0 + offset, value);
    save_to_memory(pair.1 .0 + offset, value);
}

/// `ZTHELICOPTER_SOUND_LIVE`: `setMode`, `stopLoopSound`, `updateLoopSound` and `startLoopSound` (with a sound already
/// in place), real against port on a fake rotor sound that logs every virtual call: the whole object and the calls, with
/// their arguments, must agree for each combination of mode, fade state and sound validity.
pub(crate) fn run_zthelicopter_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_SOUND_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let sound = fake_sound();
    let shared = vec![helicopter_type, sound];
    let helis = pair(helicopter_type);
    let (real_heli, port_heli) = helis;
    let prepare = |mode: i32, fading: u8, position: i32, with_sound: bool| {
        set_both(helis, heli_offsets::MODE, mode);
        set_both(helis, heli_offsets::SOUND_FADING, fading);
        set_both(helis, heli_offsets::FADE_POSITION, position);
        set_both(helis, heli_offsets::SOUND, if with_sound { sound } else { 0 });
    };

    // setMode: the recorded mode, the fade flag, and (with a sound present) no start.
    for (current, new) in [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2), (5, 0), (0, -1)] {
        for fading in [0u8, 1] {
            prepare(current, fading, 123, true);
            let real_log = take_log(real_heli.0, || real::set_mode(real_heli.0, new));
            let port_log = take_log(port_heli.0, || port_heli.set_mode(new));
            let case = format!("setMode {current}->{new} fading {fading}");
            if real_log != port_log {
                failures.push(format!("{case}: calls real {real_log:?}, port {port_log:?}"));
            }
            compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
        }
    }

    // startLoopSound with a sound already there does nothing.
    prepare(1, 0, 0, true);
    let real_log = take_log(real_heli.0, || real::start_loop_sound(real_heli.0));
    let port_log = take_log(port_heli.0, || port_heli.start_loop_sound());
    if !real_log.is_empty() || !port_log.is_empty() {
        failures.push(format!("startLoopSound with a sound: real {real_log:?}, port {port_log:?}"));
    }
    compare_memory("startLoopSound (sound present)", real_heli, port_heli, &shared, &mut failures);

    // stopLoopSound over the four valid/playing combinations.
    for valid in [0u32, 1] {
        for playing in [0u32, 1] {
            SOUND_VALID.store(valid, Ordering::SeqCst);
            SOUND_PLAYING.store(playing, Ordering::SeqCst);
            prepare(1, 1, 77, true);
            let real_log = take_log(real_heli.0, || real::stop_loop_sound(real_heli.0));
            let port_log = take_log(port_heli.0, || port_heli.stop_loop_sound());
            let case = format!("stopLoopSound valid {valid} playing {playing}");
            if real_log != port_log {
                failures.push(format!("{case}: calls real {real_log:?}, port {port_log:?}"));
            }
            compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
        }
    }
    // No sound at all.
    prepare(1, 1, 77, false);
    let real_log = take_log(real_heli.0, || real::stop_loop_sound(real_heli.0));
    let port_log = take_log(port_heli.0, || port_heli.stop_loop_sound());
    if !real_log.is_empty() || !port_log.is_empty() {
        failures.push(format!("stopLoopSound without a sound: real {real_log:?}, port {port_log:?}"));
    }

    // updateLoopSound over modes, fade states, positions, elapsed times and validity.
    let mut checked = 0;
    for valid in [0u32, 1] {
        for playing in [0u32, 1] {
            SOUND_VALID.store(valid, Ordering::SeqCst);
            SOUND_PLAYING.store(playing, Ordering::SeqCst);
            for mode in [0i32, 1] {
                for fading in [0u8, 1] {
                    for position in [0i32, 1, 100, 1333, 3990, 4000] {
                        for elapsed in [0i32, 16, 100, 5000, -50] {
                            prepare(mode, fading, position, true);
                            let real_log = take_log(real_heli.0, || real::update_loop_sound(real_heli.0, elapsed));
                            let port_log = take_log(port_heli.0, || port_heli.update_loop_sound(elapsed));
                            checked += 1;
                            let case = format!("updateLoopSound valid {valid} playing {playing} mode {mode} fading {fading} pos {position} elapsed {elapsed}");
                            if real_log != port_log {
                                failures.push(format!("{case}: calls real {real_log:?}, port {port_log:?}"));
                            }
                            compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
                            if failures.len() > 20 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    let _ = checked;

    // No sound: nothing changes.
    prepare(1, 1, 500, false);
    real::update_loop_sound(real_heli.0, 16);
    port_heli.update_loop_sound(16);
    compare_memory("updateLoopSound without a sound", real_heli, port_heli, &shared, &mut failures);

    // startLoopSound creating a real sound through the sound manager (when there is one): the same state afterwards;
    // both sounds are then stopped (or leaked when they never started) through the real body.
    let sndmgr: u32 = get_from_memory(base() + 0x0023_80a8);
    if sndmgr != 0 {
        prepare(1, 0, 0, false);
        real::start_loop_sound(real_heli.0);
        port_heli.start_loop_sound();
        compare_memory("startLoopSound (new sound)", real_heli, port_heli, &shared, &mut failures);
        for heli in [real_heli, port_heli] {
            real::stop_loop_sound(heli.0);
            save_to_memory(heli.0 + heli_offsets::SOUND, 0u32);
        }
    }

    destroy(real_heli);
    destroy(port_heli);
    finish_test(test_name, failures, failure_log)
}

static AMBIENT_CALLS: Mutex<Vec<(Vec<u8>, i8, i8, i32)>> = Mutex::new(Vec::new());

fn record_set_bs(_this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name: Vec<u8> = (begin..end).map(get_from_memory::<u8>).collect();
    AMBIENT_CALLS.lock().unwrap().push((name, call_flag, force, clear_mode));
    Some(true)
}

/// `ZTHELICOPTER_AMBIENT_LIVE`: `doAmbientAnims` starts `bIdleGround` or `bIdleAir` with the same `setBS` arguments as
/// the real body, and nothing when ambients are blocked or a call is queued.
pub(crate) fn run_zthelicopter_ambient_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_AMBIENT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let helis = pair(helicopter_type);
    let (real_heli, port_heli) = helis;
    *crate::bfentity::set_bs_override::HOOK.lock().unwrap() = Some(record_set_bs);
    for mode in [0i32, 1, 3] {
        for blocked in [0u8, 1] {
            for queued in [false, true] {
                set_both(helis, heli_offsets::MODE, mode);
                set_both(helis, 0x6d, blocked);
                let (begin, end) = if queued { (0x1000u32, 0x1004u32) } else { (0, 0) };
                set_both(helis, 0xdc, begin);
                set_both(helis, 0xe0, end);
                AMBIENT_CALLS.lock().unwrap().clear();
                real::do_ambient_anims(real_heli.0);
                let real_calls = std::mem::take(&mut *AMBIENT_CALLS.lock().unwrap());
                port_heli.do_ambient_anims();
                let port_calls = std::mem::take(&mut *AMBIENT_CALLS.lock().unwrap());
                let case = format!("doAmbientAnims mode {mode} blocked {blocked} queued {queued}");
                if real_calls != port_calls {
                    failures.push(format!("{case}: setBS calls real {real_calls:?}, port {port_calls:?}"));
                }
                let expected = blocked == 0 && !queued;
                if real_calls.is_empty() == expected {
                    failures.push(format!("{case}: real made {} calls, expected {}", real_calls.len(), expected as u8));
                }
            }
        }
    }
    *crate::bfentity::set_bs_override::HOOK.lock().unwrap() = None;
    set_both(helis, 0xdc, 0u32);
    set_both(helis, 0xe0, 0u32);
    destroy(real_heli);
    destroy(port_heli);
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------------------------------
// Position and movement (stage 3)
// ---------------------------------------------------------------------------------------------------------------------

const POSITION: u32 = 0x114;
const DESTINATION: u32 = 0x1dc;
const BS_NAME_BEGIN: u32 = 0x54;
const BS_NAME_END: u32 = 0x58;

pub(super) fn place(helis: (ZTHelicopter, ZTHelicopter), position: [i32; 3]) {
    set_both(helis, POSITION, position);
}

/// A tile pointer and the world coordinates of its centre for every sampled tile, plus a tank tile and a tile with a
/// building quadrant when the live map has them.
pub(super) struct LiveTiles {
    pub(super) plain: Vec<(u32, [i32; 3])>,
    pub(super) tank: Option<(u32, [i32; 3])>,
    pub(super) building: Option<(u32, i32, i32, u32)>,
}

pub(super) fn live_tiles() -> LiveTiles {
    let world = globals().ztworldmgr();
    let plain = super::real_unit::sample_tiles(6)
        .into_iter()
        .map(|(x, y)| (world.get_tile_ptr(x, y), [x as i32 * 64 + 32, y as i32 * 64 + 32, 0]))
        .collect();
    let mut tank = None;
    let mut building = None;
    for y in 0..world.map_y_size {
        for x in 0..world.map_x_size {
            let tile = world.get_tile_ptr(x, y);
            if tank.is_none() && get_from_memory::<u8>(tile + 0x85) & 0x20 != 0 {
                tank = Some((tile, [x as i32 * 64 + 32, y as i32 * 64 + 32, 0]));
            }
            if building.is_none() {
                for quadrant in 0..4u32 {
                    let entity: u32 = get_from_memory(tile + 4 + quadrant * 4);
                    if entity != 0 && unsafe { crate::ztmegatilemgr::entity_type_matches(entity, 0x0023_8680) } {
                        building = Some((tile, (quadrant / 2 * 32 + 5) as i32, (quadrant % 2 * 32 + 5) as i32, entity));
                        break;
                    }
                }
            }
        }
        if tank.is_some() && building.is_some() {
            break;
        }
    }
    LiveTiles { plain, tank, building }
}

/// `ZTHELICOPTER_MOVEMENT_LIVE`: `setWorldDest`, `setDestTile`, `getNextPos` (free flight, over a tank, with the
/// ascend/descend behaviour sets), `validateTankPosition`, `validatePosition` and `setBuildingGoal`, real against port
/// on twin helicopters over live tiles.
pub(crate) fn run_zthelicopter_movement_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_MOVEMENT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let tiles = live_tiles();
    let shared = vec![helicopter_type, helicopter_type + 0x80];
    let helis = pair(helicopter_type);
    let (real_heli, port_heli) = helis;

    // setWorldDest and setDestTile.
    for &(_, centre) in &tiles.plain {
        place(helis, centre);
        for offset in [[0, 0, 0], [3, 4, 0], [-300, 400, 0], [641, -257, 96], [0, -1000, 500], [-7, 0, 0]] {
            let destination: [i32; 3] = std::array::from_fn(|axis| centre[axis].wrapping_add(offset[axis]));
            real::set_world_dest(real_heli.0, destination.as_ptr() as u32);
            port_heli.set_world_dest(destination.as_ptr() as u32);
            compare_memory(&format!("setWorldDest {destination:?}"), real_heli, port_heli, &shared, &mut failures);
        }
    }
    let mut destination_tiles: Vec<u32> = tiles.plain.iter().map(|&(tile, _)| tile).collect();
    destination_tiles.extend(tiles.tank.map(|(tile, _)| tile));
    for tile in destination_tiles {
        place(helis, tiles.plain[0].1);
        real::set_dest_tile(real_heli.0, tile);
        port_heli.set_dest_tile(tile);
        compare_memory(&format!("setDestTile {tile:#x}"), real_heli, port_heli, &shared, &mut failures);
    }

    // getNextPos.
    // Positions stay well inside the map: vanilla reads the tile under every position it computes.
    let world = globals().ztworldmgr();
    let (max_x, max_y) = (world.map_x_size as i32 * 64 - 1000, world.map_y_size as i32 * 64 - 1000);
    let mut flights: Vec<[i32; 3]> = tiles.plain.iter().map(|&(_, centre)| centre).collect();
    flights.extend(tiles.tank.map(|(_, centre)| centre));
    flights.retain(|centre| centre[0] >= 1000 && centre[1] >= 1000 && centre[0] <= max_x && centre[1] <= max_y);
    let names: [&'static [u8]; 3] = [b"", b"bAscend", b"bDescend"];
    for here in flights {
        for name in names {
            let (begin, end) = if name.is_empty() { (0u32, 0u32) } else { (name.as_ptr() as u32, name.as_ptr() as u32 + name.len() as u32) };
            let (saved_begin, saved_end): (u32, u32) = (get_from_memory(real_heli.0 + BS_NAME_BEGIN), get_from_memory(real_heli.0 + BS_NAME_END));
            let (port_begin, port_end): (u32, u32) = (get_from_memory(port_heli.0 + BS_NAME_BEGIN), get_from_memory(port_heli.0 + BS_NAME_END));
            if !name.is_empty() {
                save_to_memory(real_heli.0 + BS_NAME_BEGIN, begin);
                save_to_memory(real_heli.0 + BS_NAME_END, end);
                save_to_memory(port_heli.0 + BS_NAME_BEGIN, begin);
                save_to_memory(port_heli.0 + BS_NAME_END, end);
            }
            place(helis, here);
            set_both(helis, heli_offsets::HEADING, 5i32);
            for offset in [[0, 0, 0], [3, 4, 0], [-300, 400, 0], [641, -257, 96], [1, 1, 1], [0, 0, 500], [700, 0, 0], [-700, 600, 5], [-7, 0, 0], [0, 0, -2000]] {
                let destination: [i32; 3] = std::array::from_fn(|axis| here[axis].wrapping_add(offset[axis]));
                set_both(helis, DESTINATION, destination);
                for height in [-5i32, 0, 20, 300, 5000] {
                    set_both(helis, 0x120, height);
                    set_both(helis, POSITION + 8, height);
                    for step in [0u32, 1, 5, 64, 500, 5_000, 50_000, u32::MAX] {
                        let (mut real_out, mut port_out) = ([0i32; 4], [0i32; 4]);
                        real::get_next_pos(real_heli.0, real_out.as_mut_ptr() as u32, real_out.as_mut_ptr() as u32 + 12, step);
                        port_heli.get_next_pos(port_out.as_mut_ptr() as u32, port_out.as_mut_ptr() as u32 + 12, step);
                        if real_out != port_out {
                            failures.push(format!("getNextPos {name:?} here {here:?} dest {destination:?} height {height} step {step}: real {real_out:?}, port {port_out:?}"));
                        }
                    }
                }
            }
            save_to_memory(real_heli.0 + BS_NAME_BEGIN, saved_begin);
            save_to_memory(real_heli.0 + BS_NAME_END, saved_end);
            save_to_memory(port_heli.0 + BS_NAME_BEGIN, port_begin);
            save_to_memory(port_heli.0 + BS_NAME_END, port_end);
            if failures.len() > 20 {
                break;
            }
        }
    }
    set_both(helis, 0x120, 0i32);
    // 4232² + 92² is one short of 4233², and only the game's precision rounds the root up to it. Short steps keep
    // the computed position on the map.
    let centre = tiles.plain[0].1;
    let towards = [if centre[0] < max_x / 2 { 1 } else { -1 }, if centre[1] < max_y / 2 { 1 } else { -1 }];
    place(helis, centre);
    set_both(helis, DESTINATION, [centre[0] + 4232 * towards[0], centre[1] + 92 * towards[1], centre[2]]);
    for step in [64u32, 500, 1_000] {
        let (mut real_out, mut port_out) = ([0i32; 4], [0i32; 4]);
        real::get_next_pos(real_heli.0, real_out.as_mut_ptr() as u32, real_out.as_mut_ptr() as u32 + 12, step);
        port_heli.get_next_pos(port_out.as_mut_ptr() as u32, port_out.as_mut_ptr() as u32 + 12, step);
        if real_out != port_out {
            failures.push(format!("getNextPos long flight step {step}: real {real_out:?}, port {port_out:?}"));
        }
    }

    // validateTankPosition and validatePosition (no helibase, then flying).
    let mut spots: Vec<[i32; 3]> = tiles.plain.iter().map(|&(_, centre)| centre).collect();
    spots.extend(tiles.tank.map(|(_, centre)| centre));
    for spot in spots {
        for height in [0i32, 10, 40, 400] {
            place(helis, spot);
            set_both(helis, 0x120, height);
            real::validate_tank_position(real_heli.0);
            port_heli.validate_tank_position();
            compare_memory(&format!("validateTankPosition {spot:?} height {height}"), real_heli, port_heli, &shared, &mut failures);
            for mode in [0i32, 1] {
                for snap in [false, true] {
                    set_both(helis, heli_offsets::MODE, mode);
                    set_both(helis, heli_offsets::HELIBASE, 0u32);
                    real::validate_position(real_heli.0, snap);
                    port_heli.validate_position(snap);
                    compare_memory(&format!("validatePosition {spot:?} mode {mode} snap {snap}"), real_heli, port_heli, &shared, &mut failures);
                }
            }
        }
    }
    set_both(helis, heli_offsets::MODE, 0i32);

    // A helibase: landed units are pinned to the building's slot; a missing id behaves as none.
    if let Some((tile, x, y, building)) = tiles.building {
        let id: u32 = get_from_memory(building + 0x124);
        for helibase in [id, id.wrapping_add(0x7777_7777)] {
            for slot in [0u8, 1, 3] {
                place(helis, tiles.plain[0].1);
                set_both(helis, heli_offsets::HELIBASE, helibase);
                set_both(helis, 0x24d, slot);
                set_both(helis, heli_offsets::MODE, 0i32);
                real::validate_position(real_heli.0, false);
                port_heli.validate_position(false);
                compare_memory(&format!("validatePosition helibase {helibase:#x} slot {slot}"), real_heli, port_heli, &shared, &mut failures);
            }
        }
        // setBuildingGoal removes and re-adds the unit to the map; take both out again afterwards.
        for slot in [0, 1, 2] {
            let (real_goal, port_goal) = pair(helicopter_type);
            for heli in [real_goal, port_goal] {
                save_to_memory(heli.0 + POSITION, tiles.plain[0].1);
            }
            real::set_building_goal(real_goal.0, tile, slot, x, y, 0);
            port_goal.set_building_goal(tile, slot, x, y);
            compare_memory(&format!("setBuildingGoal slot {slot}"), real_goal, port_goal, &shared, &mut failures);
            let helibase: u32 = get_from_memory(port_goal.0 + heli_offsets::HELIBASE);
            if helibase != id {
                failures.push(format!("setBuildingGoal slot {slot}: helibase {helibase:#x}, expected {id:#x}"));
            }
            for heli in [real_goal, port_goal] {
                let remove = unsafe { crate::util::virtual_method::<extern "thiscall" fn(u32, u32)>(heli.0, 0x78) };
                remove(heli.0, 0);
                destroy(heli);
            }
        }
        // Outside the tile's quadrants vanilla dereferences null; the port only records the goal and the slot.
        let port_goal = live_support::build_standalone_helicopter_port(helicopter_type);
        port_goal.set_building_goal(tile, 2, -1, 0);
        let (slot_byte, helibase): (u8, u32) = (get_from_memory(port_goal.0 + 0x24d), get_from_memory(port_goal.0 + heli_offsets::HELIBASE));
        if slot_byte != 2 || helibase != 0 {
            failures.push(format!("setBuildingGoal out of range: slot byte {slot_byte}, helibase {helibase:#x}"));
        }
        destroy(port_goal);
    }

    destroy(real_heli);
    destroy(port_heli);
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------------------------------
// Helibase checks and animation (stage 4)
// ---------------------------------------------------------------------------------------------------------------------

static UPDATE_GOALS_CALLS: AtomicU32 = AtomicU32::new(0);

/// Stands in for `ZTUnit::updateGoals`, the tail of `ZTHelicopter::updateGoals`: it evaluates the cog goal, which this
/// test does not want to run on a fixture.
fn record_unit_update_goals(_this: u32) -> bool {
    UPDATE_GOALS_CALLS.fetch_add(1, Ordering::SeqCst);
    true
}

/// `ZTHELICOPTER_HELIBASE_LIVE`: `doneTranq`, `validateBuilding`, `updateGoals`, `getIdleAnimSymbol` and `getMoveAnim`,
/// real against port on twin helicopters, with and without a live building as the helibase.
pub(crate) fn run_zthelicopter_helibase_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTHELICOPTER_HELIBASE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let tiles = live_tiles();
    let shared = vec![helicopter_type, helicopter_type + 0x80];
    let helis = pair(helicopter_type);
    let (real_heli, port_heli) = helis;

    // getIdleAnimSymbol and getMoveAnim: static strings and the type's animation.
    for mode in [0i32, 1, -1, 7] {
        set_both(helis, heli_offsets::MODE, mode);
        let (real_symbol, port_symbol) = (live_support::real_get_idle_anim_symbol(real_heli.0), port_heli.get_idle_anim_symbol());
        if real_symbol != port_symbol || real_symbol == 0 {
            failures.push(format!("getIdleAnimSymbol mode {mode}: real {real_symbol:#x}, port {port_symbol:#x}"));
        }
        let (real_anim, port_anim) = (real::get_move_anim(real_heli.0), port_heli.get_move_anim());
        if real_anim != port_anim {
            failures.push(format!("getMoveAnim mode {mode}: real {real_anim:#x}, port {port_anim:#x}"));
        }
    }
    set_both(helis, heli_offsets::MODE, 0i32);
    compare_memory("animation symbols", real_heli, port_heli, &shared, &mut failures);

    if let Some((_, _, _, building)) = tiles.building {
        let id: u32 = get_from_memory(building + 0x124);
        let counter = building + crate::ztbuilding::building_offsets::TYPE_STATE;
        let original: i32 = get_from_memory(counter);

        // doneTranq: one more tranquilised animal on the helibase; nothing without one.
        for helibase in [id, 0, id.wrapping_add(0x7777_7777)] {
            set_both(helis, heli_offsets::HELIBASE, helibase);
            let expected = if helibase == id { 1 } else { 0 };
            for (label, body) in [("real", 0), ("port", 1)] {
                save_to_memory(counter, 5i32);
                if body == 0 {
                    real::done_tranq(real_heli.0);
                } else {
                    port_heli.done_tranq();
                }
                let delta = get_from_memory::<i32>(counter) - 5;
                if delta != expected {
                    failures.push(format!("doneTranq {label} helibase {helibase:#x}: counter moved by {delta}, expected {expected}"));
                }
            }
        }
        save_to_memory(counter, original);

        // validateBuilding changes nothing.
        set_both(helis, heli_offsets::HELIBASE, id);
        let (before_real, before_port) = (words(real_heli.0), words(port_heli.0));
        let flag = false;
        unsafe { openzt_detour::generated::zthelicopter::VALIDATE_BUILDING.hooked()(real_heli.0 as *const u32, &flag, false) };
        if words(real_heli.0) != before_real || words(port_heli.0) != before_port {
            failures.push("validateBuilding changed memory".to_string());
        }

        // updateGoals: no helibase removes the unit; a helibase leaves the goal alone when one is set and otherwise
        // sets the idle or rescue goal. ZTUnit::updateGoals is recorded rather than run.
        let previous = crate::ztunit::live_support::intercept::UPDATE_GOALS.lock().unwrap().replace(record_unit_update_goals);
        for helibase in [0u32, id] {
            for goal in [0u32, 0x6f] {
                set_both(helis, heli_offsets::HELIBASE, helibase);
                set_both(helis, unit_offsets::GOAL_ID, goal);
                UPDATE_GOALS_CALLS.store(0, Ordering::SeqCst);
                real::update_goals(real_heli.0);
                let real_calls = UPDATE_GOALS_CALLS.swap(0, Ordering::SeqCst);
                port_heli.update_goals();
                let port_calls = UPDATE_GOALS_CALLS.swap(0, Ordering::SeqCst);
                if real_calls != port_calls || real_calls != u32::from(helibase != 0) {
                    failures.push(format!("updateGoals helibase {helibase:#x} goal {goal:#x}: ZTUnit::updateGoals ran {real_calls} (real) / {port_calls} (port) times"));
                }
                compare_memory(&format!("updateGoals helibase {helibase:#x} goal {goal:#x}"), real_heli, port_heli, &shared, &mut failures);
            }
        }
        *crate::ztunit::live_support::intercept::UPDATE_GOALS.lock().unwrap() = previous;
    }

    destroy(real_heli);
    destroy(port_heli);
    finish_test(test_name, failures, failure_log)
}

static UPDATE_LOG: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());
static UPDATE_OWNER: AtomicU32 = AtomicU32::new(0);

fn record_update_call(tag: u32, this: u32, first: u32) {
    let relative = if tag == 20 { this } else { this.wrapping_sub(UPDATE_OWNER.load(Ordering::SeqCst)) };
    UPDATE_LOG.lock().unwrap().push((tag, relative, first));
}

macro_rules! update_stub {
    ($name:ident, $tag:expr) => {
        extern "thiscall" fn $name(this: u32) -> u32 {
            record_update_call($tag, this, 0);
            0
        }
    };
    ($name:ident, $tag:expr, $arg:ident) => {
        extern "thiscall" fn $name(this: u32, $arg: u32) -> u32 {
            record_update_call($tag, this, $arg);
            0
        }
    };
}

update_stub!(stub_listen, 11);
update_stub!(stub_cleanup, 12);
update_stub!(stub_do_conditionals, 13);
update_stub!(stub_update_status, 14);
update_stub!(stub_run_behavior_set, 15);
update_stub!(stub_update_goals, 16);
update_stub!(stub_update_animation, 17, argument);
update_stub!(stub_update_position, 18, argument);

extern "thiscall" fn stub_get_events(this: u32, a: u32, _b: u32, _c: u32) -> u32 {
    record_update_call(10, this, a);
    0
}

extern "thiscall" fn stub_listener_send(this: u32, a: u32, _b: u32, _c: u32, _d: u32, _e: u32, _f: u32, _g: u32, _h: u32) -> u32 {
    record_update_call(20, this, a);
    0
}

/// `ZTHELICOPTER_UPDATE_FAKE`: `update` (`BFEntity::update`, then the rotor sound) over a helicopter whose vtable slots that
/// `BFEntity::update` calls are recording stubs, a fake `ZTAIMgr` and the fake rotor sound. The recorded calls (with the
/// helicopter's address made relative), the sound's calls and the whole object must agree between real and port.
pub(crate) fn run_zthelicopter_update_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::zthelicopter::UPDATE;
    let test_name = "ZTHELICOPTER_UPDATE_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = live_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let leak = |words: Vec<u32>| -> u32 { Box::leak(words.into_boxed_slice()).as_mut_ptr() as u32 };
    let sound = fake_sound();
    let shared = vec![helicopter_type, sound];

    // The real vtable with the slots `BFEntity::update` reaches replaced.
    let real_vtable = base() + HELICOPTER_VTABLE_RVA;
    let mut slots: Vec<u32> = (0..204u32).map(|index| get_from_memory::<u32>(real_vtable + index * 4)).collect();
    for (offset, function) in [
        (0xc, stub_get_events as *const () as usize),
        (0x10, stub_listen as *const () as usize),
        (0x14, stub_cleanup as *const () as usize),
        (0x2c, stub_do_conditionals as *const () as usize),
        (0x30, stub_update_status as *const () as usize),
        (0x34, stub_run_behavior_set as *const () as usize),
        (0x38, stub_update_goals as *const () as usize),
        (0x40, stub_update_animation as *const () as usize),
        (0x44, stub_update_position as *const () as usize),
    ] {
        slots[offset / 4] = function as u32;
    }
    let fake_vtable = leak(slots);
    let listener_vtable = leak(vec![0, stub_listener_send as *const () as usize as u32, 0, 0]);

    let ai_manager = GlobalOverride::capture(global::ZT_AI_MGR);
    let saved_updates: u32 = get_from_memory(helicopter_type + 0x84);
    let helis = pair(helicopter_type);
    let (real_heli, port_heli) = helis;
    let mut cases = 0;
    for period in [0u32, 5] {
        let mut manager = FakeObject::<class::ZtAiMgr>::new();
        manager[2] = listener_vtable;
        manager[0x124 / 4] = period;
        ai_manager.set(manager.leak());
        for updates in [0u32, 1] {
            save_to_memory(helicopter_type + 0x84, updates);
            for (paused, frozen) in [(0u8, 0u8), (1, 0), (0, 1)] {
                for slot in [0i32, 4, 200] {
                    for countdown in [0i32, 3] {
                        for (mode, fading, position, with_sound) in [(0i32, 0u8, 0i32, false), (0, 1, 100, true), (1, 1, 3990, true), (1, 0, 50, true)] {
                            for step in [0u32, 7] {
                                for heli in [real_heli, port_heli] {
                                    save_to_memory(heli.0, fake_vtable);
                                    save_to_memory(heli.0 + 0x142, paused);
                                    save_to_memory(heli.0 + 0x143, frozen);
                                    save_to_memory(heli.0 + 0x148, slot);
                                    save_to_memory(heli.0 + 0x14c, countdown);
                                }
                                set_both(helis, heli_offsets::MODE, mode);
                                set_both(helis, heli_offsets::SOUND_FADING, fading);
                                set_both(helis, heli_offsets::FADE_POSITION, position);
                                set_both(helis, heli_offsets::SOUND, if with_sound { sound } else { 0 });
                                SOUND_VALID.store(1, Ordering::SeqCst);
                                SOUND_PLAYING.store(1, Ordering::SeqCst);
                                let run = |heli: ZTHelicopter, real_pole: bool| {
                                    UPDATE_LOG.lock().unwrap().clear();
                                    UPDATE_OWNER.store(heli.0, Ordering::SeqCst);
                                    let sound_log = take_log(heli.0, || {
                                        if real_pole {
                                            real::update(heli.0, step)
                                        } else {
                                            unsafe { UPDATE.hooked()(heli.0 as *const u32, step) }
                                        }
                                    });
                                    (std::mem::take(&mut *UPDATE_LOG.lock().unwrap()), sound_log)
                                };
                                let (real_log, port_log) = (run(real_heli, true), run(port_heli, false));
                                let case = format!("period {period} updates {updates} paused {paused} frozen {frozen} slot {slot} countdown {countdown} mode {mode} fading {fading} pos {position} sound {with_sound} step {step}");
                                if real_log != port_log {
                                    failures.push(format!("{case}: calls real {real_log:?}, port {port_log:?}"));
                                }
                                compare_memory(&case, real_heli, port_heli, &shared, &mut failures);
                                cases += 1;
                                if failures.len() > 20 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Leave the helicopters with their real vtable before they are torn down.
    for heli in [real_heli, port_heli] {
        save_to_memory(heli.0, real_vtable);
    }
    save_to_memory(helicopter_type + 0x84, saved_updates);
    tracing::info!("{test_name}: {cases} cases");
    finish_test(test_name, failures, failure_log)
}
