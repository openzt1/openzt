//! Compares `BFEntity`'s drawing virtuals (`bfentity/draw.rs`), `BFUnit`'s AI overlay (`bfunit/draw.rs`) and the small
//! entity and type virtuals beside them against vanilla, over the live zoo's entities. The "real" pole runs `.vanilla()`
//! with the ports switched off, the "port" pole runs the address through `.hooked()`. Each case sets up and restores its
//! own state, so every "real" pole runs in one pass and every "port" pole in a second, switching the detours only twice.
//!
//! - `BFENTITY_DRAW_LIVE`: both `draw`s, `drawShadow`, `drawUnderwaterSection`, `drawSelectionGraphic` and
//!   `replaceColors` draw into identical in-memory canvases; the canvases (and the palettes) must match.
//! - `BFUNIT_AI_OVERLAY_LIVE`: `drawAIInfo` and `showGoalInfo` write text through a fake surface onto a GDI bitmap.
//! - `GAME_VIRTUALS_SMALL_LIVE`: the constant and getter virtuals.
//! - `UNIT_DRAW_VIRTUALS_LIVE`: the animal and guest `draw` and `drawAIInfo`, and `ZTUnit::showGoalInfo`.
//! - `STAFF_DRAW_VIRTUALS_LIVE`: the staff classes' `drawAIInfo`.
//! - `SCENERY_DRAW_VIRTUALS_LIVE`: the scenery and building `draw`, the building's `drawUnderwaterSection` and
//!   `getAIInfoOn`, and the scenery `getOnlySwims`/`getSwims`. Building users are stand-in slots holding live guests, and
//!   `BFMap::drawSorterEntity` is recorded.
//! - `BUILDING_AI_OVERLAY_LIVE`: the building's `drawAIInfo`, over stand-in slots and user lists.
//! - `ZTTANKWALL_DRAW_LIVE`: the tank wall's `draw` and `drawPlatform` over the live walls.
//! - `BUILDING_AI_OVERLAY_LIVE`: the building's `drawAIInfo`, over stand-in slots and user lists.
//! - `ZTTANKWALL_DRAW_LIVE`: the tank wall's `draw` and `drawPlatform` over the live walls.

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
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off};
use crate::reimplementation_tests::sorter_recorder;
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

const UNIT_DRAW_PORTS: &[&str] =
    &["ztanimal", "ztguest", "ztunit", "bfentity::draw", "bfunit::draw", "bfentitytype::config", "bfentitytype::lookup", "gxmixer", "gxlle", "bfmap", "bfuimgr", "bfconfigfile"];

const ANIMAL_TAG_RVA: u32 = 0x0023_8690;
const GUEST_TAG_RVA: u32 = 0x0023_8700;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const MIXER_BYTES: usize = 0x68;
const STATUS_MIXER_OFFSETS: [u32; 2] = [0xc0, 0x128];
const ICONS_BEGIN: u32 = 0x260;
const ICONS_SHOWN: u32 = 0x392;
const TYPE_ICON_OFFSET_Y: u32 = 0x41c;
const DRAWN: u32 = 0x13e;
const GOAL: u32 = 0x170;
const SUBGOAL: u32 = 0x174;
const TARGET_SUBPOSITION: u32 = 0x214;
const TARGET_TILE: u32 = 0x244;
const GUEST_WORDS: usize = 0x348 / 4;
const VIEW_FLAGS: u32 = 0x3e;
const MAP_VIEW_LIST: u32 = 0x36c;
const TYPE_BUILDING_FLAG: u32 = 0x194;

fn casts_to(entity: u32, tag_rva: u32) -> bool {
    let entity_type = word(entity + ENTITY_TYPE);
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { function_at(slot(entity_type, 0x1c)) };
    unsafe { is_cast_class(entity_type, module_address(tag_rva)) != 0 }
}

/// Draws the animal through one pole with `icons` as its status icons, on mixers that start alike: the world manager's own,
/// or copies of the sprite's when `borrow` is set so that the icons are sure to show something. The icons are drawn
/// above the sprite.
fn animal_draw(animal: u32, world: u32, icons: &[[u32; 2]], shown: u8, borrow: bool, zoom: i32, port: bool) -> (u64, Vec<u32>) {
    let saved_entity = words(animal, 0x3b8 / 4);
    let saved_mixers = STATUS_MIXER_OFFSETS.map(|offset| words(world + offset, MIXER_BYTES / 4));
    if borrow {
        for offset in STATUS_MIXER_OFFSETS {
            restore(world + offset, &words(animal + MIXER, MIXER_BYTES / 4));
        }
    }
    let offset = word(animal + ENTITY_TYPE) + TYPE_ICON_OFFSET_Y;
    let saved_offset = word(offset);
    save_to_memory(offset, -100i32);
    let range = icons.as_ptr_range();
    save_to_memory(animal + ICONS_BEGIN, range.start as u32);
    save_to_memory(animal + ICONS_BEGIN + 4, range.end as u32);
    save_to_memory(animal + ICONS_SHOWN, shown);
    save_to_memory(animal + VISIBLE, 1u8);
    save_to_memory(animal + SHADOW_PENDING, 0u8);
    let (x, y) = screen_of(animal);
    let canvas = Canvas::new();
    let target = unsafe { if port { openzt_detour::generated::ztanimal::DRAW.hooked() } else { openzt_detour::generated::ztanimal::DRAW.vanilla() } };
    unsafe { target(animal as *const u32, canvas.address() as *const u32, x, y, zoom, std::ptr::null()) };
    // The mixers' screen positions, which `draw` copies from the animal.
    let positions = if shown == 0 { Vec::new() } else { STATUS_MIXER_OFFSETS.iter().flat_map(|&offset| words(world + offset + 0x40, 3)).collect() };
    for (offset, saved) in STATUS_MIXER_OFFSETS.into_iter().zip(&saved_mixers) {
        restore(world + offset, saved);
    }
    restore(animal, &saved_entity);
    save_to_memory(offset, saved_offset);
    (hash(&canvas.pixels), positions)
}

#[derive(Clone, Copy, Debug)]
struct GuestScene {
    /// The world manager's view flag bits.
    flags: u8,
    /// Goal `0x68` with its target tile holding this building, or the guest's own goal.
    building: Option<u32>,
    building_flag: u8,
    listed: bool,
}

