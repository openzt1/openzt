//! `BFEntity`'s drawing virtuals: both `draw` overloads, `drawShadow`, `drawUnderwaterSection`, `drawSelectionGraphic`,
//! `replaceColors`, and the `initAfterLoad` stub (`mov al, 1`). The `GXMixer`, `GXLLE` and `GXCanvas` blitters stay in
//! vanilla; calls on the entity itself go through its vtable.
//!
//! - `drawShadow` draws either the current frame or, for a type with shadow images, the frame of the `shadow<dir>`
//!   animation that matches the entity's animation, direction and time (through a temporary `GXMixer`), flattened onto
//!   the ground at the entity's position and blended at a quarter, with an all-black palette unless the type has shadow
//!   images and does not force them black.
//! - `drawUnderwaterSection` draws the same frame of the `under<dir>` animation.
//! - `drawSelectionGraphic` picks one of three static mixers by footprint size, advances it by the wall clock and draws
//!   it above the sprite.
//! - `replaceColors` copies each of the type's chosen colour palettes over its range of the sprite's palette.
//!
//! ## Differences from vanilla
//! - A palette with no colours copies nothing where vanilla copies `-1` words.
//! - A selection mixer with no frame contributes no width where vanilla faults.
//! - A missing world map is skipped where vanilla faults.

