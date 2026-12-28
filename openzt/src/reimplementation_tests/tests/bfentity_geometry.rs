//! Compares `BFEntity`'s position-derived queries (production file `openzt/src/bfentity/geometry.rs`) against vanilla.
//! The "real" pole runs the pre-detour body through `geometry::test_real`, the "port" pole runs the address through
//! `.hooked()`.
//!
//! - `BFENTITY_GEOMETRY_FAKE`: the footprint family, the blocking rectangle and `getOrigin` on standalone entities whose
//!   type and vtable are fakes, over every rotation and a spread of footprints.
//! - `BFENTITY_GEOMETRY_LIVE`: every query over the live world's entities, with `getTiles`' vectors compared by content
//!   and handed back to the pool, and the tile queries over each entity's own tile and its neighbours.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use openzt_detour::generated::bfentity::{
    CHECK_AVOID_EDGES, GET_BLOCKING_RECT, GET_FOOTPRINT, GET_GRID_POS, GET_INSIDE_POS, GET_ORIGIN, GET_PLACEMENT_FOOTPRINT, GET_SHADOW_TILE, GET_TILE, GET_TILES, IS_ON_TILE,
};
use openzt_detour::generated::ztpath::GET_BLOCKING_RECT as ZTPATH_GET_BLOCKING_RECT;

use crate::bfentity::{geometry::test_real as real, BFENTITY_SIZE};
use crate::globals::globals;
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::harness::finish_test;
use crate::util::get_from_memory;

const POSITION: u32 = 0x114;
const ROTATION: u32 = 0x12c;
const ENTITY_TYPE: u32 = 0x128;
const FAKE_FOOTPRINT: u32 = 0x100;
const MAX_FAILURES: usize = 40;

/// The vtable's `getFootprint`: the three words at `+0x100` of the entity, written to `out`.
extern "thiscall" fn fake_get_footprint(this: u32, out: u32, _flag: u32) -> u32 {
    for axis in 0..3u32 {
        unsafe { ((out + axis * 4) as *mut u32).write(get_from_memory::<u32>(this + FAKE_FOOTPRINT + axis * 4)) };
    }
    out
}

