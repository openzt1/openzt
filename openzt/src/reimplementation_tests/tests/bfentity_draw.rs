//! Compares `BFEntity`'s drawing virtuals (`bfentity/draw.rs`), `BFUnit`'s AI overlay (`bfunit/draw.rs`) and the small
//! entity and type virtuals beside them against vanilla, over the live zoo's entities. The "real" pole runs `.vanilla()`
//! with the ports switched off, the "port" pole runs the address through `.hooked()`. Each case sets up and restores its
//! own state, so every "real" pole runs in one pass and every "port" pole in a second, switching the detours only twice.
//!
//! - `BFENTITY_DRAW_LIVE`: both `draw`s, `drawShadow`, `drawUnderwaterSection`, `drawSelectionGraphic` and
//!   `replaceColors` draw into identical in-memory canvases; the canvases (and the palettes) must match.
//! - `BFUNIT_AI_OVERLAY_LIVE`: `drawAIInfo` and `showGoalInfo` write text through a fake surface onto a GDI bitmap.
//! - `GAME_VIRTUALS_SMALL_LIVE`: the constant and getter virtuals.

use std::{
    collections::{hash_map::DefaultHasher, BTreeMap},
    ffi::c_void,
    hash::{Hash, Hasher},
    rc::Rc,
};

use openzt_detour::generated::{
    bfentity::{DRAW_0, DRAW_1, DRAW_SELECTION_GRAPHIC, DRAW_SHADOW, DRAW_UNDERWATER_SECTION, REPLACE_COLORS, VF_RETURN1_0},
    bfentitytype::{GET_CLASS, GET_SOUNDS_AIFILE, LOAD_GLOBAL_CHARACTERISTICS},
    bfunit::{DRAW_AIINFO, GET_NON_PATH_COST, SHOW_GOAL_INFO, VF_RETURN0},
    bfunittype::{GET_FAST_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL, GET_MEDIUM_ANIM_SYMBOL, GET_SLOW_ANIM_SYMBOL},
    gxmixer::GET_ANIM,
};
use tracing::info;

use crate::bfunittype::{FAST_SYMBOL, IDLE_SYMBOL, MEDIUM_SYMBOL, SLOW_SYMBOL};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off};
use crate::util::{function_at, get_from_memory, save_to_memory};

const PORTS: &[&str] = &["bfentity::draw", "bfunit::draw", "bfentitytype::config", "bfentitytype::lookup", "gxmixer", "gxlle", "bfmap"];
const MAX_FAILURES: usize = 20;

const ENTITY_TYPE: u32 = 0x128;
const ENTITY_WORDS: usize = 0x154 / 4;
const SHADOW_PENDING: u32 = 0x10;
const VISIBLE: u32 = 0x13f;
const DRAW_SELECTION: u32 = 0x145;
const MIXER: u32 = 0x74;
const POSITION: u32 = 0x114;
const TYPE_FORCE_SHADOW_BLACK: u32 = 0x5e;
const TYPE_HAS_UNDERWATER_SECTION: u32 = 0x6c;

const SELECTION_MIXERS_RVA: [u32; 3] = [0x0024_3490, 0x0024_30e8, 0x0024_31c0];
const SELECTION_CLOCK_RVA: u32 = 0x0023_b9b8;
const SHADOW_PALETTE_READY_RVA: u32 = 0x0023_9570;
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
const AI_MGR_RVA: u32 = 0x0023_8098;
const GLOBAL_LOADED_FLAG_RVA: u32 = 0x0023_f546;
const TEXT_STRING_RVA: u32 = 0x0024_8770;
const TEXT_BUFFER_RVA: u32 = 0x0025_43b8;
const TYPE_TAG_RVA: u32 = 0x0023_86b0;
const VTABLE_BFUNITTYPE_RVA: u32 = 0x0022_e4d8;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn slot(object: u32, offset: u32) -> u32 {
    word(word(object) + offset)
}

fn words(address: u32, count: usize) -> Vec<u32> {
    (0..count as u32).map(|index| word(address + index * 4)).collect()
}

fn restore(address: u32, saved: &[u32]) {
    for (index, value) in saved.iter().enumerate() {
        save_to_memory(address + index as u32 * 4, *value);
    }
}

fn live_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).filter(|&entity| entity != 0 && word(entity + ENTITY_TYPE) != 0).collect()
}