/// Draws the guest in `scene` through one pole: the canvas hash and the drawn byte.
fn guest_draw(guest: u32, world: u32, scene: GuestScene, port: bool) -> (u64, u8) {
    let saved_guest = words(guest, GUEST_WORDS);
    let saved_flags: u8 = get_from_memory(world + VIEW_FLAGS);
    let mut tile = FakeObject::<class::BfTile>::new();
    let view_list = ViewList::install(guest, scene.listed);
    save_to_memory(world + VIEW_FLAGS, saved_flags & !0x6 | scene.flags);
    let mut saved_building_flag = None;
    if let Some(building) = scene.building {
        // Sub-position (40, 10) is in the third quadrant.
        tile.write(4 + 2 * 4, building);
        save_to_memory(guest + GOAL, 0x68u32);
        save_to_memory(guest + TARGET_SUBPOSITION, [40i32, 10]);
        save_to_memory(guest + TARGET_TILE, tile.addr());
        let flag = word(building + ENTITY_TYPE) + TYPE_BUILDING_FLAG;
        saved_building_flag = Some((flag, get_from_memory::<u8>(flag)));
        save_to_memory(flag, scene.building_flag);
    }
    save_to_memory(guest + VISIBLE, 1u8);
    save_to_memory(guest + SHADOW_PENDING, 0u8);
    save_to_memory(guest + DRAWN, 0x55u8);
    let (x, y) = screen_of(guest);
    let canvas = Canvas::new();
    let target = unsafe { if port { openzt_detour::generated::ztguest::DRAW.hooked() } else { openzt_detour::generated::ztguest::DRAW.vanilla() } };
    unsafe { target(guest as *const u32, canvas.address() as *const u32, x, y, 0, std::ptr::null()) };
    let drawn = get_from_memory(guest + DRAWN);
    if let Some((flag, saved)) = saved_building_flag {
        save_to_memory(flag, saved);
    }
    drop(view_list);
    save_to_memory(world + VIEW_FLAGS, saved_flags);
    restore(guest, &saved_guest);
    (hash(&canvas.pixels), drawn)
}

/// Gives the map view a list whose first object is `object`, or an empty one, until dropped.
struct ViewList {
    /// A list head, one node at `+8`, and the node's value at `+20`, whose object is at `+0x10`.
    _list: Box<[u32; 10]>,
    view: u32,
    saved: u32,
}

impl ViewList {
    fn install(object: u32, listed: bool) -> Self {
        let view = crate::bfuimgr::map_view();
        let saved = word(view + MAP_VIEW_LIST);
        let mut list = Box::new([0u32; 10]);
        let head = list.as_ptr() as u32;
        let (node, value) = (head + 8, head + 20);
        list[0] = if listed { node } else { head };
        list[2] = head;
        list[4] = value;
        list[9] = object;
        save_to_memory(view + MAP_VIEW_LIST, head);
        Self { _list: list, view, saved }
    }
}

impl Drop for ViewList {
    fn drop(&mut self) {
        save_to_memory(self.view + MAP_VIEW_LIST, self.saved);
    }
}

