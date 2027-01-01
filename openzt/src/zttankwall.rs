//! `ZTTankWall`, the `ZTFence` subclass behind the walls, corners and gates of a tank exhibit. An instance is `0x474`
//! bytes: a `ZTFence` (`0x178` bytes) plus seven `GXMixer`s and the fields below. It is still read and written by
//! un-ported vanilla code, so it keeps vanilla's layout.
//!
//! ## Entity fields
//! - `+0x178`, `+0x1e0`, `+0x248`, `+0x2b0`: the four wall mixers, in the order `updateAnimation` runs them: bottom,
//!   middle, top and top-back (the sloped or plain cap).
//! - `+0x318`, `+0x380`: the ladder and platform mixers; only a gate (a type whose name starts with `g`) fills them.
//! - `+0x3e8`: the portal mixer.
//! - `+0x3c0` (the platform mixer's `+0x40`): its virtual position, set by `setImages` for a gate.
//! - `+0x450` is a portal; `+0x451` the portal is open; `+0x452` the portal is animating; `+0x454` the wall height;
//!   `+0x458`/`+0x45c`/`+0x460` the begin, end and capacity of a vector of `0x10`-byte draw records
//!   `{x, y, z, GXMixer*}` that `draw` reads; `+0x464` the wall has a height; `+0x465` read by `draw`; `+0x466` a combined
//!   connector; `+0x468` the edge variant (`0` left, `1` right, `2` middle, `3` both); `+0x46c` and `+0x470` the portal's
//!   close and open `SNDSound`s, made on first use.
//!
//! ## Behaviour
//! - `setLeftEdgeFence`/`setRightEdgeFence`/`setMiddleFence`/`setBothEdgesFence` store the variant, look up the four
//!   animations of that variant (the combined connector uses a different top-back and top) and make each the whole base of
//!   its mixer, then `setGateMixers` and `updateMixerFacing`.
//! - `setImages` rebuilds the draw records for the wall height: one record per tile of height, each pointing at the mixer
//!   that draws it (bottom, middles, top, then the portal's mixer when it is a portal; a gate also gets ladder records).
//!   The vector's storage comes from vanilla, so every record is added through vanilla's own `push_back`.
//! - `setIsPortal` and `setIsOpenPortal` change the portal state and its animation; opening or closing may start the
//!   matching sound. The vanilla pairing is as it reads: setting the portal open plays the *close* sound's slot.
//! - `draw` walks the draw records; `drawPlatform` draws a gate's platform mixer over them.
//!
//! ## Differences from vanilla
//! - A missing entity type is read as "not a gate" where vanilla dereferences it; the edge setters and `setImages` do
//!   nothing without a type.
//! - A sound slot that cannot be made (the allocation failed) is left alone where vanilla calls through null.
//! - With no world map `draw` draws no records, where vanilla faults.

use std::ffi::CStr;

use openzt_detour::{
    generated::{
        bfentitytype::FIND_ANIM,
        gxmixer::DRAW as MIXER_DRAW,
        standalone::OPERATOR_DELETE,
        zttankexhibit::UPDATE_TANK_INFO,
        zttankwall::{
            CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, DRAW, DRAW_PLATFORM, IS_OPEN_PORTAL, IS_PORTAL, LOAD, MORPH, SAVE, SET_BOTH_EDGES_FENCE, SET_GATE_MIXERS, SET_IMAGES, SET_IS_COMBINED_CONNECTOR, SET_IS_OPEN_PORTAL,
            SET_IS_PORTAL, SET_LEFT_EDGE_FENCE, SET_MIDDLE_FENCE, SET_PORTAL_ANIMATION, SET_RIGHT_EDGE_FENCE, SET_WALL_HEIGHT, START_PORTAL_CLOSE_SOUND, START_PORTAL_OPEN_SOUND, UPDATE_ANIMATION,
            UPDATE_MIXER_FACING, VALIDATE_POSITION,
        },
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        destroy_mixer,
        geometry::{get_tile, world_manager, world_map},
        ENTITY_TYPE, POSITION, ROTATION,
    },
    globals::get_module_base,
    gxmixer,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    ztbuilding::{
        lifecycle::{app_byte, new_sound},
        tick::with_link_entry,
    },
    ztfence, ztscenery,
};

pub(crate) const VTABLE_ZTTANKWALL: u32 = 0x0062_dbc0;
pub(crate) const ZTTANKWALL_SIZE: usize = 0x474;

