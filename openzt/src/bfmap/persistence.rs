//! The map's tile array as a whole: clearing it (`BFMap::clear`) and its part of a save (`BFMap::save` and
//! `BFMap::load`). The per-tile work is in [`crate::bftile`].
//!
//! ## Differences from vanilla
//! Vanilla faults on a map with a size but no tiles; the port does nothing for it.

use openzt_detour::generated::bfmap::{CLEAR, LOAD, SAVE};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bftile::{self, TILE_SIZE},
    util::get_from_memory,
};

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

/// Every tile of the array, row by row.
pub(super) fn tiles(map: u32) -> impl Iterator<Item = u32> {
    let count = get_from_memory::<i32>(map + MAP_HEIGHT).wrapping_mul(get_from_memory(map + MAP_WIDTH));
    let first: u32 = get_from_memory(map + MAP_TILES);
    let count = if first == 0 { 0 } else { count.max(0) as u32 };
    (0..count).map(move |index| first + index * TILE_SIZE)
}

/// `BFMap::clear` (`0x004c6b83`): clears every tile.
pub(crate) fn clear(map: u32) {
    tiles(map).for_each(bftile::clear);
}

/// `BFMap::save` (`0x00479a1a`): saves every tile, carrying on past a failed one.
pub(crate) fn save(map: u32, file: *const u32) -> bool {
    tiles(map).fold(true, |saved, tile| bftile::save(tile, file) & saved)
}

/// `BFMap::load` (`0x004c8782`): loads every tile, carrying on past a failed one.
pub(crate) fn load(map: u32, file: *const u8) -> bool {
    tiles(map).fold(true, |loaded, tile| bftile::load(tile, file) & loaded)
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn clear_detour(this: *const u32) {
        clear(this as u32);
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        save(this as u32, file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u8, _version: u32) -> bool {
        load(this as u32, file)
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfmap persistence detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