pub(crate) fn run_unit_draw_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UNIT_DRAW_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = live_entities();
    let sampled = sample(&entities);
    let units: Vec<u32> = sampled.iter().copied().filter(|&entity| is_unit(entity)).collect();
    let animals: Vec<u32> = units.iter().copied().filter(|&entity| casts_to(entity, ANIMAL_TAG_RVA)).take(6).collect();
    let guests: Vec<u32> = units.iter().copied().filter(|&entity| casts_to(entity, GUEST_TAG_RVA)).take(3).collect();
    let mut building_types = std::collections::HashSet::new();
    let buildings: Vec<u32> =
        entities.iter().copied().filter(|&entity| casts_to(entity, BUILDING_TAG_RVA) && building_types.insert(word(entity + ENTITY_TYPE))).collect();
    let world = crate::bfentity::geometry::world_manager();
    if world == 0 {
        return finish_test(test_name, vec!["no world manager".to_string()], failure_log);
    }
    if animals.is_empty() || guests.is_empty() {
        return finish_test(test_name, vec!["the live world needs an animal and a guest".to_string()], failure_log);
    }
    let draw_globals = DrawGlobals::capture();

    let icon_sets: [Vec<[u32; 2]>; 3] = [Vec::new(), vec![[0, 0]], vec![[1, 0], [0, 0]]];
    let mut icons_showed = 0;
    for &animal in &animals {
        for icons in &icon_sets {
            for (shown, borrow, zoom) in [(1u8, true, 0), (1, true, -1), (1, false, 0), (0, true, 0)] {
                draw_globals.reset();
                let real = with_ports_off(UNIT_DRAW_PORTS, || animal_draw(animal, world, icons, shown, borrow, zoom, false));
                draw_globals.reset();
                let port = animal_draw(animal, world, icons, shown, borrow, zoom, true);
                if shown == 1 && borrow && zoom == 0 && !icons.is_empty() {
                    draw_globals.reset();
                    icons_showed += usize::from(animal_draw(animal, world, &[], 0, false, 0, true).0 != port.0);
                }
                if real != port && failures.len() < MAX_FAILURES {
                    failures.push(format!("ZTAnimal::draw {animal:#x} icons {icons:?} shown {shown} borrow {borrow} zoom {zoom}: real {real:x?} port {port:x?}"));
                }
            }
        }
    }

    let (mut hidden, mut drawn, mut hidden_in_building) = (0, 0, 0);
    for &guest in &guests {
        let mut scenes = Vec::new();
        for flags in [0x6u8, 0x4, 0x2, 0] {
            for listed in [false, true] {
                scenes.push(GuestScene { flags, building: None, building_flag: 0, listed });
                for &building in &buildings {
                    scenes.push(GuestScene { flags, building: Some(building), building_flag: 0, listed });
                }
                if let Some(&building) = buildings.first() {
                    scenes.push(GuestScene { flags, building: Some(building), building_flag: 1, listed });
                }
            }
        }
        let real: Vec<(u64, u8)> = with_ports_off(UNIT_DRAW_PORTS, || {
            scenes
                .iter()
                .map(|&scene| {
                    draw_globals.reset();
                    guest_draw(guest, world, scene, false)
                })
                .collect()
        });
        for (&scene, real) in scenes.iter().zip(real) {
            draw_globals.reset();
            let port = guest_draw(guest, world, scene, true);
            hidden += usize::from(real.1 == 0);
            drawn += usize::from(real.1 == 1);
            hidden_in_building += usize::from(real.1 == 0 && scene.flags == 0x4);
            if real != port && failures.len() < MAX_FAILURES {
                failures.push(format!("ZTGuest::draw {guest:#x} {scene:?}: real {real:x?} port {port:x?}"));
            }
        }
    }

    let canvas = TextCanvas::new();
    let manager = word(module_address(AI_MGR_RVA));
    let toggle_offsets = [0xf8u32, 0xfc, 0x100, 0x108, 0x114, 0x118];
    let saved_toggles = toggle_offsets.map(|offset| word(manager + offset));
    let mut overlays_drew = 0;
    for (name, definition, unit) in animals
        .iter()
        .map(|&unit| ("ZTAnimal", openzt_detour::generated::ztanimal::DRAW_AIINFO, unit))
        .chain(guests.iter().map(|&unit| ("ZTGuest", openzt_detour::generated::ztguest::DRAW_AIINFO, unit)))
    {
        let overlay = |toggles: [u32; 6], port: bool| {
            for (&offset, value) in toggle_offsets.iter().zip(toggles) {
                save_to_memory(manager + offset, value);
            }
            let (x, y) = (get_from_memory::<i32>(unit + 0xb4) - 40, get_from_memory::<i32>(unit + 0xb8) - 320);
            canvas.clear();
            let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
            unsafe { target(unit as *const u32, canvas.address() as *const u32, x, y, 0) };
            let pixels = canvas.pixels();
            (pixels.iter().any(|&pixel| pixel != 0), hash(&pixels), text_state())
        };
        for toggles in [[0u32; 6], [1; 6], [0, 0, 1, 0, 0, 0], [1, 1, 0, 1, 1, 1]] {
            let real = with_ports_off(UNIT_DRAW_PORTS, || overlay(toggles, false));
            let port = overlay(toggles, true);
            overlays_drew += usize::from(real.0);
            if real != port && failures.len() < MAX_FAILURES {
                failures.push(format!("{name}::drawAIInfo {unit:#x} toggles {toggles:?}: real {:?} port {:?}", real.2, port.2));
            }
        }
    }
    for (&offset, value) in toggle_offsets.iter().zip(saved_toggles) {
        save_to_memory(manager + offset, value);
    }

    let unit = guests[0];
    let goal_name = |goal: u32, subgoal: u32, port: bool| {
        let saved = (word(unit + GOAL), word(unit + SUBGOAL));
        save_to_memory(unit + GOAL, goal);
        save_to_memory(unit + SUBGOAL, subgoal);
        let mut buffer = [0u8; 256];
        let (mut x, mut y) = (5i32, 100i32);
        canvas.clear();
        let definition = openzt_detour::generated::ztunit::SHOW_GOAL_INFO;
        let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
        unsafe { target(unit as *const u32, buffer.as_mut_ptr() as *const i8, &raw mut x, &raw mut y, 12, canvas.address() as *const u32) };
        save_to_memory(unit + GOAL, saved.0);
        save_to_memory(unit + SUBGOAL, saved.1);
        (hash(&canvas.pixels()), buffer.to_vec(), x, y)
    };
    // The unit goals `100..=134` and the subgoals `0..30` name the table entries.
    let goals: Vec<(u32, u32)> =
        [(0, 0), (1, 3), (2, 0)].into_iter().chain((100..135).map(|goal| (goal, goal * 7 % 30))).chain((0..30).map(|subgoal| (103, subgoal))).collect();
    let real: Vec<_> = with_ports_off(UNIT_DRAW_PORTS, || goals.iter().map(|&(goal, subgoal)| goal_name(goal, subgoal, false)).collect());
    for (&(goal, subgoal), real) in goals.iter().zip(real) {
        let port = goal_name(goal, subgoal, true);
        if real != port && failures.len() < MAX_FAILURES {
            let text = |bytes: &[u8]| String::from_utf8_lossy(bytes.split(|&byte| byte == 0).next().unwrap_or_default()).into_owned();
            failures.push(format!("ZTUnit::showGoalInfo goal {goal} subgoal {subgoal}: real {:?} at {},{} port {:?} at {},{}", text(&real.1), real.2, real.3, text(&port.1), port.2, port.3));
        }
    }
    draw_globals.restore();

    info!(
        "{test_name}: {} animals ({icons_showed} icon cases showed), {} guests with {} building types ({drawn} drawn, {hidden} hidden, {hidden_in_building} inside a structure), {overlays_drew} overlays drew text",
        animals.len(),
        guests.len(),
        buildings.len()
    );
    if icons_showed == 0 {
        failures.push("ZTAnimal::draw: no status icon showed".to_string());
    }
    if drawn == 0 || hidden == 0 || hidden_in_building == 0 {
        failures.push(format!("ZTGuest::draw: {drawn} drawn, {hidden} hidden, {hidden_in_building} hidden inside a structure"));
    }
    if overlays_drew == 0 {
        failures.push("drawAIInfo drew no text".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

const STAFF_DRAW_PORTS: &[&str] = &["ztstaff", "ztguide", "ztunit", "bfentity::draw", "bfunit::draw", "bfentitytype::config", "bfentitytype::lookup", "gxmixer", "gxlle", "bfmap"];

pub(crate) fn run_staff_draw_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STAFF_DRAW_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(staff) = super::staff_virtuals::Staff::build() else {
        return finish_test(test_name, vec!["the live world lacks a staff type".to_string()], failure_log);
    };
    let canvas = TextCanvas::new();
    let manager = word(module_address(AI_MGR_RVA));
    let toggle_offsets = [0xf8u32, 0xfc, 0x100, 0x108, 0x114, 0x118];
    let saved_toggles = toggle_offsets.map(|offset| word(manager + offset));
    let mut overlays_drew = 0;
    for (class, unit) in staff.all() {
        save_to_memory(unit + 0xb4, [200i32, 400]);
        let definition = match class {
            "ZTStaff" | "ZTHelicopter" => openzt_detour::generated::ztstaff::DRAW_AIINFO,
            _ => openzt_detour::generated::ztguide::DRAW_AIINFO,
        };
        let overlay = |toggles: [u32; 6], port: bool| {
            for (&offset, value) in toggle_offsets.iter().zip(toggles) {
                save_to_memory(manager + offset, value);
            }
            canvas.clear();
            let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
            unsafe { target(unit as *const u32, canvas.address() as *const u32, 160, 80, 0) };
            let pixels = canvas.pixels();
            (pixels.iter().any(|&pixel| pixel != 0), hash(&pixels), text_state())
        };
        let cases = [[0u32; 6], [1; 6], [0, 0, 1, 0, 0, 0], [1, 1, 0, 1, 1, 1]];
        let real: Vec<_> = with_ports_off(STAFF_DRAW_PORTS, || cases.iter().map(|&toggles| overlay(toggles, false)).collect());
        for (toggles, real) in cases.into_iter().zip(real) {
            let port = overlay(toggles, true);
            overlays_drew += usize::from(real.0);
            if real != port && failures.len() < MAX_FAILURES {
                failures.push(format!("{class}::drawAIInfo toggles {toggles:?}: real {:?} port {:?}", real.2, port.2));
            }
        }
    }
    for (&offset, value) in toggle_offsets.iter().zip(saved_toggles) {
        save_to_memory(manager + offset, value);
    }
    staff.destroy();
    if overlays_drew == 0 {
        failures.push("drawAIInfo drew no text".to_string());
    }
    info!("{test_name}: {overlays_drew} overlays drew text");
    finish_test(test_name, failures, failure_log)
}

const SCENERY_DRAW_PORTS: &[&str] = &[
    "ztbuilding",
    "ztscenery",
    "bfentity::draw",
    "bfunit::draw",
    "bfentitytype::config",
    "bfentitytype::lookup",
    "gxmixer",
    "gxlle",
    "bfmap",
    "bfuimgr",
    "bfconfigfile",
    "bfinifile",
];

const BUILDING_WORDS: usize = 0x1d0 / 4;
const SCENERY_WORDS: usize = 0x158 / 4;
const ROTATION: u32 = 0x12c;
const TYPE_FOLIAGE: u32 = 0x12a;
const TYPE_HIDE_USER: u32 = 0x194;
const TYPE_DRAW_USER: u32 = 0x196;
const TYPE_HIDE_BUILDING: u32 = 0x1a5;
const TYPE_STAYS_OUTSIDE: u32 = 0x1a6;
const TYPE_SLOTS: u32 = 0x1ac;
const USERS: u32 = 0x164;
const SLOTS: u32 = 0x170;
const OCCUPANCY: u32 = 0x18c;
const RECORD_WORDS: usize = 0x88 / 4;
const SLOT_WORDS: usize = 0x24 / 4;
/// A goal a building accepts as its top user's.
const USE_GOAL: u32 = 0x68;
const AI_INFO_READ_FLAG_RVA: u32 = 0x0023_8fc0;
const AI_INFO_SETTING_RVA: u32 = 0x0023_8fc8;
const AI_MGR_BUILDING_INFO: u32 = 0xf4;
const SCENERY_DRAW: u32 = 0x0043_306b;
const BUILDING_DRAW: u32 = 0x0043_3aaf;
/// The scenery classes' vtable slot `getSwims`.
const ENTITY_VTABLE_GET_SWIMS: u32 = 0xbc;

#[derive(Clone, Copy, Debug)]
struct SceneryScene {
    flags: u8,
    foliage: u8,
    listed: bool,
    zoom: i32,
}

/// Draws the scenery object in `scene` through one pole: the canvas hash, whether anything was drawn and the drawn byte.
fn scenery_draw(entity: u32, world: u32, scene: SceneryScene, port: bool) -> (u64, bool, u8) {
    let saved = words(entity, SCENERY_WORDS);
    let saved_flags: u8 = get_from_memory(world + VIEW_FLAGS);
    let foliage = word(entity + ENTITY_TYPE) + TYPE_FOLIAGE;
    let saved_foliage: u8 = get_from_memory(foliage);
    let view_list = ViewList::install(entity, scene.listed);
    save_to_memory(world + VIEW_FLAGS, saved_flags & !0x3 | scene.flags);
    save_to_memory(foliage, scene.foliage);
    save_to_memory(entity + VISIBLE, 1u8);
    save_to_memory(entity + SHADOW_PENDING, 0u8);
    save_to_memory(entity + DRAWN, 0x55u8);
    let (x, y) = screen_of(entity);
    let canvas = Canvas::new();
    let definition = openzt_detour::generated::ztscenery::DRAW;
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    unsafe { target(entity as *const c_void, canvas.address() as *const u32, x, y, scene.zoom, std::ptr::null()) };
    let drawn = get_from_memory(entity + DRAWN);
    drop(view_list);
    save_to_memory(foliage, saved_foliage);
    save_to_memory(world + VIEW_FLAGS, saved_flags);
    restore(entity, &saved);
    (hash(&canvas.pixels), canvas.drawn(), drawn)
}

/// Two slot records, the first showing its users in an order per rotation, and three slots: one of the first record, one
/// of the second, and one past the type's records.
struct FakeSlots {
    records: Box<[u32; 2 * RECORD_WORDS]>,
    slots: Box<[u32; 3 * SLOT_WORDS]>,
    users: Box<[u32; 2]>,
    _orders: Box<[[u32; 3]; 4]>,
    _draw_users: Box<[u32; 3]>,
}

impl FakeSlots {
    fn new(building: u32, guests: [u32; 2], top_users: [u32; 2]) -> Self {
        let orders: Box<[[u32; 3]; 4]> = Box::new([[0, 1, 2], [2, 1, 0], [1, 0, 2], [2, 0, 1]]);
        let draw_users = Box::new([guests[0], 0, guests[1]]);
        let mut records = Box::new([0u32; 2 * RECORD_WORDS]);
        records[0x44 / 4] = 1;
        for (rotation, order) in orders.iter().enumerate() {
            let begin = order.as_ptr() as u32;
            let vector = 0x58 / 4 + rotation * 3;
            records[vector..vector + 3].copy_from_slice(&[begin, begin + 12, begin + 12]);
        }
        let mut slots = Box::new([0u32; 3 * SLOT_WORDS]);
        let entries = draw_users.as_ptr() as u32;
        for (index, top) in [0, top_users[0], top_users[1]].into_iter().enumerate() {
            let slot = &mut slots[index * SLOT_WORDS..(index + 1) * SLOT_WORDS];
            slot.copy_from_slice(&[index as u32, 1, 3, 1, building, top, entries, entries + 12, entries + 12]);
        }
        Self { records, slots, users: Box::new([0xffff_fff0, 0]), _orders: orders, _draw_users: draw_users }
    }

    fn install(&self, building: u32, building_type: u32, occupied: bool) {
        let records = self.records.as_ptr() as u32;
        let end = records + (2 * RECORD_WORDS * 4) as u32;
        save_to_memory(building_type + TYPE_SLOTS, [records, end, end]);
        let slots = self.slots.as_ptr() as u32;
        let end = slots + (3 * SLOT_WORDS * 4) as u32;
        save_to_memory(building + SLOTS, [slots, end, end]);
        let users = self.users.as_ptr() as u32;
        let end = users + if occupied { 8 } else { 0 };
        save_to_memory(building + USERS, [users, end, end]);
        save_to_memory(building + OCCUPANCY, 5i32);
    }
}

#[derive(Clone, Copy, Debug)]
struct BuildingScene {
    flags: u8,
    listed: bool,
    occupied: bool,
    /// `[hide_building, draw_user, hide_user, user_stays_outside]`.
    type_flags: [u8; 4],
    rotation: u32,
    /// The goals of the two guests standing as top users.
    goals: [u32; 2],
    top_users: bool,
}

#[derive(Debug, PartialEq)]
struct BuildingOutcome {
    canvas: u64,
    drawn: u8,
    sorted: Vec<u32>,
    occupancy: i32,
    guests: [Vec<u32>; 2],
}

fn building_draw(building: u32, world: u32, guests: [u32; 2], scene: BuildingScene, port: bool) -> BuildingOutcome {
    let building_type = word(building + ENTITY_TYPE);
    let saved_building = words(building, BUILDING_WORDS);
    let saved_guests = guests.map(|guest| words(guest, GUEST_WORDS));
    let saved_flags: u8 = get_from_memory(world + VIEW_FLAGS);
    let flag_offsets = [TYPE_HIDE_BUILDING, TYPE_DRAW_USER, TYPE_HIDE_USER, TYPE_STAYS_OUTSIDE];
    let saved_type_flags = flag_offsets.map(|offset| get_from_memory::<u8>(building_type + offset));
    let saved_slots: [u32; 3] = get_from_memory(building_type + TYPE_SLOTS);

    let fake = FakeSlots::new(building, guests, if scene.top_users { guests } else { [0, 0] });
    fake.install(building, building_type, scene.occupied);
    for (offset, value) in flag_offsets.into_iter().zip(scene.type_flags) {
        save_to_memory(building_type + offset, value);
    }
    for (guest, goal) in guests.into_iter().zip(scene.goals) {
        save_to_memory(guest + GOAL, goal);
    }
    let view_list = ViewList::install(building, scene.listed);
    save_to_memory(world + VIEW_FLAGS, saved_flags & !0x3 | scene.flags);
    save_to_memory(building + ROTATION, scene.rotation);
    save_to_memory(building + VISIBLE, 1u8);
    save_to_memory(building + SHADOW_PENDING, 0u8);
    save_to_memory(building + DRAWN, 0x55u8);
    let (x, y) = screen_of(building);
    let canvas = Canvas::new();
    let definition = openzt_detour::generated::ztbuilding::DRAW;
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    sorter_recorder::begin_entity_capture();
    unsafe { target(building as *const u32, canvas.address() as *const u32, x, y, 0, std::ptr::null()) };
    let sorted = sorter_recorder::end_entity_capture();
    let outcome = BuildingOutcome {
        canvas: hash(&canvas.pixels),
        drawn: get_from_memory(building + DRAWN),
        sorted,
        occupancy: get_from_memory(building + OCCUPANCY),
        guests: guests.map(|guest| words(guest, GUEST_WORDS)),
    };
    drop(view_list);
    save_to_memory(world + VIEW_FLAGS, saved_flags);
    save_to_memory(building_type + TYPE_SLOTS, saved_slots);
    for (offset, value) in flag_offsets.into_iter().zip(saved_type_flags) {
        save_to_memory(building_type + offset, value);
    }
    for (guest, saved) in guests.into_iter().zip(&saved_guests) {
        restore(guest, saved);
    }
    restore(building, &saved_building);
    outcome
}

fn underwater_draw(building: u32, occupied: bool, hide_building: u8, port: bool) -> (u64, bool) {
    let building_type = word(building + ENTITY_TYPE);
    let saved = words(building, BUILDING_WORDS);
    let flags = [building_type + TYPE_HAS_UNDERWATER_SECTION, building_type + TYPE_HIDE_BUILDING];
    let saved_flags = flags.map(get_from_memory::<u8>);
    let users = [0xffff_fff0u32, 0];
    let begin = users.as_ptr() as u32;
    let end = begin + if occupied { 8 } else { 0 };
    save_to_memory(building + USERS, [begin, end, end]);
    save_to_memory(flags[0], 1u8);
    save_to_memory(flags[1], hide_building);
    save_to_memory(building + VISIBLE, 1u8);
    let canvas = Canvas::new();
    let definition = openzt_detour::generated::ztbuilding::DRAW_UNDERWATER_SECTION;
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    with_view_on(building, || unsafe { target(building as *const u32, canvas.address() as *const u32, 0, 0, 0, std::ptr::null()) });
    for (address, value) in flags.into_iter().zip(saved_flags) {
        save_to_memory(address, value);
    }
    restore(building, &saved);
    (hash(&canvas.pixels), canvas.drawn())
}

/// `(answer, once flag, setting)` of `getAIInfoOn` from the given state.
fn ai_info_on(building: u32, read: bool, setting: u32, toggle: u32, port: bool) -> (u32, u8, u32) {
    let manager = word(module_address(AI_MGR_RVA));
    let (flag, value) = (module_address(AI_INFO_READ_FLAG_RVA), module_address(AI_INFO_SETTING_RVA));
    let saved = (get_from_memory::<u8>(flag), word(value), word(manager + AI_MGR_BUILDING_INFO));
    save_to_memory(flag, saved.0 & !1 | u8::from(read));
    save_to_memory(value, setting);
    save_to_memory(manager + AI_MGR_BUILDING_INFO, toggle);
    let definition = openzt_detour::generated::ztbuilding::GET_AIINFO_ON;
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    let answer = unsafe { target(building as *const u32) };
    let outcome = (answer, get_from_memory::<u8>(flag) & 1, word(value));
    save_to_memory(flag, saved.0);
    save_to_memory(value, saved.1);
    save_to_memory(manager + AI_MGR_BUILDING_INFO, saved.2);
    outcome
}

/// `(answer of getOnlySwims, answer of getSwims)` with the type's two flags forced.
fn swim_answers(entity: u32, forced: [u8; 2], port: bool) -> (u8, u8) {
    let entity_type = word(entity + ENTITY_TYPE);
    let flags = [entity_type + 0x12f, entity_type + 0x133];
    let saved = flags.map(get_from_memory::<u8>);
    for (address, value) in flags.into_iter().zip(forced) {
        save_to_memory(address, value);
    }
    let answer = |definition: openzt_detour::FunctionDef<unsafe extern "thiscall" fn(*const u32) -> u32>| {
        let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
        unsafe { target(entity as *const u32) as u8 }
    };
    let answers = (answer(crate::ztscenery::GET_ONLY_SWIMS), answer(crate::ztscenery::GET_SWIMS));
    for (address, value) in flags.into_iter().zip(saved) {
        save_to_memory(address, value);
    }
    answers
}

pub(crate) fn run_scenery_draw_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCENERY_DRAW_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = live_entities();
    let sampled = sample(&entities);
    let world = crate::bfentity::geometry::world_manager();
    let guests: Vec<u32> = entities.iter().copied().filter(|&entity| is_unit(entity) && casts_to(entity, GUEST_TAG_RVA)).take(2).collect();
    let scenery: Vec<u32> = sampled.iter().copied().filter(|&entity| slot(entity, 0x58) == SCENERY_DRAW).collect();
    let mut building_types = std::collections::HashSet::new();
    let buildings: Vec<u32> =
        entities.iter().copied().filter(|&entity| slot(entity, 0x58) == BUILDING_DRAW && building_types.insert(word(entity + ENTITY_TYPE))).collect();
    let (Some(&building), &[first, second]) = (buildings.first(), &guests[..]) else {
        return finish_test(test_name, vec!["the live world needs a building and two guests".to_string()], failure_log);
    };
    let guests = [first, second];
    if world == 0 || scenery.is_empty() {
        return finish_test(test_name, vec!["the live world needs a world manager and scenery".to_string()], failure_log);
    }
    let draw_globals = DrawGlobals::capture();

    // ZTScenery::draw
    let mut scenery_scenes = Vec::new();
    for flags in 0..4u8 {
        for foliage in [0u8, 1] {
            for listed in [false, true] {
                scenery_scenes.push(SceneryScene { flags, foliage, listed, zoom: 0 });
            }
        }
    }
    scenery_scenes.push(SceneryScene { flags: 1, foliage: 1, listed: false, zoom: -1 });
    let scenery_cases: Vec<(u32, SceneryScene)> = scenery.iter().flat_map(|&entity| scenery_scenes.iter().map(move |&scene| (entity, scene))).collect();
    let (mut scenery_drew, mut scenery_hidden) = (0, 0);
    let real: Vec<_> = with_ports_off(SCENERY_DRAW_PORTS, || {
        scenery_cases
            .iter()
            .map(|&(entity, scene)| {
                draw_globals.reset();
                scenery_draw(entity, world, scene, false)
            })
            .collect()
    });
    for (&(entity, scene), real) in scenery_cases.iter().zip(real) {
        draw_globals.reset();
        let port = scenery_draw(entity, world, scene, true);
        scenery_drew += usize::from(real.1);
        scenery_hidden += usize::from(real.2 == 0);
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("ZTScenery::draw {entity:#x} class {:#x} {scene:?}: real {real:x?} port {port:x?}", word(entity)));
        }
    }

    // ZTBuilding::draw
    let plain = BuildingScene { flags: 0x3, listed: false, occupied: true, type_flags: [0, 1, 0, 0], rotation: 0, goals: [USE_GOAL, USE_GOAL], top_users: true };
    let mut building_scenes = vec![plain];
    for flags in [0u8, 0x2] {
        for listed in [false, true] {
            for occupied in [false, true] {
                building_scenes.push(BuildingScene { flags, listed, occupied, ..plain });
            }
        }
    }
    // Every building type runs the scenes above; the first runs the rest too.
    let shared_scenes = building_scenes.len();
    for type_flags in 0..16u8 {
        building_scenes.push(BuildingScene { type_flags: std::array::from_fn(|bit| (type_flags >> bit) & 1), ..plain });
    }
    for rotation in [1u32, 2, 4, 6, 7] {
        building_scenes.push(BuildingScene { rotation, ..plain });
    }
    for goals in [[0, USE_GOAL], [USE_GOAL, 0], [0, 0]] {
        building_scenes.push(BuildingScene { goals, ..plain });
    }
    building_scenes.push(BuildingScene { top_users: false, ..plain });
    let building_cases: Vec<(u32, BuildingScene)> = buildings
        .iter()
        .flat_map(|&entity| {
            let count = if entity == building { building_scenes.len() } else { shared_scenes };
            building_scenes[..count].iter().map(move |&scene| (entity, scene))
        })
        .collect();
    let (mut building_hidden, mut sorted, mut yanked) = (0, 0, 0);
    let real: Vec<_> = with_ports_off(SCENERY_DRAW_PORTS, || {
        building_cases
            .iter()
            .map(|&(entity, scene)| {
                draw_globals.reset();
                building_draw(entity, world, guests, scene, false)
            })
            .collect()
    });
    for (&(entity, scene), real) in building_cases.iter().zip(real) {
        draw_globals.reset();
        let port = building_draw(entity, world, guests, scene, true);
        building_hidden += usize::from(real.drawn == 0);
        sorted += real.sorted.len();
        yanked += usize::from(real.occupancy != 5);
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!(
                "ZTBuilding::draw {entity:#x} {scene:?}: same canvas {} drawn {}/{} sorted {:x?}/{:x?} occupancy {}/{} same guests {}",
                real.canvas == port.canvas,
                real.drawn,
                port.drawn,
                real.sorted,
                port.sorted,
                real.occupancy,
                port.occupancy,
                real.guests == port.guests,
            ));
        }
    }

    // ZTBuilding::drawUnderwaterSection
    let underwater_cases: Vec<(u32, bool, u8)> =
        buildings.iter().flat_map(|&entity| [(false, 0u8), (false, 1), (true, 0), (true, 1)].map(|(occupied, hide)| (entity, occupied, hide))).collect();
    let mut underwater_drew = 0;
    let real: Vec<_> = with_ports_off(SCENERY_DRAW_PORTS, || {
        underwater_cases
            .iter()
            .map(|&(entity, occupied, hide)| {
                draw_globals.reset();
                underwater_draw(entity, occupied, hide, false)
            })
            .collect()
    });
    for (&(entity, occupied, hide), real) in underwater_cases.iter().zip(real) {
        draw_globals.reset();
        let port = underwater_draw(entity, occupied, hide, true);
        underwater_drew += usize::from(real.1);
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("ZTBuilding::drawUnderwaterSection {entity:#x} occupied {occupied} hide {hide}: real {real:x?} port {port:x?}"));
        }
    }

    // ZTBuilding::getAIInfoOn
    let ai_cases: Vec<(bool, u32, u32)> =
        [false, true].into_iter().flat_map(|read| [0u32, 1, 0x55].into_iter().flat_map(move |setting| [0u32, 1].map(|toggle| (read, setting, toggle)))).collect();
    let mut ai_on = 0;
    let real: Vec<_> = with_ports_off(SCENERY_DRAW_PORTS, || ai_cases.iter().map(|&(read, setting, toggle)| ai_info_on(building, read, setting, toggle, false)).collect());
    for (&(read, setting, toggle), real) in ai_cases.iter().zip(real) {
        let port = ai_info_on(building, read, setting, toggle, true);
        ai_on += real.0;
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("ZTBuilding::getAIInfoOn read {read} setting {setting} toggle {toggle}: real {real:?} port {port:?}"));
        }
    }

    // ZTScenery::getOnlySwims and getSwims
    let holders: Vec<u32> = sampled.iter().copied().filter(|&entity| slot(entity, ENTITY_VTABLE_GET_SWIMS) == crate::ztscenery::GET_SWIMS.address).collect();
    let swim_cases: Vec<(u32, [u8; 2])> = holders.iter().flat_map(|&entity| [[0u8, 0], [1, 0], [0, 1], [1, 1]].map(|forced| (entity, forced))).collect();
    let real: Vec<_> = with_ports_off(SCENERY_DRAW_PORTS, || swim_cases.iter().map(|&(entity, forced)| swim_answers(entity, forced, false)).collect());
    let mut swimmers = 0;
    for (&(entity, forced), real) in swim_cases.iter().zip(real) {
        let port = swim_answers(entity, forced, true);
        swimmers += usize::from(real.1 != 0);
        if real != port && failures.len() < MAX_FAILURES {
            failures.push(format!("ZTScenery swims {entity:#x} flags {forced:?}: real {real:?} port {port:?}"));
        }
    }
    draw_globals.restore();

    let classes: std::collections::HashSet<u32> = holders.iter().map(|&entity| word(entity)).collect();
    info!(
        "{test_name}: {} scenery objects ({scenery_drew} draws drew, {scenery_hidden} hidden), {} building types ({building_hidden} hidden, {sorted} users sorted, {yanked} yanks), {underwater_drew} underwater draws drew, {ai_on} AI overlays on, {} swim classes",
        scenery.len(),
        buildings.len(),
        classes.len()
    );
    if scenery_drew == 0 || scenery_hidden == 0 || building_hidden == 0 || sorted == 0 || yanked == 0 || ai_on == 0 || swimmers == 0 {
        failures.push(format!(
            "vacuous run: scenery drew {scenery_drew} hidden {scenery_hidden}, buildings hidden {building_hidden} sorted {sorted} yanked {yanked}, ai {ai_on}, swimmers {swimmers}"
        ));
    }
    finish_test(test_name, failures, failure_log)
}