/// The vanilla layout of a `ZTTankWall`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTTankWallLayout {
    fence: crate::ztfence::ZTFenceLayout,
    pub mixer_bottom: [u8; 0x68],
    pub mixer_middle: [u8; 0x68],
    pub mixer_top: [u8; 0x68],
    pub mixer_top_back: [u8; 0x68],
    pub mixer_ladder: [u8; 0x68],
    pub mixer_platform: [u8; 0x68],
    pub mixer_portal: [u8; 0x68],
    pub is_portal: u8,
    pub portal_open: u8,
    pub portal_animating: u8,
    _gap_453: [u8; 0x1],
    pub wall_height: u32,
    pub draw_records: [u32; 3],
    pub has_height: u8,
    pub unknown_465: u8,
    pub combined_connector: u8,
    _gap_467: [u8; 0x1],
    pub edge_variant: u32,
    pub close_sound: u32,
    pub open_sound: u32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTTankWallLayout>() == 0x474);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_bottom) == 0x178);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_middle) == 0x1e0);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_top) == 0x248);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_top_back) == 0x2b0);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_ladder) == 0x318);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_platform) == 0x380);
    assert!(std::mem::offset_of!(ZTTankWallLayout, mixer_portal) == 0x3e8);
    assert!(std::mem::offset_of!(ZTTankWallLayout, is_portal) == 0x450);
    assert!(std::mem::offset_of!(ZTTankWallLayout, portal_open) == 0x451);
    assert!(std::mem::offset_of!(ZTTankWallLayout, portal_animating) == 0x452);
    assert!(std::mem::offset_of!(ZTTankWallLayout, wall_height) == 0x454);
    assert!(std::mem::offset_of!(ZTTankWallLayout, draw_records) == 0x458);
    assert!(std::mem::offset_of!(ZTTankWallLayout, has_height) == 0x464);
    assert!(std::mem::offset_of!(ZTTankWallLayout, unknown_465) == 0x465);
    assert!(std::mem::offset_of!(ZTTankWallLayout, combined_connector) == 0x466);
    assert!(std::mem::offset_of!(ZTTankWallLayout, edge_variant) == 0x468);
    assert!(std::mem::offset_of!(ZTTankWallLayout, close_sound) == 0x46c);
    assert!(std::mem::offset_of!(ZTTankWallLayout, open_sound) == 0x470);
};

/// The seven mixers, in construction order, and what each draws.
pub(crate) const MIXER_BOTTOM: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_bottom) as u32;
pub(crate) const MIXER_MIDDLE: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_middle) as u32;
pub(crate) const MIXER_TOP: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_top) as u32;
pub(crate) const MIXER_TOP_BACK: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_top_back) as u32;
pub(crate) const MIXER_LADDER: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_ladder) as u32;
pub(crate) const MIXER_PLATFORM: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_platform) as u32;
pub(crate) const MIXER_PORTAL: u32 = std::mem::offset_of!(ZTTankWallLayout, mixer_portal) as u32;
const MIXERS: [u32; 7] = [MIXER_BOTTOM, MIXER_MIDDLE, MIXER_TOP, MIXER_TOP_BACK, MIXER_LADDER, MIXER_PLATFORM, MIXER_PORTAL];
/// A mixer's virtual position (three words).
const MIXER_VIRTUAL_POSITION: u32 = 0x40;
const PLATFORM_VIRTUAL_POSITION: u32 = MIXER_PLATFORM + MIXER_VIRTUAL_POSITION;
/// A mixer's "animation ended" flag.
const MIXER_ANIMATION_ENDED: u32 = 0x61;

pub(crate) const IS_PORTAL_FIELD: u32 = std::mem::offset_of!(ZTTankWallLayout, is_portal) as u32;
pub(crate) const PORTAL_OPEN: u32 = std::mem::offset_of!(ZTTankWallLayout, portal_open) as u32;
pub(crate) const PORTAL_ANIMATING: u32 = std::mem::offset_of!(ZTTankWallLayout, portal_animating) as u32;
pub(crate) const WALL_HEIGHT: u32 = std::mem::offset_of!(ZTTankWallLayout, wall_height) as u32;
pub(crate) const DRAW_BEGIN: u32 = std::mem::offset_of!(ZTTankWallLayout, draw_records) as u32;
pub(crate) const DRAW_END: u32 = std::mem::offset_of!(ZTTankWallLayout, draw_records) as u32 + 4;
pub(crate) const DRAW_CAPACITY: u32 = std::mem::offset_of!(ZTTankWallLayout, draw_records) as u32 + 8;
pub(crate) const HAS_HEIGHT: u32 = std::mem::offset_of!(ZTTankWallLayout, has_height) as u32;
pub(crate) const FLAG_465: u32 = std::mem::offset_of!(ZTTankWallLayout, unknown_465) as u32;
pub(crate) const COMBINED_CONNECTOR: u32 = std::mem::offset_of!(ZTTankWallLayout, combined_connector) as u32;
pub(crate) const EDGE_VARIANT: u32 = std::mem::offset_of!(ZTTankWallLayout, edge_variant) as u32;
pub(crate) const CLOSE_SOUND: u32 = std::mem::offset_of!(ZTTankWallLayout, close_sound) as u32;
pub(crate) const OPEN_SOUND: u32 = std::mem::offset_of!(ZTTankWallLayout, open_sound) as u32;
/// A draw record is a position followed by its mixer.
const DRAW_RECORD_MIXER: u32 = 0xc;
const DRAW_RECORD_SIZE: u32 = 0x10;

const DRAWN_WORD: u32 = 0x130;
const VISIBLE: u32 = crate::bfentity::VISIBLE;
const DRAW_SELECTION: u32 = 0x145;

const VARIANT_LEFT: u32 = 0;
const VARIANT_RIGHT: u32 = 1;
const VARIANT_MIDDLE: u32 = 2;
const VARIANT_BOTH: u32 = 3;

const VTABLE_DRAW_SELECTION_GRAPHIC: u32 = 0x5c;
const VTABLE_REPLACE_COLORS: u32 = 0xd4;
const VTABLE_DIR_TO_SET: u32 = 0x80;
const VTABLE_VALIDATE_POSITION: u32 = 0x84;
const VTABLE_IS_PORTAL: u32 = 0x144;
/// The habitat's `+0x20` slot, which answers whether it is a tank.
const HABITAT_VTABLE_IS_TANK: u32 = 0x20;

