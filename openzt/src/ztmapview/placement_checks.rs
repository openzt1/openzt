//! Stage 3 placement checks on `ZTMapView`: `checkLandPlacement` (`0x004df3e8`),
//! `checkFencePlacement` (`0x004e027a`), and `getBaseTileUnderWaterSurface` (`0x004e18a2`).

use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{
        geometry::{self, tile_at},
        APP, APP_GUARD, APP_GUARD_INIT,
    },
    bfmap, bftile,
    bftile::layout::{TILE_BUILDING_SLOT, TILE_FENCES, TILE_FLAGS, TILE_HEIGHT, TILE_TANK_BIT, TILE_TERRAIN_FLAGS, TILE_WATER_BITS},
    globals::get_module_base,
    type_setters::{is_cast_class, FENCE_TAG_RVA},
    util::{get_from_memory, save_to_memory, virtual_method, world_to_tile},
    vanilla_pool,
    ztmapview::{is_tank_habitat, tile_habitat},
    ztscenerytype,
};

const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const MAX_TANK_HEIGHT_RVA: u32 = 0x0023_af18;
const APP_DEV_MODE: u32 = 0x442;
const ENTITY_TYPE: u32 = 0x128;

/// `ZTMapView::checkLandPlacement` (`0x004df3e8`, missing from `generated.rs`).
pub(crate) use openzt_detour::generated::ztmapview::CHECK_LAND_PLACEMENT;

/// `ZTMapView::checkFencePlacement` (`0x004e027a`, missing from `generated.rs`).
pub(crate) use openzt_detour::generated::ztmapview::CHECK_FENCE_PLACEMENT;

/// `ZTMapView::getBaseTileUnderWaterSurface` (`0x004e18a2`, missing from `generated.rs`).
pub(crate) use openzt_detour::generated::ztmapview::GET_BASE_TILE_UNDER_WATER_SURFACE;

fn tile_is_water_or_tank(tile: u32) -> bool {
    (get_from_memory::<u8>(tile + TILE_TERRAIN_FLAGS) & TILE_WATER_BITS) != 0 || (get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_TANK_BIT) != 0
}

fn is_dev_mode() -> bool {
    if get_from_memory::<u32>(APP_GUARD) == 0 {
        save_to_memory(APP_GUARD, APP_GUARD_INIT);
    }
    get_from_memory::<u8>(APP + APP_DEV_MODE) != 0
}

/// `ZTMapView::checkLandPlacement` (`0x004df3e8`): for scenery types that cannot be placed on land
/// (`entity_type + 0x12e == 0`), verifies that the entity's tile (for fences) or every tile in its footprint (for
/// other scenery) is water or a tank tile.
pub(crate) fn check_land_placement(entity: u32) -> bool {
    if entity == 0 {
        return true;
    }
    let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
    if entity_type == 0 || !is_cast_class(entity_type, SCENERY_TAG_RVA) {
        return true;
    }
    if get_from_memory::<u8>(entity_type + 0x12e) != 0 {
        return true;
    }
    if is_cast_class(entity_type, FENCE_TAG_RVA) {
        let tile = unsafe { geometry::get_tile(entity) };
        return tile_is_water_or_tank(tile);
    }
    let mut tiles_vec = [0u32; 3];
    unsafe { geometry::get_tiles(entity, tiles_vec.as_mut_ptr() as u32) };
    let begin = tiles_vec[0];
    let end = tiles_vec[1];
    let cap = tiles_vec[2];
    let mut ok = true;
    let mut cursor = begin;
    while cursor != end {
        let tile: u32 = get_from_memory(cursor);
        if !tile_is_water_or_tank(tile) {
            ok = false;
            break;
        }
        cursor = cursor.wrapping_add(4);
    }
    if begin != 0 {
        let byte_cap = ((cap.wrapping_sub(begin) as i32 >> 2) << 2) as u32;
        vanilla_pool::free(begin, byte_cap);
    }
    ok
}

