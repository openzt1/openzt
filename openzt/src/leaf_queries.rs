//! Small vanilla functions that only read: a field of one object, a global, or a short list. Each is a leaf, so the Rust
//! version is the single implementation and the detour makes vanilla's own callers use it too.
//!
//! - `ZTMapView::isUndoing` (`0x0041749d`) and `ZTMapView::hasUndoAction` (`0x00458b5f`)
//! - `ZTApp::getWorldMgr` (`0x00446429`)
//! - `BFApp::getInstalledExpansion` (`0x004ab32c`)
//! - `ZTSpecies::isSpecialDummySpecies` (`0x00446ce1`)
//! - `ZTStaff::isInvalidTile` (`0x004167a9`)
//! - `tileWithinAVA` (`0x0044ed0c`)

use crate::{
    globals::{get_module_base, globals},
    util::get_from_memory,
    vanilla_list,
    zthabitat::support::RVA_CURRENT_SPECIES_ID_STASH,
    ztstaff::staff_offsets::{SKIP_TILES_BEGIN, SKIP_TILES_END},
};
use openzt_detour::generated::{
    bfapp::GET_INSTALLED_EXPANSION, standalone::TILE_WITHIN_AVA, ztapp::GET_WORLD_MGR, ztmapview::{HAS_UNDO_ACTION, IS_UNDOING},
    ztspecies::IS_SPECIAL_DUMMY_SPECIES, ztstaff::IS_INVALID_TILE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

/// `ZTMapView` byte that is set while an undo is being applied.
const MAP_VIEW_UNDOING_OFFSET: u32 = 0x378;
/// `ZTMapView` pointer to the sentinel of the undo-record list. Each node is `{next +0x0, previous +0x4, kind +0x8, target +0xc}`.
const MAP_VIEW_UNDO_LIST_OFFSET: u32 = 0x37c;
/// `ZTMapView` byte that hides the terrain undo records ([`UNDO_KIND_TERRAIN`]) while it is set.
const MAP_VIEW_TERRAIN_UNDO_HIDDEN_OFFSET: u32 = 0x380;
const UNDO_RECORD_KIND_OFFSET: u32 = 0x8;
const UNDO_RECORD_TARGET_OFFSET: u32 = 0xc;
/// The record kind `hasUndoAction` treats specially.
const UNDO_KIND_TERRAIN: i32 = 3;

/// `BFApp` word whose bits mark the installed expansions.
const APP_INSTALLED_EXPANSIONS_OFFSET: u32 = 0x444;

/// `ZTSpeciesType` species id.
const SPECIES_ID_OFFSET: u32 = 0x1ec;

/// `BFTile` position fields.
const TILE_X_OFFSET: u32 = 0x34;
const TILE_Y_OFFSET: u32 = 0x38;
/// A habitat cell holds eight viewing-area pointers from `+0x4`; the first dword of each is its owning habitat.
const CELL_VIEWING_AREAS_OFFSET: u32 = 0x4;
const CELL_VIEWING_AREA_COUNT: u32 = 8;

/// `ZTMapView::isUndoing`: the byte at `+0x378`, which vanilla leaves in `AL`.
pub(crate) fn is_undoing(map_view: u32) -> u8 {
    get_from_memory(map_view + MAP_VIEW_UNDOING_OFFSET)
}

/// `ZTMapView::hasUndoAction`: whether the undo list holds a record of `kind` (for `target` when it is non-zero). The
/// terrain kind is skipped while the map view hides terrain undo records.
pub(crate) fn has_undo_action(map_view: u32, kind: i32, target: i32) -> bool {
    if kind == UNDO_KIND_TERRAIN && get_from_memory::<u8>(map_view + MAP_VIEW_TERRAIN_UNDO_HIDDEN_OFFSET) != 0 {
        return false;
    }
    let sentinel: u32 = get_from_memory(map_view + MAP_VIEW_UNDO_LIST_OFFSET);
    vanilla_list::nodes(sentinel)
        .any(|node| get_from_memory::<i32>(node + UNDO_RECORD_KIND_OFFSET) == kind && (target == 0 || target == get_from_memory::<i32>(node + UNDO_RECORD_TARGET_OFFSET)))
}

/// `ZTApp::getWorldMgr`: `GLOBAL_ZTWorldMgr`, read each call.
pub(crate) fn world_mgr() -> u32 {
    globals().ztworldmgr_ptr() as u32
}

/// `BFApp::getInstalledExpansion`: whether any of the low 16 bits of `number` is set in the app's expansion word.
pub(crate) fn installed_expansion(app: u32, number: u32) -> bool {
    (get_from_memory::<u16>(app + APP_INSTALLED_EXPANSIONS_OFFSET) & number as u16) != 0
}

/// `ZTSpecies::isSpecialDummySpecies`: whether the species type's id equals the id vanilla keeps in its own scratch global
/// (`DAT_006393c8`). Callers write the id they are looking for there first.
pub(crate) fn is_special_dummy_species(species_type: u32) -> bool {
    let stash: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + RVA_CURRENT_SPECIES_ID_STASH);
    get_from_memory::<u32>(species_type + SPECIES_ID_OFFSET) == stash
}