const VIRTUAL_POSITION: u32 = 0xb4;
const TILE_HEIGHT: i32 = 0x10;
/// The portal opening replaces this many of the topmost middle sections of the wall.
const PORTAL_OPENING: i32 = 4;

const APP_LOADING_BYTE: u32 = 0x441;
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;
const SOUND_VTABLE_ACQUIRE: u32 = 0x10;
const SOUND_SLOT_DELETE: u32 = 0x0;
const SOUND_SLOT_VALID: u32 = 0x14;
const SOUND_SLOT_PLAY: u32 = 0x24;
const SOUND_SLOT_SET_VOLUME: u32 = 0x40;
const SOUND_SLOT_SET_ATTENUATION: u32 = 0x48;
const SOUND_SLOT_IS_PLAYING: u32 = 0x50;
const SOUND_SLOT_STOP: u32 = 0x60;

/// The portal sounds in the `ZTTankWallType`: the open sound's name and attenuation, then the close sound's.
const TYPE_OPEN_SOUND_NAME: u32 = 0x1b0;
const TYPE_OPEN_SOUND_ATTENUATION: u32 = 0x1c0;
const TYPE_CLOSE_SOUND_NAME: u32 = 0x1a4;
const TYPE_CLOSE_SOUND_ATTENUATION: u32 = 0x1bc;


fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

/// Whether the entity's type is a gate type: its name starts with `g`. A missing type is not.
fn is_gate(this: u32) -> bool {
    let entity_type = word(this + ENTITY_TYPE);
    entity_type != 0 && ztfence::is_gate_type(entity_type)
}

unsafe fn call_validate_position(this: u32, snap: bool) {
    let slot: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(this, VTABLE_VALIDATE_POSITION) };
    unsafe { slot(this, u32::from(snap)) };
}

unsafe fn call_slot_u32(object: u32, offset: u32, argument: u32) {
    let slot: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(object, offset) };
    unsafe { slot(object, argument) };
}

unsafe fn call_slot_bool(object: u32, offset: u32) -> bool {
    let slot: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(object, offset) };
    low_byte_bool(unsafe { slot(object) })
}

/// `ZTTankWall::isPortal` (`0x411134`).
pub(crate) unsafe fn is_portal(this: u32) -> u8 {
    byte(this + IS_PORTAL_FIELD)
}

/// `ZTTankWall::isOpenPortal` (`0x605b87`).
pub(crate) unsafe fn is_open_portal(this: u32) -> u8 {
    byte(this + PORTAL_OPEN)
}

/// Draws `mixer` through `GXMixer::draw`.
unsafe fn draw_mixer(mixer: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    unsafe { MIXER_DRAW.original()(mixer as *const u32, canvas as *const u32, x, y, zoom, tint as *const u8) };
}

/// The wall's `replaceColors` virtual for one of its mixers.
unsafe fn replace_colors(this: u32, mixer: u32) {
    unsafe { call_slot_u32(this, VTABLE_REPLACE_COLORS, mixer) };
}

/// `ZTTankWall::draw(canvas, x, y, zoom, tint)` (`0x492bd9`). A wall with no height draws as scenery. Otherwise each
/// draw record's mixer is moved to the record's position and drawn, then a gate's platform when `+0x465` is set, then
/// the selection graphic around the last mixer.
pub(crate) unsafe fn draw(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    if word(this + WALL_HEIGHT) == 0 {
        unsafe { ztscenery::draw(this, canvas, x, y, zoom, tint) };
        return;
    }
    if byte(this + VISIBLE) != 0 {
        let mut mixer = 0;
        if let Some(map) = world_map() {
            let mut record = word(this + DRAW_BEGIN);
            while record != word(this + DRAW_END) {
                mixer = word(record + DRAW_RECORD_MIXER);
                unsafe { replace_colors(this, mixer) };
                let virtual_position = crate::bfmap::world_to_virtual(map, get_from_memory(record));
                save_to_memory(mixer + MIXER_VIRTUAL_POSITION, virtual_position);
                unsafe { draw_mixer(mixer, canvas, x, y, zoom, tint) };
                record += DRAW_RECORD_SIZE;
            }
        }
        if byte(this + FLAG_465) != 0 && is_gate(this) {
            unsafe { draw_platform(this, canvas, x, y, zoom, tint) };
        }
        if byte(this + DRAW_SELECTION) != 0 && mixer != 0 {
            let selection: unsafe extern "thiscall" fn(u32, u32, i32, i32, i32, u32) = unsafe { virtual_method(this, VTABLE_DRAW_SELECTION_GRAPHIC) };
            unsafe { selection(this, canvas, x, y, zoom, mixer) };
        }
    }
    save_to_memory(this + DRAWN_WORD, 0u32);
}

/// `ZTTankWall::drawPlatform(canvas, x, y, zoom, tint)` (`0x495007`): the platform mixer of a gate that has a height.
pub(crate) unsafe fn draw_platform(this: u32, canvas: u32, x: i32, y: i32, zoom: i32, tint: u32) {
    if word(this + WALL_HEIGHT) == 0 || !is_gate(this) {
        return;
    }
    unsafe {
        replace_colors(this, this + MIXER_PLATFORM);
        draw_mixer(this + MIXER_PLATFORM, canvas, x, y, zoom, tint);
    }
}