/// `ZTMapView::checkFencePlacement` (`0x004e027a`): validates placing `fence` on `tile` at grid `(tile_x, tile_y)`
/// along the current edge direction (`map_view + 0x35c`).
pub(crate) fn check_fence_placement(map_view: u32, fence: u32, tile: u32, tile_x: i32, tile_y: i32) -> bool {
    let edge_dir: i32 = get_from_memory(map_view + 0x35c);
    let existing_fence = if edge_dir != -1 {
        let f: u32 = get_from_memory(tile + TILE_FENCES + ((edge_dir / 2) as u32) * 4);
        if f != 0 && is_cast_class(get_from_memory(f + ENTITY_TYPE), FENCE_TAG_RVA) {
            f
        } else {
            0
        }
    } else {
        0
    };

    if !bftile::is_in_zoo(tile, true) {
        return false;
    }

    if existing_fence != 0 {
        let et: u32 = get_from_memory(existing_fence + ENTITY_TYPE);
        let ef_type = if et != 0 && is_cast_class(et, FENCE_TAG_RVA) { et } else { 0 };
        if ef_type != 0 && get_from_memory::<u8>(ef_type + 0x190) != 0 && !is_dev_mode() {
            return false;
        }
    }

    let hab = tile_habitat(tile);
    if is_tank_habitat(hab) {
        let ft: u32 = get_from_memory(fence + ENTITY_TYPE);
        let f_type = if ft != 0 && is_cast_class(ft, FENCE_TAG_RVA) { ft } else { 0 };
        if f_type == 0 || get_from_memory::<u8>(f_type + 0x193) == 0 {
            return false;
        }
    }
    if is_tank_habitat(hab) {
        let tank_has_water = is_tank_habitat(hab) && get_from_memory::<u32>(hab + 4) != 0;
        let ft: u32 = get_from_memory(fence + ENTITY_TYPE);
        let fence_is_water = ft != 0 && is_cast_class(ft, FENCE_TAG_RVA) && get_from_memory::<u8>(ft + 0x6f) != 0;
        if tank_has_water != fence_is_water {
            return false;
        }
    }

    let map: u32 = get_from_memory(map_view + 0x360);
    let neighbor = bfmap::get_neighbor(map, tile, edge_dir as u32);
    let mut ok = !bftile::has_shared_entity(tile, neighbor);

    if ok {
        if get_from_memory::<u8>(map_view + 0x3ac) != 0 {
            let mut x = tile_x.wrapping_sub(4);
            let x_end = tile_x.wrapping_add(4);
            while x <= x_end && ok {
                let dx = tile_x.wrapping_sub(x);
                let mut y = tile_y.wrapping_sub(4);
                let y_end = tile_y.wrapping_add(4);
                while y <= y_end && ok {
                    let dy = tile_y.wrapping_sub(y);
                    let map: u32 = get_from_memory(map_view + 0x360);
                    let t = tile_at(map, x, y);
                    if t != 0 && bftile::is_in_zoo(t, true) {
                        if bftile::has_unit(t, [0, 0, 0, 0]) {
                            let head: u32 = get_from_memory(t);
                            let mut node: u32 = get_from_memory(head);
                            while node != head {
                                let next: u32 = get_from_memory(node);
                                let u: u32 = get_from_memory(node + 8);
                                if unsafe { geometry::get_tile(u) } == t {
                                    let mut fp = [0i32; 3];
                                    let fp_ptr = unsafe {
                                        virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3]>(u, 0x94)(u, &mut fp, 0)
                                    };
                                    let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
                                    if (fp[0] > 2 || fp[1] > 2) && dx.abs().wrapping_mul(2) <= fp[0] / 2 && dy.abs().wrapping_mul(2) <= fp[1] / 2 {
                                        ok = false;
                                        break;
                                    }
                                }
                                node = next;
                            }
                        }
                        if ok {
                            let ent: u32 = get_from_memory(t + TILE_BUILDING_SLOT);
                            if ent != 0 && unsafe { geometry::get_tile(ent) } == t {
                                let mut fp = [0i32; 3];
                                let fp_ptr = unsafe {
                                    virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3], u8) -> *const [i32; 3]>(ent, 0x94)(ent, &mut fp, 0)
                                };
                                let fp = get_from_memory::<[i32; 3]>(fp_ptr as u32);
                                let mut pfp = [0i32; 3];
                                let pfp_ptr = unsafe {
                                    virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3]) -> *const [i32; 3]>(ent, 0x98)(ent, &mut pfp)
                                };
                                let pfp = get_from_memory::<[i32; 3]>(pfp_ptr as u32);
                                if pfp != fp {
                                    let mut pfp2 = [0i32; 3];
                                    let pfp2_ptr = unsafe {
                                        virtual_method::<unsafe extern "thiscall" fn(u32, *mut [i32; 3]) -> *const [i32; 3]>(ent, 0x98)(ent, &mut pfp2)
                                    };
                                    let pfp2 = get_from_memory::<[i32; 3]>(pfp2_ptr as u32);
                                    let fx: i32 = get_from_memory(fence + crate::ztunit::unit_offsets::POS_X);
                                    let fy: i32 = get_from_memory(fence + crate::ztunit::unit_offsets::POS_Y);
                                    let ex: i32 = get_from_memory(ent + 0x114);
                                    let ey: i32 = get_from_memory(ent + 0x118);
                                    let bx = i32::from(fx > ex);
                                    let by = i32::from(fy > ey);
                                    if fx.wrapping_sub(ex).abs().wrapping_add(bx) < pfp2[0].wrapping_mul(32) / 2
                                        && fy.wrapping_sub(ey).abs().wrapping_add(by) < pfp2[1].wrapping_mul(32) / 2
                                    {
                                        ok = false;
                                    }
                                }
                            }
                        }
                    }
                    y = y.wrapping_add(1);
                }
                x = x.wrapping_add(1);
            }
        }
        if ok {
            let ent: u32 = get_from_memory(tile + TILE_BUILDING_SLOT);
            if ent != 0 {
                let et: u32 = get_from_memory(ent + ENTITY_TYPE);
                if et != 0 && is_cast_class(et, SCENERY_TAG_RVA) && unsafe { ztscenerytype::is_zoo_gate(et) } {
                    ok = false;
                }
            }
        }
    }
    ok
}

