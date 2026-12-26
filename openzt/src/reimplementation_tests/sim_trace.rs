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
        atomic::{AtomicU32, Ordering},
        OnceLock,
    },
};

use openzt_detour::generated::{
    bfmap::WORLD_TO_VIRTUAL,
    standalone::{FCLOSE, FOPEN},
    uielement::GET_SCREEN_POS,
    ztgamemgr::START,
    ztmapview::{
        CANCEL_CURRENT_OPERATION, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP,
        HANDLE_MOUSE_MOVE, SET_TEMP_ENTITY,
    },
    ztui_general::GET_MAPVIEW,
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
    util::{function_at, get_from_memory, save_to_memory},
    vanilla_string::object_bytes,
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
type KeyState = unsafe extern "system" fn(i32) -> i16;

static GET_CURSOR_POS: OnceLock<GenericDetour<CursorPos>> = OnceLock::new();
static GET_KEY_STATE: OnceLock<GenericDetour<KeyState>> = OnceLock::new();
static GET_ASYNC_KEY_STATE: OnceLock<GenericDetour<KeyState>> = OnceLock::new();

unsafe extern "system" fn pinned_cursor_pos(out: *mut Point) -> i32 {
    if GetCurrentThreadId() == GAME_THREAD.load(Ordering::Relaxed) {
        if !out.is_null() {
            unsafe { out.write(Point { x: 0, y: 0 }) };
        }
        1
    } else {
        unsafe { GET_CURSOR_POS.get().expect("set before it is enabled").call(out) }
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
    unsafe {
        let module = LoadLibraryA(s!("user32.dll")).map_err(|error| error.to_string())?;
        let address = GetProcAddress(module, s!("GetCursorPos")).ok_or("GetCursorPos not found")?;
        let original: CursorPos = std::mem::transmute(address);
        let detour = GenericDetour::new(original, pinned_cursor_pos as CursorPos).map_err(|e| e.to_string())?;
        let _ = GET_CURSOR_POS.set(detour);
        GET_CURSOR_POS.get().expect("just set").enable().map_err(|e| e.to_string())?;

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

/// Convert a tile `(tx, ty)` center to `ZTMapView` screen coordinates `(sx, sy)` and world pos.
pub(super) fn tile_to_screen(mapview: u32, tx: i32, ty: i32) -> Result<((i32, i32), IVec3), String> {
    let world_mgr = globals().ztworldmgr();
    let map_x = world_mgr.map_x_size as i32;
    let map_y = world_mgr.map_y_size as i32;
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return Err(format!("tile ({tx}, {ty}) out of bounds ({map_x}x{map_y})"));
    }
    let tile_addr = world_mgr.tile_array + ((map_x * ty + tx) as u32) * 0x8c;
    let tile_z: i32 = get_from_memory(tile_addr + 0x3c);
    let world = IVec3::new(tx * 64 + 32, ty * 64 + 32, tile_z * 16);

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

fn find_scenery_type(target_name: &[u8]) -> Option<u32> {
    const SCENERY_TYPE_VTABLE: u32 = 0x0063_03f4;
    let world = globals().ztworldmgr();
    let mut ptr = world.entity_type_array_start;
    let mut fallback = None;
    while ptr < world.entity_type_array_end {
        let etype: u32 = get_from_memory(ptr);
        ptr += 4;
        if etype == 0 {
            continue;
        }
        if get_from_memory::<u32>(etype) == SCENERY_TYPE_VTABLE {
            let name = object_bytes(etype + 0x98);
            if name == target_name {
                return Some(etype);
            }
            if fallback.is_none() {
                fallback = Some(etype);
            }
        }
    }
    fallback
}

/// Finds an existing non-transient animal in the zoo and returns `(entity_type, tile_x, tile_y)`.
fn find_existing_animal_and_tile() -> Option<(u32, i32, i32)> {
    const ANIMAL_TYPE_VTABLE: u32 = 0x0063_0268;
    let world = globals().ztworldmgr();
    let mut ptr = world.entity_array_start;
    while ptr < world.entity_array_end {
        let entity: u32 = get_from_memory(ptr);
        ptr += 4;
        if entity == 0 {
            continue;
        }
        let etype: u32 = get_from_memory(entity + 0x128);
        if etype == 0 || get_from_memory::<u8>(etype + 0x6d) != 0 {
            continue;
        }
        if get_from_memory::<u32>(etype) == ANIMAL_TYPE_VTABLE {
            let x: i32 = get_from_memory(entity + 0x114);
            let y: i32 = get_from_memory(entity + 0x118);
            return Some((etype, x >> 6, y >> 6));
        }
    }
    None
}

/// Select `entity_type`, move to the first valid tile in `candidates`, click to buy, and cancel follow-up temp entity.
fn spike_purchase(label: &str, entity_type: u32, candidates: &[(i32, i32)]) -> Result<String, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err(format!("{label}: getMapview() returned null"));
    }
    let entity = create_entity_from_type(entity_type);
    if entity == 0 {
        return Err(format!("{label}: BFEntityType::create returned null"));
    }
    let type_name = String::from_utf8_lossy(&object_bytes(entity_type + 0x98)).into_owned();
    let cash_before = current_cash();
    let count_before = world_entity_count();

    let first_tile = *candidates.first().ok_or_else(|| format!("{label}: no candidate tiles"))?;
    let (_, initial_world) = tile_to_screen(mapview, first_tile.0, first_tile.1)?;
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, entity as *const u32, &initial_world, false, true, true);
    }

    let mut chosen = None;
    for &(tx, ty) in candidates {
        let Ok(((sx, sy), _)) = tile_to_screen(mapview, tx, ty) else {
            continue;
        };
        unsafe {
            HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
        }
        if temp_entity_valid(mapview) {
            chosen = Some((tx, ty, sx, sy));
            break;
        }
    }
    let Some((tx, ty, sx, sy)) = chosen else {
        unsafe { CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0) };
        return Err(format!("{label} ({type_name}): no valid tile found among {} candidates", candidates.len()));
    };

    unsafe {
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
        CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
    }

    let cash_after = current_cash();
    let count_after = world_entity_count();
    let summary = format!(
        "{label}\ttype={type_name}\ttile=({tx},{ty})\tscreen=({sx},{sy})\tcash={cash_before:.1}->{cash_after:.1}\tentities={count_before}->{count_after}"
    );
    if count_after <= count_before {
        return Err(format!("purchase did not add an entity: {summary}"));
    }
    Ok(summary)
}