/// `ZTTankWall::setIsPortal` (`0x5aa9ed`): a changed flag has the draw order recalculated; unless the app is loading a
/// save the portal is closed and not animating; the position is revalidated.
pub(crate) unsafe fn set_is_portal(this: u32, is_portal: bool) {
    if byte(this + IS_PORTAL_FIELD) == u8::from(is_portal) {
        return;
    }
    save_to_memory(this + IS_PORTAL_FIELD, u8::from(is_portal));
    unsafe {
        if world_manager() != 0 {
            crate::leaf_queries::set_needs_order_recalculate(1);
        }
        if app_byte(APP_LOADING_BYTE) == 0 {
            save_to_memory(this + PORTAL_OPEN, 0u8);
            save_to_memory(this + PORTAL_ANIMATING, 0u8);
        }
        call_validate_position(this, true);
    }
}

/// `ZTTankWall::setIsOpenPortal` (`0x59ea94`): a changed state starts animating towards the new one; when `play_sound`,
/// the sound slot for the change starts.
pub(crate) unsafe fn set_is_open_portal(this: u32, open: bool, play_sound: bool) {
    if byte(this + PORTAL_OPEN) == u8::from(open) {
        return;
    }
    save_to_memory(this + PORTAL_OPEN, u8::from(open));
    save_to_memory(this + PORTAL_ANIMATING, 1u8);
    unsafe {
        set_portal_animation(this, !open);
        if play_sound {
            if open {
                start_portal_close_sound(this);
            } else {
                start_portal_open_sound(this);
            }
        }
    }
}

/// `ZTTankWall::setIsCombinedConnector` (`0x458b9f`): a changed flag rebuilds the images for the edge variant and
/// revalidates the position.
pub(crate) unsafe fn set_is_combined_connector(this: u32, combined: bool) {
    if byte(this + COMBINED_CONNECTOR) == u8::from(combined) {
        return;
    }
    save_to_memory(this + COMBINED_CONNECTOR, u8::from(combined));
    unsafe {
        match word(this + EDGE_VARIANT) {
            VARIANT_BOTH => set_both_edges_fence(this),
            VARIANT_RIGHT => set_right_edge_fence(this),
            VARIANT_LEFT => set_left_edge_fence(this),
            _ => set_middle_fence(this),
        }
        call_validate_position(this, true);
    }
}

/// Makes `anim` (when there is one) the whole base of the mixer at `mixer_offset` and clears it. `flag` is the link's flag
/// byte.
unsafe fn set_mixer_base(this: u32, mixer_offset: u32, anim: u32, flag: u8) {
    if anim == 0 {
        return;
    }
    with_link_entry([anim, 0, u32::from(flag)], |links| unsafe {
        gxmixer::set_base(this + mixer_offset, links, true);
        gxmixer::total_clear(this + mixer_offset);
    });
}

unsafe fn find_anim(entity_type: u32, name: &CStr) -> u32 {
    unsafe { FIND_ANIM.hooked()(entity_type as *const u32, name.as_ptr()) as u32 }
}

/// `ZTTankWall::setGateMixers` (`0x458bc4`): a gate takes the type's `ladder` and `platform` animations.
pub(crate) unsafe fn set_gate_mixers(this: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 || !ztfence::is_gate_type(entity_type) {
        return;
    }
    unsafe {
        let ladder = find_anim(entity_type, c"ladder");
        let platform = find_anim(entity_type, c"platform");
        set_mixer_base(this, MIXER_LADDER, ladder, 0);
        set_mixer_base(this, MIXER_PLATFORM, platform, 0);
    }
}

/// The animation names of one edge variant: the plain and the combined-connector top-back and top, then bottom and middle.
struct EdgeAnimations {
    top_back: &'static CStr,
    top: &'static CStr,
    combined_top_back: &'static CStr,
    combined_top: &'static CStr,
    bottom: &'static CStr,
    middle: &'static CStr,
}

const LEFT_EDGE: EdgeAnimations = EdgeAnimations { top_back: c"tblidle", top: c"tlidle", combined_top_back: c"lcrlowsl", combined_top: c"lcrtopsl", bottom: c"blidle", middle: c"mlidle" };
const RIGHT_EDGE: EdgeAnimations = EdgeAnimations { top_back: c"tbridle", top: c"tridle", combined_top_back: c"rcrlowsl", combined_top: c"rcrtopsl", bottom: c"bridle", middle: c"mridle" };
const MIDDLE_EDGE: EdgeAnimations = EdgeAnimations { top_back: c"tbmidle", top: c"tmidle", combined_top_back: c"midlowsl", combined_top: c"midtopsl", bottom: c"bmidle", middle: c"mmidle" };
const BOTH_EDGES: EdgeAnimations = EdgeAnimations { top_back: c"idle", top: c"tlridle", combined_top_back: c"idlesl", combined_top: c"coltopsl", bottom: c"blridle", middle: c"mlridle" };

/// The body shared by the four edge setters: stores the variant, makes the variant's four animations the bases of the
/// wall mixers (the combined connector's top-back and top unless the type is a gate), then the gate mixers and facing.
unsafe fn set_edge_fence(this: u32, variant: u32, names: &EdgeAnimations) {
    save_to_memory(this + EDGE_VARIANT, variant);
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let combined = byte(this + COMBINED_CONNECTOR) != 0 && !ztfence::is_gate_type(entity_type);
        let (top_back_name, top_name) = if combined { (names.combined_top_back, names.combined_top) } else { (names.top_back, names.top) };
        let top_back = find_anim(entity_type, top_back_name);
        let top = find_anim(entity_type, top_name);
        let bottom = find_anim(entity_type, names.bottom);
        let middle = find_anim(entity_type, names.middle);
        set_mixer_base(this, MIXER_BOTTOM, bottom, 0);
        set_mixer_base(this, MIXER_MIDDLE, middle, 0);
        set_mixer_base(this, MIXER_TOP, top, 0);
        set_mixer_base(this, MIXER_TOP_BACK, top_back, 0);
        set_gate_mixers(this);
        update_mixer_facing(this);
    }
}

