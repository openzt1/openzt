//! Determinism runner (`orchestrator/plans/standalone-and-accuracy-plan.md`, phase 1): loads a zoo, steps
//! `ZTApp::updateSim` with a fixed delta from a pinned RNG state, and records the RNG state and the world's save stream
//! after every tick. Replaces the test battery in a process that has `OPENZT_SIM_TRACE` (an output directory) set.
//! `openzt/scripts/sim_trace.py` launches the runs and compares their traces.
//!
//! - `OPENZT_SIM_TICKS` (default 200), `OPENZT_SIM_DT` (ms per tick, default 55), `OPENZT_SIM_SEED`
//! - `OPENZT_SIM_SAVE_EVERY` (default 1): capture only every N ticks, to check that capturing changes nothing
//! - `OPENZT_SIM_DUMP` (comma-separated ticks): also write those ticks' stream and write records
//! - `OPENZT_TEST_ZOO`: the save to load
//! - `OPENZT_SIM_DRAWS=1`: log every RNG write made during a tick to `draws.tsv` (see `draw_trace`)
//! - `OPENZT_SIM_MASK`: file of write-site addresses (hex, one per line) whose bytes are zeroed before hashing
//! - `OPENZT_SIM_REAL_CLOCK=1`: leave the clocks alone instead of advancing them by the delta per tick
//! - `OPENZT_SIM_RECORD` (a call graph `.tsv`): write the functions the load and the ticks enter to `executed.tsv` (see
//!   `run_recorder`)
//! - `OPENZT_DETOURS_OFF=*,!resource_manager,!reimplementation_tests` gives a vanilla run

use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicI32, AtomicU32, Ordering},
        OnceLock,
    },
};

use openzt_detour::generated::{
    bfmap::WORLD_TO_VIRTUAL,
    standalone::{FCLOSE, FOPEN},
    uielement::GET_SCREEN_POS,
    ztgamemgr::START,
    ztworldmgr::SAVE,
};
use glam::i32::IVec3;
use retour::GenericDetour;
use windows::{
    core::s,
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentThreadId() -> u32;
}

use super::{battery::detour_zoo_main::run_load_live_zoo, draw_trace, io_redirect, run_recorder, sim_script};
use crate::{
    globals::globals,
    save_trailer,
    util::{function_at, get_from_memory, save_to_memory},
};

/// The clock the game thread sees once [`pin_clock`] has run.
static VIRTUAL_MS: AtomicU32 = AtomicU32::new(0);
static GAME_THREAD: AtomicU32 = AtomicU32::new(0);

type Clock = unsafe extern "system" fn() -> u32;

static TICK_COUNT: OnceLock<GenericDetour<Clock>> = OnceLock::new();
static TIME_GET_TIME: OnceLock<GenericDetour<Clock>> = OnceLock::new();

/// Other threads (sound, the OS) keep the real clock: they would hang on one that only moves between ticks.
fn read_clock(detour: &OnceLock<GenericDetour<Clock>>) -> u32 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        VIRTUAL_MS.load(Ordering::Relaxed)
    } else {
        unsafe { detour.get().expect("set before it is enabled").call() }
    }
}

unsafe extern "system" fn tick_count() -> u32 {
    read_clock(&TICK_COUNT)
}

unsafe extern "system" fn time_get_time() -> u32 {
    read_clock(&TIME_GET_TIME)
}

/// Calendar time matters too: a zoo load reseeds the RNG from `time(NULL)`.
type Calendar = unsafe extern "system" fn(*mut SystemTime);

static SYSTEM_TIME: OnceLock<GenericDetour<Calendar>> = OnceLock::new();
static LOCAL_TIME: OnceLock<GenericDetour<Calendar>> = OnceLock::new();

/// `SYSTEMTIME`.
#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

fn read_calendar(detour: &OnceLock<GenericDetour<Calendar>>, out: *mut SystemTime) {
    if GetCurrentThreadId() != GAME_THREAD.load(Ordering::Relaxed) {
        return unsafe { detour.get().expect("set before it is enabled").call(out) };
    }
    let ms = VIRTUAL_MS.load(Ordering::Relaxed);
    // Monday 1 October 2001, from noon; a trace covers far less than the twelve hours left in the day.
    let now = SystemTime {
        year: 2001,
        month: 10,
        day_of_week: 1,
        day: 1,
        hour: 12 + (ms / 3_600_000 % 12) as u16,
        minute: (ms / 60_000 % 60) as u16,
        second: (ms / 1000 % 60) as u16,
        milliseconds: (ms % 1000) as u16,
    };
    unsafe { out.write(now) };
}