fn run_spike_action(tick: u32, log: &mut Vec<String>) -> Result<(), String> {
    match tick {
        5 => {
            let etype = find_scenery_type(b"bench").ok_or("no scenery entity type found")?;
            let hab_mgr = globals().zthabitatmgr();
            let cx = hab_mgr.zoo_entrance_x as i32;
            let cy = hab_mgr.zoo_entrance_y as i32;
            let mut candidates = Vec::new();
            for dy in -12..=12 {
                for dx in -12..=12 {
                    candidates.push((cx + dx, cy + dy));
                }
            }
            let line = spike_purchase("tick5_object", etype, &candidates)?;
            log.push(line);
        }
        10 => {
            let (etype, ax, ay) = find_existing_animal_and_tile().ok_or("no existing animal found in zoo")?;
            let mut candidates = Vec::new();
            for r in 0i32..=6 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs() == r || dy.abs() == r {
                            candidates.push((ax + dx, ay + dy));
                        }
                    }
                }
            }
            let line = spike_purchase("tick10_animal", etype, &candidates)?;
            log.push(line);
        }
        _ => {}
    }
    Ok(())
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
    let records = io_redirect::take_write_log();
    unsafe { FCLOSE.original()(file) };
    save_to_memory(GAME_RNG, seed);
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

fn run_ticks(directory: &Path, app: u32, step: &mut dyn FnMut(u32)) -> Result<(), String> {
    let ticks = number("OPENZT_SIM_TICKS", 200);
    let delta = number("OPENZT_SIM_DT", 55);
    let seed = number("OPENZT_SIM_SEED", 0x1234_5678);
    let save_every = number("OPENZT_SIM_SAVE_EVERY", 1).max(1);
    let dumps: Vec<u32> = std::env::var("OPENZT_SIM_DUMP").unwrap_or_default().split(',').filter_map(|tick| tick.trim().parse().ok()).collect();

    // Before the load, so that timestamps it takes come from the same clock the ticks do.
    if std::env::var_os("OPENZT_SIM_REAL_CLOCK").is_none() {
        pin_clock()?;
        pin_calendar()?;
    }
    let spike = std::env::var_os("OPENZT_SIM_SPIKE").is_some();
    let script = match std::env::var_os("OPENZT_SIM_SCRIPT") {
        Some(path) => Some(sim_script::Script::load(Path::new(&path))?),
        None => None,
    };
    if spike || script.is_some() {
        pin_input()?;
    }
    if let Some(call_graph) = std::env::var_os("OPENZT_SIM_RECORD") {
        run_recorder::init(Path::new(&call_graph))?;
    }
    // The load draws too (countdowns the save does not hold), so it starts from the pinned state as well.
    save_to_memory(GAME_RNG, seed);
    let draws = std::env::var_os("OPENZT_SIM_DRAWS").is_some();
    if draws {
        // The load's draws are logged as tick 0.
        draw_trace::arm(GAME_RNG);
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
    let mut spike_log: Vec<String> = Vec::new();
    let mut action_log: Vec<sim_script::ActionRecord> = Vec::new();
    if script.is_some() {
        sim_script::enable_dialog_interception();
    }
    let loop_result: Result<(), String> = (|| {
        for tick in 0..=ticks {
            if let Some(ref s) = script {
                for action in s.actions_at(tick) {
                    sim_script::execute_action(action, &mut action_log)?;
                }
            }
            if tick > 0 {
                if spike {
                    run_spike_action(tick, &mut spike_log)?;
                }
                VIRTUAL_MS.fetch_add(delta, Ordering::Relaxed);
                if draws {
                    draw_trace::set_tick(Some(tick));
                }
                run_recorder::during(tick, || step(delta));
                draw_trace::set_tick(None);
                if script.is_some() {
                    sim_script::check_unexpected_dialog()?;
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
    if spike {
        fs::write(directory.join("spike.tsv"), spike_log.join("\n") + "\n").map_err(io_error)?;
    }
    if draws {
        fs::write(directory.join("draws.tsv"), draw_trace::report()).map_err(io_error)?;
    }
    if let Some(report) = run_recorder::report() {
        fs::write(directory.join("executed.tsv"), report).map_err(io_error)?;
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