/// `ZTStaff::isInvalidTile`: whether `tile` is one of the tiles the staff member skips (`vector<BFTile*>` at `+0x27c`).
pub(crate) fn is_invalid_tile(staff: u32, tile: u32) -> bool {
    let begin: u32 = get_from_memory(staff + SKIP_TILES_BEGIN);
    let end: u32 = get_from_memory(staff + SKIP_TILES_END);
    (begin..end).step_by(4).any(|slot| get_from_memory::<u32>(slot) == tile)
}

/// `tileWithinAVA`: whether one of the viewing areas of `tile`'s habitat cell belongs to `habitat`. Vanilla indexes the cell
/// array without bounds checks and faults on a tile outside it; this answers `false`.
pub(crate) fn tile_within_ava(tile: u32, habitat: u32) -> bool {
    let habitat_mgr = globals().zthabitatmgr_ptr();
    if habitat_mgr.is_null() {
        return false;
    }
    let (x, y): (i32, i32) = (get_from_memory(tile + TILE_X_OFFSET), get_from_memory(tile + TILE_Y_OFFSET));
    let Some(cell) = unsafe { &*habitat_mgr }.get_habitat_cell_addr(x, y) else {
        return false;
    };
    (0..CELL_VIEWING_AREA_COUNT).any(|slot| {
        let viewing_area: u32 = get_from_memory(cell + CELL_VIEWING_AREAS_OFFSET + slot * 4);
        viewing_area != 0 && get_from_memory::<u32>(viewing_area) == habitat
    })
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(IS_UNDOING)]
    unsafe extern "fastcall" fn is_undoing_detour(this: *const u32) -> u8 {
        is_undoing(this as u32)
    }

    #[detour(HAS_UNDO_ACTION)]
    unsafe extern "thiscall" fn has_undo_action_detour(this: *const u32, kind: i32, target: i32) -> u32 {
        u32::from(has_undo_action(this as u32, kind, target))
    }

    #[detour(GET_WORLD_MGR)]
    unsafe extern "stdcall" fn get_world_mgr_detour() -> u32 {
        world_mgr()
    }

    #[detour(GET_INSTALLED_EXPANSION)]
    unsafe extern "thiscall" fn get_installed_expansion_detour(this: *const u32, number: u32) -> bool {
        installed_expansion(this as u32, number)
    }

    #[detour(IS_SPECIAL_DUMMY_SPECIES)]
    unsafe extern "cdecl" fn is_special_dummy_species_detour(species_type: i32) -> bool {
        is_special_dummy_species(species_type as u32)
    }

    #[detour(IS_INVALID_TILE)]
    unsafe extern "thiscall" fn is_invalid_tile_detour(this: *const u32, tile: *const u32) -> bool {
        is_invalid_tile(this as u32, tile as u32)
    }

    #[detour(TILE_WITHIN_AVA)]
    unsafe extern "cdecl" fn tile_within_ava_detour(tile: i32, habitat: i32) -> u32 {
        u32::from(tile_within_ava(tile as u32, habitat as u32))
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise leaf query detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