/// `ZTTankWall::setMiddleFence` (`0x459fdf`).
pub(crate) unsafe fn set_middle_fence(this: u32) {
    unsafe { set_edge_fence(this, VARIANT_MIDDLE, &MIDDLE_EDGE) }
}

/// `ZTTankWall::setRightEdgeFence` (`0x45a409`).
pub(crate) unsafe fn set_right_edge_fence(this: u32) {
    unsafe { set_edge_fence(this, VARIANT_RIGHT, &RIGHT_EDGE) }
}

/// `ZTTankWall::setLeftEdgeFence` (`0x45a833`).
pub(crate) unsafe fn set_left_edge_fence(this: u32) {
    unsafe { set_edge_fence(this, VARIANT_LEFT, &LEFT_EDGE) }
}

/// `ZTTankWall::setBothEdgesFence` (`0x45afed`).
pub(crate) unsafe fn set_both_edges_fence(this: u32) {
    unsafe { set_edge_fence(this, VARIANT_BOTH, &BOTH_EDGES) }
}

/// `ZTTankWall::setPortalAnimation` (`0x59f39e`): the type's `portal` animation, with `flag` as the link's flag byte,
/// becomes the base of the portal mixer; then the images are rebuilt.
pub(crate) unsafe fn set_portal_animation(this: u32, flag: bool) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type != 0 {
        unsafe {
            let anim = find_anim(entity_type, c"portal");
            set_mixer_base(this, MIXER_PORTAL, anim, u8::from(flag));
        }
    }
    unsafe { set_images(this) };
}

/// Adds one draw record to the end of the wall's record vector.
fn push_record(this: u32, record: [u32; 4]) {
    crate::std_vectors::record_push_back(this + DRAW_BEGIN, record.as_ptr() as u32);
}

/// `ZTTankWall::setImages` (`0x44a8b1`): empties the draw-record vector and refills it for the wall height. A wall of
/// height `1` is a single top-back record; a taller one is a bottom record, a middle record per tile of height between
/// (a portal leaves out its topmost three while it is a portal), a top record, and the portal mixer's record when it is a
/// portal. A gate then gets a ladder record per tile of height, a ladder record at the top and a final one a tile above
/// it, and the platform mixer's virtual position is taken from that last height.
pub(crate) unsafe fn set_images(this: u32) {
    let height = word(this + WALL_HEIGHT) as i32;
    if height == 0 {
        return;
    }
    unsafe {
        save_to_memory(this + DRAW_END, word(this + DRAW_BEGIN));
        let entity_type = word(this + ENTITY_TYPE);
        let gate = entity_type != 0 && ztfence::is_gate_type(entity_type);
        let [x, y, z]: [i32; 3] = get_from_memory(this + POSITION);
        let record = |height: i32, mixer: u32| [x as u32, y as u32, height as u32, this + mixer];
        let mut top = z;
        if height == 1 {
            push_record(this, record(z, MIXER_TOP_BACK));
        } else {
            push_record(this, record(z, MIXER_BOTTOM));
            let mut tile = 1;
            while tile < height - 1 {
                top = top.wrapping_add(TILE_HEIGHT);
                if !call_slot_bool(this, VTABLE_IS_PORTAL) || tile < height - PORTAL_OPENING {
                    push_record(this, record(top, MIXER_MIDDLE));
                }
                tile += 1;
            }
            top = top.wrapping_add(TILE_HEIGHT);
            push_record(this, record(top, MIXER_TOP));
            if byte(this + IS_PORTAL_FIELD) != 0 {
                push_record(this, record(top, MIXER_PORTAL));
            }
            if gate {
                let [x, y, z]: [i32; 3] = get_from_memory(this + POSITION);
                let mut rung = z;
                for _ in 0..height - 1 {
                    push_record(this, [x as u32, y as u32, rung as u32, this + MIXER_LADDER]);
                    rung = rung.wrapping_add(TILE_HEIGHT);
                }
            }
        }
        if !gate {
            return;
        }
        push_record(this, record(top, MIXER_LADDER));
        top = top.wrapping_add(TILE_HEIGHT);
        push_record(this, record(top, MIXER_LADDER));
        let Some(map) = world_map() else { return };
        let virtual_position = crate::bfmap::world_to_virtual(map, [x, y, top]);
        save_to_memory(this + PLATFORM_VIRTUAL_POSITION, virtual_position);
    }
}

/// `ZTTankWall::updateMixerFacing` (`0x44aadb`): each mixer takes the view of the entity's rotation that its own animation
/// set has (the wall mixers, a gate's ladder and platform, a portal's mixer).
pub(crate) unsafe fn update_mixer_facing(this: u32) {
    let rotation = word(this + ROTATION);
    let mut mirrored = 0u8;
    let mut face = |mixer_offset: u32| unsafe {
        let mixer = this + mixer_offset;
        let dir_to_set: unsafe extern "thiscall" fn(u32, u32, *mut u8, u32, u32) -> u32 = virtual_method(this, VTABLE_DIR_TO_SET);
        let view = dir_to_set(this, rotation, &mut mirrored, gxmixer::get_anim_set(mixer), 0);
        gxmixer::set_set(mixer, view, mirrored);
    };
    for mixer in [MIXER_BOTTOM, MIXER_TOP, MIXER_MIDDLE, MIXER_TOP_BACK] {
        face(mixer);
    }
    if is_gate(this) {
        face(MIXER_LADDER);
        face(MIXER_PLATFORM);
    }
    if byte(this + IS_PORTAL_FIELD) != 0 {
        face(MIXER_PORTAL);
    }
}