use glam::i32::IVec3;
use openzt_detour::generated::{
    bfentity::{DRAW_0, DRAW_1, DRAW_SELECTION_GRAPHIC, DRAW_SHADOW, DRAW_UNDERWATER_SECTION, REPLACE_COLORS, VF_RETURN1_0},
    bfentitytype::FIND_ANIM as TYPE_FIND_ANIM,
    bflog::FORMAT_LOG_MESSAGE,
    gxlle::DRAW_BLENDED,
    gxmixer::{DRAW as MIXER_DRAW, GET_LLE},
    gxpalettemap::SET_PIXEL_FORMAT_0,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;
use windows::Win32::System::SystemInformation::GetTickCount;

use super::{geometry::world_map, ENTITY_TYPE, MIXER, POSITION};
use crate::{
    bfmap::{world_to_tile_ptr, world_to_virtual},
    globals::get_module_base,
    gxmixer::{self, LiveOps},
    util::{get_from_memory, save_to_memory, virtual_method},
    ztmapview::BFTile,
};

const SHADOW_PENDING: u32 = 0x10;
const VISIBLE: u32 = 0x13f;
const DRAW_SELECTION: u32 = 0x145;
const DRAWN_WORD: u32 = 0x130;

const TYPE_USES_COLOR_REPS: u32 = 0x5a;
const TYPE_USES_REAL_SHADOWS: u32 = 0x5c;
const TYPE_HAS_SHADOW_IMAGES: u32 = 0x5d;
const TYPE_FORCE_SHADOW_BLACK: u32 = 0x5e;
const TYPE_HAS_UNDERWATER_SECTION: u32 = 0x6c;

const VTABLE_GET_COLOR_REP_INFO: u32 = 0x50;
const VTABLE_DRAW_SELECTION_GRAPHIC: u32 = 0x5c;
const VTABLE_AI_INFO_ON: u32 = 0x60;
const VTABLE_DRAW_AI_INFO: u32 = 0x64;
const VTABLE_GET_FOOTPRINT: u32 = 0x94;
const VTABLE_REPLACE_COLORS: u32 = 0xd4;
const VTABLE_DRAW_SHADOW: u32 = 0xf0;
const VTABLE_CALC_SHADOW_WORLD_POSITION: u32 = 0x114;

const MIXER_SIZE_WORDS: usize = 0x68 / 4;
const MIXER_ANIM_INDEX: u32 = 0x4c;
const MIXER_FLIP: u32 = 0x64;
/// The mixer's screen position (three words).
const MIXER_SCREEN: u32 = 0x40;

const ANIM_PALETTE: u32 = 0x04;
const ANIM_FRAMES_BEGIN: u32 = 0x08;
const ANIM_FRAMES_END: u32 = 0x0c;
const ANIM_DATA: u32 = 0x14;
const ANIM_COUNT_BYTE: u32 = 0x18;
const ANIM_SIZE: u32 = 0x1c;
const DATA_NAME: u32 = 0x08;
const SET_ANIMS_BEGIN: u32 = 0x10;
const SET_ANIMS_END: u32 = 0x14;
/// Vanilla copies at most this much of an animation name before cutting it.
const NAME_LIMIT: usize = 0x3c;

const PALETTE_COLOR_COUNT: u32 = 0x24;
const PALETTE_COLORS: u32 = 0x28;
const GRAPHICS_PALETTES: u32 = 0x154;
const TILE_LEVEL: u32 = 0x3c;
const VIEW_X: u32 = 0x14;
const VIEW_Y: u32 = 0x18;

const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
/// The all-black `GXPaletteMap` shadows are drawn with, built on first use.
const SHADOW_PALETTE_RVA: u32 = 0x0023_9540;
const SHADOW_PALETTE_READY_RVA: u32 = 0x0023_9570;
/// `"shadow%s"` and `"under%s"`.
const SHADOW_FORMAT_RVA: u32 = 0x0023_9574;
const UNDER_FORMAT_RVA: u32 = 0x0023_ae3c;
/// The selection graphic mixers for footprints of at most 1x1, at most 4x4, and larger.
const SELECTION_SMALL_RVA: u32 = 0x0024_3490;
const SELECTION_MEDIUM_RVA: u32 = 0x0024_30e8;
const SELECTION_LARGE_RVA: u32 = 0x0024_31c0;
/// The tick the selection graphic last advanced at, `-1` before the first.
const SELECTION_CLOCK_RVA: u32 = 0x0023_b9b8;

/// `GXLLE::draw`, which `generated.rs` lacks.
const LLE_DRAW: FunctionDef<unsafe extern "thiscall" fn(u32, u32, u32, i32, i32, u32, i32, u32) -> u32> = FunctionDef::new(0x0043_2710);
/// `GXMixer::drawBlended`, which `generated.rs` lacks.
const MIXER_DRAW_BLENDED: FunctionDef<unsafe extern "thiscall" fn(u32, u32, i32, i32, i32, f32)> = FunctionDef::new(0x0061_cf06);
/// `GXPaletteMap::createNewColors`, which `generated.rs` lacks.
const CREATE_NEW_COLORS: FunctionDef<unsafe extern "thiscall" fn(u32, u32)> = FunctionDef::new(0x004e_bcbf);

/// A field of sprite frame data, which starts at any byte offset.
fn unaligned<T: Copy>(address: u32) -> T {
    unsafe { std::ptr::read_unaligned(address as *const T) }
}

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory::<u8>(address)
}

/// `BFLog::FormatLogMessage`, which is `sprintf`; `generated.rs` omits its variadic arguments.
pub(crate) unsafe fn game_sprintf() -> unsafe extern "C" fn(u32, u32, ...) -> i32 {
    unsafe { std::mem::transmute::<unsafe extern "cdecl" fn(*const i8, *const i8) -> i32, unsafe extern "C" fn(u32, u32, ...) -> i32>(FORMAT_LOG_MESSAGE.original()) }
}

fn graphics_palette(index: u32) -> u32 {
    let graphics = word(module_address(GRAPHICS_MGR_RVA));
    word(word(graphics + GRAPHICS_PALETTES) + index * 4)
}

/// `BFEntity::initAfterLoad` (`0x410cb0`), and the other virtuals folded onto it.
pub(crate) fn init_after_load() -> u8 {
    1
}

