//! Compares `ZTMapView::check_tank_placement` against real vanilla.

use glam::i32::IVec3;
use openzt_detour::generated::ztmapview::CHECK_TANK_PLACEMENT;
use std::collections::BTreeMap;
use std::io::Write;
use tracing::error;

use crate::bfentitytype::{zt_entity_type_class_is, ZTEntityTypeClass};
use crate::globals::globals;
use crate::reimplementation_tests::harness::{write_battery_marker, write_success_line};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory};
use crate::zthabitatmgr::ZTHabitat;
use crate::ztmapview::ZTMapView;
use crate::ztworldmgr::BFEntity;

const ENTITY_TYPE_OFFSET: u32 = 0x128;
const TYPE_SHOW_OFFSET: u32 = 0x6f;
const ANIMAL_BOXED_OFFSET: u32 = 0x394;
const ANIMAL_EGG_OFFSET: u32 = 0x395;
const TANK_FILLED_OFFSET: u32 = 0x198;

/// ZTMAPVIEW_CHECK_TANK_PLACEMENT_REAL_VS_PORT: one live entity of every type against every tank tile of the
/// loaded zoo, with the type's `show` flag both clear and set; animals also boxed, as eggs and over drained tanks
/// (all restored afterwards). Compares whether the placement is allowed and, when it is not, the error string, for
/// the port and for the detoured address.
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
        let class = unsafe { ref_from_memory::<BFEntity>(entity) }.entity_type_class();
        let is_animal = zt_entity_type_class_is(&class, &ZTEntityTypeClass::Animal);
        for variant in 0..if is_animal { 5u8 } else { 2 } {
            save_to_memory(entity_type + TYPE_SHOW_OFFSET, variant & 1);
            let flags = is_animal.then(|| (get_from_memory::<u8>(entity + ANIMAL_BOXED_OFFSET), get_from_memory::<u8>(entity + ANIMAL_EGG_OFFSET)));
            if flags.is_some() {
                save_to_memory(entity + ANIMAL_BOXED_OFFSET, u8::from(variant == 2));
                save_to_memory(entity + ANIMAL_EGG_OFFSET, u8::from(variant == 3));
            }
            for &tile in &tank_tiles {
                let pos = get_from_memory::<IVec3>(tile + 0x34);
                let habitat = habitat_mgr.get_habitat_ptr(pos.x, pos.y);
                let filled = get_from_memory::<u8>(habitat + TANK_FILLED_OFFSET);
                if variant == 4 {
                    save_to_memory(habitat + TANK_FILLED_OFFSET, 0u8);
                }
                let (mut code, mut hooked_code) = (0u32, 0u32);
                let allowed = unsafe { CHECK_TANK_PLACEMENT.vanilla()(entity as *const u32, tile as *const u32, &mut code) };
                let real = if allowed { Ok(()) } else { Err(code) };
                let port = ZTMapView::check_tank_placement(entity, tile).map_err(|e| e as u32);
                let hooked_allowed = unsafe { CHECK_TANK_PLACEMENT.hooked()(entity as *const u32, tile as *const u32, &mut hooked_code) };
                let hooked = if hooked_allowed { Ok(()) } else { Err(hooked_code) };
                save_to_memory(habitat + TANK_FILLED_OFFSET, filled);
                *results.entry(real).or_insert(0u32) += 1;
                if real != port || real != hooked {
                    mismatches += 1;
                    let example = format!("variant={variant} type={entity_type:#x} real={real:x?} port={port:x?} hooked={hooked:x?}");
                    if examples.len() < 8 && !examples.iter().any(|seen: &String| seen.ends_with(&format!("real={real:x?} port={port:x?} hooked={hooked:x?}"))) {
                        examples.push(example);
                    }
                }
            }
            if let Some((boxed, egg)) = flags {
                save_to_memory(entity + ANIMAL_BOXED_OFFSET, boxed);
                save_to_memory(entity + ANIMAL_EGG_OFFSET, egg);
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
