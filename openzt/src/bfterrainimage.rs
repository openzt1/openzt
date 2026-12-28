//! `BFTerrainImage`'s size pass: the screen rectangle covering every image a terrain cell is drawn from.
//!
//! ## Layout read here
//! `+0x0..+0xc` a `vector` of 12-byte overlays `{image, y, x}`, `+0xc`, `+0x14` and `+0x18` images drawn at `(32, 32)`,
//! `+0x1c..+0x2c` the result `[top, left, bottom, right]`. An image's `+0x14` points at its header: width (low 15 bits),
//! height, then the signed `x` and `y` of its origin, all 16-bit.

use openzt_detour::generated::bfterrainimage::COMPUTE_IMAGE_SIZE;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::util::{get_from_memory, save_to_memory};

const OVERLAYS_BEGIN: u32 = 0x0;
const OVERLAYS_END: u32 = 0x4;
const OVERLAY_SIZE: i32 = 0xc;
const BASE_IMAGE: u32 = 0xc;
const EXTRA_IMAGES: [u32; 2] = [0x14, 0x18];
const BOUNDS: u32 = 0x1c;
const IMAGE_HEADER: u32 = 0x14;
/// Where the images that are not overlays are anchored.
const CELL_ANCHOR: i32 = 0x20;

struct Bounds {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
}

impl Bounds {
    fn include(&mut self, image: u32, y: i32, x: i32) {
        let header: u32 = get_from_memory(image + IMAGE_HEADER);
        let width = i32::from(get_from_memory::<u16>(header) & 0x7fff);
        let height = i32::from(get_from_memory::<u16>(header + 2));
        let origin_x = i32::from(get_from_memory::<i16>(header + 4));
        let origin_y = i32::from(get_from_memory::<i16>(header + 6));
        self.top = self.top.min(y.wrapping_sub(origin_y));
        self.left = self.left.min(x.wrapping_sub(origin_x));
        self.bottom = self.bottom.max((height - origin_y).wrapping_add(y));
        self.right = self.right.max((width - origin_x).wrapping_add(x));
    }
}

/// `BFTerrainImage::computeImageSize` (`0x004aee5a`). With nothing to draw the rectangle is left inside out
/// (`[MAX, MAX, MIN, MIN]`).
pub(crate) fn compute_image_size(this: u32) {
    let mut bounds = Bounds { top: i32::MAX, left: i32::MAX, bottom: i32::MIN, right: i32::MIN };
    let base: u32 = get_from_memory(this + BASE_IMAGE);
    if base != 0 {
        bounds.include(base, CELL_ANCHOR, CELL_ANCHOR);
    }
    let begin: u32 = get_from_memory(this + OVERLAYS_BEGIN);
    let count = get_from_memory::<u32>(this + OVERLAYS_END).wrapping_sub(begin) as i32 / OVERLAY_SIZE;
    for index in 0..count as u32 {
        let overlay = begin + index * OVERLAY_SIZE as u32;
        let image: u32 = get_from_memory(overlay);
        if image != 0 {
            bounds.include(image, get_from_memory(overlay + 4), get_from_memory(overlay + 8));
        }
    }
    for offset in EXTRA_IMAGES {
        let image: u32 = get_from_memory(this + offset);
        if image != 0 {
            bounds.include(image, CELL_ANCHOR, CELL_ANCHOR);
        }
    }
    save_to_memory(this + BOUNDS, [bounds.top, bounds.left, bounds.bottom, bounds.right]);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(COMPUTE_IMAGE_SIZE)]
    unsafe extern "thiscall" fn compute_image_size_detour(this: *const std::ffi::c_void) {
        compute_image_size(this as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfterrainimage detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