/// `BFEntity::replaceColors` (`0x432fc7`).
pub(crate) unsafe fn replace_colors(this: u32, mixer: u32) {
    let anim = unsafe { gxmixer::get_anim(mixer) };
    if anim == 0 || byte(word(this + ENTITY_TYPE) + TYPE_USES_COLOR_REPS) == 0 {
        return;
    }
    let graphics = word(module_address(GRAPHICS_MGR_RVA));
    let color_rep_info: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_COLOR_REP_INFO) };
    // `{count, vector<int> destinations, vector<int> source palettes}`.
    let info = unsafe { color_rep_info(this) };
    let palettes = word(graphics + GRAPHICS_PALETTES);
    let target = word(palettes + word(anim + ANIM_PALETTE) * 4);
    let mut index = 0;
    while index < word(info) {
        let source = word(word(graphics + GRAPHICS_PALETTES) + word(word(info + 0x10) + index * 4) * 4);
        let count = word(source + PALETTE_COLOR_COUNT).saturating_sub(1);
        let destination = word(target + PALETTE_COLORS).wrapping_add(word(word(info + 4) + index * 4).wrapping_mul(4));
        // The first colour of a source palette is the transparent one.
        let colors = word(source + PALETTE_COLORS) + 4;
        for color in 0..count {
            save_to_memory(destination + color * 4, word(colors + color * 4));
        }
        index += 1;
    }
}

/// The AI debug overlay, under the sprite, when the entity's `getAIInfoOn` says so.
unsafe fn draw_ai_info_if_on(this: u32, canvas: u32, x: i32, y: i32, zoom: i32) {
    let ai_info_on: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_AI_INFO_ON) };
    if unsafe { ai_info_on(this) } != 0 {
        let draw_ai_info: unsafe extern "thiscall" fn(u32, u32, i32, i32, i32) = unsafe { virtual_method(this, VTABLE_DRAW_AI_INFO) };
        unsafe { draw_ai_info(this, canvas, x, y.wrapping_add(0x14), zoom) };
    }
}

unsafe fn call_replace_colors(this: u32) {
    let replace: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(this, VTABLE_REPLACE_COLORS) };
    unsafe { replace(this, this + MIXER) };
}

/// `BFEntity::draw(canvas, x, y, zoom, tint)` (`0x432ff4`). While a shadow is pending and `tint` is given, only the
/// shadow is drawn.
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    if byte(this + SHADOW_PENDING) != 0 && tint != 0 {
        if byte(this + VISIBLE) != 0 {
            let draw_shadow: unsafe extern "thiscall" fn(u32, u32, i32, i32, i32, u32) = unsafe { virtual_method(this, VTABLE_DRAW_SHADOW) };
            unsafe { draw_shadow(this, canvas, x, y, zoom, tint) };
        }
        return;
    }
    if byte(this + VISIBLE) != 0 {
        unsafe {
            call_replace_colors(this);
            MIXER_DRAW.original()((this + MIXER) as *const u32, canvas as *const u32, x, y, zoom, tint as *const u8);
        }
        if byte(this + DRAW_SELECTION) != 0 {
            let selection: unsafe extern "thiscall" fn(u32, u32, i32, i32, i32, u32) = unsafe { virtual_method(this, VTABLE_DRAW_SELECTION_GRAPHIC) };
            unsafe { selection(this, canvas, x, y, zoom, this + MIXER) };
        }
    }
    unsafe { draw_ai_info_if_on(this, canvas, x, y, zoom) };
    save_to_memory(this + DRAWN_WORD, 0u32);
}

/// `BFEntity::draw(canvas, x, y, zoom, alpha)` (`0x5ff95b`): blended when `alpha` is within `0..=1`.
pub(crate) unsafe fn draw_blended(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, alpha: f32) {
    if byte(this + VISIBLE) != 0 {
        unsafe { call_replace_colors(this) };
        if (0.0..=1.0).contains(&alpha) {
            unsafe { MIXER_DRAW_BLENDED.original()(this + MIXER, canvas, x, y, zoom, alpha) };
        }
    }
    unsafe { draw_ai_info_if_on(this, canvas, x, y, zoom) };
    save_to_memory(this + DRAWN_WORD, 0u32);
}