/// Up to two entities of each `(class, type)` pair.
fn sample(entities: &[u32]) -> Vec<u32> {
    let mut seen: std::collections::HashMap<(u32, u32), usize> = Default::default();
    entities
        .iter()
        .copied()
        .filter(|&entity| {
            let count = seen.entry((word(entity), word(entity + ENTITY_TYPE))).or_default();
            *count += 1;
            *count <= 2
        })
        .collect()
}

/// The sampled entities whose class holds `address` at vtable `offset`, or a few of the rest when none does.
fn holders(sampled: &[u32], offset: u32, address: u32) -> Vec<u32> {
    let found: Vec<u32> = sampled.iter().copied().filter(|&entity| slot(entity, offset) == address).collect();
    if found.is_empty() {
        sampled.iter().copied().take(8).collect()
    } else {
        found
    }
}

const CANVAS_SIZE: usize = 512;
const BACKGROUND: u32 = 0x00a5_5a3c;
const GUARD_ROWS: usize = 4;

/// An in-memory 32-bit canvas, already "locked", with guard rows above and below.
struct Canvas {
    pixels: Vec<u32>,
    header: Box<[u32; 0x40]>,
}

impl Canvas {
    fn new() -> Self {
        let mut pixels = vec![BACKGROUND; CANVAS_SIZE * (CANVAS_SIZE + 2 * GUARD_ROWS)];
        let base = pixels[GUARD_ROWS * CANVAS_SIZE..].as_mut_ptr() as u32;
        let mut header = Box::new([0u32; 0x40]);
        header[0] = 2;
        header[0xc / 4] = CANVAS_SIZE as u32;
        header[0x10 / 4] = CANVAS_SIZE as u32;
        header[0x14 / 4] = CANVAS_SIZE as u32 * 4;
        header[0x28 / 4] = base;
        header[0x58 / 4] = 32;
        Self { pixels, header }
    }

    fn address(&self) -> u32 {
        self.header.as_ptr() as u32
    }

    fn drawn(&self) -> bool {
        self.pixels.iter().any(|&pixel| pixel != BACKGROUND)
    }
}

/// Globals a draw may write, put back before each pole so both start alike.
struct DrawGlobals {
    selection: Vec<Vec<u32>>,
    clock: u32,
}

impl DrawGlobals {
    fn capture() -> Self {
        Self { selection: SELECTION_MIXERS_RVA.iter().map(|&rva| words(module_address(rva), 0x68 / 4)).collect(), clock: word(module_address(SELECTION_CLOCK_RVA)) }
    }

    /// The clock reads "never advanced", so the wall clock cannot move the selection graphic between the poles.
    fn reset(&self) {
        for (&rva, saved) in SELECTION_MIXERS_RVA.iter().zip(&self.selection) {
            restore(module_address(rva), saved);
        }
        save_to_memory(module_address(SELECTION_CLOCK_RVA), u32::MAX);
        save_to_memory(module_address(SHADOW_PALETTE_READY_RVA), 0u8);
    }

    fn restore(self) {
        self.reset();
        save_to_memory(module_address(SELECTION_CLOCK_RVA), self.clock);
    }
}

/// What one pole of a case left behind: the canvas (hashed), whether anything was drawn, and the entity's words.
struct Outcome {
    canvas: u64,
    drew: bool,
    entity: Vec<u32>,
}

/// One comparison: `run(true)` draws through the port, `run(false)` through vanilla.
struct Case {
    method: &'static str,
    label: String,
    entity: u32,
    run: Box<dyn Fn(bool) -> Outcome>,
}

/// The entity a case draws and what it forces for the call.
struct Setup {
    entity: u32,
    /// `(address, value)` bytes written for the call and put back afterwards.
    bytes: Vec<(u32, u8)>,
    scroll_view: bool,
}

fn draw_case(globals: &Rc<DrawGlobals>, method: &'static str, label: String, setup: Setup, draw: impl Fn(bool, u32) + 'static) -> Case {
    let entity = setup.entity;
    let globals = globals.clone();
    let run = move |port: bool| {
        let saved = words(setup.entity, ENTITY_WORDS);
        let saved_bytes: Vec<u8> = setup.bytes.iter().map(|&(address, _)| get_from_memory(address)).collect();
        for &(address, value) in &setup.bytes {
            save_to_memory(address, value);
        }
        globals.reset();
        let canvas = Canvas::new();
        if setup.scroll_view {
            with_view_on(setup.entity, || draw(port, canvas.address()));
        } else {
            draw(port, canvas.address());
        }
        let after = words(setup.entity, ENTITY_WORDS);
        for (&(address, _), &value) in setup.bytes.iter().zip(&saved_bytes) {
            save_to_memory(address, value);
        }
        restore(setup.entity, &saved);
        Outcome { canvas: hash(&canvas.pixels), drew: canvas.drawn(), entity: after }
    };
    Case { method, label, entity, run: Box::new(run) }
}

