//! Compares `ZTMapView::check_tank_placement` against real vanilla.

use openzt_detour::generated::ztmapview::CHECK_TANK_PLACEMENT;
use std::collections::BTreeMap;
use std::io::Write;
use tracing::error;

use crate::globals::globals;
use crate::reimplementation_tests::harness::{write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::zthabitatmgr::ZTHabitat;
use crate::ztmapview::ZTMapView;

const ENTITY_TYPE_OFFSET: u32 = 0x128;
const TYPE_SHOW_OFFSET: u32 = 0x6f;

/// ZTMAPVIEW_CHECK_TANK_PLACEMENT_REAL_VS_PORT: one live entity of every type against every tank tile of the
/// loaded zoo, with the type's `show` flag both clear and set (restored afterwards). Compares whether the
/// placement is allowed and, when it is not, the error string.
pub(crate) fn run_ztmapview_check_tank_placement_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAPVIEW_CHECK_TANK_PLACEMENT_REAL_VS_PORT";
    let world = globals().ztworldmgr();
    let habitat_mgr = globals().zthabitatmgr();

    let mut tank_tiles = Vec::new();
    for x in 0..world.map_x_size {
        for y in 0..world.map_y_size {
            let habitat = habitat_mgr.get_habitat_ptr(x as i32, y as i32);
            if habitat != 0 && get_from_memory::<ZTHabitat>(habitat).is_tank() {
                tank_tiles.push(world.get_tile_ptr(x, y));
            }
        }
    }

    let entities: BTreeMap<u32, u32> =
        world.entity_array().map(|entity| (get_from_memory::<u32>(entity + ENTITY_TYPE_OFFSET), entity)).collect();

    let mut mismatches = 0;
    let mut examples = Vec::new();
    let mut results = BTreeMap::new();
    for (&entity_type, &entity) in &entities {
        let show = get_from_memory::<u8>(entity_type + TYPE_SHOW_OFFSET);
        for forced_show in [0u8, 1] {
            save_to_memory(entity_type + TYPE_SHOW_OFFSET, forced_show);
            for &tile in &tank_tiles {
                let mut code = 0u32;
                let allowed = unsafe { CHECK_TANK_PLACEMENT.vanilla()(entity as *const u32, tile as *const u32, &mut code) };
                let real = if allowed { Ok(()) } else { Err(code) };
                let port = ZTMapView::check_tank_placement(entity, tile).map_err(|e| e as u32);
                *results.entry(real).or_insert(0u32) += 1;
                if real != port {
                    mismatches += 1;
                    let example = format!("show={forced_show} type={entity_type:#x} real={real:x?} port={port:x?}");
                    if examples.len() < 8 && !examples.iter().any(|seen: &String| seen.ends_with(&format!("real={real:x?} port={port:x?}"))) {
                        examples.push(example);
                    }
                }
            }
        }
        save_to_memory(entity_type + TYPE_SHOW_OFFSET, show);
    }

    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={} tank tiles={} real results={results:x?}", entities.len(), tank_tiles.len()),
    );
    let failure = if results.is_empty() {
        Some("no tank tile or no entity to compare".to_string())
    } else {
        (mismatches > 0).then(|| format!("{mismatches} mismatches, e.g. {}", examples.join("; ")))
    };
    let Some(failure) = failure else {
        write_success_line(failure_log, test_name);
        return false;
    };
    error!("{}: {}", test_name, failure);
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Failed {test_name}: {failure}\n").as_bytes());
    }
    true
}