/// The name of an animation's loaded data, when it has one.
fn anim_name(anim: u32) -> Option<u32> {
    let data = if anim == 0 { 0 } else { word(anim + ANIM_DATA) };
    let name = if data == 0 { 0 } else { word(data + DATA_NAME) };
    (name != 0).then_some(name)
}

/// The second-to-last `/`-separated component of an animation path.
fn parent_directory(path: &[u8]) -> Option<&[u8]> {
    let end = path.iter().rposition(|&byte| byte == b'/')?;
    let start = path[..end].iter().rposition(|&byte| byte == b'/')?;
    Some(&path[start + 1..end])
}

/// The type's animation set named by `format` applied to the directory of the current animation of `this`, or `0`.
unsafe fn companion_anim_set(this: u32, format_rva: u32) -> u32 {
    let mixer = this + MIXER;
    if unsafe { gxmixer::get_anim(mixer) } == 0 {
        return 0;
    }
    let Some(name) = anim_name(unsafe { gxmixer::get_anim(mixer) }) else {
        return 0;
    };
    let mut path = [0u8; NAME_LIMIT];
    let mut length = 0;
    while length < NAME_LIMIT && byte(name + length as u32) != 0 {
        path[length] = byte(name + length as u32);
        length += 1;
    }
    let Some(parent) = parent_directory(&path[..length]) else {
        return 0;
    };
    let mut directory = [0u8; NAME_LIMIT + 1];
    directory[..parent.len()].copy_from_slice(parent);
    let mut companion = [0u8; 0x80];
    let companion = companion.as_mut_ptr() as u32;
    unsafe {
        game_sprintf()(companion, module_address(format_rva), directory.as_ptr());
        TYPE_FIND_ANIM.hooked()(word(this + ENTITY_TYPE) as *const u32, companion as *const i8) as u32
    }
}

/// The shadow image to draw and its animation: the frame of the `shadow<dir>` set that a mixer playing it with the
/// entity's animation, direction and time shows. `None` when there is no such set.
unsafe fn shadow_image(this: u32) -> Option<(u32, u32)> {
    let set = unsafe { companion_anim_set(this, SHADOW_FORMAT_RVA) };
    if set == 0 {
        return None;
    }
    let mixer = this + MIXER;

    let mut link = [0u32; 3];
    let link = link.as_mut_ptr() as u32;
    gxmixer::construct_link(link, set, 0, 0);
    let mut links = [link, link + 12, link + 12];
    let mut shadow = [0u32; MIXER_SIZE_WORDS];
    let shadow = shadow.as_mut_ptr() as u32;
    gxmixer::construct(shadow);
    gxmixer::set_base(shadow, links.as_mut_ptr() as u32, true);
    let frame = unsafe {
        gxmixer::total_clear(shadow);
        gxmixer::set_set(shadow, word(mixer + MIXER_ANIM_INDEX), byte(mixer + MIXER_FLIP));
        gxmixer::set_time(shadow, gxmixer::get_current_time(mixer) as i32, 0);
        let anim = word(set + SET_ANIMS_BEGIN).wrapping_add(word(shadow + MIXER_ANIM_INDEX).wrapping_mul(ANIM_SIZE));
        gxmixer::ensure_loaded(&mut LiveOps, set, anim);
        let frame = (anim != 0).then(|| {
            let current = gxmixer::get_current_frame(shadow) as u32;
            (word(anim + ANIM_FRAMES_BEGIN).wrapping_add(current.wrapping_mul(4)), anim)
        });
        super::destroy_mixer(shadow);
        frame
    };
    crate::std_vectors::mixer_link_release(link);
    frame
}