fn hash(pixels: &[u32]) -> u64 {
    let mut hasher = DefaultHasher::new();
    pixels.hash(&mut hasher);
    hasher.finish()
}

/// The screen arguments that put the entity's sprite in the canvas.
fn screen_of(entity: u32) -> (i32, i32) {
    (get_from_memory::<i32>(entity + MIXER + 0x40) - 256, get_from_memory::<i32>(entity + MIXER + 0x44) - 320)
}

/// Runs `body` with the view scrolled so the entity's world position is mid-canvas.
fn with_view_on<R>(entity: u32, body: impl FnOnce() -> R) -> R {
    let Some(map) = crate::bfentity::geometry::world_map() else {
        return body();
    };
    let saved: [i32; 2] = get_from_memory(map + 0x14);
    let screen = crate::bfmap::world_to_virtual(map, get_from_memory(entity + POSITION));
    save_to_memory(map + 0x14, [screen[0] - 256, screen[1] - 320]);
    let result = body();
    save_to_memory(map + 0x14, saved);
    result
}

/// The palette `replaceColors` writes for the entity's current animation, as `(colours, count)`.
fn target_palette(entity: u32) -> Option<(u32, usize)> {
    let anim = unsafe { GET_ANIM.hooked()((entity + MIXER) as *const u32) } as u32;
    if anim == 0 {
        return None;
    }
    let graphics = word(module_address(GRAPHICS_MGR_RVA));
    let palette = word(word(graphics + 0x154) + word(anim + 4) * 4);
    Some((word(palette + 0x28), word(palette + 0x24) as usize))
}

