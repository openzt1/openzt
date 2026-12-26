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

/// `ZTMAPVIEW_TEMP_ENTITIES_LIVE`: checks `temp_entities` detours are enabled and compares
/// `ZTMVTempEntity::~ZTMVTempEntity` (`0x004df59d`), `ZTMVTempEntityList::clear` (`0x00443e12`), and
/// `ZTMVTempEntityList::~ZTMVTempEntityList` (`0x0060a912`) between `.vanilla()`, the Rust port, and `.hooked()`.
pub(crate) fn run_ztmapview_temp_entities_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        standalone::OPERATOR_NEW,
        ztmvtempentity::DESTRUCTOR as TEMP_ENTITY_DESTRUCTOR,
        ztmvtempentitylist::{CLEAR as TEMP_ENTITY_LIST_CLEAR, DESTRUCTOR as TEMP_ENTITY_LIST_DESTRUCTOR},
    };
    use std::sync::Mutex;

    static DTOR_LOG: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    unsafe extern "thiscall" fn fake_dtor(this: u32, flags: u32) -> u32 {
        DTOR_LOG.lock().unwrap().push((this, flags));
        this
    }

    let test_name = "ZTMAPVIEW_TEMP_ENTITIES_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let disabled: Vec<&'static str> = crate::ztmapview::temp_entities::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }

    // Fake vtable with fake_dtor at both slot 0 (ZTMVTempEntity::~ZTMVTempEntity) and slot +0x18 (BFEntity::~BFEntity).
    let mut fake_vt = [0u32; 8];
    fake_vt[0] = fake_dtor as *const () as usize as u32;
    fake_vt[6] = fake_dtor as *const () as usize as u32;
    let fake_entity = [fake_vt.as_ptr() as u32];
    let fake_entity_ptr = fake_entity.as_ptr() as u32;

    // 1. ZTMVTempEntity::~ZTMVTempEntity (flags=0, with null and non-null owned entity)
    for owned in [0u32, fake_entity_ptr] {
        let init = [0x1111_1111u32, 0x2222_2222, 0x3333_3333, 0x4444_4444, owned];
        let a = init;
        let mut b = init;
        let c = init;

        DTOR_LOG.lock().unwrap().clear();
        let ra = unsafe { TEMP_ENTITY_DESTRUCTOR.vanilla()(a.as_ptr(), 0) as u32 };
        let la = DTOR_LOG.lock().unwrap().clone();

        DTOR_LOG.lock().unwrap().clear();
        let rb = unsafe { crate::ztmapview::temp_entities::destroy_temp_entity(b.as_mut_ptr() as u32, 0) };
        let lb = DTOR_LOG.lock().unwrap().clone();

        DTOR_LOG.lock().unwrap().clear();
        let rc = unsafe { TEMP_ENTITY_DESTRUCTOR.hooked()(c.as_ptr(), 0) as u32 };
        let lc = DTOR_LOG.lock().unwrap().clone();

        if ra != a.as_ptr() as u32 || rb != b.as_ptr() as u32 || rc != c.as_ptr() as u32 {
            failures.push(format!("~ZTMVTempEntity(owned={owned:#x}) bad ret"));
        }
        if a != b || a != c {
            failures.push(format!("~ZTMVTempEntity(owned={owned:#x}) words: real={a:x?} port={b:x?} hooked={c:x?}"));
        }
        if la != lb || la != lc {
            failures.push(format!("~ZTMVTempEntity(owned={owned:#x}) log: real={la:x?} port={lb:x?} hooked={lc:x?}"));
        }
    }

    // ZTMVTempEntity::~ZTMVTempEntity (flags=1, heap-allocated via operator_new)
    for pole in 0..3 {
        let block = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
        save_to_memory::<[u32; 5]>(block, [0, 7, 0x0102_0304, 0x0506_0708, fake_entity_ptr]);
        DTOR_LOG.lock().unwrap().clear();
        let ret = match pole {
            0 => unsafe { TEMP_ENTITY_DESTRUCTOR.vanilla()(block as *const u32, 1) as u32 },
            1 => unsafe { crate::ztmapview::temp_entities::destroy_temp_entity(block, 1) },
            _ => unsafe { TEMP_ENTITY_DESTRUCTOR.hooked()(block as *const u32, 1) as u32 },
        };
        if ret != block || *DTOR_LOG.lock().unwrap() != vec![(fake_entity_ptr, 1)] {
            failures.push(format!("~ZTMVTempEntity(flags=1, pole={pole}) mismatch"));
        }
    }

    // Helper: build a ZTMVTempEntityList in a 12-byte pool sentinel + N items (including a null item)
    let build_list = |items: &[u32]| -> (u32, u32) {
        let head = crate::std_vectors::allocate(12);
        save_to_memory::<u32>(head, head);
        save_to_memory::<u32>(head + 4, head);
        save_to_memory::<u32>(head + 8, 0);
        for &item in items {
            let node = crate::std_vectors::allocate(12);
            let prev: u32 = get_from_memory(head + 4);
            save_to_memory::<u32>(node, head);
            save_to_memory::<u32>(node + 4, prev);
            save_to_memory::<u32>(node + 8, item);
            save_to_memory::<u32>(prev, node);
            save_to_memory::<u32>(head + 4, node);
        }
        let list = unsafe { OPERATOR_NEW.original()(8) } as u32;
        save_to_memory::<u32>(list, 0);
        save_to_memory::<u32>(list + 4, head);
        (list, head)
    };

    // 2. ZTMVTempEntityList::clear
    let items = [fake_entity_ptr, 0, fake_entity_ptr];
    let mut clear_logs = Vec::new();
    for pole in 0..3 {
        let (list, head) = build_list(&items);
        DTOR_LOG.lock().unwrap().clear();
        match pole {
            0 => unsafe { TEMP_ENTITY_LIST_CLEAR.vanilla()(list as *const u32) },
            1 => unsafe { crate::ztmapview::temp_entities::clear_temp_entity_list(list) },
            _ => unsafe { TEMP_ENTITY_LIST_CLEAR.hooked()(list as *const u32) },
        }
        clear_logs.push(DTOR_LOG.lock().unwrap().clone());
        let next: u32 = get_from_memory(head);
        let prev: u32 = get_from_memory(head + 4);
        if next != head || prev != head {
            failures.push(format!("clear(pole={pole}) did not reset sentinel links"));
        }
        // Clean up list & sentinel using port dtor (flags=1)
        unsafe { crate::ztmapview::temp_entities::destroy_temp_entity_list(list, 1) };
    }
    if clear_logs[0] != clear_logs[1] || clear_logs[0] != clear_logs[2] {
        failures.push(format!("clear logs mismatch: {clear_logs:x?}"));
    }

    // 3. ZTMVTempEntityList::~ZTMVTempEntityList (flags=1; disable temp_entities detours on .vanilla() so clear runs vanilla too)
    let mut dtor_logs = Vec::new();
    for pole in 0..3 {
        let (list, _head) = build_list(&items);
        DTOR_LOG.lock().unwrap().clear();
        let ret = match pole {
            0 => crate::detour_toggles::with_disabled(
                |m, _| m.contains("temp_entities"),
                || unsafe { TEMP_ENTITY_LIST_DESTRUCTOR.vanilla()(list as *const u32, 1) as u32 },
            ),
            1 => unsafe { crate::ztmapview::temp_entities::destroy_temp_entity_list(list, 1) },
            _ => unsafe { TEMP_ENTITY_LIST_DESTRUCTOR.hooked()(list as *const u32, 1) as u32 },
        };
        if ret != list {
            failures.push(format!("~ZTMVTempEntityList(pole={pole}) bad ret"));
        }
        dtor_logs.push(DTOR_LOG.lock().unwrap().clone());
    }
    if dtor_logs[0] != dtor_logs[1] || dtor_logs[0] != dtor_logs[2] {
        failures.push(format!("~ZTMVTempEntityList logs mismatch: {dtor_logs:x?}"));
    }

    crate::reimplementation_tests::harness::finish_test(test_name, failures, failure_log)
}