unsafe fn black_shadow_palette(mixer: u32) -> u32 {
    let palette = module_address(SHADOW_PALETTE_RVA);
    if byte(module_address(SHADOW_PALETTE_READY_RVA)) == 0 {
        unsafe {
            let source = graphics_palette(word(gxmixer::get_anim(mixer) + ANIM_PALETTE));
            SET_PIXEL_FORMAT_0.original()(palette as *const _, (source + 4) as *const u8);
            CREATE_NEW_COLORS.original()(palette, word(source + PALETTE_COLOR_COUNT));
            for color in 0..word(source + PALETTE_COLOR_COUNT) {
                save_to_memory(word(palette + PALETTE_COLORS) + color * 4, 0u32);
            }
        }
        save_to_memory(module_address(SHADOW_PALETTE_READY_RVA), 1u8);
    }
    palette
}

/// `BFEntity::drawShadow(canvas, x, y, zoom, tint)` (`0x43f81c`). The shadow's screen position comes from the entity's
/// world position; `x`, `y` and `tint` are unused.
pub(crate) unsafe fn draw_shadow(this: u32, canvas: u32, zoom: i32) {
    if byte(this + SHADOW_PENDING) == 0 && byte(word(this + ENTITY_TYPE) + TYPE_USES_REAL_SHADOWS) == 0 {
        return;
    }
    if byte(this + VISIBLE) == 0 {
        return;
    }
    let mixer = this + MIXER;
    save_to_memory(this + SHADOW_PENDING, 0u8);
    if unsafe { gxmixer::get_anim(mixer) } == 0 {
        return;
    }
    let entity_type = word(this + ENTITY_TYPE);
    let (image, shadow_anim) = if byte(word(this + ENTITY_TYPE) + TYPE_HAS_SHADOW_IMAGES) != 0 {
        let Some(found) = (unsafe { shadow_image(this) }) else {
            return;
        };
        found
    } else {
        (unsafe { GET_LLE.original()(mixer as *const u32) } as u32, 0)
    };
    if image == 0 {
        return;
    }

    let mut world = [0i32; 2];
    let calc: unsafe extern "thiscall" fn(u32, *mut i32, *mut i32) = unsafe { virtual_method(this, VTABLE_CALC_SHADOW_WORLD_POSITION) };
    let [world_x, world_y] = &mut world;
    unsafe { calc(this, world_x, world_y) };
    let [world_x, world_y] = world;
    let Some(map) = world_map() else {
        return;
    };
    let tile = world_to_tile_ptr(map, [world_x, world_y, 0]);
    if tile == 0 {
        return;
    }
    let local = IVec3::new(world_x % 64, world_y % 64, 0);
    let slope = get_from_memory::<BFTile>(tile as *const BFTile).get_local_elevation(local);
    let height = slope.wrapping_add(get_from_memory::<i32>(tile + TILE_LEVEL).wrapping_shl(4));
    let screen = world_to_virtual(map, [world_x, world_y, height]);
    let screen_x = screen[0].wrapping_sub(get_from_memory(map + VIEW_X));
    let screen_y = screen[1].wrapping_sub(get_from_memory(map + VIEW_Y));

    let palette = if byte(word(this + ENTITY_TYPE) + TYPE_HAS_SHADOW_IMAGES) != 0 && byte(entity_type + TYPE_FORCE_SHADOW_BLACK) == 0 {
        graphics_palette(word(shadow_anim + ANIM_PALETTE))
    } else {
        unsafe { black_shadow_palette(mixer) }
    };
    unsafe {
        DRAW_BLENDED.original()(image as *const u32, canvas as *const u32, palette as *const _, screen_x, screen_y, byte(mixer + MIXER_FLIP) != 0, zoom, 0.25);
    }
}