/// `ZTTankWall::setWallHeight` (`0x44ac6e`): stores the height and whether there is one, then rebuilds the images and the
/// facing.
pub(crate) unsafe fn set_wall_height(this: u32, height: i32) {
    save_to_memory(this + WALL_HEIGHT, height);
    save_to_memory(this + HAS_HEIGHT, u8::from(height != 0));
    unsafe {
        set_images(this);
        update_mixer_facing(this);
    }
}

/// `ZTTankWall::validatePosition` (`0x44ac9c`): `ZTFence::validatePosition`, the wall height again, the portal's
/// animation for its state (the state it is heading to while animating) and the facing.
pub(crate) unsafe fn validate_position(this: u32, snap: bool) {
    unsafe {
        ztfence::validate_position(this, snap);
        set_wall_height(this, word(this + WALL_HEIGHT) as i32);
        if byte(this + IS_PORTAL_FIELD) != 0 {
            let mut open = byte(this + PORTAL_OPEN);
            if byte(this + PORTAL_ANIMATING) != 0 {
                open = u8::from(open == 0);
            }
            set_portal_animation(this, open != 0);
        }
        update_mixer_facing(this);
    }
}

/// `ZTTankWall::updateAnimation` (`0x492cf2`): the fence's, then every mixer in use; a portal that is animating runs its
/// mixer stopping at the end, and when that has ended takes the animation for its settled state.
pub(crate) unsafe fn update_animation(this: u32, step: u32) {
    unsafe {
        ztfence::update_animation(this, step);
        for mixer in [MIXER_TOP, MIXER_MIDDLE, MIXER_BOTTOM, MIXER_TOP_BACK] {
            gxmixer::update(this + mixer, step as i32, 0);
        }
        if is_gate(this) {
            gxmixer::update(this + MIXER_LADDER, step as i32, 0);
            gxmixer::update(this + MIXER_PLATFORM, step as i32, 0);
        }
        if byte(this + PORTAL_ANIMATING) != 0 {
            gxmixer::update(this + MIXER_PORTAL, step as i32, 1);
            if byte(this + MIXER_PORTAL + MIXER_ANIMATION_ENDED) != 0 {
                save_to_memory(this + MIXER_PORTAL + MIXER_ANIMATION_ENDED, 0u8);
                save_to_memory(this + PORTAL_ANIMATING, 0u8);
                set_portal_animation(this, byte(this + PORTAL_OPEN) != 0);
            }
        }
    }
}

/// Starts the portal sound kept in `field`: made on first use, loaded by the sound manager when it holds nothing, then
/// played at the wall's position, silent at first. Needs a type and a sound manager.
unsafe fn start_portal_sound(this: u32, field: u32, name_offset: u32, attenuation_offset: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    let manager = word(base() + SOUND_MANAGER_RVA);
    if entity_type == 0 || manager == 0 {
        return;
    }
    unsafe {
        if word(this + field) == 0 {
            save_to_memory(this + field, new_sound());
        }
        let sound = word(this + field);
        if sound == 0 {
            return;
        }
        if !call_slot_bool(sound, SOUND_SLOT_VALID) {
            let acquire: unsafe extern "thiscall" fn(u32, u32, u32) = virtual_method(manager, SOUND_VTABLE_ACQUIRE);
            acquire(manager, sound, word(entity_type + name_offset));
        }
        let sound = word(this + field);
        if sound != 0 && call_slot_bool(sound, SOUND_SLOT_VALID) {
            call_slot_u32(sound, SOUND_SLOT_SET_ATTENUATION, word(entity_type + attenuation_offset));
            call_slot_u32(sound, SOUND_SLOT_SET_VOLUME, 0);
            call_slot_u32(sound, SOUND_SLOT_PLAY, this + VIRTUAL_POSITION);
        }
    }
}

/// `ZTTankWall::startPortalOpenSound` (`0x5a35e1`).
pub(crate) unsafe fn start_portal_open_sound(this: u32) {
    unsafe { start_portal_sound(this, OPEN_SOUND, TYPE_OPEN_SOUND_NAME, TYPE_OPEN_SOUND_ATTENUATION) }
}

/// `ZTTankWall::startPortalCloseSound` (`0x5a333b`).
pub(crate) unsafe fn start_portal_close_sound(this: u32) {
    unsafe { start_portal_sound(this, CLOSE_SOUND, TYPE_CLOSE_SOUND_NAME, TYPE_CLOSE_SOUND_ATTENUATION) }
}

/// `ZTTankWall::morph` (`0x4868a9`): `ZTFence::morph`; a wall with a height has the tank exhibit it belongs to, if it is
/// a tank, recompute its tank info.
pub(crate) unsafe fn morph(this: u32, new_type: u32, replace: bool) {
    unsafe {
        ztfence::morph(this, new_type, replace);
        if byte(this + HAS_HEIGHT) == 0 {
            return;
        }
        let habitat = ztscenery::habitat_at(get_tile(this));
        if habitat != 0 && call_slot_bool(habitat, HABITAT_VTABLE_IS_TANK) {
            UPDATE_TANK_INFO.hooked()(habitat as *const u32);
        }
    }
}