const BUILDING_OVERLAY_PORTS: &[&str] = &["ztbuilding", "ztworld"];
const ENTITY_ID: u32 = 0x124;
const TOTAL_USERS: u32 = 0x190;
const TOTAL_INCOME: u32 = 0x1a0;

#[derive(Debug)]
struct OverlayScene {
    frozen_detail: u32,
    has_slots: bool,
    /// `(entity id, location)`.
    users: Vec<[u32; 2]>,
    occupancy: i32,
    total_users: i32,
    income: f32,
}

/// Draws the building's overlay through one pole: whether text showed, the canvas hash and the last line built.
fn building_overlay(building: u32, canvas: &TextCanvas, scene: &OverlayScene, port: bool) -> (bool, u64, Vec<u8>) {
    let manager = word(module_address(AI_MGR_RVA));
    let saved_building = words(building, BUILDING_WORDS);
    let saved_toggle = word(manager + 0xfc);
    save_to_memory(manager + 0xfc, scene.frozen_detail);
    let slot = [0u32; SLOT_WORDS];
    let slots = slot.as_ptr() as u32;
    let slots_end = slots + if scene.has_slots { (SLOT_WORDS * 4) as u32 } else { 0 };
    save_to_memory(building + SLOTS, [slots, slots_end, slots_end]);
    let users = scene.users.as_ptr() as u32;
    let users_end = users + (scene.users.len() * 8) as u32;
    save_to_memory(building + USERS, [users, users_end, users_end]);
    save_to_memory(building + OCCUPANCY, scene.occupancy);
    save_to_memory(building + TOTAL_USERS, scene.total_users);
    save_to_memory(building + TOTAL_INCOME, scene.income);
    let (x, y) = (get_from_memory::<i32>(building + 0xb4) - 40, get_from_memory::<i32>(building + 0xb8) - 480);
    canvas.clear();
    let definition = openzt_detour::generated::ztbuilding::DRAW_AIINFO;
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    unsafe { target(building as *const u32, canvas.address() as *const u32, x, y, 0) };
    let pixels = canvas.pixels();
    save_to_memory(manager + 0xfc, saved_toggle);
    restore(building, &saved_building);
    (pixels.iter().any(|&pixel| pixel != 0), hash(&pixels), text_state().1)
}