/// `BFEntity::getUnderwaterSectionAnim` (`0x496a03`): the `under<dir>` animation for the current direction, when it has
/// the current frame.
unsafe fn underwater_section_anim(this: u32) -> u32 {
    let set = unsafe { companion_anim_set(this, UNDER_FORMAT_RVA) };
    if set == 0 {
        return 0;
    }
    let mixer = this + MIXER;
    let index = word(mixer + MIXER_ANIM_INDEX);
    let count = (word(set + SET_ANIMS_END).wrapping_sub(word(set + SET_ANIMS_BEGIN)) as i32 / ANIM_SIZE as i32) as u32;
    if index >= count {
        return 0;
    }
    let anim = word(set + SET_ANIMS_BEGIN) + index * ANIM_SIZE;
    gxmixer::ensure_loaded(&mut LiveOps, set, anim);
    let frames = (word(anim + ANIM_FRAMES_END).wrapping_sub(word(anim + ANIM_FRAMES_BEGIN)) as i32 >> 2) as u32;
    if unsafe { gxmixer::get_current_frame(mixer) } as u32 >= frames {
        return 0;
    }
    anim
}

/// `BFEntity::drawUnderwaterSection(canvas, x, y, zoom, tint)` (`0x496b99`); `x` and `y` are unused.
pub(crate) unsafe fn draw_underwater_section(this: u32, canvas: u32, zoom: i32, tint: u32) {
    if byte(this + VISIBLE) == 0 || byte(word(this + ENTITY_TYPE) + TYPE_HAS_UNDERWATER_SECTION) == 0 {
        return;
    }
    let anim = unsafe { underwater_section_anim(this) };
    if anim == 0 {
        return;
    }
    let mixer = this + MIXER;
    let current = unsafe { gxmixer::get_current_frame(mixer) } as u32;
    let image = word(anim + ANIM_FRAMES_BEGIN).wrapping_add(current.wrapping_mul(4));
    if image == 0 {
        return;
    }
    let Some(map) = world_map() else {
        return;
    };
    let screen = world_to_virtual(map, get_from_memory(this + POSITION));
    let x = screen[0].wrapping_sub(get_from_memory(map + VIEW_X));
    let y = screen[1].wrapping_sub(get_from_memory(map + VIEW_Y));
    let palette = graphics_palette(word(anim + ANIM_PALETTE));
    if word(image) != 0 {
        unsafe { LLE_DRAW.original()(image, canvas, palette, x, y, byte(mixer + MIXER_FLIP) as u32, zoom, tint) };
    }
}

/// `value` scaled for the view's zoom: multiplied when zoomed in, divided when zoomed out past `-1`.
fn scale_for_zoom(value: i32, zoom: i32) -> i32 {
    if zoom > 1 {
        value.wrapping_mul(zoom)
    } else if zoom < -1 {
        value.wrapping_div(zoom).wrapping_neg()
    } else {
        value
    }
}