/// `ZTTankWall::ZTTankWall` (`0x45cd8d`): the `ZTFence` constructor, seven mixers and the wall's own fields cleared.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe {
        ztfence::construct(this, entity_type);
        for mixer in MIXERS {
            gxmixer::construct(this + mixer);
        }
    }
    for flag in [IS_PORTAL_FIELD, PORTAL_OPEN, PORTAL_ANIMATING, HAS_HEIGHT, FLAG_465, COMBINED_CONNECTOR] {
        save_to_memory(this + flag, 0u8);
    }
    for field in [WALL_HEIGHT, DRAW_BEGIN, DRAW_END, DRAW_CAPACITY, CLOSE_SOUND, OPEN_SOUND] {
        save_to_memory(this + field, 0u32);
    }
    save_to_memory(this, VTABLE_ZTTANKWALL);
}

/// Stops the sound in `field` when it is playing, deletes it through its vtable and forgets it.
unsafe fn release_sound(this: u32, field: u32) {
    let sound = word(this + field);
    if sound == 0 {
        return;
    }
    unsafe {
        if call_slot_bool(sound, SOUND_SLOT_IS_PLAYING) {
            let stop: unsafe extern "thiscall" fn(u32) = virtual_method(sound, SOUND_SLOT_STOP);
            stop(sound);
        }
        let sound = word(this + field);
        if sound != 0 {
            call_slot_u32(sound, SOUND_SLOT_DELETE, 1);
        }
    }
    save_to_memory(this + field, 0u32);
}

/// `ZTTankWall::~ZTTankWall` (`0x5ae7a0`): restores the vtable, releases the two portal sounds and the draw-record buffer,
/// tears the mixers down in reverse order, then runs the `ZTFence` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTTANKWALL);
    unsafe {
        release_sound(this, CLOSE_SOUND);
        release_sound(this, OPEN_SOUND);
        let (begin, capacity) = (word(this + DRAW_BEGIN), word(this + DRAW_CAPACITY));
        crate::std_vectors::free_records_16(begin, (capacity.wrapping_sub(begin) as i32) >> 4);
        for mixer in MIXERS.into_iter().rev() {
            destroy_mixer(this + mixer);
        }
        ztfence::destroy(this);
    }
}

/// `ZTTankWall::save` (`0x605b38`): the fence, then the portal and open flags; both flags are written whatever the
/// earlier writes returned.
pub(crate) unsafe fn save(this: u32, file: *const i8) -> bool {
    unsafe {
        let fence = ztfence::save(this, file);
        let portal = crate::bfscriptmgr::write_file_bytes((this + IS_PORTAL_FIELD) as *const u8, 1, file);
        let open = crate::bfscriptmgr::write_file_bytes((this + PORTAL_OPEN) as *const u8, 1, file);
        fence && portal && open
    }
}