unsafe extern "system" fn system_time(out: *mut SystemTime) {
    read_calendar(&SYSTEM_TIME, out)
}

unsafe extern "system" fn local_time(out: *mut SystemTime) {
    read_calendar(&LOCAL_TIME, out)
}

fn pin_calendar() -> Result<(), String> {
    for (name, slot, replacement) in [(s!("GetSystemTime"), &SYSTEM_TIME, system_time as Calendar), (s!("GetLocalTime"), &LOCAL_TIME, local_time as Calendar)] {
        unsafe {
            let module = LoadLibraryA(s!("kernel32.dll")).map_err(|error| error.to_string())?;
            let address = GetProcAddress(module, name).ok_or("calendar function not found")?;
            let original: Calendar = std::mem::transmute(address);
            let detour = GenericDetour::new(original, replacement).map_err(|error| error.to_string())?;
            let _ = slot.set(detour);
            slot.get().expect("just set").enable().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn pin_clock() -> Result<(), String> {
    const START_MS: u32 = 1_000_000;
    VIRTUAL_MS.store(START_MS, Ordering::Relaxed);
    GAME_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    for (library, name, slot, replacement) in [
        (s!("kernel32.dll"), s!("GetTickCount"), &TICK_COUNT, tick_count as Clock),
        (s!("winmm.dll"), s!("timeGetTime"), &TIME_GET_TIME, time_get_time as Clock),
    ] {
        unsafe {
            let module = LoadLibraryA(library).map_err(|error| error.to_string())?;
            let address = GetProcAddress(module, name).ok_or("clock function not found")?;
            let original: Clock = std::mem::transmute(address);
            let detour = GenericDetour::new(original, replacement).map_err(|error| error.to_string())?;
            let _ = slot.set(detour);
            slot.get().expect("just set").enable().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

/// `POINT` for `GetCursorPos`.
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

type CursorPos = unsafe extern "system" fn(*mut Point) -> i32;
type ScreenToClientFn = unsafe extern "system" fn(isize, *mut Point) -> i32;
type KeyState = unsafe extern "system" fn(i32) -> i16;

static GET_CURSOR_POS: OnceLock<GenericDetour<CursorPos>> = OnceLock::new();
static SCREEN_TO_CLIENT: OnceLock<GenericDetour<ScreenToClientFn>> = OnceLock::new();
static GET_KEY_STATE: OnceLock<GenericDetour<KeyState>> = OnceLock::new();
static GET_ASYNC_KEY_STATE: OnceLock<GenericDetour<KeyState>> = OnceLock::new();

static PINNED_CURSOR_X: AtomicI32 = AtomicI32::new(0);
static PINNED_CURSOR_Y: AtomicI32 = AtomicI32::new(0);

/// Puts the pinned cursor at client-space `(sx, sy)` while `f` runs, for modes that poll it (such as
/// `ZTAssignHabitatMode::checkMouseOverEntity`). It is otherwise at the client origin.
pub(super) fn with_pinned_client_cursor<R>(sx: i32, sy: i32, f: impl FnOnce() -> R) -> R {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            PINNED_CURSOR_X.store(0, Ordering::Relaxed);
            PINNED_CURSOR_Y.store(0, Ordering::Relaxed);
        }
    }
    PINNED_CURSOR_X.store(sx, Ordering::Relaxed);
    PINNED_CURSOR_Y.store(sy, Ordering::Relaxed);
    let _guard = Guard;
    f()
}

unsafe extern "system" fn pinned_cursor_pos(out: *mut Point) -> i32 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        if !out.is_null() {
            let (x, y) = (PINNED_CURSOR_X.load(Ordering::Relaxed), PINNED_CURSOR_Y.load(Ordering::Relaxed));
            unsafe { out.write(Point { x, y }) };
        }
        1
    } else {
        unsafe { GET_CURSOR_POS.get().expect("set before it is enabled").call(out) }
    }
}

/// Screen and client space are the same on the game thread, so the window's position does not matter.
unsafe extern "system" fn pinned_screen_to_client(hwnd: isize, pt: *mut Point) -> i32 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        1
    } else {
        unsafe { SCREEN_TO_CLIENT.get().expect("set before it is enabled").call(hwnd, pt) }
    }
}