pub(crate) fn run_bfentity_draw_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_DRAW_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let sampled = sample(&live_entities());
    if sampled.is_empty() {
        return finish_test(test_name, vec!["the live world holds no entity".to_string()], failure_log);
    }
    let globals = Rc::new(DrawGlobals::capture());
    let tint_color: Box<[u8; 4]> = Box::new([0x80, 0x40, 0x20, 0xc0]);
    let tint = tint_color.as_ptr() as u32;
    let mut cases = Vec::new();

    for &entity in &holders(&sampled, 0x58, DRAW_0.address) {
        let (x, y) = screen_of(entity);
        for (pending, tint, selected, zoom) in [(0u8, 0, 0u8, 0), (0, 0, 1, 0), (0, 0, 0, 2), (0, 0, 0, -1), (0, tint, 0, 0), (1, tint, 0, 0), (1, 0, 0, 0)] {
            let setup = Setup { entity, bytes: vec![(entity + VISIBLE, 1), (entity + SHADOW_PENDING, pending), (entity + DRAW_SELECTION, selected)], scroll_view: true };
            let label = format!("draw pending {pending} tint {} selected {selected} zoom {zoom}", tint != 0);
            cases.push(draw_case(&globals, "draw", label, setup, move |port, canvas| unsafe {
                let target = if port { DRAW_0.hooked() } else { DRAW_0.vanilla() };
                target(entity as *const u32, canvas as *const u32, x, y, zoom, tint as *const u32);
            }));
        }
    }

    for &entity in &holders(&sampled, 0x54, DRAW_1.address) {
        let (x, y) = screen_of(entity);
        for alpha in [0.0f32, 0.25, 0.5, 0.75, 1.0, 1.5, -1.0, f32::NAN] {
            let setup = Setup { entity, bytes: vec![(entity + VISIBLE, 1)], scroll_view: false };
            cases.push(draw_case(&globals, "draw alpha", format!("draw alpha {alpha}"), setup, move |port, canvas| unsafe {
                let target = if port { DRAW_1.hooked() } else { DRAW_1.vanilla() };
                target(entity as *const u32, canvas as *const u32, x, y, 0, alpha);
            }));
        }
    }

    for &entity in &holders(&sampled, 0xf0, DRAW_SHADOW.address) {
        let entity_type = word(entity + ENTITY_TYPE);
        let force_black: u8 = get_from_memory(entity_type + TYPE_FORCE_SHADOW_BLACK);
        for (pending, black, zoom) in [(1u8, force_black, 0), (1, force_black, -1), (0, force_black, 0), (1, u8::from(force_black == 0), 0)] {
            let setup = Setup { entity, bytes: vec![(entity + VISIBLE, 1), (entity + SHADOW_PENDING, pending), (entity_type + TYPE_FORCE_SHADOW_BLACK, black)], scroll_view: true };
            let label = format!("drawShadow pending {pending} black {black} zoom {zoom}");
            cases.push(draw_case(&globals, "drawShadow", label, setup, move |port, canvas| unsafe {
                let target = if port { DRAW_SHADOW.hooked() } else { DRAW_SHADOW.vanilla() };
                target(entity as *const u32, canvas as *const u32, 0, 0, zoom, std::ptr::null());
            }));
        }
    }

    // Every sampled entity: few types have an underwater section, so the type's flag is forced on to reach the lookup.
    for &entity in sampled.iter().filter(|&&entity| slot(entity, 0xec) == DRAW_UNDERWATER_SECTION.address) {
        let entity_type = word(entity + ENTITY_TYPE);
        for (tint, zoom) in [(0, 0), (tint, 0), (0, -1)] {
            let setup = Setup { entity, bytes: vec![(entity + VISIBLE, 1), (entity_type + TYPE_HAS_UNDERWATER_SECTION, 1)], scroll_view: true };
            let label = format!("drawUnderwaterSection tint {} zoom {zoom}", tint != 0);
            cases.push(draw_case(&globals, "drawUnderwaterSection", label, setup, move |port, canvas| unsafe {
                let target = if port { DRAW_UNDERWATER_SECTION.hooked() } else { DRAW_UNDERWATER_SECTION.vanilla() };
                target(entity as *const u32, canvas as *const u32, 0, 0, zoom, tint as *const u32);
            }));
        }
    }

    for &entity in &holders(&sampled, 0x5c, DRAW_SELECTION_GRAPHIC.address) {
        let (x, y) = screen_of(entity);
        for zoom in [0, 2, -1, -2] {
            let setup = Setup { entity, bytes: Vec::new(), scroll_view: false };
            cases.push(draw_case(&globals, "drawSelectionGraphic", format!("drawSelectionGraphic zoom {zoom}"), setup, move |port, canvas| unsafe {
                let target = if port { DRAW_SELECTION_GRAPHIC.hooked() } else { DRAW_SELECTION_GRAPHIC.vanilla() };
                target(entity as *const u32, canvas as *const u32, x, y, zoom, (entity + MIXER) as *const u32);
            }));
        }
    }

    let recolorable = holders(&sampled, 0xd4, REPLACE_COLORS.address);
    let recolor = |entity: u32, port: bool| -> Option<Vec<u32>> {
        let (colors, count) = target_palette(entity)?;
        let saved = words(colors, count);
        restore(colors, &vec![0x0101_0101; count]);
        let target = unsafe { if port { REPLACE_COLORS.hooked() } else { REPLACE_COLORS.vanilla() } };
        unsafe { target(entity as *const u32, (entity + MIXER) as *const u32) };
        let written = words(colors, count);
        restore(colors, &saved);
        Some(written)
    };

    let (real_draws, real_colors) = with_ports_off(PORTS, || {
        (cases.iter().map(|case| (case.run)(false)).collect::<Vec<_>>(), recolorable.iter().map(|&entity| recolor(entity, false)).collect::<Vec<_>>())
    });
    // `(cases that drew, cases)` per method.
    let mut tallies: BTreeMap<&str, (usize, usize)> = Default::default();
    for (case, real) in cases.iter().zip(real_draws) {
        let port = (case.run)(true);
        let tally = tallies.entry(case.method).or_default();
        tally.0 += usize::from(real.drew);
        tally.1 += 1;
        // The mixer's buffers are reallocated by playback, so only the words outside it are compared.
        let outside_mixer = |index: usize| !(0x74 / 4..0xdc / 4).contains(&index);
        let differing = (0..ENTITY_WORDS).find(|&index| outside_mixer(index) && real.entity[index] != port.entity[index]);
        if (real.canvas != port.canvas || differing.is_some()) && failures.len() < MAX_FAILURES {
            let canvas = if real.canvas == port.canvas { "matches" } else { "differs" };
            failures.push(format!("{}: entity {:#x} class {:#x}: canvas {canvas}, entity word {differing:?}", case.label, case.entity, word(case.entity)));
        }
    }
    let mut recoloured = 0;
    for (&entity, real) in recolorable.iter().zip(real_colors) {
        recoloured += usize::from(real.iter().flatten().any(|&color| color != 0x0101_0101));
        if real != recolor(entity, true) && failures.len() < MAX_FAILURES {
            failures.push(format!("replaceColors: entity {entity:#x} class {:#x}: palettes differ", word(entity)));
        }
    }
    drop(cases);
    if let Some(globals) = Rc::into_inner(globals) {
        globals.restore();
    }

    for (method, (drawn, compared)) in tallies {
        info!("{test_name}: {method}: {drawn} of {compared} cases drew");
        if drawn == 0 && method != "drawUnderwaterSection" {
            failures.push(format!("{method}: none of {compared} cases drew anything"));
        }
    }
    info!("{test_name}: replaceColors recoloured {recoloured} entities");
    if recoloured == 0 {
        failures.push("replaceColors: no entity was recoloured".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    rest: [u32; 6],
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateDIBSection(dc: isize, info: *const BitmapInfoHeader, usage: u32, bits: *mut *mut u32, section: isize, offset: u32) -> isize;
    fn SelectObject(dc: isize, object: isize) -> isize;
    fn DeleteObject(object: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
    fn GdiFlush() -> i32;
}

static TEXT_DC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

unsafe extern "system" fn surface_get_dc(_surface: *const c_void, out: *mut isize) -> i32 {
    unsafe { out.write(TEXT_DC.load(std::sync::atomic::Ordering::Relaxed)) };
    0
}

unsafe extern "system" fn surface_release_dc(_surface: *const c_void, _dc: isize) -> i32 {
    0
}

/// A canvas whose "surface" hands out a memory device context over a bitmap.
struct TextCanvas {
    bitmap: isize,
    bits: *mut u32,
    _surface_vtable: Box<[u32; 0x40]>,
    _surface: Box<u32>,
    header: Box<[u32; 0x40]>,
}

impl TextCanvas {
    fn new() -> Self {
        let info = BitmapInfoHeader { size: 40, width: CANVAS_SIZE as i32, height: -(CANVAS_SIZE as i32), planes: 1, bit_count: 32, rest: [0; 6] };
        let mut bits = std::ptr::null_mut();
        let dc = unsafe { CreateCompatibleDC(0) };
        let bitmap = unsafe { CreateDIBSection(dc, &info, 0, &mut bits, 0, 0) };
        unsafe { SelectObject(dc, bitmap) };
        TEXT_DC.store(dc, std::sync::atomic::Ordering::Relaxed);
        let mut vtable = Box::new([0u32; 0x40]);
        vtable[0x44 / 4] = surface_get_dc as *const () as u32;
        vtable[0x68 / 4] = surface_release_dc as *const () as u32;
        let surface = Box::new(vtable.as_ptr() as u32);
        let mut header = Box::new([0u32; 0x40]);
        header[0x80 / 4] = &*surface as *const u32 as u32;
        Self { bitmap, bits, _surface_vtable: vtable, _surface: surface, header }
    }

    fn address(&self) -> u32 {
        self.header.as_ptr() as u32
    }

    fn clear(&self) {
        unsafe { std::ptr::write_bytes(self.bits, 0, CANVAS_SIZE * CANVAS_SIZE) };
    }

    fn pixels(&self) -> Vec<u32> {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, CANVAS_SIZE * CANVAS_SIZE).to_vec()
        }
    }
}