pub(crate) fn run_building_ai_overlay_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BUILDING_AI_OVERLAY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = live_entities();
    let mut types = std::collections::HashSet::new();
    let buildings: Vec<u32> = entities
        .iter()
        .copied()
        .filter(|&entity| slot(entity, 0x64) == openzt_detour::generated::ztbuilding::DRAW_AIINFO.address && types.insert(word(entity + ENTITY_TYPE)))
        .collect();
    let guests: Vec<u32> = entities.iter().copied().filter(|&entity| is_unit(entity) && casts_to(entity, GUEST_TAG_RVA)).take(40).collect();
    if buildings.is_empty() || guests.len() < 2 {
        return finish_test(test_name, vec!["the live world needs a building and two guests".to_string()], failure_log);
    }
    let unfound = [0xffff_fff0u32, 7];
    let found: Vec<[u32; 2]> = guests.iter().enumerate().map(|(index, &guest)| [word(guest + ENTITY_ID), index as u32 * 3]).collect();
    // Enough users that the line's length limit cuts the list.
    let crowd: Vec<[u32; 2]> = found.iter().copied().cycle().take(60).collect();
    let user_lists = [Vec::new(), vec![unfound], vec![found[0], unfound, [found[1][0], u32::MAX]], crowd, vec![unfound; 30]];
    let mut scenes = Vec::new();
    for frozen_detail in [0u32, 1] {
        for has_slots in [false, true] {
            for users in &user_lists {
                scenes.push(OverlayScene { frozen_detail, has_slots, users: users.clone(), occupancy: 3, total_users: 12, income: 1234.567 });
            }
        }
    }
    let shared_scenes = scenes.len();
    for (occupancy, total_users, income) in [(0, 0, 0.0f32), (-1, i32::MAX, -0.005), (5, 100, 16_777_217.0)] {
        scenes.push(OverlayScene { frozen_detail: 1, has_slots: true, users: vec![found[0]], occupancy, total_users, income });
    }

    let canvas = TextCanvas::new();
    let mut drew = 0;
    let mut users_line_showed = false;
    for (index, &building) in buildings.iter().enumerate() {
        // Every building type draws the shared scenes; the first draws the rest too.
        let scenes = if index == 0 { &scenes[..] } else { &scenes[..shared_scenes] };
        let real: Vec<_> = with_ports_off(BUILDING_OVERLAY_PORTS, || scenes.iter().map(|scene| building_overlay(building, &canvas, scene, false)).collect());
        for (scene, real) in scenes.iter().zip(&real) {
            let port = building_overlay(building, &canvas, scene, true);
            drew += usize::from(real.0);
            if *real != port && failures.len() < MAX_FAILURES {
                let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
                failures.push(format!("ZTBuilding::drawAIInfo {building:#x} {scene:?}: real {:?} port {:?}", text(&real.2), text(&port.2)));
            }
        }
        if index == 0 {
            // The first two scenes with slots differ only in whether a user is listed.
            users_line_showed = real[user_lists.len()].1 != real[user_lists.len() + 1].1;
        }
    }
    info!("{test_name}: {} building types, {drew} overlays drew text", buildings.len());
    if drew == 0 || !users_line_showed {
        failures.push(format!("vacuous run: {drew} overlays drew text, users line visible {users_line_showed}"));
    }
    finish_test(test_name, failures, failure_log)
}