/// `BFEntity::drawSelectionGraphic(canvas, x, y, zoom, mixer)` (`0x4ed85d`): `mixer` is the entity's sprite.
pub(crate) unsafe fn draw_selection_graphic(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, sprite: u32) {
    let footprint: unsafe extern "thiscall" fn(u32, *mut u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_FOOTPRINT) };
    let mut size = [0u32; 3];
    let size = unsafe { footprint(this, size.as_mut_ptr(), 0) };
    let (width, depth) = (get_from_memory::<i32>(size), get_from_memory::<i32>(size + 4));
    let selection = module_address(if width <= 1 && depth <= 1 {
        SELECTION_SMALL_RVA
    } else if width > 4 || depth > 4 {
        SELECTION_LARGE_RVA
    } else {
        SELECTION_MEDIUM_RVA
    });

    let (mut offset_x, mut offset_y) = (0i32, 0i32);
    let set = gxmixer::get_anim_set(selection);
    if set != 0 && word(set + SET_ANIMS_BEGIN) != word(set + SET_ANIMS_END) {
        let anim = unsafe { gxmixer::get_anim(sprite) };
        save_to_memory::<[u32; 3]>(selection + MIXER_SCREEN, get_from_memory(sprite + MIXER_SCREEN));
        let mut frame = 0;
        if anim != 0 && byte(anim + ANIM_COUNT_BYTE) != 0 {
            frame = word(anim + ANIM_FRAMES_END).wrapping_sub(4);
        }
        if frame == 0 {
            frame = unsafe { GET_LLE.original()(sprite as *const u32) } as u32;
        }
        if frame != 0 {
            let image = word(frame);
            offset_x = i32::from(unaligned::<i16>(image + 6)) / 4;
            let own = unsafe { GET_LLE.original()(selection as *const u32) } as u32;
            let width = if own == 0 { 0 } else { i32::from(unaligned::<u16>(word(own)) & 0x7fff) >> 1 };
            offset_y = i32::from(unaligned::<i16>(image + 4)) + width + 5;
        }
        offset_x = scale_for_zoom(offset_x, zoom);
        offset_y = scale_for_zoom(offset_y, zoom);
        let now = unsafe { GetTickCount() };
        let clock = module_address(SELECTION_CLOCK_RVA);
        let last = word(clock);
        if last != u32::MAX {
            unsafe { gxmixer::update(selection, now.wrapping_sub(last) as i32, 0) };
        }
        save_to_memory(clock, now);
    }
    unsafe {
        MIXER_DRAW.original()(selection as *const u32, canvas as *const u32, x.wrapping_add(offset_x), y.wrapping_add(offset_y), zoom, std::ptr::null());
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(VF_RETURN1_0)]
    unsafe extern "thiscall" fn init_after_load_detour(_this: *const u32, _version: u32) -> u8 {
        init_after_load()
    }

    #[detour(REPLACE_COLORS)]
    unsafe extern "thiscall" fn replace_colors_detour(this: *const u32, mixer: *const u32) {
        unsafe { replace_colors(this as u32, mixer as u32) }
    }

    #[detour(DRAW_0)]
    unsafe extern "thiscall" fn draw_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(DRAW_1)]
    unsafe extern "thiscall" fn draw_blended_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, alpha: f32) {
        unsafe { draw_blended(this as u32, canvas as u32, x, y, zoom, alpha) }
    }

    #[detour(DRAW_SHADOW)]
    unsafe extern "thiscall" fn draw_shadow_detour(this: *const u32, canvas: *const u32, _x: i32, _y: i32, zoom: i32, _tint: *const u32) {
        unsafe { draw_shadow(this as u32, canvas as u32, zoom) }
    }

    #[detour(DRAW_UNDERWATER_SECTION)]
    unsafe extern "thiscall" fn draw_underwater_section_detour(this: *const u32, canvas: *const u32, _x: i32, _y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw_underwater_section(this as u32, canvas as u32, zoom, tint as u32) }
    }

    #[detour(DRAW_SELECTION_GRAPHIC)]
    unsafe extern "thiscall" fn draw_selection_graphic_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, sprite: *const u32) {
        unsafe { draw_selection_graphic(this as u32, canvas as u32, x, y, zoom, sprite as u32) }
    }

}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity draw detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_directory_is_the_second_to_last_component() {
        assert_eq!(parent_directory(b"animals/lion/m/stand"), Some(&b"m"[..]));
        assert_eq!(parent_directory(b"a/b/c"), Some(&b"b"[..]));
        assert_eq!(parent_directory(b"a//c"), Some(&b""[..]));
        assert_eq!(parent_directory(b"a/c"), None);
        assert_eq!(parent_directory(b"abc"), None);
    }

    #[test]
    fn zoom_scaling_divides_toward_zero_when_zoomed_out() {
        assert_eq!(scale_for_zoom(7, 0), 7);
        assert_eq!(scale_for_zoom(7, -1), 7);
        assert_eq!(scale_for_zoom(7, 2), 14);
        assert_eq!(scale_for_zoom(7, -2), 3);
        assert_eq!(scale_for_zoom(-7, -2), -3);
    }
}