impl Drop for TextCanvas {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(TEXT_DC.swap(0, std::sync::atomic::Ordering::Relaxed));
            DeleteObject(self.bitmap);
        }
    }
}

fn is_unit(entity: u32) -> bool {
    let entity_type = word(entity + ENTITY_TYPE);
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { function_at(slot(entity_type, 0x1c)) };
    unsafe { is_cast_class(entity_type, module_address(TYPE_TAG_RVA)) != 0 }
}

/// The global string's characters and the `sprintf` buffer's.
fn text_state() -> (Vec<u8>, Vec<u8>) {
    let string = module_address(TEXT_STRING_RVA);
    let characters = (word(string)..word(string + 4)).map(get_from_memory::<u8>).collect();
    (characters, crate::vanilla_string::c_string_bytes(module_address(TEXT_BUFFER_RVA)))
}

pub(crate) fn run_bfunit_ai_overlay_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFUNIT_AI_OVERLAY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let units: Vec<u32> = sample(&live_entities()).into_iter().filter(|&entity| is_unit(entity) && word(entity + 0x170) < 3).collect();
    if units.is_empty() {
        return finish_test(test_name, vec!["the live world holds no unit".to_string()], failure_log);
    }
    let canvas = TextCanvas::new();
    let manager = word(module_address(AI_MGR_RVA));
    let toggle_offsets = [0xf8u32, 0xfc, 0x108, 0x114, 0x118];
    let saved_toggles = toggle_offsets.map(|offset| word(manager + offset));
    let draw_overlay = |unit: u32, toggles: [u32; 5], port: bool| {
        for (&offset, value) in toggle_offsets.iter().zip(toggles) {
            save_to_memory(manager + offset, value);
        }
        let (x, y) = (get_from_memory::<i32>(unit + 0xb4) - 40, get_from_memory::<i32>(unit + 0xb8) - 480);
        canvas.clear();
        let target = unsafe { if port { DRAW_AIINFO.hooked() } else { DRAW_AIINFO.vanilla() } };
        unsafe { target(unit as *const u32, canvas.address() as *const u32, x, y, 0) };
        let pixels = canvas.pixels();
        (pixels.iter().any(|&pixel| pixel != 0), hash(&pixels), text_state())
    };
    let draw_goal = |unit: u32, start: (i32, i32), port: bool| {
        let mut buffer = [0u8; 256];
        let (mut x, mut y) = start;
        canvas.clear();
        let target = unsafe { if port { SHOW_GOAL_INFO.hooked() } else { SHOW_GOAL_INFO.vanilla() } };
        unsafe { target(unit as *const u32, buffer.as_mut_ptr() as *const i8, &raw mut x, &raw mut y, 12, canvas.address() as *const u32) };
        (hash(&canvas.pixels()), buffer.to_vec(), x, y)
    };
    let cases: Vec<(u32, [u32; 5])> =
        units.iter().flat_map(|&unit| [[0u32; 5], [1; 5], [0, 1, 0, 0, 0], [0, 0, 0, 1, 0], [1, 0, 1, 0, 1]].map(|toggles| (unit, toggles))).collect();
    let goals: Vec<(u32, (i32, i32))> = units.iter().flat_map(|&unit| [(5, 100), (-20, 7)].map(|start| (unit, start))).collect();

    let (real_overlays, real_goals) = with_ports_off(PORTS, || {
        (
            cases.iter().map(|&(unit, toggles)| draw_overlay(unit, toggles, false)).collect::<Vec<_>>(),
            goals.iter().map(|&(unit, start)| draw_goal(unit, start, false)).collect::<Vec<_>>(),
        )
    });
    let mut drawn = 0;
    for (&(unit, toggles), real) in cases.iter().zip(real_overlays) {
        let port = draw_overlay(unit, toggles, true);
        drawn += usize::from(real.0);
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("drawAIInfo unit {unit:#x} toggles {toggles:?}: real {:?} port {:?}", real.2, port.2));
        }
    }
    for (&(unit, start), real) in goals.iter().zip(real_goals) {
        let port = draw_goal(unit, start, true);
        if real != port && failures.len() < MAX_FAILURES {
            let (real_text, port_text) = (String::from_utf8_lossy(&real.1), String::from_utf8_lossy(&port.1));
            failures.push(format!("showGoalInfo unit {unit:#x}: real {real_text:?} at {},{} port {port_text:?} at {},{}", real.2, real.3, port.2, port.3));
        }
    }
    for (&offset, value) in toggle_offsets.iter().zip(saved_toggles) {
        save_to_memory(manager + offset, value);
    }
    if drawn == 0 {
        failures.push("drawAIInfo drew no text".to_string());
    }
    info!("{test_name}: {} units, {drawn} overlays drew text", units.len());
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_game_virtuals_small_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "GAME_VIRTUALS_SMALL_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = live_entities();
    let sampled = sample(&entities);
    let Some(&unit) = sampled.iter().find(|&&entity| is_unit(entity)) else {
        return finish_test(test_name, vec!["the live world holds no unit".to_string()], failure_log);
    };
    let unit_type = word(unit + ENTITY_TYPE);
    let mut compare = |label: &str, real: u32, port: u32| {
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: real={real:#x} port={port:#x}"));
        }
    };

    let constants = |entity: u32, port: bool| {
        let entity_type = word(entity + ENTITY_TYPE) as *const u32;
        unsafe {
            let sounds = if port { GET_SOUNDS_AIFILE.hooked() } else { GET_SOUNDS_AIFILE.vanilla() };
            let init = if port { VF_RETURN1_0.hooked() } else { VF_RETURN1_0.vanilla() };
            [sounds(entity_type) as u32, init(entity as *const u32, 0) as u32, init(entity as *const u32, 0x43) as u32]
        }
    };
    let real: Vec<[u32; 3]> = with_ports_off(PORTS, || sampled.iter().map(|&entity| constants(entity, false)).collect());
    for (&entity, real) in sampled.iter().zip(real) {
        let port = constants(entity, true);
        for (index, label) in ["getSoundsAIFile", "initAfterLoad 0", "initAfterLoad 0x43"].into_iter().enumerate() {
            compare(label, real[index], port[index]);
        }
    }
    compare("getClass", unsafe { GET_CLASS.vanilla()(unit_type as *const u32) } as u32, unsafe { GET_CLASS.hooked()(unit_type as *const u32) } as u32);
    compare("getNonPathCost", unsafe { GET_NON_PATH_COST.vanilla()(unit as *const u32) }, unsafe { GET_NON_PATH_COST.hooked()(unit as *const u32) });
    let position = glam::IVec3::new(1, 2, 3);
    compare("VF_RETURN0", unsafe { VF_RETURN0.vanilla()(unit as *const u32, &position) } as u32, unsafe { VF_RETURN0.hooked()(unit as *const u32, &position) } as u32);

    // Only `BFUnitType`'s own vtable holds these; the getters ignore `this`, so a live unit type stands in for one.
    let vtable = module_address(VTABLE_BFUNITTYPE_RVA);
    let mut built = 0;
    for (name, slot, symbol, def, text) in [
        ("idle", 0xa4, IDLE_SYMBOL, GET_IDLE_ANIM_SYMBOL, "idle"),
        ("slow", 0xa8, SLOW_SYMBOL, GET_SLOW_ANIM_SYMBOL, "walk"),
        ("medium", 0xac, MEDIUM_SYMBOL, GET_MEDIUM_ANIM_SYMBOL, "walk"),
        ("fast", 0xb0, FAST_SYMBOL, GET_FAST_ANIM_SYMBOL, "run"),
    ] {
        // A symbol nothing has asked for yet is built by the port; vanilla then finds it built.
        built += u32::from(get_from_memory::<u8>(module_address(symbol.guard_rva)) & 1 == 0);
        let port = unsafe { def.hooked()(unit_type as *const u32) } as u32;
        compare(name, unsafe { def.vanilla()(unit_type as *const u32) } as u32, port);
        compare(name, module_address(symbol.string_rva), port);
        compare(name, def.address, word(vtable + slot));
        let (begin, end, capacity) = (word(port), word(port + 4), word(port + 8));
        let held: Vec<u8> = (begin..end).map(get_from_memory::<u8>).collect();
        let shape = u32::from(held == text.as_bytes() && get_from_memory::<u8>(end) == 0 && capacity == end + 1);
        compare(&format!("{name} holds {held:?}"), 1, shape);
    }
    info!("{test_name}: {built} anim symbols built by the port");

    let flag = module_address(GLOBAL_LOADED_FLAG_RVA);
    let saved: u8 = get_from_memory(flag);
    for start in [0u8, 1] {
        let run = |pole: &dyn Fn() -> u8| {
            save_to_memory(flag, start);
            let result = pole();
            (result, get_from_memory::<u8>(flag))
        };
        let real = run(&|| with_ports_off(PORTS, || unsafe { LOAD_GLOBAL_CHARACTERISTICS.vanilla()(unit_type as *const u32) }));
        let port = run(&|| unsafe { LOAD_GLOBAL_CHARACTERISTICS.hooked()(unit_type as *const u32) });
        if real != port {
            failures.push(format!("loadGlobalCharacteristics from flag {start}: real={real:?} port={port:?}"));
        }
    }
    save_to_memory(flag, saved);
    finish_test(test_name, failures, failure_log)
}