const TANKWALL_DRAW_PORTS: &[&str] = &["zttankwall", "ztscenery", "bfentity::draw", "bfunit::draw", "bfentitytype::config", "bfentitytype::lookup", "gxmixer", "gxlle", "bfmap", "bfuimgr", "bfconfigfile"];
const WALL_MIXERS: [u32; 7] = [0x178, 0x1e0, 0x248, 0x2b0, 0x318, 0x380, 0x3e8];
const WALL_HEIGHT: u32 = 0x454;
const WALL_PLATFORM_FLAG: u32 = 0x465;
const WALL_EDGE_VARIANT: u32 = 0x468;
const WALL_IS_PORTAL: u32 = 0x450;
const DRAWN_WORD: u32 = 0x130;
const MAX_WALLS: usize = 40;

#[derive(Clone, Copy, Debug)]
struct WallScene {
    visible: u8,
    selected: u8,
    platform: u8,
    /// Force the height to zero, which draws the wall as scenery.
    flat: bool,
    zoom: i32,
    tinted: bool,
}

#[derive(Debug, PartialEq)]
struct WallOutcome {
    canvas: u64,
    drew: bool,
    drawn_word: u32,
    positions: Vec<u32>,
}

/// Draws the wall in `scene` through one pole of `draw`, or of `drawPlatform` when `platform_only`.
fn wall_draw(wall: u32, scene: WallScene, tint: u32, platform_only: bool, port: bool) -> WallOutcome {
    let Some(map) = crate::bfentity::geometry::world_map() else {
        return WallOutcome { canvas: 0, drew: false, drawn_word: 0, positions: Vec::new() };
    };
    let bytes = [VISIBLE, DRAW_SELECTION, WALL_PLATFORM_FLAG, SHADOW_PENDING];
    let saved_bytes = bytes.map(|offset| get_from_memory::<u8>(wall + offset));
    let saved_height = word(wall + WALL_HEIGHT);
    let saved_drawn = word(wall + DRAWN_WORD);
    let saved_positions = WALL_MIXERS.map(|mixer| words(wall + mixer + 0x40, 3));
    for (offset, value) in bytes.into_iter().zip([scene.visible, scene.selected, scene.platform, 0]) {
        save_to_memory(wall + offset, value);
    }
    if scene.flat {
        save_to_memory(wall + WALL_HEIGHT, 0u32);
    }
    save_to_memory(wall + DRAWN_WORD, 0x55u32);
    let screen = crate::bfmap::world_to_virtual(map, get_from_memory(wall + POSITION));
    let (x, y) = (screen[0] - 256, screen[1] - 320);
    let tint = if scene.tinted { tint } else { 0 };
    let canvas = Canvas::new();
    let definition = if platform_only { openzt_detour::generated::zttankwall::DRAW_PLATFORM } else { openzt_detour::generated::zttankwall::DRAW };
    let target = unsafe { if port { definition.hooked() } else { definition.vanilla() } };
    with_view_on(wall, || unsafe { target(wall as *const u32, canvas.address() as *const u32, x, y, scene.zoom, tint as *const u32) });
    let outcome = WallOutcome {
        canvas: hash(&canvas.pixels),
        drew: canvas.drawn(),
        drawn_word: word(wall + DRAWN_WORD),
        positions: WALL_MIXERS.iter().flat_map(|&mixer| words(wall + mixer + 0x40, 3)).collect(),
    };
    for (offset, value) in bytes.into_iter().zip(saved_bytes) {
        save_to_memory(wall + offset, value);
    }
    save_to_memory(wall + WALL_HEIGHT, saved_height);
    save_to_memory(wall + DRAWN_WORD, saved_drawn);
    for (mixer, saved) in WALL_MIXERS.into_iter().zip(&saved_positions) {
        restore(wall + mixer + 0x40, saved);
    }
    outcome
}