unsafe extern "system" fn pinned_key_state(vkey: i32) -> i16 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        0
    } else {
        unsafe { GET_KEY_STATE.get().expect("set before it is enabled").call(vkey) }
    }
}

unsafe extern "system" fn pinned_async_key_state(vkey: i32) -> i16 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        0
    } else {
        unsafe { GET_ASYNC_KEY_STATE.get().expect("set before it is enabled").call(vkey) }
    }
}

fn pin_input() -> Result<(), String> {
    GAME_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    unsafe {
        let module = LoadLibraryA(s!("user32.dll")).map_err(|error| error.to_string())?;
        let address = GetProcAddress(module, s!("GetCursorPos")).ok_or("GetCursorPos not found")?;
        let original: CursorPos = std::mem::transmute(address);
        let detour = GenericDetour::new(original, pinned_cursor_pos as CursorPos).map_err(|e| e.to_string())?;
        let _ = GET_CURSOR_POS.set(detour);
        GET_CURSOR_POS.get().expect("just set").enable().map_err(|e| e.to_string())?;

        let address = GetProcAddress(module, s!("ScreenToClient")).ok_or("ScreenToClient not found")?;
        let original: ScreenToClientFn = std::mem::transmute(address);
        let detour = GenericDetour::new(original, pinned_screen_to_client as ScreenToClientFn).map_err(|e| e.to_string())?;
        let _ = SCREEN_TO_CLIENT.set(detour);
        SCREEN_TO_CLIENT.get().expect("just set").enable().map_err(|e| e.to_string())?;

        for (name, slot, replacement) in [
            (s!("GetKeyState"), &GET_KEY_STATE, pinned_key_state as KeyState),
            (s!("GetAsyncKeyState"), &GET_ASYNC_KEY_STATE, pinned_async_key_state as KeyState),
        ] {
            let address = GetProcAddress(module, name).ok_or("key state function not found")?;
            let original: KeyState = std::mem::transmute(address);
            let detour = GenericDetour::new(original, replacement).map_err(|e| e.to_string())?;
            let _ = slot.set(detour);
            slot.get().expect("just set").enable().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Convert a sub-tile point `(tx, ty, sub_x, sub_y)` (with `sub_x`/`sub_y` in `0..64`) to `ZTMapView`
/// screen coordinates `(sx, sy)` and world pos.
pub(super) fn tile_sub_to_screen(mapview: u32, tx: i32, ty: i32, sub_x: i32, sub_y: i32) -> Result<((i32, i32), IVec3), String> {
    let world_mgr = globals().ztworldmgr();
    let map_x = world_mgr.map_x_size as i32;
    let map_y = world_mgr.map_y_size as i32;
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return Err(format!("tile ({tx}, {ty}) out of bounds ({map_x}x{map_y})"));
    }
    let tile_addr = world_mgr.tile_array + ((map_x * ty + tx) as u32) * 0x8c;
    let tile_z: i32 = get_from_memory(tile_addr + 0x3c);
    let world = IVec3::new(tx * 64 + sub_x, ty * 64 + sub_y, tile_z * 16);

    let map_ptr: u32 = get_from_memory(mapview + 0x360);
    if map_ptr == 0 {
        return Err("ZTMapView+0x360 (BFMap*) is null".to_string());
    }
    let world_arr = [world.x, world.y, world.z];
    let mut virt = [0i32; 3];
    unsafe { WORLD_TO_VIRTUAL.hooked()(map_ptr as *const u32, virt.as_mut_ptr(), world_arr.as_ptr()) };
    let mut elem = [0i32; 2];
    unsafe { GET_SCREEN_POS.hooked()(mapview as *const u32, elem.as_mut_ptr()) };
    let scroll_x: i32 = get_from_memory(map_ptr + 0x14);
    let scroll_y: i32 = get_from_memory(map_ptr + 0x18);
    let sx = virt[0] - scroll_x + elem[0];
    let sy = virt[1] - scroll_y + elem[1];
    Ok(((sx, sy), world))
}

/// Convert a tile `(tx, ty)` center to `ZTMapView` screen coordinates `(sx, sy)` and world pos.
pub(super) fn tile_to_screen(mapview: u32, tx: i32, ty: i32) -> Result<((i32, i32), IVec3), String> {
    tile_sub_to_screen(mapview, tx, ty, 32, 32)
}

pub(super) fn create_entity_from_type(entity_type: u32) -> u32 {
    let vtable: u32 = get_from_memory(entity_type);
    let create: unsafe extern "thiscall" fn(*const u32, bool) -> u32 = unsafe { function_at(get_from_memory(vtable + 0x24)) };
    unsafe { create(entity_type as *const u32, false) }
}

pub(super) fn world_entity_count() -> usize {
    let world = globals().ztworldmgr();
    ((world.entity_array_end - world.entity_array_start) / 4) as usize
}

pub(super) fn current_cash() -> f32 {
    let gm = globals().ztgamemgr_ptr() as u32;
    get_from_memory(gm + 0x0c)
}

pub(super) fn start_game_mgr(manager: u32) {
    unsafe { START.hooked()(manager as i32) };
}

pub(super) fn temp_entity_valid(mapview: u32) -> bool {
    let list_head: u32 = get_from_memory(mapview + 0x36c);
    if list_head == 0 {
        return false;
    }
    let first: u32 = get_from_memory(list_head);
    if first == list_head || first == 0 {
        return false;
    }
    let entry: u32 = get_from_memory(first + 8);
    if entry == 0 {
        return false;
    }
    get_from_memory::<u8>(entry + 8) != 0
}

/// The one LCG state vanilla's inlined `rand()` steps.
const GAME_RNG: u32 = 0x0063_8060;

fn directory() -> Option<PathBuf> {
    std::env::var_os("OPENZT_SIM_TRACE").map(PathBuf::from)
}

pub(crate) fn requested() -> bool {
    directory().is_some()
}

/// The ports `lib.rs` installs that the battery does not, so that a ported run is the shipped build's set.
pub(super) fn install_remaining_ports() {
    crate::ztgamemgr::init();
    crate::ztworldmgr::init();
    crate::ztresearch::init();
    crate::ztmegatilemgr::init();
    crate::ztawardmgr::init();
    // Only this one: the rest of `ztmapview::init` is already installed for the battery.
    if let Err(error) = unsafe { crate::ztmapview::zoo_ztmapview::init_detours() } {
        tracing::error!("Failed to initialise zoo_ztmapview detours: {error}");
    }
}

fn number(name: &str, default: u32) -> u32 {
    std::env::var(name).ok().and_then(|value| value.trim().parse().ok()).unwrap_or(default)
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// The world's save stream, into memory. Unlike `ZTUI::gameopts::saveGame` this keeps the transient entities:
/// removing them does not restore them all, so capturing would change the run. The RNG state is put back afterwards.
fn capture_save(log: bool) -> Result<(Vec<u8>, Vec<io_redirect::WriteRecord>), String> {
    let world = globals().ztworldmgr_ptr() as *const u32;
    let seed: u32 = get_from_memory(GAME_RNG);
    // A real handle, so anything that writes around the redirected function lands nowhere.
    let file = unsafe { FOPEN.original()(c"NUL".as_ptr() as u32, c"wb".as_ptr()) };
    if file.is_null() {
        return Err("fopen(NUL) failed".to_string());
    }
    let mask = masked_sites();
    if log || !mask.is_empty() {
        io_redirect::begin_write_log();
    }
    io_redirect::begin_capture_for(file as usize);
    let saved = unsafe { SAVE.hooked()(world, file) };
    let mut bytes = io_redirect::end_capture();
    let mut records = io_redirect::take_write_log();
    unsafe { FCLOSE.original()(file) };
    save_to_memory(GAME_RNG, seed);
    // Only the port writes a trailer, and only the world data is compared with vanilla's.
    bytes.truncate(save_trailer::world_data_length(&bytes));
    records.retain(|record| record.offset < bytes.len());
    for record in records.iter().filter(|record| mask.contains(&record.callers[0])) {
        if let Some(field) = bytes.get_mut(record.offset..record.offset + record.length) {
            field.fill(0);
        }
    }
    if saved { Ok((bytes, records)) } else { Err("ZTWorldMgr::save failed".to_string()) }
}

/// Call sites that write bytes which differ between two loads of one file (uninitialised memory, pointers).
fn masked_sites() -> &'static HashSet<usize> {
    static SITES: OnceLock<HashSet<usize>> = OnceLock::new();
    SITES.get_or_init(|| {
        let text = std::env::var_os("OPENZT_SIM_MASK").and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default();
        text.lines().filter_map(|line| usize::from_str_radix(line.trim().trim_start_matches("0x"), 16).ok()).collect()
    })
}

fn dump(directory: &Path, tick: u32, bytes: &[u8], records: &[io_redirect::WriteRecord]) -> std::io::Result<()> {
    fs::write(directory.join(format!("tick{tick}.bin")), bytes)?;
    let mut lines = String::new();
    for record in records {
        let [a, b, c] = record.callers;
        lines.push_str(&format!("{}\t{}\t{a:#x}\t{b:#x}\t{c:#x}\n", record.offset, record.length));
    }
    fs::write(directory.join(format!("tick{tick}.writes.tsv")), lines)
}

static RECORDER: OnceLock<Result<(), String>> = OnceLock::new();

/// With `OPENZT_SIM_RECORD`, starts recording the boot. Every detour must be installed by now.
pub(super) fn arm_recorder() {
    if let Some(call_graph) = std::env::var_os("OPENZT_SIM_RECORD") {
        let _ = RECORDER.set(run_recorder::init(Path::new(&call_graph)));
        run_recorder::start_boot();
    }
}

fn run_ticks(directory: &Path, app: u32, step: &mut dyn FnMut(u32)) -> Result<(), String> {
    let ticks = number("OPENZT_SIM_TICKS", 200);
    let delta = number("OPENZT_SIM_DT", 55);
    let seed = number("OPENZT_SIM_SEED", 0x1234_5678);
    let save_every = number("OPENZT_SIM_SAVE_EVERY", 1).max(1);
    if super::deterministic_heap::game_thread() != Some(GetCurrentThreadId()) {
        return Err("the deterministic heap is not installed on the game thread".to_string());
    }
    let dumps: Vec<u32> = std::env::var("OPENZT_SIM_DUMP").unwrap_or_default().split(',').filter_map(|tick| tick.trim().parse().ok()).collect();

    // Before the load, so that timestamps it takes come from the same clock the ticks do.
    if std::env::var_os("OPENZT_SIM_REAL_CLOCK").is_none() {
        pin_clock()?;
        pin_calendar()?;
    }
    let script = match std::env::var_os("OPENZT_SIM_SCRIPT") {
        Some(path) => {
            let loaded = sim_script::Script::load(Path::new(&path))?;
            loaded.validate_max_tick(ticks)?;
            Some(loaded)
        }
        None => None,
    };
    if script.is_some() {
        pin_input()?;
    }
    run_recorder::end_boot();
    if let Some(Err(error)) = RECORDER.get() {
        return Err(error.clone());
    }
    // The load draws too (countdowns the save does not hold), so it starts from the pinned state as well.
    save_to_memory(GAME_RNG, seed);
    let draws = std::env::var_os("OPENZT_SIM_DRAWS").is_some();
    let draws_from = number("OPENZT_SIM_DRAWS_FROM", 0);
    let mut draws_armed = false;
    if draws && draws_from == 0 {
        // The load's draws are logged as tick 0.
        draw_trace::arm(GAME_RNG);
        draws_armed = true;
        draw_trace::set_tick(Some(0));
    }
    let manager = run_recorder::during(run_recorder::LOAD, || {
        let loaded = run_load_live_zoo(&mut None);
        draw_trace::set_tick(None);
        if !loaded {
            return None;
        }
        // `updateSim` does nothing while the game is stopped or the app is paused.
        let manager = globals().ztgamemgr_ptr() as u32;
        // The UI starts the game after a load; `LOAD_FILE` alone does not.
        if get_from_memory::<u8>(manager + 4) == 0 {
            unsafe { START.hooked()(manager as i32) };
        }
        Some(manager)
    });
    let Some(manager) = manager else {
        return Err("the zoo did not load".to_string());
    };
    let started: u8 = get_from_memory(manager + 4);
    let paused: u8 = get_from_memory(app + 0x440);
    if started == 0 || paused != 0 {
        return Err(format!("the simulation is not running after the load (started {started}, paused {paused})"));
    }
    save_to_memory(GAME_RNG, seed);

    let io_error = |error: std::io::Error| error.to_string();
    let mut trace = fs::File::create(directory.join("trace.tsv")).map_err(io_error)?;
    let mut action_log: Vec<sim_script::ActionRecord> = Vec::new();
    if let Some(ref s) = script {
        sim_script::enable_dialog_interception(s.header.auto_dialog);
    }
    let loop_result: Result<(), String> = (|| {
        for tick in 0..=ticks {
            if draws && !draws_armed && tick >= draws_from {
                draw_trace::arm(GAME_RNG);
                draws_armed = true;
            }
            if let Some(ref s) = script {
                let record_tick = if tick == 0 { run_recorder::LOAD } else { tick };
                for action in s.actions_at(tick) {
                    // An action's draws are logged under its tick, ahead of the step's.
                    if draws_armed {
                        draw_trace::set_tick(Some(tick));
                    }
                    run_recorder::during(record_tick, || sim_script::execute_action(action, &mut action_log))?;
                    draw_trace::set_tick(None);
                }
            }
            if tick > 0 {
                let tick_dialogs = script.as_ref().map(|s| s.tick_dialogs_at(tick)).unwrap_or_default();
                if script.is_some() {
                    sim_script::arm_tick_dialogs(&tick_dialogs);
                }
                VIRTUAL_MS.fetch_add(delta, Ordering::Relaxed);
                if draws_armed {
                    draw_trace::set_tick(Some(tick));
                }
                run_recorder::during(tick, || step(delta));
                draw_trace::set_tick(None);
                if script.is_some() {
                    sim_script::finish_tick_dialogs(tick, &tick_dialogs, &mut action_log)?;
                }
            }
            if tick % save_every != 0 && tick != ticks && !dumps.contains(&tick) {
                continue;
            }
            let rng: u32 = get_from_memory(GAME_RNG);
            let (bytes, records) = capture_save(dumps.contains(&tick))?;
            writeln!(trace, "{tick}\t{rng:08x}\t{}\t{:016x}", bytes.len(), hash(&bytes)).map_err(io_error)?;
            if dumps.contains(&tick) {
                dump(directory, tick, &bytes, &records).map_err(io_error)?;
            }
        }
        Ok(())
    })();
    if script.is_some() {
        sim_script::disable_dialog_interception();
        let _ = sim_script::write_actions_tsv(directory, &action_log);
    }
    loop_result?;
    if super::deterministic_heap::filled() {
        return Err("the deterministic heap filled up, so addresses no longer repeat".to_string());
    }
    if draws {
        fs::write(directory.join("draws.tsv"), draw_trace::report()).map_err(io_error)?;
    }
    if let Some(report) = run_recorder::report() {
        fs::write(directory.join("executed.tsv"), report).map_err(io_error)?;
    }
    if let Some(watched) = run_recorder::watched() {
        fs::write(directory.join("watched.txt"), watched).map_err(io_error)?;
    }
    Ok(())
}

/// Runs the whole trace from inside the first `updateSim` call and ends the process. `step` runs one tick.
pub(super) fn run_and_exit(app: u32, mut step: impl FnMut(u32)) -> ! {
    let directory = directory().expect("only called when requested");
    let result = fs::create_dir_all(&directory).map_err(|error| error.to_string()).and_then(|()| run_ticks(&directory, app, &mut step));
    let (status, code) = match result {
        Ok(()) => ("ok".to_string(), 0),
        Err(error) => (error, 1),
    };
    let _ = fs::write(directory.join("status.txt"), status);
    std::process::exit(code);
}