/// `ZTMapView::getBaseTileUnderWaterSurface` (`0x004e18a2`): rays across tank exhibits from the screen point
/// `(screen_x, screen_y)` to find the deepest tank base tile whose water surface projects onto `screen_y`, writing
/// its world position into `out_pos` and returning the tile pointer (or `0`).
pub(crate) fn get_base_tile_under_water_surface(map_view: u32, out_pos: u32, screen_x: i32, screen_y: i32) -> u32 {
    let map: u32 = get_from_memory(map_view + 0x360);
    let rot: i32 = get_from_memory(map + 0x10);
    let step_x: i32 = if rot == 1 || rot == 2 { 32 } else { -32 };
    let step_y: i32 = if rot == 0 || rot == 1 { 32 } else { -32 };
    let zoom: i32 = get_from_memory(map + 0xc);
    let height_scale: i32 = if zoom > 1 {
        zoom << 4
    } else if zoom < -1 {
        -16 / zoom
    } else {
        16
    };

    let virt = [
        get_from_memory::<i32>(map + 0x14).wrapping_add(screen_x),
        get_from_memory::<i32>(map + 0x18).wrapping_add(screen_y),
        0,
    ];
    let mut world = bfmap::virtual_to_world(map, virt);
    let max_steps: i32 = get_from_memory::<i32>(get_module_base("zoo.exe") as u32 + MAX_TANK_HEIGHT_RVA).wrapping_add(0x30);
    if max_steps <= 0 {
        return 0;
    }

    let mut best_tile: u32 = 0;
    for _ in 0..max_steps {
        let map: u32 = get_from_memory(map_view + 0x360);
        let tile = tile_at(map, world_to_tile(world[0]), world_to_tile(world[1]));
        if tile != 0 {
            let hab = tile_habitat(tile);
            if is_tank_habitat(hab) {
                world[2] = get_from_memory::<i32>(tile + TILE_HEIGHT) << 4;
                let map: u32 = get_from_memory(map_view + 0x360);
                let v = bfmap::world_to_virtual(map, world);
                let tank_height: i32 = get_from_memory(hab + 0x188);
                let projected = v[1].wrapping_sub(get_from_memory::<i32>(map + 0x18)).wrapping_sub(screen_y) / height_scale;
                if tank_height == projected {
                    save_to_memory(out_pos, world);
                    best_tile = tile;
                }
            }
        }
        world[0] = world[0].wrapping_add(step_x);
        world[1] = world[1].wrapping_add(step_y);
    }
    best_tile
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CHECK_LAND_PLACEMENT)]
    unsafe extern "stdcall" fn check_land_placement_detour(entity: *const std::ffi::c_void, _tile: *const std::ffi::c_void) -> bool {
        check_land_placement(entity as u32)
    }

    #[detour(CHECK_FENCE_PLACEMENT)]
    unsafe extern "thiscall" fn check_fence_placement_detour(this: *const u32, fence: *const std::ffi::c_void, tile: *const u32, tile_x: i32, tile_y: i32, _tile_z: i32) -> bool {
        check_fence_placement(this as u32, fence as u32, tile as u32, tile_x, tile_y)
    }

    #[detour(GET_BASE_TILE_UNDER_WATER_SURFACE)]
    unsafe extern "thiscall" fn get_base_tile_under_water_surface_detour(this: *const u32, out_pos: *const i32, screen_x: i32, screen_y: i32) -> i32 {
        get_base_tile_under_water_surface(this as u32, out_pos as u32, screen_x, screen_y) as *const u32 as i32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztmapview placement_checks detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