/// `ZTTankWall::load` (`0x45ce3d`): the fence; from version `101` the portal and open flags, both read whatever the
/// earlier reads returned.
pub(crate) unsafe fn load(this: u32, file: *const u8, version: u32) -> bool {
    unsafe {
        let mut ok = ztfence::load(this, file, version);
        if version > 100 {
            let portal = crate::bfscriptmgr::read_file_bytes((this + IS_PORTAL_FIELD) as *mut u8, 1, file);
            let open = crate::bfscriptmgr::read_file_bytes((this + PORTAL_OPEN) as *mut u8, 1, file);
            ok = ok && portal && open;
        }
        ok
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(DRAW)]
    unsafe extern "thiscall" fn draw_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(DRAW_PLATFORM)]
    unsafe extern "thiscall" fn draw_platform_detour(this: *const u32, canvas: *const u32, x: i32, y: i32, zoom: i32, tint: *const u32) {
        unsafe { draw_platform(this as u32, canvas as u32, x, y, zoom, tint as u32) }
    }

    #[detour(IS_PORTAL)]
    unsafe extern "thiscall" fn is_portal_detour(this: *const u32) -> u8 {
        unsafe { is_portal(this as u32) }
    }

    #[detour(IS_OPEN_PORTAL)]
    unsafe extern "thiscall" fn is_open_portal_detour(this: *const u32) -> u8 {
        unsafe { is_open_portal(this as u32) }
    }

    #[detour(SET_IS_PORTAL)]
    unsafe extern "thiscall" fn set_is_portal_detour(this: *const u32, is_portal: bool) {
        unsafe { set_is_portal(this as u32, is_portal) }
    }

    #[detour(SET_IS_OPEN_PORTAL)]
    unsafe extern "thiscall" fn set_is_open_portal_detour(this: *const u32, open: bool, play_sound: bool) {
        #[cfg(feature = "reimplementation-tests")]
        if crate::reimplementation_tests::portal_dispatch_recorder::record(this as u32, open, play_sound) {
            return;
        }
        unsafe { set_is_open_portal(this as u32, open, play_sound) }
    }

    #[detour(SET_IS_COMBINED_CONNECTOR)]
    unsafe extern "thiscall" fn set_is_combined_connector_detour(this: *const u32, combined: bool) {
        unsafe { set_is_combined_connector(this as u32, combined) }
    }

    #[detour(SET_GATE_MIXERS)]
    unsafe extern "thiscall" fn set_gate_mixers_detour(this: *const u32) {
        unsafe { set_gate_mixers(this as u32) }
    }

    #[detour(SET_MIDDLE_FENCE)]
    unsafe extern "thiscall" fn set_middle_fence_detour(this: *const u32) {
        unsafe { set_middle_fence(this as u32) }
    }

    #[detour(SET_RIGHT_EDGE_FENCE)]
    unsafe extern "thiscall" fn set_right_edge_fence_detour(this: *const u32) {
        unsafe { set_right_edge_fence(this as u32) }
    }

    #[detour(SET_LEFT_EDGE_FENCE)]
    unsafe extern "thiscall" fn set_left_edge_fence_detour(this: *const u32) {
        unsafe { set_left_edge_fence(this as u32) }
    }

    #[detour(SET_BOTH_EDGES_FENCE)]
    unsafe extern "thiscall" fn set_both_edges_fence_detour(this: *const u32) {
        unsafe { set_both_edges_fence(this as u32) }
    }

    #[detour(SET_PORTAL_ANIMATION)]
    unsafe extern "thiscall" fn set_portal_animation_detour(this: *const u32, flag: bool) {
        unsafe { set_portal_animation(this as u32, flag) }
    }

    #[detour(SET_IMAGES)]
    unsafe extern "thiscall" fn set_images_detour(this: *const u32) {
        unsafe { set_images(this as u32) }
    }

    #[detour(UPDATE_MIXER_FACING)]
    unsafe extern "thiscall" fn update_mixer_facing_detour(this: *const u32) {
        unsafe { update_mixer_facing(this as u32) }
    }

    #[detour(SET_WALL_HEIGHT)]
    unsafe extern "thiscall" fn set_wall_height_detour(this: *const u32, height: i32) {
        unsafe { set_wall_height(this as u32, height) }
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position_detour(this: *const u32, snap: bool) {
        unsafe { validate_position(this as u32, snap) }
    }

    #[detour(UPDATE_ANIMATION)]
    unsafe extern "thiscall" fn update_animation_detour(this: *const u32, step: u32) {
        unsafe { update_animation(this as u32, step) }
    }

    #[detour(START_PORTAL_OPEN_SOUND)]
    unsafe extern "thiscall" fn start_portal_open_sound_detour(this: *const u32) {
        unsafe { start_portal_open_sound(this as u32) }
    }

    #[detour(START_PORTAL_CLOSE_SOUND)]
    unsafe extern "thiscall" fn start_portal_close_sound_detour(this: *const u32) {
        unsafe { start_portal_close_sound(this as u32) }
    }

    #[detour(MORPH)]
    unsafe extern "thiscall" fn morph_detour(this: *const u32, new_type: *const u32, replace: bool) {
        unsafe { morph(this as u32, new_type as u32, replace) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: i32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load(this as u32, file as *const u8, version) }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn is_portal(this: u32) -> u8 {
            unsafe { super::IS_PORTAL_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn is_open_portal(this: u32) -> u8 {
            unsafe { super::IS_OPEN_PORTAL_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_is_portal(this: u32, is_portal: bool) {
            unsafe { super::SET_IS_PORTAL_DETOUR.call(this as *const u32, is_portal) }
        }
        pub(crate) fn set_is_open_portal(this: u32, open: bool, play_sound: bool) {
            unsafe { super::SET_IS_OPEN_PORTAL_DETOUR.call(this as *const u32, open, play_sound) }
        }
        pub(crate) fn set_is_combined_connector(this: u32, combined: bool) {
            unsafe { super::SET_IS_COMBINED_CONNECTOR_DETOUR.call(this as *const u32, combined) }
        }
        pub(crate) fn set_gate_mixers(this: u32) {
            unsafe { super::SET_GATE_MIXERS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_middle_fence(this: u32) {
            unsafe { super::SET_MIDDLE_FENCE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_right_edge_fence(this: u32) {
            unsafe { super::SET_RIGHT_EDGE_FENCE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_left_edge_fence(this: u32) {
            unsafe { super::SET_LEFT_EDGE_FENCE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_both_edges_fence(this: u32) {
            unsafe { super::SET_BOTH_EDGES_FENCE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_portal_animation(this: u32, flag: bool) {
            unsafe { super::SET_PORTAL_ANIMATION_DETOUR.call(this as *const u32, flag) }
        }
        pub(crate) fn set_images(this: u32) {
            unsafe { super::SET_IMAGES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn update_mixer_facing(this: u32) {
            unsafe { super::UPDATE_MIXER_FACING_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_wall_height(this: u32, height: i32) {
            unsafe { super::SET_WALL_HEIGHT_DETOUR.call(this as *const u32, height) }
        }
        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const u32, snap) }
        }
        pub(crate) fn update_animation(this: u32, step: u32) {
            unsafe { super::UPDATE_ANIMATION_DETOUR.call(this as *const u32, step) }
        }
        pub(crate) fn start_portal_open_sound(this: u32) {
            unsafe { super::START_PORTAL_OPEN_SOUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn start_portal_close_sound(this: u32) {
            unsafe { super::START_PORTAL_CLOSE_SOUND_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn morph(this: u32, new_type: u32, replace: bool) {
            unsafe { super::MORPH_DETOUR.call(this as *const u32, new_type as *const u32, replace) }
        }
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as i32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn save(this: u32, file: *const i8) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const u32, file as *const u32) }
        }
        pub(crate) fn load(this: u32, file: *const u8, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const u32, file as *const u32, version) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise zttankwall detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