/// Whether the wall's type name starts with `g`.
fn is_gate_wall(wall: u32) -> bool {
    crate::ztfence::is_gate_type(word(wall + ENTITY_TYPE))
}

pub(crate) fn run_zttankwall_draw_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKWALL_DRAW_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut walls: Vec<u32> = live_entities()
        .into_iter()
        .filter(|&entity| word(entity) == crate::zttankwall::VTABLE_ZTTANKWALL)
        .filter(|&wall| seen.insert((word(wall + ENTITY_TYPE), word(wall + WALL_EDGE_VARIANT), word(wall + WALL_HEIGHT), get_from_memory::<u8>(wall + WALL_IS_PORTAL))))
        .collect();
    walls.sort_by_key(|&wall| !is_gate_wall(wall));
    walls.truncate(MAX_WALLS);
    if walls.is_empty() {
        return finish_test(test_name, vec!["the live world holds no tank wall".to_string()], failure_log);
    }
    let draw_globals = DrawGlobals::capture();
    let tint_color: Box<[u8; 4]> = Box::new([0x80, 0x40, 0x20, 0xc0]);
    let tint = tint_color.as_ptr() as u32;

    let base = WallScene { visible: 1, selected: 0, platform: 0, flat: false, zoom: 0, tinted: false };
    let scenes = [
        base,
        WallScene { selected: 1, ..base },
        WallScene { platform: 1, ..base },
        WallScene { selected: 1, platform: 1, zoom: -1, ..base },
        WallScene { platform: 1, zoom: 2, ..base },
        WallScene { tinted: true, ..base },
        WallScene { visible: 0, platform: 1, ..base },
        WallScene { flat: true, ..base },
        WallScene { selected: 1, platform: 1, flat: true, ..base },
        WallScene { visible: 0, selected: 1, flat: true, ..base },
    ];
    let platform_scenes = [base, WallScene { zoom: -1, ..base }, WallScene { tinted: true, ..base }, WallScene { flat: true, ..base }];
    let cases: Vec<(u32, WallScene, bool)> = walls
        .iter()
        .flat_map(|&wall| scenes.into_iter().map(move |scene| (wall, scene, false)).chain(platform_scenes.into_iter().map(move |scene| (wall, scene, true))))
        .collect();
    let real: Vec<WallOutcome> = with_ports_off(TANKWALL_DRAW_PORTS, || {
        cases
            .iter()
            .map(|&(wall, scene, platform_only)| {
                draw_globals.reset();
                wall_draw(wall, scene, tint, platform_only, false)
            })
            .collect()
    });
    let (mut drew, mut platforms_drew) = (0, 0);
    for (&(wall, scene, platform_only), real) in cases.iter().zip(&real) {
        draw_globals.reset();
        let port = wall_draw(wall, scene, tint, platform_only, true);
        drew += usize::from(real.drew);
        platforms_drew += usize::from(platform_only && real.drew);
        if *real != port && failures.len() < MAX_FAILURES {
            let method = if platform_only { "drawPlatform" } else { "draw" };
            failures.push(format!(
                "ZTTankWall::{method} {wall:#x} {scene:?}: canvas {} drawn word {:#x}/{:#x} positions {}",
                if real.canvas == port.canvas { "matches" } else { "differs" },
                real.drawn_word,
                port.drawn_word,
                if real.positions == port.positions { "match" } else { "differ" },
            ));
        }
    }
    draw_globals.restore();

    // What the selection flag and the platform flag add to a plain draw, over all walls.
    let per_wall = scenes.len() + platform_scenes.len();
    let changed = |scene: usize| real.chunks(per_wall).filter(|outcomes| outcomes[scene].canvas != outcomes[0].canvas).count();
    let (selections, platforms_in_draw) = (changed(1), changed(2));
    let gates = walls.iter().filter(|&&wall| is_gate_wall(wall)).count();
    info!("{test_name}: {} walls ({gates} gates), {drew} draws drew, {platforms_drew} platforms drew, selection showed on {selections}, platform on {platforms_in_draw}", walls.len());
    if drew == 0 || platforms_drew == 0 || selections == 0 || platforms_in_draw == 0 {
        failures.push(format!("vacuous run: {gates} gates, {drew} drew, {platforms_drew} platforms drew, selection showed on {selections}, platform on {platforms_in_draw}"));
    }
    finish_test(test_name, failures, failure_log)
}