/// A standalone entity (`0x154` bytes) with a fake type holding `footprint` at `+0xb4` and `placement` at `+0xc0`, a
/// vtable answering `getFootprint` from `footprint`, and the given position and rotation.
fn build_entity(footprint: [i32; 3], placement: [i32; 3], transient: bool, avoid_edges: u32, position: [i32; 3], rotation: i32) -> u32 {
    let mut type_object = FakeObject::<class::AnyEntityType>::new();
    let mut put = |offset: usize, value: i32| type_object.bytes_mut()[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    for axis in 0..3 {
        put(0xb4 + axis * 4, footprint[axis]);
        put(0xc0 + axis * 4, placement[axis]);
    }
    put(0x74, avoid_edges as i32);
    type_object.bytes_mut()[0x6d] = transient as u8;
    let type_object = type_object.leak();

    let mut vtable = vec![0u32; 0x80];
    vtable[0x94 / 4] = fake_get_footprint as *const () as usize as u32;
    let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;

    let entity = Box::leak(vec![0u32; BFENTITY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let write = |offset: u32, value: u32| unsafe { ((entity + offset) as *mut u32).write(value) };
    write(0, vtable);
    write(ENTITY_TYPE, type_object);
    write(ROTATION, rotation as u32);
    for axis in 0..3u32 {
        write(POSITION + axis * 4, position[axis as usize] as u32);
        write(FAKE_FOOTPRINT + axis * 4, footprint[axis as usize] as u32);
    }
    entity
}

fn words<const N: usize>(address: u32) -> [i32; N] {
    std::array::from_fn(|index| get_from_memory::<i32>(address + index as u32 * 4))
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `BFENTITY_GEOMETRY_FAKE`.
pub(crate) fn run_bfentity_geometry_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_GEOMETRY_FAKE";
    let mut failures: Vec<String> = Vec::new();

    let footprints: [[i32; 3]; 7] = [[0, 0, 0], [1, 1, 1], [2, 3, 1], [4, 4, 2], [3, 0, 1], [-2, 5, 1], [7, 2, 0]];
    let placements: [[i32; 3]; 3] = [[1, 1, 1], [3, 5, 2], [0, 4, 0]];
    for rotation in -5..=6 {
        for (index, footprint) in footprints.into_iter().enumerate() {
            let placement = placements[index % placements.len()];
            for transient in [false, true] {
                let position = [rotation * 37 + 5, -rotation * 11 - 3, index as i32 * 16];
                let (r, p) = (build_entity(footprint, placement, transient, 0, position, rotation), build_entity(footprint, placement, transient, 0, position, rotation));
                let label = format!("rotation={rotation} footprint={footprint:?} transient={transient}");

                let (mut real_out, mut port_out) = ([0x5a5a_5a5ai32; 4], [0x5a5a_5a5ai32; 4]);
                real::get_footprint(r, real_out.as_mut_ptr() as u32);
                let port_ret = unsafe { GET_FOOTPRINT.hooked()(p as *const u32, port_out.as_mut_ptr() as *const u32, false) };
                compare(&mut failures, &format!("{label} getFootprint"), real_out, port_out);
                compare(&mut failures, &format!("{label} getFootprint return"), port_ret as u32, port_out.as_ptr() as u32);

                real_out = [0x5a5a_5a5a; 4];
                port_out = [0x5a5a_5a5a; 4];
                real::get_placement_footprint(r, real_out.as_mut_ptr() as u32);
                let port_ret = unsafe { GET_PLACEMENT_FOOTPRINT.hooked()(p as *const u32, port_out.as_mut_ptr() as *const u32) };
                compare(&mut failures, &format!("{label} getPlacementFootprint"), real_out, port_out);
                compare(&mut failures, &format!("{label} getPlacementFootprint return"), port_ret as u32, port_out.as_ptr() as u32);

                let (mut real_rect, mut port_rect) = ([0x5a5a_5a5ai32; 4], [0x5a5a_5a5ai32; 4]);
                real::get_blocking_rect(r, real_rect.as_mut_ptr() as u32);
                unsafe { GET_BLOCKING_RECT.hooked()(p as *const u32, port_rect.as_mut_ptr() as *const std::ffi::c_void) };
                compare(&mut failures, &format!("{label} getBlockingRect"), real_rect, port_rect);

                let (mut real_origin, mut port_origin) = ([0x5a5a_5a5ai32; 3], [0x5a5a_5a5ai32; 3]);
                real::get_origin(r, real_origin.as_mut_ptr() as u32);
                let origin_ret = unsafe { GET_ORIGIN.hooked()(p as *const u32, port_origin.as_mut_ptr() as *const glam::IVec3) };
                compare(&mut failures, &format!("{label} getOrigin"), real_origin, port_origin);
                compare(&mut failures, &format!("{label} getOrigin return"), origin_ret as u32, port_origin.as_ptr() as u32);
            }
        }
    }

    let (mut real_rect, mut port_rect) = ([0x77i32; 4], [0x77i32; 4]);
    real::ztpath_get_blocking_rect(0, real_rect.as_mut_ptr() as u32);
    unsafe { ZTPATH_GET_BLOCKING_RECT.hooked()(std::ptr::null(), port_rect.as_mut_ptr()) };
    compare(&mut failures, "ZTPath::getBlockingRect", real_rect, port_rect);

    finish_test(test_name, failures, failure_log)
}

fn world_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0).collect()
}

/// A tile and the tiles around it that are inside the map.
fn tiles_around(tile: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    let (x, y) = (get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38));
    let mut tiles = vec![tile];
    for (dx, dy) in [(-2, 0), (-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1), (2, 2)] {
        let (nx, ny) = (x + dx, y + dy);
        if nx >= 0 && ny >= 0 && (nx as u32) < world.map_x_size && (ny as u32) < world.map_y_size {
            tiles.push(world.get_tile_ptr(nx as u32, ny as u32));
        }
    }
    tiles
}

/// The contents of a `getTiles` vector, then the buffer back to the pool. Also the vector's shape: whether the
/// capacity end equals the end, and whether it is empty with all three words null.
fn take_tiles(words: [u32; 3]) -> (Vec<u32>, bool) {
    let contents = (words[0]..words[1]).step_by(4).map(get_from_memory::<u32>).collect();
    let tight = words[1] == words[2];
    drop(PoolVec::adopt_four_byte_elements(words));
    (contents, tight)
}

/// `BFENTITY_GEOMETRY_LIVE`.
pub(crate) fn run_bfentity_geometry_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_GEOMETRY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = world_entities();
    if entities.is_empty() {
        failures.push("no live entities".to_string());
    }
    let mut nonempty_tiles = 0;
    let mut inside_found = 0;

    for entity in entities.into_iter().take(700) {
        if get_from_memory::<u32>(entity + ENTITY_TYPE) == 0 {
            continue;
        }
        let label = format!("entity {entity:#x}");
        let this = entity as *const u32;

        let (real_tile, port_tile) = (real::get_tile(entity), unsafe { GET_TILE.hooked()(this) } as u32);
        compare(&mut failures, &format!("{label} getTile"), real_tile, port_tile);

        let (mut real_grid, mut port_grid) = ([0x1234i32; 3], [0x1234i32; 3]);
        real::get_grid_pos(entity, real_grid.as_mut_ptr() as u32);
        unsafe { GET_GRID_POS.hooked()(this, port_grid.as_mut_ptr()) };
        compare(&mut failures, &format!("{label} getGridPos"), real_grid, port_grid);

        let (mut real_origin, mut port_origin) = ([0x1234i32; 3], [0x1234i32; 3]);
        real::get_origin(entity, real_origin.as_mut_ptr() as u32);
        unsafe { GET_ORIGIN.hooked()(this, port_origin.as_mut_ptr() as *const glam::IVec3) };
        compare(&mut failures, &format!("{label} getOrigin"), real_origin, port_origin);

        compare(&mut failures, &format!("{label} getShadowTile"), real::get_shadow_tile(entity), unsafe { GET_SHADOW_TILE.hooked()(this) } as u32);

        let (mut real_fp, mut port_fp) = ([0x1234i32; 3], [0x1234i32; 3]);
        real::get_footprint(entity, real_fp.as_mut_ptr() as u32);
        unsafe { GET_FOOTPRINT.hooked()(this, port_fp.as_mut_ptr() as *const u32, false) };
        compare(&mut failures, &format!("{label} getFootprint"), real_fp, port_fp);

        real::get_placement_footprint(entity, real_fp.as_mut_ptr() as u32);
        unsafe { GET_PLACEMENT_FOOTPRINT.hooked()(this, port_fp.as_mut_ptr() as *const u32) };
        compare(&mut failures, &format!("{label} getPlacementFootprint"), real_fp, port_fp);

        let (mut real_rect, mut port_rect) = ([0x1234i32; 4], [0x1234i32; 4]);
        real::get_blocking_rect(entity, real_rect.as_mut_ptr() as u32);
        unsafe { GET_BLOCKING_RECT.hooked()(this, port_rect.as_mut_ptr() as *const std::ffi::c_void) };
        compare(&mut failures, &format!("{label} getBlockingRect"), real_rect, port_rect);

        let (mut real_vector, mut port_vector) = ([0xdeadu32; 3], [0xdeadu32; 3]);
        real::get_tiles(entity, real_vector.as_mut_ptr() as u32);
        unsafe { GET_TILES.hooked()(this, port_vector.as_mut_ptr() as *const u32) };
        let (real_tiles, real_tight) = take_tiles(real_vector);
        let (port_tiles, port_tight) = take_tiles(port_vector);
        compare(&mut failures, &format!("{label} getTiles"), &real_tiles, &port_tiles);
        compare(&mut failures, &format!("{label} getTiles tight"), real_tight, port_tight);
        compare(&mut failures, &format!("{label} getTiles empty shape"), real_vector[0] == 0, port_vector[0] == 0);
        nonempty_tiles += usize::from(!real_tiles.is_empty());

        // The queries below are only defined for an entity that has a tile.
        if real_tile == 0 {
            continue;
        }
        for tile in tiles_around(real_tile) {
            compare(&mut failures, &format!("{label} checkAvoidEdges {tile:#x}"), real::check_avoid_edges(entity, tile), unsafe { CHECK_AVOID_EDGES.hooked()(this, tile as *const u32) });
            compare(&mut failures, &format!("{label} isOnTile {tile:#x}"), real::is_on_tile(entity, tile), unsafe { IS_ON_TILE.hooked()(this, tile as *const u32) });

            let target = [get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38), 7];
            // Vanilla dereferences null when the walk leaves the map, so the port says first whether it does.
            let (mut real_inside, mut port_inside) = ([0x1234u32; 3], [0x1234u32; 3]);
            if unsafe { crate::bfentity::geometry::inside_pos(entity, port_inside.as_mut_ptr() as u32, target.as_ptr() as u32) } {
                continue;
            }
            real::get_inside_pos(entity, real_inside.as_mut_ptr() as u32, target.as_ptr() as u32);
            unsafe { GET_INSIDE_POS.hooked()(this, port_inside.as_mut_ptr(), target.as_ptr()) };
            compare(&mut failures, &format!("{label} getInsidePos {tile:#x}"), real_inside, port_inside);
            inside_found += usize::from(real_inside[2] == 7);
        }
    }
    if nonempty_tiles == 0 {
        failures.push("no entity covered a tile: the getTiles comparison never saw a non-empty vector".to_string());
    }
    if inside_found == 0 {
        failures.push("getInsidePos never found a tile: the comparison only covered the no-position answer".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
