//! Compares `ZTMapView::check_tank_placement` and `ZTMapView::removeEntity` against real vanilla.

use glam::i32::IVec3;
use openzt_detour::generated::ztmapview::{CHECK_TANK_PLACEMENT, REMOVE_ENTITY};
use std::collections::BTreeMap;
use std::io::Write;
use std::time::Duration;
use tracing::error;

use super::scripting_changes::{check, prepare_subjects, set_running};
use crate::globals::get_module_base;
use crate::reimplementation_tests::battery::detour_zoo_main::run_load_live_zoo;
use crate::reimplementation_tests::harness::finish_test;
use crate::reimplementation_tests::scenario_dialog_recorder;
use crate::scripting::{events, execute_within, reset_console};
use crate::zoostatus::ZooStatus;
use crate::ztmapview::removal::{detour_status, NO_REFUNDS_RVA};

use crate::bfentitytype::{zt_entity_type_class_is, ZTEntityTypeClass};
use crate::globals::globals;
use crate::reimplementation_tests::harness::{write_battery_marker, write_success_line};
use crate::util::{get_from_memory, ref_from_memory, save_to_memory};
use crate::zthabitatmgr::ZTHabitat;
use crate::ztmapview::ZTMapView;
use crate::ztworldmgr::BFEntity;

const ENTITY_TYPE_OFFSET: u32 = 0x128;
const TYPE_SHOW_OFFSET: u32 = 0x6f;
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
            let flags = is_animal.then(|| (get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::BOXED), get_from_memory::<u8>(entity + crate::ztanimal::animal_offsets::EGG)));
            if flags.is_some() {
                save_to_memory(entity + crate::ztanimal::animal_offsets::BOXED, u8::from(variant == 2));
                save_to_memory(entity + crate::ztanimal::animal_offsets::EGG, u8::from(variant == 3));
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
                save_to_memory(entity + crate::ztanimal::animal_offsets::BOXED, boxed);
                save_to_memory(entity + crate::ztanimal::animal_offsets::EGG, egg);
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

const CASH: u32 = 0x0c;
const ZOO_STATUS: u32 = 0x10;
const MAPVIEW_UNDO_ACTIONS: u32 = 0x374 + 0x8;
/// The map view's flag to ask before selling or firing.
const MAPVIEW_CONFIRMS: u32 = 0x456;

/// What a removal did: the words of the game manager's money it changed, as `(offset, value)`, the undo actions it
/// added, whether the entity left the world and what the player was asked.
#[derive(Debug, PartialEq)]
struct Removal {
    money: Vec<(u32, u32)>,
    undo_actions: u32,
    gone: bool,
    dialogs: Vec<String>,
}

fn undo_actions(map_view: u32) -> u32 {
    let sentinel: u32 = get_from_memory(map_view + MAPVIEW_UNDO_ACTIONS);
    let mut node: u32 = get_from_memory(sentinel);
    let mut count = 0;
    while node != sentinel {
        node = get_from_memory(node);
        count += 1;
    }
    count
}

/// Runs a removal of `entity`, then puts the money back so that the next starts from the same.
fn observe(map_view: u32, entity: u32, remove: impl FnOnce()) -> Removal {
    let manager = globals().ztgamemgr_ptr() as u32;
    let words: Vec<u32> = std::iter::once(CASH)
        .chain((0..std::mem::size_of::<ZooStatus>() as u32 / 4).map(|word| ZOO_STATUS + word * 4))
        .collect();
    let before: Vec<u32> = words.iter().map(|&offset| get_from_memory(manager + offset)).collect();
    let actions = undo_actions(map_view);
    let id: i32 = get_from_memory(entity + 0x124);
    scenario_dialog_recorder::begin_capture();
    remove();
    let dialogs = scenario_dialog_recorder::end_capture();
    let money: Vec<(u32, u32)> = words
        .iter()
        .zip(&before)
        .filter_map(|(&offset, &old)| {
            let new: u32 = get_from_memory(manager + offset);
            (new != old).then(|| {
                save_to_memory(manager + offset, old);
                (offset, new)
            })
        })
        .collect();
    Removal {
        money,
        undo_actions: undo_actions(map_view).wrapping_sub(actions),
        gone: globals().ztworldmgr().get_entity(id, false) as u32 != entity,
        dialogs,
    }
}

/// ZTMAPVIEW_REMOVE_ENTITY_REAL_VS_PORT: pairs of a building, scenery, an animal and a keeper placed in the loaded zoo,
/// one of each pair removed by vanilla and the other by the port, with and without undo, with sales free, and with the
/// player declining. Reloads the zoo afterwards.
pub(crate) fn run_ztmapview_remove_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAPVIEW_REMOVE_ENTITY_REAL_VS_PORT";
    let mut failures: Vec<String> = detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| format!("{name} is not enabled")).collect();

    let view = crate::bfuimgr::map_view();
    let free_address = get_module_base("zoo.exe") as u32 + NO_REFUNDS_RVA;
    let (asks, free_was): (u8, u8) = (get_from_memory(view + MAPVIEW_CONFIRMS), get_from_memory(free_address));
    let was_running = set_running(1);
    reset_console();
    prepare_subjects(&mut failures);
    check(
        &mut failures,
        "placing",
        "local function around(t)
            local tiles = {}
            for r = 1, 25 do
                for dx = -r, r do
                    for dy = -r, r do
                        if math.max(math.abs(dx), math.abs(dy)) == r then table.insert(tiles, { x = t.x + dx, y = t.y + dy }) end
                    end
                end
            end
            return tiles
        end
        local function place(type, tiles)
            for _, tile in tiles do
                local e = zoo.spawn(type, tile)
                if e then return e end
            end
            error(`no tile takes {type:type_name()}`)
        end
        local scenery
        for _, e in zoo.entities('scenery') do
            if e:type():get('deletable') then scenery = e:type() break end
        end
        assert(scenery, 'the zoo has no scenery which can be deleted')
        local shop
        for _, e in zoo.buildings() do
            if e:type():get('deletable') then shop = e:type() break end
        end
        assert(shop, 'the zoo has no building which can be deleted')
        local kinds = { shop, scenery, animal:type(), keeper:type() }
        local places = { around(building:tile()), around(building:tile()), home:tiles(), around(building:tile()) }
        pairs_of = {}
        for index, type in kinds do
            pairs_of[index] = {}
            for _ = 1, 8 do table.insert(pairs_of[index], place(type, places[index])) end
        end",
    );

    if failures.is_empty() {
        for (index, class) in ["building", "scenery", "animal", "keeper"].into_iter().enumerate() {
            let mut entity = |number: usize| {
                let code = format!("return pairs_of[{}][{number}]:id()", index + 1);
                let id: i32 = execute_within(&code, Duration::from_secs(60)).ok().and_then(|id| id.parse().ok()).unwrap_or(0);
                globals().ztworldmgr().get_entity(id, false) as u32
            };
            let subjects: Vec<u32> = (1..=8).map(&mut entity).collect();
            if subjects.contains(&0) {
                failures.push(format!("a {class} is missing"));
                continue;
            }
            // (delete at once, free, ask and be declined)
            let cases = [(0i8, 0u8, false), (1, 0, false), (0, 1, false), (0, 0, true)];
            for (pair, (delete, free, declined)) in subjects.chunks(2).zip(cases) {
                save_to_memory(free_address, free);
                save_to_memory(view + MAPVIEW_CONFIRMS, u8::from(declined));
                let real = observe(view, pair[0], || unsafe { REMOVE_ENTITY.vanilla()(view as *const u32, pair[0] as *const i32, delete) });
                let port = observe(view, pair[1], || unsafe { REMOVE_ENTITY.hooked()(view as *const u32, pair[1] as *const i32, delete) });
                save_to_memory(free_address, free_was);
                if real != port {
                    failures.push(format!("{class}, delete {delete}, free {free}, declined {declined}: real {real:?}, port {port:?}"));
                }
                // Declining keeps what was asked about, which animals and keepers always are.
                let asked = declined && (matches!(class, "animal" | "keeper") || !real.dialogs.is_empty());
                if real.gone == asked || (asked && real.dialogs.len() != 1) {
                    failures.push(format!("{class}, delete {delete}, free {free}, declined {declined}: {real:?}"));
                }
                // A keeper pays nothing back, and nothing does where sales are free.
                if delete == 0 && !declined && real.money.is_empty() != (free != 0 || class == "keeper") {
                    failures.push(format!("{class}, free {free}: {} words of money changed", real.money.len()));
                }
            }
        }
        // A null entity is left alone.
        unsafe {
            REMOVE_ENTITY.vanilla()(view as *const u32, std::ptr::null(), 0);
            REMOVE_ENTITY.hooked()(view as *const u32, std::ptr::null(), 0);
        }
    }

    save_to_memory(view + MAPVIEW_CONFIRMS, asks);
    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    set_running(was_running);
    events::clear();
    reset_console();
    finish_test(test_name, failures, failure_log)
}


/// `ZTMAPVIEW_STAGE2_CONTAINERS_AND_UNDO_LIVE`: verifies all Stage 2 detours are enabled and compares
/// `ZTMVTempEntityList::addEntity`, `ZTMapView::getTempEntity`, `UBEntry::UBEntry`, `ZTUndoBuffer::addAction`,
/// `ZTUndoBuffer::clear`, `ZTMapView::addUndoAction`, `ZTMapView::clearUndoActions`, and
/// `ZTMapView::clearConflictingEntities` between `.vanilla()`, the Rust port, and `.hooked()`.
pub(crate) fn run_ztmapview_stage2_containers_and_undo_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        standalone::OPERATOR_NEW,
        ztmapview::{ADD_UNDO_ACTION, CLEAR_CONFLICTING_ENTITIES, CLEAR_UNDO_ACTIONS},
        ztmvtempentitylist::ADD_ENTITY as TEMP_ENTITY_LIST_ADD_ENTITY,
        ztundobuffer::{ADD_ACTION, CLEAR as UNDO_CLEAR},
    };
    use std::sync::Mutex;

    use crate::ztmapview::{selection, temp_entities, undo_buffer};

    static CALL_LOG: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());
    unsafe extern "thiscall" fn fake_dtor(this: u32, flags: u32) -> u32 {
        CALL_LOG.lock().unwrap().push((this, flags, 0x18));
        this
    }
    unsafe extern "thiscall" fn fake_unhighlight(this: u32, a: u32, b: u32) {
        CALL_LOG.lock().unwrap().push((this, a, b));
    }

    let test_name = "ZTMAPVIEW_STAGE2_CONTAINERS_AND_UNDO_LIVE";
    let mut failures: Vec<String> = Vec::new();

    for (name, enabled) in temp_entities::detour_status()
        .into_iter()
        .chain(undo_buffer::live_support::detour_status())
        .chain(selection::detour_status())
        .chain(detour_status())
    {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }

    let alloc_str = |s: &[u8]| -> (u32, u32, u32) {
        let buf = crate::std_vectors::allocate((s.len() + 1) as u32);
        for (i, &b) in s.iter().enumerate() {
            save_to_memory::<u8>(buf + i as u32, b);
        }
        save_to_memory::<u8>(buf + s.len() as u32, 0);
        (buf, buf + s.len() as u32, buf + s.len() as u32 + 1)
    };
    let read_str = |entry_str_off: u32| -> Vec<u8> {
        let b: u32 = get_from_memory(entry_str_off);
        let e: u32 = get_from_memory(entry_str_off + 4);
        (b..e).map(get_from_memory::<u8>).collect()
    };

    // 1. ZTMVTempEntityList::addEntity + ZTMapView::getTempEntity
    {
        let mut fake_mv = [0u32; 0x100];
        let mut results = Vec::new();
        for pole in 0..3 {
            let head = crate::std_vectors::allocate(12);
            save_to_memory::<u32>(head, head);
            save_to_memory::<u32>(head + 4, head);
            save_to_memory::<u32>(head + 8, 0);
            let list = unsafe { OPERATOR_NEW.original()(8) } as u32;
            save_to_memory::<u32>(list, 0);
            save_to_memory::<u32>(list + 4, head);
            fake_mv[0x36c / 4] = head;
            let mv_ptr = fake_mv.as_ptr() as u32;

            let empty_get = match pole {
                0 => unsafe { temp_entities::GET_TEMP_ENTITY.vanilla()(mv_ptr as *const u32) },
                1 => temp_entities::get_temp_entity(mv_ptr),
                _ => unsafe { temp_entities::GET_TEMP_ENTITY.hooked()(mv_ptr as *const u32) },
            };
            let item = match pole {
                0 => unsafe { TEMP_ENTITY_LIST_ADD_ENTITY.vanilla()(list as *const u32, 0x1234_5678, 0x8765_4321u32 as *const i32) as u32 },
                1 => unsafe { temp_entities::add_temp_entity(list, 0x1234_5678, 0x8765_4321) },
                _ => unsafe { TEMP_ENTITY_LIST_ADD_ENTITY.hooked()(list as *const u32, 0x1234_5678, 0x8765_4321u32 as *const i32) as u32 },
            };
            let non_empty_get = match pole {
                0 => unsafe { temp_entities::GET_TEMP_ENTITY.vanilla()(mv_ptr as *const u32) },
                1 => temp_entities::get_temp_entity(mv_ptr),
                _ => unsafe { temp_entities::GET_TEMP_ENTITY.hooked()(mv_ptr as *const u32) },
            };
            let words: [u32; 5] = get_from_memory(item);
            results.push((empty_get, non_empty_get, words));
            // Zero owned entity before destroying list so fake pointer isn't deleted
            save_to_memory::<u32>(item + 0x10, 0);
            unsafe { temp_entities::destroy_temp_entity_list(list, 1) };
        }
        if results[0] != results[1] || results[0] != results[2] {
            failures.push(format!("addEntity/getTempEntity mismatch: {results:x?}"));
        }
    }

    // 2. UBEntry::UBEntry (null and non-null pos_ptr, empty and non-empty label)
    for (has_pos, label) in [(false, b"".as_slice()), (true, b"undo-test".as_slice())] {
        let pos = [10u32, 20, 30];
        let pos_ptr = if has_pos { pos.as_ptr() } else { std::ptr::null() };
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let mut buf = [0xaa55_aa55u32; 0x3c / 4];
            let (b, e, c) = alloc_str(label);
            let ret = match pole {
                0 => unsafe {
                    undo_buffer::UB_ENTRY_CTOR.vanilla()(
                        buf.as_mut_ptr().cast(),
                        7,
                        0x1111,
                        0x2222,
                        pos_ptr,
                        5,
                        6,
                        7,
                        8,
                        9,
                        10,
                        b as *const u32,
                        e as i32,
                        c as i32,
                    ) as u32
                },
                1 => undo_buffer::construct_ub_entry(buf.as_mut_ptr() as u32, 7, 0x1111, 0x2222, pos_ptr as u32, 5, 6, 7, 8, 9, 10, b, e, c),
                _ => unsafe {
                    undo_buffer::UB_ENTRY_CTOR.hooked()(
                        buf.as_mut_ptr().cast(),
                        7,
                        0x1111,
                        0x2222,
                        pos_ptr,
                        5,
                        6,
                        7,
                        8,
                        9,
                        10,
                        b as *const u32,
                        e as i32,
                        c as i32,
                    ) as u32
                },
            };
            let copied = read_str(buf.as_ptr() as u32 + 0x30);
            let out_b = buf[0x30 / 4];
            let out_c = buf[0x38 / 4];
            if out_b != 0 {
                crate::vanilla_pool::free(out_b, out_c.wrapping_sub(out_b));
            }
            snaps.push((ret == buf.as_ptr() as u32, buf[..0x30 / 4].to_vec(), copied));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("UBEntry::UBEntry(has_pos={has_pos}) mismatch: {snaps:?}"));
        }
    }

    // 3. ZTUndoBuffer::addAction + ZTUndoBuffer::clear
    {
        let mut fake_vt = [0u32; 8];
        fake_vt[0x18 / 4] = fake_dtor as *const () as usize as u32;
        let fake_ent = [fake_vt.as_ptr() as u32];
        let fake_ent_ptr = fake_ent.as_ptr() as u32;

        let mut snaps = Vec::new();
        for pole in 0..3 {
            let head = crate::std_vectors::allocate(0x48);
            save_to_memory::<u32>(head, head);
            save_to_memory::<u32>(head + 4, head);
            let mut ub = [0u32; 4]; // +0x4 locked, +0x8 head, +0xc pending_clear
            ub[2] = head;
            let ub_ptr = ub.as_mut_ptr() as u32;

            // Add action kind 1 and kind 2 (with fake entity), then clear(1)
            let (b1, e1, c1) = alloc_str(b"first");
            let (b2, e2, c2) = alloc_str(b"second");
            CALL_LOG.lock().unwrap().clear();
            match pole {
                0 => crate::detour_toggles::with_disabled(
                    |m, _| m.contains("undo_buffer"),
                    || unsafe {
                        ADD_ACTION.vanilla()(ub_ptr as *const u32, 1, 0x100, 0, std::ptr::null(), 0, 0, 0, 0, 0, std::ptr::null(), b1 as *const u32, e1 as i32, c1 as i32);
                        ADD_ACTION.vanilla()(ub_ptr as *const u32, 2, fake_ent_ptr, 0, std::ptr::null(), 0, 0, 0, 0, 0, std::ptr::null(), b2 as *const u32, e2 as i32, c2 as i32);
                    },
                ),
                1 => {
                    undo_buffer::add_action(ub_ptr, 1, 0x100, 0, 0, 0, 0, 0, 0, 0, 0, b1, e1, c1);
                    undo_buffer::add_action(ub_ptr, 2, fake_ent_ptr, 0, 0, 0, 0, 0, 0, 0, 0, b2, e2, c2);
                }
                _ => unsafe {
                    ADD_ACTION.hooked()(ub_ptr as *const u32, 1, 0x100, 0, std::ptr::null(), 0, 0, 0, 0, 0, std::ptr::null(), b1 as *const u32, e1 as i32, c1 as i32);
                    ADD_ACTION.hooked()(ub_ptr as *const u32, 2, fake_ent_ptr, 0, std::ptr::null(), 0, 0, 0, 0, 0, std::ptr::null(), b2 as *const u32, e2 as i32, c2 as i32);
                },
            }
            let mut entries = Vec::new();
            let mut node: u32 = get_from_memory(head);
            while node != head {
                entries.push((get_from_memory::<u32>(node + 8), get_from_memory::<u32>(node + 0xc), read_str(node + 0x38)));
                node = get_from_memory(node);
            }
            match pole {
                0 => crate::detour_toggles::with_disabled(
                    |m, _| m.contains("undo_buffer"),
                    || unsafe { UNDO_CLEAR.vanilla()(ub_ptr as *const u32, 1) },
                ),
                1 => undo_buffer::clear(ub_ptr, 1),
                _ => unsafe { UNDO_CLEAR.hooked()(ub_ptr as *const u32, 1) },
            }
            let cleared = get_from_memory::<u32>(head) == head && get_from_memory::<u32>(head + 4) == head;
            let log = CALL_LOG.lock().unwrap().clone();
            snaps.push((entries, cleared, log));
            crate::vanilla_pool::free(head, 0x48);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("ZTUndoBuffer addAction/clear mismatch: {snaps:?}"));
        }
    }

    // 4. ZTMapView::addUndoAction + ZTMapView::clearUndoActions on live map view
    {
        let view = crate::bfuimgr::map_view();
        undo_buffer::clear_undo_actions(view, 0);
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let (b1, e1, c1) = alloc_str(b"mv-undo");
            let (b2, e2, c2) = alloc_str(b"mv-dup");
            match pole {
                0 => crate::detour_toggles::with_disabled(
                    |m, _| m.contains("undo_buffer"),
                    || unsafe {
                        ADD_UNDO_ACTION.vanilla()(view as *const u32, 2, 0x2222, 0, std::ptr::null(), u32::MAX, 0, 0, 0, 0, std::ptr::null(), b1 as *const u32, e1 as i32, c1 as i32);
                        ADD_UNDO_ACTION.vanilla()(view as *const u32, 2, 0x2222, 0, std::ptr::null(), u32::MAX, 0, 0, 0, 0, std::ptr::null(), b2 as *const u32, e2 as i32, c2 as i32);
                    },
                ),
                1 => {
                    undo_buffer::add_undo_action(view, 2, 0x2222, 0, 0, u32::MAX, 0, 0, 0, 0, 0, b1, e1, c1);
                    undo_buffer::add_undo_action(view, 2, 0x2222, 0, 0, u32::MAX, 0, 0, 0, 0, 0, b2, e2, c2);
                }
                _ => unsafe {
                    ADD_UNDO_ACTION.hooked()(view as *const u32, 2, 0x2222, 0, std::ptr::null(), u32::MAX, 0, 0, 0, 0, std::ptr::null(), b1 as *const u32, e1 as i32, c1 as i32);
                    ADD_UNDO_ACTION.hooked()(view as *const u32, 2, 0x2222, 0, std::ptr::null(), u32::MAX, 0, 0, 0, 0, std::ptr::null(), b2 as *const u32, e2 as i32, c2 as i32);
                },
            }
            let count_after_add = undo_actions(view);
            match pole {
                0 => crate::detour_toggles::with_disabled(
                    |m, _| m.contains("undo_buffer"),
                    || unsafe { CLEAR_UNDO_ACTIONS.vanilla()(view as *const u32, 0) },
                ),
                1 => undo_buffer::clear_undo_actions(view, 0),
                _ => unsafe { CLEAR_UNDO_ACTIONS.hooked()(view as *const u32, 0) },
            }
            let count_after_clear = undo_actions(view);
            snaps.push((count_after_add, count_after_clear));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] || snaps[0] != (1, 0) {
            failures.push(format!("ZTMapView addUndoAction/clearUndoActions mismatch: {snaps:?}"));
        }
    }

    // 5. ZTMapView::clearConflictingEntities (single-key erase + clear-all)
    {
        let mut fake_vt = [0u32; 0xe0 / 4];
        fake_vt[0xd0 / 4] = fake_unhighlight as *const () as usize as u32;
        let fake_a = [fake_vt.as_ptr() as u32];
        let fake_b = [fake_vt.as_ptr() as u32];
        let ea = fake_a.as_ptr() as u32;
        let eb = fake_b.as_ptr() as u32;
        let (lo, hi) = if ea < eb { (ea, eb) } else { (eb, ea) };

        let mut snaps = Vec::new();
        for pole in 0..3 {
            let mut fake_mv = [0u32; 0x460 / 4];
            let head = crate::std_vectors::allocate(0x14);
            let n_lo = crate::std_vectors::allocate(0x14);
            let n_hi = crate::std_vectors::allocate(0x14);
            // Build valid 2-node RB-tree: root = n_lo (black), right child = n_hi (red)
            save_to_memory::<[u32; 5]>(head, [0, n_lo, n_lo, n_hi, 0]);
            save_to_memory::<[u32; 5]>(n_lo, [1, head, 0, n_hi, lo]);
            save_to_memory::<[u32; 5]>(n_hi, [0, n_lo, 0, 0, hi]);
            fake_mv[0x440 / 4] = head;
            fake_mv[0x444 / 4] = 2;
            let mv_ptr = fake_mv.as_mut_ptr() as u32;

            CALL_LOG.lock().unwrap().clear();
            match pole {
                0 => unsafe {
                    CLEAR_CONFLICTING_ENTITIES.vanilla()(mv_ptr as *const u32, lo as *const i32);
                    CLEAR_CONFLICTING_ENTITIES.vanilla()(mv_ptr as *const u32, std::ptr::null());
                },
                1 => {
                    selection::clear_conflicting_entities(mv_ptr, lo);
                    selection::clear_conflicting_entities(mv_ptr, 0);
                }
                _ => unsafe {
                    CLEAR_CONFLICTING_ENTITIES.hooked()(mv_ptr as *const u32, lo as *const i32);
                    CLEAR_CONFLICTING_ENTITIES.hooked()(mv_ptr as *const u32, std::ptr::null());
                },
            }
            let count_after = fake_mv[0x444 / 4];
            let root_after: u32 = get_from_memory(head + 4);
            let left_after: u32 = get_from_memory(head + 8);
            let right_after: u32 = get_from_memory(head + 0xc);
            let log = CALL_LOG.lock().unwrap().clone();
            snaps.push((count_after, root_after == 0, left_after == head, right_after == head, log));
            crate::vanilla_pool::free(head, 0x14);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("clearConflictingEntities mismatch: {snaps:x?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}


/// `ZTMAPVIEW_STAGE2_SELECTION_AND_REMOVAL_LIVE`: compares `setSelectedEntity`, `prepareToDeleteEntity`,
/// `pickUpSelectedEntity`, `cancelEntityMove`, `cancelCurrentOperation`, `confirmRemove`, `removeSelectedEntity`,
/// and `removeEntityFromMap` (including `is_undo = 1`) between `.vanilla()` and `.hooked()` on live zoo entities,
/// reloading the zoo afterwards.
pub(crate) fn run_ztmapview_stage2_selection_and_removal_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztmapview::{
        CANCEL_CURRENT_OPERATION, CANCEL_ENTITY_MOVE, PICK_UP_SELECTED_ENTITY, PREPARE_TO_DELETE_ENTITY,
        REMOVE_ENTITY_FROM_MAP, REMOVE_SELECTED_ENTITY, SET_SELECTED_ENTITY_0,
    };

    use crate::ztmapview::{removal, temp_entities};

    let test_name = "ZTMAPVIEW_STAGE2_SELECTION_AND_REMOVAL_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let view = crate::bfuimgr::map_view();
    let asks: u8 = get_from_memory(view + MAPVIEW_CONFIRMS);
    let was_running = set_running(1);

    // 1. setSelectedEntity across live entity classes (show_panel = false and true)
    {
        let world = globals().ztworldmgr();
        let mut sample = Vec::new();
        for e in world.entity_array() {
            if sample.len() >= 12 {
                break;
            }
            sample.push(e);
        }
        for &e in &sample {
            for show in [false, true] {
                let mut snaps = Vec::new();
                for pole in 0..2 {
                    unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, std::ptr::null(), false) };
                    if pole == 0 {
                        crate::detour_toggles::with_disabled(
                            |m, _| m.contains("selection"),
                            || unsafe { SET_SELECTED_ENTITY_0.vanilla()(view as *const u32, e as *const u32, show) },
                        );
                    } else {
                        unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, e as *const u32, show) };
                    }
                    let sel: u32 = get_from_memory(view + 0x438);
                    let followed: u8 = get_from_memory(view + 0x43c);
                    snaps.push((sel, followed));
                }
                if snaps[0] != snaps[1] {
                    failures.push(format!("setSelectedEntity(e={e:#x}, show={show}) mismatch: {snaps:x?}"));
                }
            }
        }
        unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, std::ptr::null(), true) };
    }

    // 2. pickUpSelectedEntity + cancelEntityMove + cancelCurrentOperation + prepareToDeleteEntity
    reset_console();
    prepare_subjects(&mut failures);
    if failures.is_empty() {
        let animal_id: i32 = execute_within("return animal:id()", Duration::from_secs(30))
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let animal = globals().ztworldmgr().get_entity(animal_id, false) as u32;
        if animal == 0 {
            failures.push("missing live animal subject".to_string());
        } else {
            let mut snaps = Vec::new();
            for pole in 0..2 {
                unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, animal as *const u32, false) };
                if pole == 0 {
                    crate::detour_toggles::with_disabled(
                        |m, _| m.contains("selection") || m.contains("temp_entities"),
                        || unsafe { PICK_UP_SELECTED_ENTITY.vanilla()(view as *const u32) },
                    );
                } else {
                    unsafe { PICK_UP_SELECTED_ENTITY.hooked()(view as *const u32) };
                }
                let moving_after_pickup: u8 = get_from_memory(view + 0x40c);
                let temp_after_pickup = temp_entities::get_temp_entity(view);
                let picked_flag: u8 = get_from_memory(animal + 0x143);

                if pole == 0 {
                    crate::detour_toggles::with_disabled(
                        |m, _| m.contains("selection") || m.contains("temp_entities"),
                        || unsafe { CANCEL_ENTITY_MOVE.vanilla()(view as *const u32, 1) },
                    );
                } else {
                    unsafe { CANCEL_ENTITY_MOVE.hooked()(view as *const u32, 1) };
                }
                let moving_after_cancel: u8 = get_from_memory(view + 0x40c);
                let temp_after_cancel = temp_entities::get_temp_entity(view);
                let sel_after_cancel: u32 = get_from_memory(view + 0x438);

                // cancelCurrentOperation clears the selected entity
                if pole == 0 {
                    crate::detour_toggles::with_disabled(
                        |m, _| m.contains("selection") || m.contains("temp_entities"),
                        || unsafe { CANCEL_CURRENT_OPERATION.vanilla()(view as *const u32, 0) },
                    );
                } else {
                    unsafe { CANCEL_CURRENT_OPERATION.hooked()(view as *const u32, 0) };
                }
                let sel_after_cancel_op: u32 = get_from_memory(view + 0x438);

                // prepareToDeleteEntity clears selection
                unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, animal as *const u32, false) };
                if pole == 0 {
                    crate::detour_toggles::with_disabled(
                        |m, _| m.contains("selection") || m.contains("temp_entities"),
                        || unsafe { PREPARE_TO_DELETE_ENTITY.vanilla()(view as *const u32, animal as *const u32) },
                    );
                } else {
                    unsafe { PREPARE_TO_DELETE_ENTITY.hooked()(view as *const u32, animal as *const u32) };
                }
                let sel_after_prepare: u32 = get_from_memory(view + 0x438);

                snaps.push((
                    moving_after_pickup,
                    temp_after_pickup,
                    picked_flag,
                    moving_after_cancel,
                    temp_after_cancel,
                    sel_after_cancel,
                    sel_after_cancel_op,
                    sel_after_prepare,
                ));
            }
            if snaps[0] != snaps[1] {
                failures.push(format!("pickup/cancel/prepare mismatch: {snaps:x?}"));
            }

            // 3. confirmRemove (both MAPVIEW_CONFIRMS = 0 and 1, answered both yes=6 and no=7 under dialog recorder)
            for confirm_flag in [0u8, 1u8] {
                save_to_memory(view + MAPVIEW_CONFIRMS, confirm_flag);
                for answer in [7u32, 6u32] {
                    let mut csnaps = Vec::new();
                    for pole in 0..3 {
                        scenario_dialog_recorder::begin_capture();
                        scenario_dialog_recorder::set_confirm_answer(answer);
                        let ok = match pole {
                            0 => unsafe { removal::CONFIRM_REMOVE.vanilla()(view as *const u32, animal, 0x9a as *const u32, 250) },
                            1 => removal::confirm_remove(view, animal, 0x9a, 250),
                            _ => unsafe { removal::CONFIRM_REMOVE.hooked()(view as *const u32, animal, 0x9a as *const u32, 250) },
                        };
                        let dialogs = scenario_dialog_recorder::end_capture();
                        csnaps.push((ok, dialogs));
                    }
                    let expected_ok = confirm_flag == 0 || answer == 6;
                    if csnaps[0] != csnaps[1] || csnaps[0] != csnaps[2] || csnaps[0].0 != expected_ok {
                        failures.push(format!(
                            "confirmRemove(flag={confirm_flag}, answer={answer}, expected={expected_ok}) mismatch: {csnaps:?}"
                        ));
                    }
                }
            }
        }
    }

    // 4. removeSelectedEntity + removeEntityFromMap(is_undo=1) on spawned animal pairs
    check(
        &mut failures,
        "spawning pairs for Stage 2 removal",
        "s2_pairs = {}
        local tiles = home:tiles()
        for i = 1, 4 do
            for _, t in tiles do
                local e = zoo.spawn(animal:type(), t)
                if e then s2_pairs[i] = e break end
            end
            assert(s2_pairs[i], 'failed to spawn animal')
        end",
    );
    if failures.is_empty() {
        let get_pair = |idx: usize| -> u32 {
            let code = format!("return s2_pairs[{idx}]:id()");
            let id: i32 = execute_within(&code, Duration::from_secs(30)).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            globals().ztworldmgr().get_entity(id, false) as u32
        };
        let (a0, a1, a2, a3) = (get_pair(1), get_pair(2), get_pair(3), get_pair(4));
        if [a0, a1, a2, a3].contains(&0) {
            failures.push("missing spawned animal for removeSelectedEntity/removeEntityFromMap".to_string());
        } else {
            save_to_memory(view + MAPVIEW_CONFIRMS, 0u8);
            let r_real = observe(view, a0, || {
                unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, a0 as *const u32, false) };
                crate::detour_toggles::with_disabled(
                    |m, _| m.contains("selection") || m.contains("removal") || m.contains("undo_buffer"),
                    || unsafe { REMOVE_SELECTED_ENTITY.vanilla()(view as *const u32, 1) },
                );
            });
            let r_port = observe(view, a1, || {
                unsafe { SET_SELECTED_ENTITY_0.hooked()(view as *const u32, a1 as *const u32, false) };
                unsafe { REMOVE_SELECTED_ENTITY.hooked()(view as *const u32, 1) };
            });
            if r_real != r_port {
                failures.push(format!("removeSelectedEntity mismatch: real={r_real:?} port={r_port:?}"));
            }

            let u_real = observe(view, a2, || {
                crate::detour_toggles::with_disabled(
                    |m, _| m.contains("selection") || m.contains("removal") || m.contains("undo_buffer"),
                    || unsafe { REMOVE_ENTITY_FROM_MAP.vanilla()(view as *const u32, a2 as *const i32, -100.0, 1, std::ptr::null(), 1) },
                );
            });
            let u_port = observe(view, a3, || unsafe {
                REMOVE_ENTITY_FROM_MAP.hooked()(view as *const u32, a3 as *const i32, -100.0, 1, std::ptr::null(), 1);
            });
            if u_real != u_port {
                failures.push(format!("removeEntityFromMap(is_undo=1) mismatch: real={u_real:?} port={u_port:?}"));
            }
        }
    }

    save_to_memory(view + MAPVIEW_CONFIRMS, asks);
    if !run_load_live_zoo(&mut None) {
        failures.push("the test zoo did not reload".to_string());
    }
    set_running(was_running);
    events::clear();
    reset_console();
    finish_test(test_name, failures, failure_log)
}


/// `ZTMAPVIEW_STAGE3_PLACEMENT_CHECKS_LIVE`: verifies all 8 callable Stage 3 placement-check detours
/// (`BFTile::hasSharedEntity`, `BFMap::canAddPath`, `BFMap::getChangedTerrainBounds`, `BFMap::validateSelection`
/// [subsuming `0x489303`], `BFMap::getBlockingEntities`, `ZTMapView::checkLandPlacement`,
/// `ZTMapView::checkFencePlacement`, `ZTMapView::getBaseTileUnderWaterSurface`) against `.vanilla()`, the Rust port,
/// and `.hooked()` on the live zoo.
pub(crate) fn run_ztmapview_stage3_placement_checks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::{
        bfentity::geometry::tile_at,
        bfmap, bftile,
        std_trees,
        vanilla_rbtree::{rb_tree_destroy, SET_NODE_SIZE},
        ztmapview::placement_checks,
    };

    let test_name = "ZTMAPVIEW_STAGE3_PLACEMENT_CHECKS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    for (name, enabled) in placement_checks::detour_status() {
        if !enabled {
            failures.push(format!("placement_checks detour {name} is not enabled"));
        }
    }

    let view = crate::bfuimgr::map_view();
    let map: u32 = get_from_memory(view + 0x360);
    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);

    // 1. BFTile::hasSharedEntity
    {
        let mut tiles = vec![0u32];
        for &(x, y) in &[(0, 0), (1, 1), (5, 5), (10, 10), (10, 11), (11, 10), (15, 15), (20, 20), (width / 2, height / 2)] {
            let t = tile_at(map, x, y);
            if t != 0 {
                tiles.push(t);
            }
        }
        // Also include tiles under live entities so shared multi-tile entities are exercised.
        for e in globals().ztworldmgr().entity_array().into_iter().take(20) {
            let t = unsafe { crate::bfentity::geometry::get_tile(e) };
            if t != 0 && !tiles.contains(&t) {
                tiles.push(t);
                let nb = bfmap::get_neighbor(map, t, 2);
                if nb != 0 && !tiles.contains(&nb) {
                    tiles.push(nb);
                }
            }
        }
        for &a in tiles.iter().filter(|&&t| t != 0).take(16) {
            for &b in tiles.iter().take(16) {
                let r0 = unsafe { bftile::HAS_SHARED_ENTITY.vanilla()(a as *const u32, b as *const u32) };
                let r1 = bftile::has_shared_entity(a, b);
                let r2 = unsafe { bftile::HAS_SHARED_ENTITY.hooked()(a as *const u32, b as *const u32) };
                if r0 != r1 || r0 != r2 {
                    failures.push(format!("hasSharedEntity({a:#x}, {b:#x}) mismatch: {r0}/{r1}/{r2}"));
                    break;
                }
            }
        }
    }

    // 2. BFMap::canAddPath
    {
        let coords = [
            [-64, 0, 0],
            [0, -64, 0],
            [0, 0, 0],
            [64 * 2, 64 * 2, 0],
            [64 * (width / 2), 64 * (height / 2), 0],
            [64 * (width / 2) + 32, 64 * (height / 2) + 32, 0],
            [64 * width, 0, 0],
            [0, 64 * height, 0],
        ];
        let mut all_positions: Vec<[i32; 3]> = coords.to_vec();
        for x in (0..width).step_by(5) {
            for y in (0..height).step_by(5) {
                all_positions.push([x * 64 + 16, y * 64 + 16, 0]);
            }
        }
        for pos in all_positions {
            let r0 = unsafe { bfmap::CAN_ADD_PATH.vanilla()(map as *const u32, pos.as_ptr()) };
            let r1 = bfmap::can_add_path(map, pos);
            let r2 = unsafe { bfmap::CAN_ADD_PATH.hooked()(map as *const u32, pos.as_ptr()) };
            if r0 != r1 || r0 != r2 {
                failures.push(format!("canAddPath({pos:?}) mismatch: {r0}/{r1}/{r2}"));
                break;
            }
        }
    }

    // 3. BFMap::getChangedTerrainBounds (both empty and populated saved-terrain tree)
    {
        let run_bounds = |use_pending: bool| -> Vec<(i32, i32, i32)> {
            let mut out = Vec::new();
            let (mut x0, mut y0, mut s0) = (0, 0u32, 0);
            unsafe { bfmap::GET_CHANGED_TERRAIN_BOUNDS.vanilla()(map as *const u32, &mut x0, &mut y0, &mut s0, u8::from(use_pending) as i8) };
            out.push((x0, y0 as i32, s0));
            out.push(bfmap::changed_terrain_bounds(map, use_pending));
            let (mut x2, mut y2, mut s2) = (0, 0u32, 0);
            unsafe { bfmap::GET_CHANGED_TERRAIN_BOUNDS.hooked()(map as *const u32, &mut x2, &mut y2, &mut s2, u8::from(use_pending) as i8) };
            out.push((x2, y2 as i32, s2));
            out
        };
        for use_pending in [false, true] {
            let snaps = run_bounds(use_pending);
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("getChangedTerrainBounds(empty, use_pending={use_pending}) mismatch: {snaps:?}"));
            }
        }
        let saved_count: u32 = get_from_memory(map + 0x40);
        if saved_count == 0 {
            for &(tx, ty) in &[(4, 6), (12, 5), (8, 15)] {
                let t = tile_at(map, tx, ty);
                if t != 0 {
                    bfmap::save_tile_terrain(map, t);
                }
            }
            let snaps = run_bounds(false);
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("getChangedTerrainBounds(populated) mismatch: {snaps:?}"));
            }
            bfmap::clear_tile_terrain(map, false);
        }
    }

    // 4. BFMap::validateSelection (subsuming validateSelection_tail_0x489303)
    {
        let orig_bounds: [i32; 4] = get_from_memory(map + 0x1c);
        save_to_memory(map + 0x1c, [0i32, 0, 8.min(width), 8.min(height)]);
        for terrain in [0u32, 1, 3, 14, 999] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                match pole {
                    0 => unsafe { bfmap::VALIDATE_SELECTION.vanilla()(map as *const u32, terrain) },
                    1 => bfmap::validate_selection(map, terrain),
                    _ => unsafe { bfmap::VALIDATE_SELECTION.hooked()(map as *const u32, terrain) },
                }
                let begin: u32 = get_from_memory(map);
                let end: u32 = get_from_memory(map + 4);
                let mut tiles = Vec::new();
                let mut cur = begin;
                while cur != end {
                    tiles.push(get_from_memory::<u32>(cur));
                    cur = cur.wrapping_add(4);
                }
                snaps.push(tiles);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("validateSelection(terrain={terrain}) mismatch: lens {}/{}/{}", snaps[0].len(), snaps[1].len(), snaps[2].len()));
            }
        }
        save_to_memory(map + 0x1c, orig_bounds);
        save_to_memory(map + 4, get_from_memory::<u32>(map));
    }

    // 5. BFMap::getBlockingEntities
    {
        let read_ptr_set = |set_ptr: u32| -> Vec<u32> {
            let head: u32 = get_from_memory(set_ptr);
            let mut out = Vec::new();
            if head == 0 {
                return out;
            }
            let mut node: u32 = get_from_memory(head + 8);
            while node != head {
                out.push(get_from_memory::<u32>(node + 0x10));
                let right: u32 = get_from_memory(node + 0xc);
                if right != 0 {
                    node = right;
                    loop {
                        let left: u32 = get_from_memory(node + 8);
                        if left == 0 {
                            break;
                        }
                        node = left;
                    }
                } else {
                    let mut parent: u32 = get_from_memory(node + 4);
                    while node == get_from_memory::<u32>(parent + 0xc) {
                        node = parent;
                        parent = get_from_memory(node + 4);
                    }
                    if get_from_memory::<u32>(node + 0xc) != parent {
                        node = parent;
                    }
                }
            }
            out
        };

        let sample_entities: Vec<u32> = globals().ztworldmgr().entity_array().into_iter().take(12).collect();
        for &e in &sample_entities {
            let epos: [i32; 3] = [get_from_memory(e + 0x114), get_from_memory(e + 0x118), get_from_memory(e + 0x11c)];
            for pos in [epos, [64 * (width / 2), 64 * (height / 2), 0], [0, 0, 0]] {
                let mut snaps = Vec::new();
                for pole in 0..3 {
                    let mut set_buf = [0u32; 4];
                    let set_ptr = set_buf.as_mut_ptr() as u32;
                    std_trees::construct_int_float_map(set_ptr, 0);
                    let res = match pole {
                        0 => unsafe { bfmap::GET_BLOCKING_ENTITIES.vanilla()(map as *const u32, e as *const std::ffi::c_void, pos.as_ptr(), set_ptr as *const std::ffi::c_void) },
                        1 => bfmap::get_blocking_entities(map, e, pos, set_ptr),
                        _ => unsafe { bfmap::GET_BLOCKING_ENTITIES.hooked()(map as *const u32, e as *const std::ffi::c_void, pos.as_ptr(), set_ptr as *const std::ffi::c_void) },
                    };
                    let items = read_ptr_set(set_ptr);
                    rb_tree_destroy(set_ptr, SET_NODE_SIZE);
                    snaps.push((res, items));
                }
                if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                    failures.push(format!("getBlockingEntities(e={e:#x}, pos={pos:?}) mismatch: {snaps:x?}"));
                    break;
                }
            }
        }
    }

    // 6. ZTMapView::checkLandPlacement
    {
        let mut entities = vec![0u32];
        entities.extend(globals().ztworldmgr().entity_array().into_iter().take(30));
        for e in entities {
            let r0 = unsafe { placement_checks::CHECK_LAND_PLACEMENT.vanilla()(e as *const std::ffi::c_void, std::ptr::null()) };
            let r1 = placement_checks::check_land_placement(e);
            let r2 = unsafe { placement_checks::CHECK_LAND_PLACEMENT.hooked()(e as *const std::ffi::c_void, std::ptr::null()) };
            if r0 != r1 || r0 != r2 {
                failures.push(format!("checkLandPlacement({e:#x}) mismatch: {r0}/{r1}/{r2}"));
                break;
            }
        }
    }

    // 7. ZTMapView::checkFencePlacement
    {
        let orig_dir: i32 = get_from_memory(view + 0x35c);
        let orig_3ac: u8 = get_from_memory(view + 0x3ac);
        let fences: Vec<u32> = globals()
            .ztworldmgr()
            .entity_array()
            .into_iter()
            .filter(|&e| {
                let et: u32 = get_from_memory(e + 0x128);
                et != 0 && crate::type_setters::is_cast_class(et, crate::type_setters::FENCE_TAG_RVA)
            })
            .take(6)
            .collect();
        for &f in &fences {
            let f_tile = unsafe { crate::bfentity::geometry::get_tile(f) };
            let test_tiles = [f_tile, tile_at(map, 0, 0), tile_at(map, width / 2, height / 2)];
            for &t in &test_tiles {
                if t == 0 {
                    continue;
                }
                let tx: i32 = get_from_memory(t + 0x34);
                let ty: i32 = get_from_memory(t + 0x38);
                for &dir in &[-1, 0, 2, 4, 6] {
                    for &flag in &[0u8, 1u8] {
                        save_to_memory(view + 0x35c, dir);
                        save_to_memory(view + 0x3ac, flag);
                        let r0 = unsafe { placement_checks::CHECK_FENCE_PLACEMENT.vanilla()(view as *const u32, f as *const std::ffi::c_void, t as *const u32, tx, ty, 0) };
                        let r1 = placement_checks::check_fence_placement(view, f, t, tx, ty);
                        let r2 = unsafe { placement_checks::CHECK_FENCE_PLACEMENT.hooked()(view as *const u32, f as *const std::ffi::c_void, t as *const u32, tx, ty, 0) };
                        if r0 != r1 || r0 != r2 {
                            failures.push(format!("checkFencePlacement(f={f:#x}, t={t:#x}, dir={dir}, flag={flag}) mismatch: {r0}/{r1}/{r2}"));
                            break;
                        }
                    }
                }
            }
        }
        save_to_memory(view + 0x35c, orig_dir);
        save_to_memory(view + 0x3ac, orig_3ac);
    }

    // 8. ZTMapView::getBaseTileUnderWaterSurface
    {
        let orig_rot: i32 = get_from_memory(map + 0x10);
        for rot in 0..4 {
            save_to_memory(map + 0x10, rot);
            for &(sx, sy) in &[(-50, -50), (0, 0), (160, 120), (320, 240), (480, 360)] {
                let mut p0 = [-1i32; 3];
                let mut p1 = [-1i32; 3];
                let mut p2 = [-1i32; 3];
                let t0 = unsafe { placement_checks::GET_BASE_TILE_UNDER_WATER_SURFACE.vanilla()(view as *const u32, p0.as_mut_ptr(), sx, sy) } as u32;
                let t1 = placement_checks::get_base_tile_under_water_surface(view, p1.as_mut_ptr() as u32, sx, sy);
                let t2 = unsafe { placement_checks::GET_BASE_TILE_UNDER_WATER_SURFACE.hooked()(view as *const u32, p2.as_mut_ptr(), sx, sy) } as u32;
                if t0 != t1 || t0 != t2 || p0 != p1 || p0 != p2 {
                    failures.push(format!("getBaseTileUnderWaterSurface(rot={rot}, {sx},{sy}) mismatch: t={t0:#x}/{t1:#x}/{t2:#x} p={p0:?}/{p1:?}/{p2:?}"));
                    break;
                }
            }
        }
        save_to_memory(map + 0x10, orig_rot);
    }

    finish_test(test_name, failures, failure_log)
}


/// `ZTMAPVIEW_STAGE4_PLACEMENT_PREVIEW_LIVE`: verifies all 3 callable Stage 4 placement-preview detours
/// (`ZTMapView::isObjectSurfacePlacement`, `ZTMapView::setTempEntity`, and `ZTMapView::setEntityPosition`, whose
/// three hot/cold split tails `0x004e1564`, `0x004e68bf`, and `0x004f885e` are non-callable internal continuations
/// subsumed by the `0x004ded90` detour) against `.vanilla()` on a live loaded zoo.
pub fn run_ztmapview_stage4_placement_preview_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use glam::i32::IVec3;
    use openzt_detour::generated::ztmapview::{SET_CURRENT_COST, SET_ENTITY_POSITION, SET_TEMP_ENTITY};

    use crate::{
        bfentity::orientation,
        globals::globals,
        type_setters::is_cast_class,
        util::{get_from_memory, save_to_memory, virtual_method},
        ztmapview::{placement_preview, selection, temp_entities},
    };

    const CAST_FENCE_RVA: u32 = 0x0023_8660;
    const CAST_SCENERY_RVA: u32 = 0x0023_8670;
    const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
    const CAST_PATH_RVA: u32 = 0x0023_86a0;
    const CAST_GUEST_RVA: u32 = 0x0023_8700;
    const CAST_STAFF_RVA: u32 = 0x0023_8710;

    let test_name = "ZTMAPVIEW_STAGE4_PLACEMENT_PREVIEW_LIVE";
    let mut failures = Vec::new();

    for (name, enabled) in placement_preview::detour_status() {
        if !enabled {
            failures.push(format!("Stage 4 detour not enabled: {name}"));
        }
    }

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    let map: u32 = get_from_memory(view + 0x360);
    if view == 0 || map == 0 {
        failures.push(format!("missing mapview ({view:#x}) or map ({map:#x})"));
        return finish_test(test_name, failures, failure_log);
    }
    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);

    // 1. ZTMapView::isObjectSurfacePlacement
    {
        let entities: Vec<u32> = globals().ztworldmgr().entity_array().into_iter().take(60).collect();
        for e in entities {
            let r0 = unsafe { placement_preview::IS_OBJECT_SURFACE_PLACEMENT.vanilla()(e as *const u32) };
            let r1 = placement_preview::is_object_surface_placement(e);
            let r2 = unsafe { placement_preview::IS_OBJECT_SURFACE_PLACEMENT.hooked()(e as *const u32) };
            if r0 != r1 || r0 != r2 {
                failures.push(format!("isObjectSurfacePlacement({e:#x}) mismatch: {r0}/{r1}/{r2}"));
                break;
            }
        }
    }

    // Helper: pick one representative live entity for each major category so we cover all branches of setEntityPosition
    // and setTempEntity (scenery, fence, path, animal, staff, guest).
    let all_entities: Vec<u32> = globals().ztworldmgr().entity_array().collect();
    let find_kind = |tag: u32, exclude_fence_path: bool| -> Option<u32> {
        all_entities.iter().copied().find(|&e| {
            let et: u32 = get_from_memory(e + 0x128);
            if et == 0 || !is_cast_class(et, tag) {
                return false;
            }
            if exclude_fence_path && (is_cast_class(et, CAST_FENCE_RVA) || is_cast_class(et, CAST_PATH_RVA)) {
                return false;
            }
            true
        })
    };

    let mut sample_entities = Vec::new();
    for cand in [
        find_kind(CAST_SCENERY_RVA, true),
        find_kind(CAST_FENCE_RVA, false),
        find_kind(CAST_PATH_RVA, false),
        find_kind(CAST_ANIMAL_RVA, false),
        find_kind(CAST_STAFF_RVA, false),
        find_kind(CAST_GUEST_RVA, false),
    ]
    .into_iter()
    .flatten()
    {
        if !sample_entities.contains(&cand) {
            sample_entities.push(cand);
        }
    }

    // 2. ZTMapView::setEntityPosition (subsuming tails 0x004e1564, 0x004e68bf, 0x004f885e)
    {
        let orig_edge_dir: u32 = get_from_memory(view + 0x35c);
        let mid_x = (width / 2) * 64;
        let mid_y = (height / 2) * 64;

        for &e in &sample_entities {
            let et: u32 = get_from_memory(e + 0x128);
            let is_path = is_cast_class(et, CAST_PATH_RVA);
            let is_fence = is_cast_class(et, CAST_FENCE_RVA);

            let orig_wpos: [i32; 3] = get_from_memory(e + 0x114);
            let orig_vpos: [i32; 3] = get_from_memory(e + 0xb4);
            let orig_rot: u32 = get_from_memory(e + 0x12c);

            let test_positions: &[[i32; 3]] = &[
                [mid_x + 10, mid_y + 50, 0],
                [mid_x + 50, mid_y + 10, 0],
                [mid_x + 10, mid_y + 10, 0],
                [mid_x + 50, mid_y + 50, 0],
                [16, 16, 0],
                orig_wpos,
            ];

            for &pos in test_positions {
                for &update_dir in &[false, true] {
                    let mut snaps = Vec::new();
                    for pole in 0..3 {
                        // Reset entity & mapview before each pole
                        save_to_memory(view + 0x35c, orig_edge_dir);
                        save_to_memory(e + 0xb4, orig_vpos);
                        save_to_memory(e + 0x12c, orig_rot);
                        unsafe { orientation::set_world_pos(e, orig_wpos.as_ptr() as u32) };
                        selection::clear_conflicting_entities(view, 0);

                        let mut held = [0u32; 6];
                        held[1] = 100.0f32.to_bits();
                        held[4] = e;
                        let held_ptr = held.as_mut_ptr() as u32;
                        save_to_memory::<u8>(held_ptr + 0xa, u8::from(is_path));
                        save_to_memory::<u8>(held_ptr + 0xb, u8::from(is_fence));

                        match pole {
                            0 => unsafe {
                                SET_ENTITY_POSITION.vanilla()(
                                    view as *const u32,
                                    held_ptr as i32,
                                    pos[0] as usize as *const c_void,
                                    pos[1] as u32,
                                    pos[2] as u32,
                                    u32::from(update_dir),
                                );
                            },
                            1 => placement_preview::set_entity_position(view, held_ptr, pos[0], pos[1], pos[2], update_dir),
                            _ => unsafe {
                                SET_ENTITY_POSITION.hooked()(
                                    view as *const u32,
                                    held_ptr as i32,
                                    pos[0] as usize as *const c_void,
                                    pos[1] as u32,
                                    pos[2] as u32,
                                    u32::from(update_dir),
                                );
                            },
                        }

                        let snap = (
                            get_from_memory::<u32>(held_ptr + 4),
                            get_from_memory::<u8>(held_ptr + 8),
                            get_from_memory::<u8>(held_ptr + 9),
                            get_from_memory::<u8>(held_ptr + 0xc),
                            get_from_memory::<u32>(held_ptr + 0x14),
                            get_from_memory::<[i32; 3]>(e + 0x114),
                            get_from_memory::<[i32; 3]>(e + 0xb4),
                            get_from_memory::<u32>(e + 0x12c),
                            get_from_memory::<u32>(view + 0x35c),
                        );
                        snaps.push(snap);
                    }
                    if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                        failures.push(format!(
                            "setEntityPosition(e={e:#x}, pos={pos:?}, update_dir={update_dir}) mismatch: vanilla={:?} port={:?} hooked={:?}",
                            snaps[0], snaps[1], snaps[2]
                        ));
                        break;
                    }
                }
            }

            // Restore entity to its exact pre-test state
            save_to_memory(e + 0xb4, orig_vpos);
            save_to_memory(e + 0x12c, orig_rot);
            unsafe { orientation::set_world_pos(e, orig_wpos.as_ptr() as u32) };
            selection::clear_conflicting_entities(view, 0);
        }
        save_to_memory(view + 0x35c, orig_edge_dir);
        unsafe { SET_CURRENT_COST.original()(view as *const u32, 0.0) };
    }

    // 3. ZTMapView::setTempEntity (clear path and fresh preview entity placement across types)
    {
        let mid_pos = IVec3::new((width / 2) * 64 + 16, (height / 2) * 64 + 16, 0);

        // 3a. Clear (entity = null) across all 3 poles
        let mut clear_snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(view + 0x3ae, 1);
            save_to_memory::<u8>(view + 0x3af, 1);
            save_to_memory::<u8>(view + 0x45a, 1);
            match pole {
                0 => unsafe { SET_TEMP_ENTITY.vanilla()(view as *const u32, std::ptr::null(), std::ptr::null(), false, true, true) },
                1 => placement_preview::set_temp_entity(view, 0, 0, false, true, true),
                _ => unsafe { SET_TEMP_ENTITY.hooked()(view as *const u32, std::ptr::null(), std::ptr::null(), false, true, true) },
            }
            clear_snaps.push((
                temp_entities::get_temp_entity(view),
                get_from_memory::<u8>(view + 0x3ae),
                get_from_memory::<u8>(view + 0x3af),
                get_from_memory::<u8>(view + 0x45a),
            ));
        }
        if clear_snaps[0] != clear_snaps[1] || clear_snaps[0] != clear_snaps[2] {
            failures.push(format!("setTempEntity(null) mismatch: {clear_snaps:?}"));
        }

        // 3b. Non-null fresh preview entities for representative entity types
        for &src_e in sample_entities.iter().take(4) {
            let et: u32 = get_from_memory(src_e + 0x128);
            if et == 0 {
                continue;
            }
            let mut snaps = Vec::new();
            for pole in 0..3 {
                let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(et, 0x24) };
                let fresh = unsafe { create(et, 0) };
                if fresh == 0 {
                    continue;
                }
                match pole {
                    0 => unsafe { SET_TEMP_ENTITY.vanilla()(view as *const u32, fresh as *const u32, &mid_pos, false, true, true) },
                    1 => placement_preview::set_temp_entity(view, fresh, &mid_pos as *const IVec3 as u32, false, true, true),
                    _ => unsafe { SET_TEMP_ENTITY.hooked()(view as *const u32, fresh as *const u32, &mid_pos, false, true, true) },
                }
                let head: u32 = get_from_memory(view + 0x36c);
                let first_node: u32 = get_from_memory(head);
                let entry: u32 = if first_node != head { get_from_memory(first_node + 8) } else { 0 };
                let snap = (
                    temp_entities::get_temp_entity(view) == fresh,
                    get_from_memory::<u8>(view + 0x45a),
                    if entry != 0 { get_from_memory::<u32>(entry + 4) } else { 0 },
                    if entry != 0 { get_from_memory::<u8>(entry + 8) } else { 0 },
                    if entry != 0 { get_from_memory::<u8>(entry + 0xa) } else { 0 },
                    if entry != 0 { get_from_memory::<u8>(entry + 0xb) } else { 0 },
                    if entry != 0 { get_from_memory::<u8>(entry + 0xc) } else { 0 },
                    if entry != 0 { get_from_memory::<u32>(entry + 0x14) } else { 0 },
                    get_from_memory::<[i32; 3]>(fresh + 0x114),
                    get_from_memory::<[i32; 3]>(fresh + 0xb4),
                    get_from_memory::<u32>(fresh + 0x12c),
                );
                snaps.push(snap);
                // Cleanly destroy the temporary preview entity
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            }
            if snaps.len() == 3 && (snaps[0] != snaps[1] || snaps[0] != snaps[2]) {
                failures.push(format!(
                    "setTempEntity(et={et:#x}) mismatch: vanilla={:?} port={:?} hooked={:?}",
                    snaps[0], snaps[1], snaps[2]
                ));
                break;
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE5_FENCES_AND_HABITATS_LIVE`: verifies all 9 Stage 5 detours on `ZTMapView`
/// (`replaceFence`, `doSnake`, `doYSnake`, `doXSnake`, `setTankWallSnakeOrder`, `setPlaceGateMode`,
/// `checkFenceDeletesHabitat`, `confirmMergeHabitats`, `addHabitatNameUndoActions`) are enabled and match
/// `.vanilla()` across `.vanilla()`, the Rust port, and `.hooked()`.
pub(crate) fn run_ztmapview_stage5_fences_and_habitats_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::{
        bfmap,
        globals::get_module_base,
        type_setters::{is_cast_class, FENCE_TAG_RVA},
        util::{get_from_memory, save_to_memory, virtual_method},
        vanilla_pool,
        ztmapview::{fences_and_habitats, placement_preview, temp_entities, undo_buffer},
    };
    use openzt_detour::generated::{
        uielement::GET_SCREEN_POS,
        ztmapview::{
            ADD_HABITAT_NAME_UNDO_ACTIONS, CHECK_FENCE_DELETES_HABITAT, CONFIRM_MERGE_HABITATS, DO_SNAKE, DO_XSNAKE, DO_YSNAKE,
            REPLACE_FENCE, SET_CURRENT_COST, SET_PLACE_GATE_MODE,
        },
    };

    const TANK_WALL_TAG_RVA: u32 = 0x0023_8720;
    const SNAKE_LAST_TILE_RVA: u32 = 0x0023_b838;
    const SNAKE_LAST_WORLD_RVA: u32 = 0x0023_b850;

    let test_name = "ZTMAPVIEW_STAGE5_FENCES_AND_HABITATS_LIVE";
    let mut failures = Vec::new();

    // 0. Detour enabled check
    let status = fences_and_habitats::detour_status();
    if status.len() != 9 {
        failures.push(format!("expected 9 fences_and_habitats detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("fences_and_habitats detour {name} is not enabled"));
        }
    }

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    let map: u32 = if view != 0 { get_from_memory(view + 0x360) } else { 0 };
    if view == 0 || map == 0 {
        failures.push(format!("missing mapview ({view:#x}) or map ({map:#x})"));
        return finish_test(test_name, failures, failure_log);
    }

    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);
    let tile_at = |x: i32, y: i32| -> u32 { crate::bfentity::geometry::tile_at(map, x, y) };

    // Collect sample live fences and tank walls on the map
    let mut fences: Vec<u32> = Vec::new();
    let mut tank_walls: Vec<u32> = Vec::new();
    let mut fence_types: Vec<u32> = Vec::new();
    'scan: for x in 0..width {
        for y in 0..height {
            let t = tile_at(x, y);
            if t == 0 {
                continue;
            }
            for dir_slot in 0..4u32 {
                let f: u32 = get_from_memory(t + 0x14 + dir_slot * 4);
                if f == 0 {
                    continue;
                }
                let et: u32 = get_from_memory(f + 0x128);
                if et == 0 || !is_cast_class(et, FENCE_TAG_RVA) {
                    continue;
                }
                if is_cast_class(et, TANK_WALL_TAG_RVA) {
                    if tank_walls.len() < 4 && !tank_walls.contains(&f) {
                        tank_walls.push(f);
                    }
                } else {
                    if fences.len() < 16 && !fences.contains(&f) {
                        fences.push(f);
                    }
                    if !fence_types.contains(&et) {
                        fence_types.push(et);
                    }
                }
                if fences.len() >= 16 && tank_walls.len() >= 4 && fence_types.len() >= 2 {
                    break 'scan;
                }
            }
        }
    }

    // 1. ZTMapView::setPlaceGateMode
    {
        let orig_gate_mode: u8 = get_from_memory(view + 0x405);
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(view + 0x405, 0);
            let mut pole_res = Vec::new();
            for enable in [true, true, false, false] {
                match pole {
                    0 => unsafe { SET_PLACE_GATE_MODE.vanilla()(view as *const u32, enable) },
                    1 => fences_and_habitats::set_place_gate_mode(view, enable),
                    _ => unsafe { SET_PLACE_GATE_MODE.hooked()(view as *const u32, enable) },
                }
                pole_res.push((get_from_memory::<u8>(view + 0x405), temp_entities::get_temp_entity(view)));
            }
            snaps.push(pole_res);
        }
        save_to_memory::<u8>(view + 0x405, orig_gate_mode);
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("setPlaceGateMode mismatch: {snaps:?}"));
        }
    }

    // 2. ZTMapView::checkFenceDeletesHabitat
    {
        let mut checked = 0usize;
        for &f in fences.iter().chain(tank_walls.iter()) {
            let mut res = Vec::new();
            for pole in 0..3 {
                let mut h1 = 0u32;
                let mut h2 = 0u32;
                let del = match pole {
                    0 => unsafe {
                        CHECK_FENCE_DELETES_HABITAT.vanilla()(
                            view as *const u32,
                            f as *const u32,
                            &mut h1 as *mut u32 as *const i32,
                            &mut h2 as *mut u32 as *const i32,
                        )
                    },
                    1 => fences_and_habitats::check_fence_deletes_habitat(view, f, &mut h1, &mut h2),
                    _ => unsafe {
                        CHECK_FENCE_DELETES_HABITAT.hooked()(
                            view as *const u32,
                            f as *const u32,
                            &mut h1 as *mut u32 as *const i32,
                            &mut h2 as *mut u32 as *const i32,
                        )
                    },
                };
                res.push((del, h1, h2));
            }
            if res[0] != res[1] || res[0] != res[2] {
                failures.push(format!("checkFenceDeletesHabitat(fence={f:#x}) mismatch: {res:?}"));
                break;
            }
            checked += 1;
        }
        if checked == 0 {
            failures.push("checkFenceDeletesHabitat found no live fences to test".into());
        }
    }

    // 3. ZTMapView::addHabitatNameUndoActions
    {
        let snapshot_undo = |view: u32| -> Vec<(i32, u32, u32, u32, u32, u32, Vec<u8>)> {
            let mut out = Vec::new();
            let head: u32 = get_from_memory(view + 0x374 + 0x8);
            if head == 0 {
                return out;
            }
            let mut node: u32 = get_from_memory(head);
            while node != head {
                let entry = node + 8;
                let kind: i32 = get_from_memory(entry);
                let rot: u32 = get_from_memory(entry + 0x18);
                let x: u32 = get_from_memory(entry + 0x20);
                let y: u32 = get_from_memory(entry + 0x24);
                let gx: u32 = get_from_memory(entry + 0x28);
                let gy: u32 = get_from_memory(entry + 0x2c);
                let sb: u32 = get_from_memory(entry + 0x30);
                let se: u32 = get_from_memory(entry + 0x34);
                let mut name = Vec::new();
                if sb != 0 && se >= sb {
                    let len = se.wrapping_sub(sb) as usize;
                    name.extend_from_slice(unsafe { std::slice::from_raw_parts(sb as *const u8, len) });
                }
                out.push((kind, rot, x, y, gx, gy, name));
                node = get_from_memory(node);
            }
            out
        };

        for &f in fences.iter().take(6) {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                undo_buffer::clear_undo_actions(view, 0);
                match pole {
                    0 => unsafe { ADD_HABITAT_NAME_UNDO_ACTIONS.vanilla()(view as *const u32, f as *const u32) },
                    1 => fences_and_habitats::add_habitat_name_undo_actions(view, f),
                    _ => unsafe { ADD_HABITAT_NAME_UNDO_ACTIONS.hooked()(view as *const u32, f as *const u32) },
                }
                snaps.push(snapshot_undo(view));
                undo_buffer::clear_undo_actions(view, 0);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("addHabitatNameUndoActions(fence={f:#x}) mismatch: {snaps:?}"));
                break;
            }
        }
    }

    // 4. ZTMapView::confirmMergeHabitats (dedup fast-path — no modal dialog)
    {
        let head: u32 = get_from_memory(view + 0x510);
        if head != 0 {
            let dummy_a = 0x1111_0000u32;
            let dummy_b = 0x2222_0000u32;
            let node = vanilla_pool::allocate_small(16);
            let prev: u32 = get_from_memory(head + 4);
            save_to_memory::<u32>(node, head);
            save_to_memory::<u32>(node + 4, prev);
            save_to_memory::<u32>(node + 8, dummy_a);
            save_to_memory::<u32>(node + 12, dummy_b);
            save_to_memory::<u32>(prev, node);
            save_to_memory::<u32>(head + 4, node);

            let mut snaps = Vec::new();
            for pole in 0..3 {
                let r1 = match pole {
                    0 => unsafe { CONFIRM_MERGE_HABITATS.vanilla()(view as *const u32, dummy_a as *const u32, dummy_b as *const u32) },
                    1 => fences_and_habitats::confirm_merge_habitats(view, dummy_a, dummy_b),
                    _ => unsafe { CONFIRM_MERGE_HABITATS.hooked()(view as *const u32, dummy_a as *const u32, dummy_b as *const u32) },
                };
                let r2 = match pole {
                    0 => unsafe { CONFIRM_MERGE_HABITATS.vanilla()(view as *const u32, dummy_b as *const u32, dummy_a as *const u32) },
                    1 => fences_and_habitats::confirm_merge_habitats(view, dummy_b, dummy_a),
                    _ => unsafe { CONFIRM_MERGE_HABITATS.hooked()(view as *const u32, dummy_b as *const u32, dummy_a as *const u32) },
                };
                snaps.push((r1, r2));
            }

            // Unlink and return our test node to PoolAlloc
            let n_next: u32 = get_from_memory(node);
            let n_prev: u32 = get_from_memory(node + 4);
            save_to_memory::<u32>(n_prev, n_next);
            save_to_memory::<u32>(n_next + 4, n_prev);
            vanilla_pool::free(node, 16);

            if snaps != vec![(false, false), (false, false), (false, false)] {
                failures.push(format!("confirmMergeHabitats dedup mismatch: {snaps:?}"));
            }

            // 4b. confirmMergeHabitats for pairs NOT in +0x510, answered both yes (6) and no (7).
            let hab_mgr = crate::globals::globals().zthabitatmgr();
            let mut live_habs: Vec<u32> = Vec::new();
            let mut world_hab = 0u32;
            'scan_habs: for x in 0..width {
                for y in 0..height {
                    let h = hab_mgr.get_habitat_ptr(x, y);
                    if h == 0 {
                        continue;
                    }
                    if get_from_memory::<u8>(h + 0x2c) != 0 {
                        if world_hab == 0 {
                            world_hab = h;
                        }
                    } else if !live_habs.contains(&h) {
                        live_habs.push(h);
                        if live_habs.len() >= 2 && world_hab != 0 {
                            break 'scan_habs;
                        }
                    }
                }
            }
            let mut merge_pairs: Vec<(u32, u32)> = Vec::new();
            if live_habs.len() >= 2 {
                merge_pairs.push((live_habs[0], live_habs[1]));
            }
            if let Some(&h0) = live_habs.first() {
                if world_hab != 0 {
                    merge_pairs.push((h0, world_hab));
                }
            }
            let count_merge_list = |head: u32| -> usize {
                let mut n = 0usize;
                let mut cur: u32 = get_from_memory(head);
                while cur != head {
                    n += 1;
                    cur = get_from_memory(cur);
                }
                n
            };
            let unlink_pair = |head: u32, a: u32, b: u32| {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                let mut cur: u32 = get_from_memory(head);
                while cur != head {
                    let next: u32 = get_from_memory(cur);
                    if get_from_memory::<u32>(cur + 8) == lo && get_from_memory::<u32>(cur + 12) == hi {
                        let prev: u32 = get_from_memory(cur + 4);
                        save_to_memory::<u32>(prev, next);
                        save_to_memory::<u32>(next + 4, prev);
                        vanilla_pool::free(cur, 16);
                    }
                    cur = next;
                }
            };
            for &(h1, h2) in &merge_pairs {
                for answer in [7u32, 6u32] {
                    let mut msnaps = Vec::new();
                    for pole in 0..3 {
                        unlink_pair(head, h1, h2);
                        let before_len = count_merge_list(head);
                        scenario_dialog_recorder::begin_capture();
                        scenario_dialog_recorder::set_confirm_answer(answer);
                        let first_ret = match pole {
                            0 => unsafe { CONFIRM_MERGE_HABITATS.vanilla()(view as *const u32, h1 as *const u32, h2 as *const u32) },
                            1 => fences_and_habitats::confirm_merge_habitats(view, h1, h2),
                            _ => unsafe { CONFIRM_MERGE_HABITATS.hooked()(view as *const u32, h1 as *const u32, h2 as *const u32) },
                        };
                        let first_dialogs = scenario_dialog_recorder::end_capture();
                        let after_len = count_merge_list(head);

                        // A second call for the same pair (reversed order) must hit the +0x510 dedup fast-path.
                        scenario_dialog_recorder::begin_capture();
                        scenario_dialog_recorder::set_confirm_answer(6);
                        let second_ret = match pole {
                            0 => unsafe { CONFIRM_MERGE_HABITATS.vanilla()(view as *const u32, h2 as *const u32, h1 as *const u32) },
                            1 => fences_and_habitats::confirm_merge_habitats(view, h2, h1),
                            _ => unsafe { CONFIRM_MERGE_HABITATS.hooked()(view as *const u32, h2 as *const u32, h1 as *const u32) },
                        };
                        let second_dialogs = scenario_dialog_recorder::end_capture();

                        unlink_pair(head, h1, h2);
                        msnaps.push((first_ret, first_dialogs, after_len.wrapping_sub(before_len), second_ret, second_dialogs));
                    }
                    let expected_first = answer == 6;
                    if msnaps[0] != msnaps[1]
                        || msnaps[0] != msnaps[2]
                        || msnaps[0].0 != expected_first
                        || msnaps[0].2 != 1
                        || msnaps[0].3
                        || !msnaps[0].4.is_empty()
                    {
                        failures.push(format!(
                            "confirmMergeHabitats(h1={h1:#x}, h2={h2:#x}, answer={answer}) mismatch: {msnaps:?}"
                        ));
                    }
                }
            }
        }
    }

    // Helper to snapshot the temp-entity list (world pos, rot, valid, cost bits)
    let snapshot_temp_list = |view: u32| -> Vec<([i32; 3], u32, u8, u32)> {
        let mut out = Vec::new();
        let head: u32 = get_from_memory(view + 0x36c);
        if head == 0 {
            return out;
        }
        let mut node: u32 = get_from_memory(head);
        while node != head {
            let entry: u32 = get_from_memory(node + 8);
            let ent: u32 = get_from_memory(entry + 0x10);
            let wpos: [i32; 3] = if ent != 0 { get_from_memory(ent + 0x114) } else { [0; 3] };
            let rot: u32 = if ent != 0 { get_from_memory(ent + 0x12c) } else { 0 };
            let valid: u8 = get_from_memory(entry + 8);
            let cost_bits: u32 = get_from_memory(entry + 4);
            out.push((wpos, rot, valid, cost_bits));
            node = get_from_memory(node);
        }
        out
    };

    // 5. ZTMapView::doXSnake, doYSnake, doSnake (including doSnake_tail_0x48f0fc case 0)
    if let Some(&fence_type) = fence_types.first() {
        let saved_dir: u32 = get_from_memory(view + 0x35c);
        let saved_is_edge: u8 = get_from_memory(view + 0x3af);
        let saved_snake_type: u32 = get_from_memory(view + 0x3b4);
        let saved_prev: [i32; 3] = get_from_memory(view + 0x3b8);
        let saved_start: [i32; 3] = get_from_memory(view + 0x3c4);
        let saved_axis: u8 = get_from_memory(view + 0x3d0);
        let saved_saved_dir: u32 = get_from_memory(view + 0x3d4);
        let saved_dir_x: u32 = get_from_memory(view + 0x3d8);
        let saved_dir_y: u32 = get_from_memory(view + 0x3dc);
        let base = get_module_base("zoo.exe") as u32;
        let saved_last_tile: [i32; 3] = get_from_memory(base + SNAKE_LAST_TILE_RVA);
        let saved_last_world: [i32; 3] = get_from_memory(base + SNAKE_LAST_WORLD_RVA);

        let mid_x = width / 2;
        let mid_y = height / 2;

        // 5a. doXSnake & doYSnake
        for is_y in [false, true] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
                save_to_memory::<u8>(view + 0x3af, 1);
                save_to_memory::<u32>(view + 0x3b4, fence_type);
                save_to_memory::<[i32; 3]>(view + 0x3c4, [mid_x, mid_y, 0]);
                save_to_memory::<u32>(view + 0x3d8, 0);
                save_to_memory::<u32>(view + 0x3dc, 2);
                save_to_memory::<u32>(view + 0x35c, 0);
                let mut cur = IVec3::new(mid_x, mid_y, 0);
                match (is_y, pole) {
                    (false, 0) => unsafe { DO_XSNAKE.vanilla()(view as *const u32, &cur, 2, 1) },
                    (false, 1) => fences_and_habitats::do_x_snake(view, &mut cur as *mut IVec3 as u32, 2, 1),
                    (false, _) => unsafe { DO_XSNAKE.hooked()(view as *const u32, &cur, 2, 1) },
                    (true, 0) => unsafe { DO_YSNAKE.vanilla()(view as *const u32, &cur, 2, 1) },
                    (true, 1) => fences_and_habitats::do_y_snake(view, &mut cur as *mut IVec3 as u32, 2, 1),
                    (true, _) => unsafe { DO_YSNAKE.hooked()(view as *const u32, &cur, 2, 1) },
                }
                snaps.push((cur, get_from_memory::<u32>(view + 0x35c), snapshot_temp_list(view)));
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!(
                    "{} mismatch: vanilla={:?} port={:?} hooked={:?}",
                    if is_y { "doYSnake" } else { "doXSnake" },
                    snaps[0],
                    snaps[1],
                    snaps[2]
                ));
            }
        }

        // 5b. doSnake across all 4 fence edge directions (0 hits doSnake_tail_0x48f0fc!)
        let mut screen_pos = [0i32; 3];
        unsafe { GET_SCREEN_POS.original()(view as *const u32, screen_pos.as_mut_ptr()) };
        let target_world = [(mid_x + 2) * 64 + 40, (mid_y + 2) * 64 + 40, 0];
        let virt = bfmap::world_to_virtual(map, target_world);
        let mouse_x = virt[0].wrapping_sub(get_from_memory::<i32>(map + 0x14)).wrapping_add(screen_pos[0]);
        let mouse_y = virt[1].wrapping_sub(get_from_memory::<i32>(map + 0x18)).wrapping_add(screen_pos[1]);

        for dir in [0u32, 2, 4, 6] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
                save_to_memory::<[i32; 3]>(base + SNAKE_LAST_TILE_RVA, [-1, -1, -1]);
                save_to_memory::<[i32; 3]>(base + SNAKE_LAST_WORLD_RVA, [-9999, -9999, 0]);
                save_to_memory::<u8>(view + 0x3af, 1);
                save_to_memory::<u32>(view + 0x3b4, fence_type);
                save_to_memory::<u32>(view + 0x35c, dir);
                save_to_memory::<[i32; 3]>(view + 0x3b8, [mid_x, mid_y, 0]);
                save_to_memory::<[i32; 3]>(view + 0x3c4, [mid_x, mid_y, 0]);
                save_to_memory::<u8>(view + 0x3d0, 0);
                match pole {
                    0 => unsafe { DO_SNAKE.vanilla()(view as *const u32, mouse_x, mouse_y) },
                    1 => fences_and_habitats::do_snake(view, mouse_x, mouse_y),
                    _ => unsafe { DO_SNAKE.hooked()(view as *const u32, mouse_x, mouse_y) },
                }
                let snap = (
                    get_from_memory::<u32>(view + 0x35c),
                    get_from_memory::<u8>(view + 0x3d0),
                    get_from_memory::<u32>(view + 0x3d4),
                    get_from_memory::<u32>(view + 0x3d8),
                    get_from_memory::<u32>(view + 0x3dc),
                    get_from_memory::<[i32; 3]>(base + SNAKE_LAST_TILE_RVA),
                    snapshot_temp_list(view),
                );
                snaps.push(snap);
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!(
                    "doSnake(dir={dir}) mismatch: vanilla={:?} port={:?} hooked={:?}",
                    snaps[0], snaps[1], snaps[2]
                ));
                break;
            }
        }

        // Restore saved ZTMapView & static snake state
        save_to_memory::<u32>(view + 0x35c, saved_dir);
        save_to_memory::<u8>(view + 0x3af, saved_is_edge);
        save_to_memory::<u32>(view + 0x3b4, saved_snake_type);
        save_to_memory::<[i32; 3]>(view + 0x3b8, saved_prev);
        save_to_memory::<[i32; 3]>(view + 0x3c4, saved_start);
        save_to_memory::<u8>(view + 0x3d0, saved_axis);
        save_to_memory::<u32>(view + 0x3d4, saved_saved_dir);
        save_to_memory::<u32>(view + 0x3d8, saved_dir_x);
        save_to_memory::<u32>(view + 0x3dc, saved_dir_y);
        save_to_memory::<[i32; 3]>(base + SNAKE_LAST_TILE_RVA, saved_last_tile);
        save_to_memory::<[i32; 3]>(base + SNAKE_LAST_WORLD_RVA, saved_last_world);
        unsafe { SET_CURRENT_COST.original()(view as *const u32, 0.0) };
    }

    // 6. ZTMapView::setTankWallSnakeOrder
    if let Some(&tw) = tank_walls.first() {
        let tw_type: u32 = get_from_memory(tw + 0x128);
        let tw_pos: [i32; 3] = get_from_memory(tw + 0x114);
        let mid_pos = IVec3::new((width / 2) * 64 + 16, (height / 2) * 64 + 16, 0);
        let existing_pos = IVec3::new(tw_pos[0], tw_pos[1], tw_pos[2]);

        let mut snaps = Vec::new();
        for pole in 0..3 {
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(tw_type, 0x24) };
            let e1 = unsafe { create(tw_type, 0) };
            let e2 = unsafe { create(tw_type, 0) };
            placement_preview::set_temp_entity(view, e1, &mid_pos as *const IVec3 as u32, false, true, true);
            placement_preview::set_temp_entity(view, e2, &existing_pos as *const IVec3 as u32, true, true, true);
            match pole {
                0 => unsafe { fences_and_habitats::SET_TANK_WALL_SNAKE_ORDER.vanilla()(view as *const u32) },
                1 => fences_and_habitats::set_tank_wall_snake_order(view),
                _ => unsafe { fences_and_habitats::SET_TANK_WALL_SNAKE_ORDER.hooked()(view as *const u32) },
            }
            snaps.push(snapshot_temp_list(view));
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("setTankWallSnakeOrder mismatch: {snaps:?}"));
        }
    }

    // 7. ZTMapView::replaceFence (same-class morph with is_undo=true so it doesn't pollute undo or pop modal dialogs)
    if let (Some(&f), Some(&alt_type)) = (fences.first(), fence_types.iter().find(|&&t| t != get_from_memory::<u32>(fences[0] + 0x128))) {
        let orig_type: u32 = get_from_memory(f + 0x128);
        let create_alt: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(alt_type, 0x24) };
        let create_orig: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(orig_type, 0x24) };
        let alt_tmpl = unsafe { create_alt(alt_type, 0) };
        let orig_tmpl = unsafe { create_orig(orig_type, 0) };
        if alt_tmpl != 0 && orig_tmpl != 0 {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                let r = match pole {
                    0 => unsafe { REPLACE_FENCE.vanilla()(view as *const u32, f as *const u32, alt_tmpl as *const u32, 0.0, true) as u32 },
                    1 => fences_and_habitats::replace_fence(view, f, alt_tmpl, 0.0, true),
                    _ => unsafe { REPLACE_FENCE.hooked()(view as *const u32, f as *const u32, alt_tmpl as *const u32, 0.0, true) as u32 },
                };
                snaps.push((r == f, get_from_memory::<u32>(r + 0x128) == alt_type));
                // Restore back to orig_type
                fences_and_habitats::replace_fence(view, f, orig_tmpl, 0.0, true);
            }
            // Destroy temporary template entities via vtable deleting destructor (slot 0x18, flags=1)
            let dtor_alt: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(alt_tmpl, 0x18) };
            let dtor_orig: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(orig_tmpl, 0x18) };
            unsafe {
                dtor_alt(alt_tmpl, 1);
                dtor_orig(orig_tmpl, 1);
            }
            if snaps != vec![(true, true), (true, true), (true, true)] {
                failures.push(format!("replaceFence same-class morph mismatch: {snaps:?}"));
            }

            // 7b. replaceFence same-class morph with is_undo = false (records kind-1 undo entry).
            let snapshot_undo_summary = |view: u32| -> Vec<(i32, u32, u32, u32, u32)> {
                let mut out = Vec::new();
                let head: u32 = get_from_memory(view + 0x374 + 0x8);
                if head == 0 {
                    return out;
                }
                let mut node: u32 = get_from_memory(head);
                while node != head {
                    let entry = node + 8;
                    out.push((
                        get_from_memory::<i32>(entry),
                        get_from_memory::<u32>(entry + 0x8),
                        get_from_memory::<u32>(entry + 0x18),
                        get_from_memory::<u32>(entry + 0x1c),
                        get_from_memory::<u32>(entry + 0x20),
                    ));
                    node = get_from_memory(node);
                }
                out
            };
            let mut undo_snaps = Vec::new();
            for pole in 0..3 {
                undo_buffer::clear_undo_actions(view, 0);
                let r = match pole {
                    0 => unsafe { REPLACE_FENCE.vanilla()(view as *const u32, f as *const u32, alt_tmpl as *const u32, 55.0, false) as u32 },
                    1 => fences_and_habitats::replace_fence(view, f, alt_tmpl, 55.0, false),
                    _ => unsafe { REPLACE_FENCE.hooked()(view as *const u32, f as *const u32, alt_tmpl as *const u32, 55.0, false) as u32 },
                };
                undo_snaps.push((r == f, get_from_memory::<u32>(r + 0x128) == alt_type, snapshot_undo_summary(view)));
                fences_and_habitats::replace_fence(view, f, orig_tmpl, 0.0, true);
                undo_buffer::clear_undo_actions(view, 0);
            }
            if undo_snaps[0] != undo_snaps[1] || undo_snaps[0] != undo_snaps[2] || undo_snaps[0].2.len() != 1 || undo_snaps[0].2[0].0 != 1 {
                failures.push(format!("replaceFence same-class (is_undo=false) mismatch: {undo_snaps:?}"));
            }
        }
    }

    // 7c. ZTMapView::replaceFence across classes (plain fence <-> tank wall) with is_undo = false and true.
    if let (Some(&plain_type), Some(&tw)) = (fence_types.first(), tank_walls.first()) {
        let tw_type: u32 = get_from_memory(tw + 0x128);
        // Find an open in-zoo tile without existing fences on edge 0.
        let mut open_tile = 0u32;
        'find_open: for x in 4..(width - 4) {
            for y in 4..(height - 4) {
                let t = tile_at(x, y);
                if t != 0
                    && crate::bftile::is_in_zoo(t, true)
                    && get_from_memory::<u8>(t + 0x81) == 0
                    && (get_from_memory::<u8>(t + 0x83) & 0x0b) == 0
                    && (0..4u32).all(|s| get_from_memory::<u32>(t + 0x14 + s * 4) == 0)
                    && (1..=4u32).all(|s| get_from_memory::<u32>(t + s * 4) == 0)
                {
                    let head: u32 = get_from_memory(t);
                    if head != 0 && get_from_memory::<u32>(head) == head {
                        open_tile = t;
                        break 'find_open;
                    }
                }
            }
        }
        if open_tile != 0 && tw_type != 0 {
            let tx: i32 = get_from_memory(open_tile + 0x34);
            let ty: i32 = get_from_memory(open_tile + 0x38);
            let snap_edge = crate::bftile::snap_to_edge(0);
            let wpos = [tx * 64 + snap_edge[0], ty * 64 + snap_edge[1], 0];
            let create_plain: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(plain_type, 0x24) };
            let create_tw: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(tw_type, 0x24) };
            let tw_tmpl = unsafe { create_tw(tw_type, 0) };
            let plain_tmpl = unsafe { create_plain(plain_type, 0) };

            let snapshot_kind9 = |view: u32| -> Vec<(i32, bool, u32)> {
                let mut out = Vec::new();
                let head: u32 = get_from_memory(view + 0x374 + 0x8);
                if head == 0 {
                    return out;
                }
                let mut node: u32 = get_from_memory(head);
                while node != head {
                    let entry = node + 8;
                    out.push((
                        get_from_memory::<i32>(entry),
                        get_from_memory::<u32>(entry + 0x4) != 0,
                        get_from_memory::<u32>(entry + 0x1c),
                    ));
                    node = get_from_memory(node);
                }
                out
            };

            if tw_tmpl != 0 && plain_tmpl != 0 {
                for is_undo in [false, true] {
                    let mut xsnaps = Vec::new();
                    for pole in 0..3 {
                        undo_buffer::clear_undo_actions(view, 0);
                        let seed_fence = unsafe { create_plain(plain_type, 0) };
                        unsafe { crate::bfentity::orientation::set_world_pos(seed_fence, wpos.as_ptr() as u32) };
                        save_to_memory::<u32>(seed_fence + 0x12c, 0);
                        let placed = crate::ztmapview::place_entity::place_entity_on_map(view, seed_fence, 0.0, true);
                        undo_buffer::clear_undo_actions(view, 0);

                        let replaced = match pole {
                            0 => unsafe { REPLACE_FENCE.vanilla()(view as *const u32, placed as *const u32, tw_tmpl as *const u32, 75.0, is_undo) as u32 },
                            1 => fences_and_habitats::replace_fence(view, placed, tw_tmpl, 75.0, is_undo),
                            _ => unsafe { REPLACE_FENCE.hooked()(view as *const u32, placed as *const u32, tw_tmpl as *const u32, 75.0, is_undo) as u32 },
                        };
                        let kind9 = snapshot_kind9(view);
                        let rep_type: u32 = if replaced != 0 { get_from_memory(replaced + 0x128) } else { 0 };
                        let rep_rot: u32 = if replaced != 0 { get_from_memory(replaced + 0x12c) } else { u32::MAX };
                        let rep_pos: [i32; 3] = if replaced != 0 { get_from_memory(replaced + 0x114) } else { [0; 3] };

                        // Clean up: replace back or remove the temporary fence and clear undo buffer.
                        if replaced != 0 {
                            crate::ztmapview::removal::remove_entity_from_map(view, replaced, 0.0, 1, 0, 1);
                        }
                        undo_buffer::clear_undo_actions(view, 0);

                        xsnaps.push((replaced != 0 && replaced != placed, rep_type == tw_type, rep_rot, rep_pos, kind9));
                    }
                    let expected_undo_len = if is_undo { 0 } else { 2 };
                    if xsnaps[0] != xsnaps[1] || xsnaps[0] != xsnaps[2] || !xsnaps[0].0 || !xsnaps[0].1 || xsnaps[0].4.len() != expected_undo_len {
                        failures.push(format!("replaceFence cross-class (is_undo={is_undo}) mismatch: {xsnaps:?}"));
                    }
                }
                let dtor_tw: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(tw_tmpl, 0x18) };
                let dtor_plain: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(plain_tmpl, 0x18) };
                unsafe {
                    dtor_tw(tw_tmpl, 1);
                    dtor_plain(plain_tmpl, 1);
                }
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE6_MAP_CLICKS_LIVE`: live real-vs-port comparison for Stage 6 map-click handlers
/// (`ZTMapView::handleMouseMove`, `ZTMapView::handleLeftButtonDown`, `ZTMapView::handleLeftButtonUp`,
/// `ZTMapView::handleRightButtonUp`).
pub(crate) fn run_ztmapview_stage6_map_clicks_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        uielement::GET_SCREEN_POS,
        ztmapview::{HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE, HANDLE_RIGHT_BUTTON_UP, USE_CURSOR},
    };
    use crate::{
        bfmap,
        globals::globals,
        type_setters::is_cast_class,
        util::{get_from_memory, save_to_memory, virtual_method},
        ztmapview::{map_clicks, placement_preview, selection, temp_entities},
    };

    let test_name = "ZTMAPVIEW_STAGE6_MAP_CLICKS_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let status = map_clicks::detour_status();
    if status.len() != 4 {
        failures.push(format!("expected 4 map_clicks detours, got {}", status.len()));
    }
    for (name, enabled) in &status {
        if !enabled {
            failures.push(format!("map_clicks detour {name} is not enabled"));
        }
    }

    let map: u32 = get_from_memory(view + 0x360);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);
    let saved_map_hl: u8 = get_from_memory(map + 0x34);
    let saved_view_flags: u32 = get_from_memory(view + 0x7c);
    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(view as *const u32, screen_pos.as_mut_ptr()) };
    let mid_world = [(width / 2) * 64 + 32, (height / 2) * 64 + 32, 0];
    let mid_virt = bfmap::world_to_virtual(map, mid_world);
    let click_x = screen_pos[0] + mid_virt[0] - get_from_memory::<i32>(map + 0x14);
    let click_y = screen_pos[1] + mid_virt[1] - get_from_memory::<i32>(map + 0x18);

    // Find a fence entity, a scenery/animal entity, and a live habitat from the loaded zoo.
    let world = globals().ztworldmgr_ptr() as u32;
    let ent_begin: u32 = get_from_memory(world + 0x80);
    let ent_end: u32 = get_from_memory(world + 0x84);
    let mut sample_fence_type = 0u32;
    let mut sample_scenery_type = 0u32;
    let mut sample_selectable = 0u32;
    let mut cur = ent_begin;
    while cur < ent_end {
        let ent: u32 = get_from_memory(cur);
        if ent != 0 {
            let etype: u32 = get_from_memory(ent + 0x128);
            if etype != 0 {
                if sample_fence_type == 0
                    && is_cast_class(etype, 0x0023_8660)
                    && get_from_memory::<u8>(etype + 0x193) == 0
                {
                    sample_fence_type = etype;
                }
                if sample_scenery_type == 0
                    && is_cast_class(etype, 0x0023_8670)
                    && !is_cast_class(etype, 0x0023_8660)
                {
                    sample_scenery_type = etype;
                }
                if sample_selectable == 0 && is_cast_class(etype, 0x0023_8690) {
                    sample_selectable = ent;
                }
            }
        }
        cur += 4;
    }

    // 1. handleRightButtonUp: clears active habitat highlight pointers (+0x514/+0x518) and calls cancelCurrentOperation.
    if sample_scenery_type != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_scenery_type, 0x24) };
            let ent = unsafe { create(sample_scenery_type, 0) };
            placement_preview::set_temp_entity(view, ent, mid_world.as_ptr() as u32, false, true, true);
            save_to_memory::<u32>(view + 0x514, 0);
            save_to_memory::<u32>(view + 0x518, 0);
            let ret = match pole {
                0 => unsafe { HANDLE_RIGHT_BUTTON_UP.vanilla()(view as *const u32, 0, click_x, click_y) },
                1 => map_clicks::handle_right_button_up(view, 0, click_x, click_y),
                _ => unsafe { HANDLE_RIGHT_BUTTON_UP.hooked()(view as *const u32, 0, click_x, click_y) },
            };
            snaps.push((
                ret,
                temp_entities::get_temp_entity(view) == ent,
                get_from_memory::<u32>(view + 0x514),
                get_from_memory::<u32>(view + 0x518),
            ));
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("handleRightButtonUp mismatch: {snaps:?}"));
        }
    }

    // 2. handleMouseMove: idle (no temp entity) and with a fence temp entity (updates pos + map selection).
    {
        placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        let mut idle_rets = Vec::new();
        for pole in 0..3 {
            let ret = match pole {
                0 => unsafe { HANDLE_MOUSE_MOVE.vanilla()(view as *const u32, 0, click_x, click_y) },
                1 => map_clicks::handle_mouse_move(view, 0, click_x, click_y),
                _ => unsafe { HANDLE_MOUSE_MOVE.hooked()(view as *const u32, 0, click_x, click_y) },
            };
            idle_rets.push(ret);
        }
        if idle_rets != vec![0, 0, 0] {
            failures.push(format!("handleMouseMove(idle) mismatch: {idle_rets:?}"));
        }
    }
    if sample_fence_type != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_fence_type, 0x24) };
            let ent = unsafe { create(sample_fence_type, 0) };
            placement_preview::set_temp_entity(view, ent, mid_world.as_ptr() as u32, false, true, true);
            let ret = match pole {
                0 => unsafe { HANDLE_MOUSE_MOVE.vanilla()(view as *const u32, 0, click_x + 24, click_y + 12) },
                1 => map_clicks::handle_mouse_move(view, 0, click_x + 24, click_y + 12),
                _ => unsafe { HANDLE_MOUSE_MOVE.hooked()(view as *const u32, 0, click_x + 24, click_y + 12) },
            };
            let head: u32 = get_from_memory(view + 0x36c);
            let item: u32 = get_from_memory(get_from_memory::<u32>(head + 4) + 8);
            let pos: [i32; 3] = get_from_memory(get_from_memory::<u32>(item + 0x10) + 0x114);
            let sel_bounds: [i32; 4] = get_from_memory(map + 0x1c);
            snaps.push((ret, pos, get_from_memory::<u8>(item + 8), sel_bounds));
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("handleMouseMove(fence) mismatch: {snaps:?}"));
        }
    }

    // 3. handleLeftButtonDown: starts fence snake drag and populates snake fields identically.
    if sample_fence_type != 0 {
        let saved_flags: (u8, u8, u8, u32, [i32; 3], [i32; 3], u8, u8) = (
            get_from_memory(view + 0x380),
            get_from_memory(view + 0x3ae),
            get_from_memory(view + 0x3af),
            get_from_memory(view + 0x3b4),
            get_from_memory(view + 0x3b8),
            get_from_memory(view + 0x3c4),
            get_from_memory(view + 0x3d0),
            get_from_memory(view + 0x454),
        );
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_fence_type, 0x24) };
            let ent = unsafe { create(sample_fence_type, 0) };
            placement_preview::set_temp_entity(view, ent, mid_world.as_ptr() as u32, false, true, true);
            save_to_memory::<u8>(view + 0x380, 0);
            save_to_memory::<u8>(view + 0x3ae, 0);
            save_to_memory::<u8>(view + 0x3af, 0);
            save_to_memory::<u8>(view + 0x458, 0);
            let ret = match pole {
                0 => unsafe { HANDLE_LEFT_BUTTON_DOWN.vanilla()(view as *const u32, 1, click_x, click_y) },
                1 => map_clicks::handle_left_button_down(view, 1, click_x, click_y),
                _ => unsafe { HANDLE_LEFT_BUTTON_DOWN.hooked()(view as *const u32, 1, click_x, click_y) },
            };
            snaps.push((
                ret,
                get_from_memory::<u8>(view + 0x380),
                get_from_memory::<u8>(view + 0x3ae),
                get_from_memory::<u8>(view + 0x3af),
                get_from_memory::<u32>(view + 0x3b4),
                get_from_memory::<[i32; 3]>(view + 0x3b8),
                get_from_memory::<[i32; 3]>(view + 0x3c4),
                get_from_memory::<u8>(view + 0x3d0),
                get_from_memory::<u8>(view + 0x454),
            ));
            save_to_memory::<u8>(view + 0x3ae, 0);
            save_to_memory::<u8>(view + 0x3af, 0);
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        save_to_memory::<u8>(view + 0x380, saved_flags.0);
        save_to_memory::<u8>(view + 0x3ae, saved_flags.1);
        save_to_memory::<u8>(view + 0x3af, saved_flags.2);
        save_to_memory::<u32>(view + 0x3b4, saved_flags.3);
        save_to_memory::<[i32; 3]>(view + 0x3b8, saved_flags.4);
        save_to_memory::<[i32; 3]>(view + 0x3c4, saved_flags.5);
        save_to_memory::<u8>(view + 0x3d0, saved_flags.6);
        save_to_memory::<u8>(view + 0x454, saved_flags.7);
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("handleLeftButtonDown(fence snake) mismatch: {snaps:?}"));
        }
    }

    // 4. handleLeftButtonUp: selecting a highlighted entity and skip-next-up (+0x3b0 == 1) behavior.
    if sample_selectable != 0 {
        let saved_hl: u32 = get_from_memory(view + 0x434);
        let mut snaps = Vec::new();
        for pole in 0..3 {
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            selection::set_selected_entity(view, 0, false);
            save_to_memory::<u32>(view + 0x434, sample_selectable);
            let ret = match pole {
                0 => unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(view as *const u32, 0, click_x, click_y) },
                1 => map_clicks::handle_left_button_up(view, 0, click_x, click_y),
                _ => unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(view as *const u32, 0, click_x, click_y) },
            };
            snaps.push((ret, get_from_memory::<u32>(view + 0x438)));
            selection::set_selected_entity(view, 0, false);
        }
        save_to_memory::<u32>(view + 0x434, saved_hl);
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("handleLeftButtonUp(select) mismatch: {snaps:?}"));
        }
    }
    if sample_scenery_type != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_scenery_type, 0x24) };
            let ent = unsafe { create(sample_scenery_type, 0) };
            placement_preview::set_temp_entity(view, ent, mid_world.as_ptr() as u32, false, true, true);
            save_to_memory::<u8>(view + 0x3b0, 1);
            let ret = match pole {
                0 => unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(view as *const u32, 0, click_x, click_y) },
                1 => map_clicks::handle_left_button_up(view, 0, click_x, click_y),
                _ => unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(view as *const u32, 0, click_x, click_y) },
            };
            snaps.push((
                ret,
                get_from_memory::<u8>(view + 0x3b0),
                temp_entities::get_temp_entity(view) == ent,
            ));
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("handleLeftButtonUp(skip_up) mismatch: {snaps:?}"));
        }
    }

    // 5. handleLeftButtonUp: actually placing a valid scenery entity and rejecting an unaffordable placement.
    if sample_scenery_type != 0 {
        let mut open_world = None;
        'find_open_click: for x in 4..(width - 4) {
            for y in 4..(height - 4) {
                let t = crate::bfentity::geometry::tile_at(map, x, y);
                if t != 0
                    && crate::bftile::is_in_zoo(t, true)
                    && get_from_memory::<u8>(t + 0x81) == 0
                    && (get_from_memory::<u8>(t + 0x83) & 0x0b) == 0
                    && (1..=4u32).all(|s| get_from_memory::<u32>(t + s * 4) == 0)
                {
                    let head: u32 = get_from_memory(t);
                    if head != 0 && get_from_memory::<u32>(head) == head {
                        open_world = Some([x * 64 + 16, y * 64 + 16, 0]);
                        break 'find_open_click;
                    }
                }
            }
        }
        if let Some(open_pos) = open_world {
            let open_virt = bfmap::world_to_virtual(map, open_pos);
            let ox = screen_pos[0] + open_virt[0] - get_from_memory::<i32>(map + 0x14);
            let oy = screen_pos[1] + open_virt[1] - get_from_memory::<i32>(map + 0x18);
            let game_mgr = globals().ztgamemgr_ptr() as u32;
            let saved_cash: f32 = get_from_memory(game_mgr + 0xc);

            // 5a. Valid placement with sufficient cash.
            let mut place_snaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<f32>(game_mgr + 0xc, 50_000.0);
                crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
                let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_scenery_type, 0x24) };
                let ent = unsafe { create(sample_scenery_type, 0) };
                placement_preview::set_temp_entity(view, ent, open_pos.as_ptr() as u32, false, true, true);
                let head: u32 = get_from_memory(view + 0x36c);
                let item: u32 = get_from_memory(get_from_memory::<u32>(head) + 8);
                let valid_before: u8 = get_from_memory(item + 8);
                let count_before = globals().ztworldmgr().entity_array().count();
                let ret = match pole {
                    0 => unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(view as *const u32, 0, ox, oy) },
                    1 => map_clicks::handle_left_button_up(view, 0, ox, oy),
                    _ => unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(view as *const u32, 0, ox, oy) },
                };
                let cash_after: f32 = get_from_memory(game_mgr + 0xc);
                let count_after = globals().ztworldmgr().entity_array().count();
                let new_temp = temp_entities::get_temp_entity(view);
                let placed_in_world = globals().ztworldmgr().entity_array().any(|e| e == ent);
                let undo_head: u32 = get_from_memory(view + 0x374 + 0x8);
                let mut undo_len = 0usize;
                let mut ucur: u32 = get_from_memory(undo_head);
                while ucur != undo_head {
                    undo_len += 1;
                    ucur = get_from_memory(ucur);
                }
                place_snaps.push((
                    ret,
                    valid_before,
                    (50_000.0f32 - cash_after).to_bits(),
                    count_after.wrapping_sub(count_before),
                    placed_in_world,
                    new_temp != 0 && new_temp != ent,
                    undo_len,
                ));
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
                if placed_in_world {
                    crate::ztmapview::removal::remove_entity_from_map(view, ent, 0.0, 1, 0, 1);
                }
                crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
            }
            if place_snaps[0] != place_snaps[1] || place_snaps[0] != place_snaps[2] || !place_snaps[0].4 {
                failures.push(format!("handleLeftButtonUp(place entity) mismatch: {place_snaps:?}"));
            }

            // 5b. Unaffordable placement (cash = 0.0 -> displays 0x2712 message, does not place).
            let mut unaff_snaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<f32>(game_mgr + 0xc, 0.0);
                let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sample_scenery_type, 0x24) };
                let ent = unsafe { create(sample_scenery_type, 0) };
                placement_preview::set_temp_entity(view, ent, open_pos.as_ptr() as u32, false, true, true);
                let head: u32 = get_from_memory(view + 0x36c);
                let item: u32 = get_from_memory(get_from_memory::<u32>(head) + 8);
                save_to_memory::<f32>(item + 4, 250.0);
                crate::reimplementation_tests::display_message_recorder::begin_capture();
                let ret = match pole {
                    0 => unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(view as *const u32, 0, ox, oy) },
                    1 => map_clicks::handle_left_button_up(view, 0, ox, oy),
                    _ => unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(view as *const u32, 0, ox, oy) },
                };
                let msgs = crate::reimplementation_tests::display_message_recorder::end_capture();
                let still_temp = temp_entities::get_temp_entity(view) == ent;
                unaff_snaps.push((ret, still_temp, msgs));
                placement_preview::set_temp_entity(view, 0, 0, false, true, true);
            }
            save_to_memory::<f32>(game_mgr + 0xc, saved_cash);
            if unaff_snaps[0] != unaff_snaps[1] || unaff_snaps[0] != unaff_snaps[2] || !unaff_snaps[0].1 {
                failures.push(format!("handleLeftButtonUp(unaffordable) mismatch: {unaff_snaps:?}"));
            }
        }
    }

    selection::clear_conflicting_entities(view, 0);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    save_to_memory::<u8>(map + 0x34, saved_map_hl);
    save_to_memory::<u32>(view + 0x7c, saved_view_flags);
    unsafe { USE_CURSOR.original()(view as *const u32, 0) };

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE7_TERRAFORM_LIVE`: live real-vs-port comparison for Stage 7 terraforming
/// (`ZTEcon::canAfford`, `ZTMapView::commitTerraform`/`cancelTerraform`, and all 14 detoured `ZTTerraformMode`
/// functions).
pub(crate) fn run_ztmapview_stage7_terraform_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        uielement::GET_SCREEN_POS,
        ztmapview::{CANCEL_TERRAFORM as MAPVIEW_CANCEL_TERRAFORM, COMMIT_TERRAFORM as MAPVIEW_COMMIT_TERRAFORM, USE_CURSOR},
        ztterraformmode::{
            ACTIVATE, CANCEL_TERRAFORM, COMMIT_TERRAFORM, DO_TERRAFORM, DO_TERRAIN_PAINT, EXIT_OVERRIDE, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP,
            HANDLE_MOUSE_MOVE, HIGHLIGHT, HILITE_HABITATS, UNHIGHLIGHT, UNHILITE_HABITATS,
        },
    };
    use crate::{
        bfmap,
        globals::globals,
        util::{get_from_memory, save_to_memory},
        ztmapview::terraform_mode,
    };

    let test_name = "ZTMAPVIEW_STAGE7_TERRAFORM_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let tf_mode: u32 = get_from_memory(view + 0x3f8);
    if tf_mode == 0 {
        failures.push("ZTMapView+0x3f8 (ZTTerraformMode) is null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let status = terraform_mode::detour_status();
    if status.len() != 17 {
        failures.push(format!("expected 17 terraform_mode detours, got {}", status.len()));
    }
    for (name, enabled) in &status {
        if !enabled {
            failures.push(format!("terraform_mode detour {name} is not enabled"));
        }
    }

    // 1. ZTEcon::canAfford across boundary costs.
    {
        let mut fake_cash = 500.0f32;
        let econ = &mut fake_cash as *mut f32 as u32;
        for &cost in &[-10.0f32, 0.0, 499.9, 500.0, 500.1, 10_000.0, f32::NAN] {
            let v = unsafe { terraform_mode::ZTECON_CAN_AFFORD.vanilla()(econ as *const std::ffi::c_void, cost) };
            let p = terraform_mode::can_afford(econ, cost);
            let h = unsafe { terraform_mode::ZTECON_CAN_AFFORD.hooked()(econ as *const std::ffi::c_void, cost) };
            if v != p || v != h {
                failures.push(format!("ZTEcon::canAfford(500.0, {cost}) mismatch: vanilla={v} port={p} hooked={h}"));
            }
        }
    }

    let map: u32 = get_from_memory(view + 0x360);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);
    let saved_map_hl: u8 = get_from_memory(map + 0x34);
    let saved_brush: i32 = get_from_memory(tf_mode + 0x10);
    let saved_painting: u8 = get_from_memory(tf_mode + 0x14);
    let saved_terrain_idx: u32 = get_from_memory(tf_mode + 0x18);
    let saved_smooth: u8 = get_from_memory(tf_mode + 0x09);
    let saved_flatten: u8 = get_from_memory(tf_mode + 0x0a);

    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);
    let mut screen_pos = [0i32; 2];
    unsafe { GET_SCREEN_POS.original()(view as *const u32, screen_pos.as_mut_ptr()) };
    let mid_world = [(width / 2) * 64 + 32, (height / 2) * 64 + 32, 0];
    let mid_virt = bfmap::world_to_virtual(map, mid_world);
    let click_x = screen_pos[0] + mid_virt[0] - get_from_memory::<i32>(map + 0x14);
    let click_y = screen_pos[1] + mid_virt[1] - get_from_memory::<i32>(map + 0x18);

    // 2. setTerraformBrushSize across clamped (0, -2) and valid (1, 2, 3) sizes.
    for &size in &[-2i32, 0, 1, 2, 3] {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<i32>(tf_mode + 0x10, 1);
            match pole {
                0 => unsafe { terraform_mode::SET_TERRAFORM_BRUSH_SIZE.vanilla()(tf_mode as *const u32, size as u32) },
                1 => terraform_mode::set_terraform_brush_size(tf_mode, size),
                _ => unsafe { terraform_mode::SET_TERRAFORM_BRUSH_SIZE.hooked()(tf_mode as *const u32, size as u32) },
            }
            snaps.push((
                get_from_memory::<i32>(tf_mode + 0x10),
                get_from_memory::<i32>(map + 0x24) - get_from_memory::<i32>(map + 0x1c),
            ));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("setTerraformBrushSize({size}) mismatch: {snaps:?}"));
        }
    }

    // 3. activate + exit_override in both elevation mode (0) and painting mode (1).
    for &painting in &[0u8, 1u8] {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(tf_mode + 0x04, 0);
            save_to_memory::<u8>(tf_mode + 0x14, painting);
            match pole {
                0 => unsafe { ACTIVATE.vanilla()(tf_mode as *const u32) },
                1 => terraform_mode::activate(tf_mode),
                _ => unsafe { ACTIVATE.hooked()(tf_mode as *const u32) },
            }
            let after_act = (
                get_from_memory::<u8>(tf_mode + 0x04),
                get_from_memory::<u8>(view + 0x454),
                get_from_memory::<u8>(view + 0x45a),
            );
            match pole {
                0 => unsafe { EXIT_OVERRIDE.vanilla()(tf_mode as *const u32) },
                1 => terraform_mode::exit_override(tf_mode),
                _ => unsafe { EXIT_OVERRIDE.hooked()(tf_mode as *const u32) },
            }
            let after_exit = (
                get_from_memory::<u8>(tf_mode + 0x04),
                get_from_memory::<u8>(view + 0x454),
                get_from_memory::<u8>(view + 0x45a),
            );
            snaps.push((after_act, after_exit));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("activate/exit_override(painting={painting}) mismatch: {snaps:?}"));
        }
    }

    // 4. highlight / hiliteHabitats / unhighlight / unhiliteHabitats.
    {
        save_to_memory::<u8>(tf_mode + 0x14, 0);
        bfmap::sizing::set_selection(map, width / 2, height / 2, 3);
        let mut snaps = Vec::new();
        for pole in 0..3 {
            match pole {
                0 => {
                    unsafe { HIGHLIGHT.vanilla()(tf_mode as *const u32) };
                    let c1: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { HILITE_HABITATS.vanilla()(tf_mode as *const u32) };
                    let c2: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { UNHIGHLIGHT.vanilla()(tf_mode as *const u32) };
                    let c3: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { UNHILITE_HABITATS.vanilla()(tf_mode as *const u32) };
                    let c4: u32 = get_from_memory(tf_mode + 0x40);
                    snaps.push((c1, c2, c3, c4));
                }
                1 => {
                    terraform_mode::highlight(tf_mode);
                    let c1: u32 = get_from_memory(tf_mode + 0x40);
                    terraform_mode::hilite_habitats(tf_mode);
                    let c2: u32 = get_from_memory(tf_mode + 0x40);
                    terraform_mode::unhighlight(tf_mode);
                    let c3: u32 = get_from_memory(tf_mode + 0x40);
                    terraform_mode::unhilite_habitats(tf_mode);
                    let c4: u32 = get_from_memory(tf_mode + 0x40);
                    snaps.push((c1, c2, c3, c4));
                }
                _ => {
                    unsafe { HIGHLIGHT.hooked()(tf_mode as *const u32) };
                    let c1: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { HILITE_HABITATS.hooked()(tf_mode as *const u32) };
                    let c2: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { UNHIGHLIGHT.hooked()(tf_mode as *const u32) };
                    let c3: u32 = get_from_memory(tf_mode + 0x40);
                    unsafe { UNHILITE_HABITATS.hooked()(tf_mode as *const u32) };
                    let c4: u32 = get_from_memory(tf_mode + 0x40);
                    snaps.push((c1, c2, c3, c4));
                }
            }
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("highlight/unhighlight habitat count mismatch: {snaps:?}"));
        }
    }

    // 5. Terrain paint workflow: activate -> handleMouseMove -> handleLeftButtonDown -> doTerrainPaint
    //    -> handleLeftButtonUp -> ZTMapView::cancelTerraform (restores tiles cleanly).
    {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(tf_mode + 0x04, 0);
            save_to_memory::<u8>(tf_mode + 0x08, 0);
            save_to_memory::<u8>(tf_mode + 0x14, 1);
            save_to_memory::<u32>(tf_mode + 0x18, 2);
            bfmap::sizing::set_selection(map, 1, 1, 1);
            terraform_mode::activate(tf_mode);
            match pole {
                0 => {
                    unsafe { HANDLE_MOUSE_MOVE.vanilla()(tf_mode as *const u32, 0, click_x, click_y) };
                    unsafe { HANDLE_LEFT_BUTTON_DOWN.vanilla()(tf_mode as *const u32, 1, click_x, click_y) };
                    unsafe { DO_TERRAIN_PAINT.vanilla()(tf_mode as *const u32, click_x + 8, click_y, false) };
                    unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(tf_mode as *const u32, 0, click_x + 8, click_y) };
                }
                1 => {
                    terraform_mode::handle_mouse_move(tf_mode, 0, click_x, click_y);
                    terraform_mode::handle_left_button_down(tf_mode, 1, click_x, click_y);
                    terraform_mode::do_terrain_paint(tf_mode, click_x + 8, click_y, false);
                    terraform_mode::handle_left_button_up(tf_mode, 0, click_x + 8, click_y);
                }
                _ => {
                    unsafe { HANDLE_MOUSE_MOVE.hooked()(tf_mode as *const u32, 0, click_x, click_y) };
                    unsafe { HANDLE_LEFT_BUTTON_DOWN.hooked()(tf_mode as *const u32, 1, click_x, click_y) };
                    unsafe { DO_TERRAIN_PAINT.hooked()(tf_mode as *const u32, click_x + 8, click_y, false) };
                    unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(tf_mode as *const u32, 0, click_x + 8, click_y) };
                }
            }
            let cost_before_cancel: f32 = get_from_memory(map + 0x58);
            let sel_after_paint: [i32; 4] = get_from_memory(map + 0x1c);
            let dragging_after_up: u8 = get_from_memory(tf_mode + 0x08);
            match pole {
                0 => unsafe { MAPVIEW_CANCEL_TERRAFORM.vanilla()(view as *const u32, true) },
                1 => terraform_mode::mapview_cancel_terraform(view, true),
                _ => unsafe { MAPVIEW_CANCEL_TERRAFORM.hooked()(view as *const u32, true) },
            }
            let cost_after_cancel: f32 = get_from_memory(map + 0x58);
            let active_after_cancel: u8 = get_from_memory(tf_mode + 0x04);
            snaps.push((
                cost_before_cancel.to_bits(),
                sel_after_paint,
                dragging_after_up,
                cost_after_cancel.to_bits(),
                active_after_cancel,
            ));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("terrain paint + cancelTerraform mismatch: {snaps:?}"));
        }
    }

    // 6. Elevation raise + ZTTerraformMode::cancelTerraform, plus zero-cost ZTMapView/ZTTerraformMode::commitTerraform.
    {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(tf_mode + 0x04, 0);
            save_to_memory::<u8>(tf_mode + 0x08, 0);
            save_to_memory::<u8>(tf_mode + 0x09, 1);
            save_to_memory::<u8>(tf_mode + 0x0a, 0);
            save_to_memory::<u8>(tf_mode + 0x14, 0);
            bfmap::sizing::set_selection(map, width / 2, height / 2, 1);
            terraform_mode::activate(tf_mode);
            terraform_mode::handle_left_button_down(tf_mode, 1, click_x, click_y);
            match pole {
                0 => unsafe { DO_TERRAFORM.vanilla()(tf_mode as *const u32, click_x, click_y - 32) },
                1 => terraform_mode::do_terraform(tf_mode, click_x, click_y - 32),
                _ => unsafe { DO_TERRAFORM.hooked()(tf_mode as *const u32, click_x, click_y - 32) },
            }
            let cost_after_tf: f32 = get_from_memory(map + 0x58);
            match pole {
                0 => unsafe { CANCEL_TERRAFORM.vanilla()(tf_mode as *const u32, false) },
                1 => terraform_mode::cancel_terraform(tf_mode, false),
                _ => unsafe { CANCEL_TERRAFORM.hooked()(tf_mode as *const u32, false) },
            }
            let cost_after_cancel: f32 = get_from_memory(map + 0x58);
            match pole {
                0 => {
                    unsafe { COMMIT_TERRAFORM.vanilla()(tf_mode as *const u32, false) };
                    unsafe { MAPVIEW_COMMIT_TERRAFORM.vanilla()(view as *const u32, true) };
                }
                1 => {
                    terraform_mode::commit_terraform(tf_mode, false);
                    terraform_mode::mapview_commit_terraform(view, true);
                }
                _ => {
                    unsafe { COMMIT_TERRAFORM.hooked()(tf_mode as *const u32, false) };
                    unsafe { MAPVIEW_COMMIT_TERRAFORM.hooked()(view as *const u32, true) };
                }
            }
            snaps.push((
                cost_after_tf.to_bits(),
                cost_after_cancel.to_bits(),
                get_from_memory::<u8>(tf_mode + 0x04),
                get_from_memory::<f32>(globals().ztgamemgr() as *const _ as u32 + 0x0c).to_bits(),
            ));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("doTerraform + cancelTerraform + commitTerraform mismatch: {snaps:?}"));
        }
    }

    // 7. Non-zero-cost terrain paint -> commitTerraform (vanilla vs port vs hooked), then undo to restore tile & cash.
    {
        let mut paint_tile = 0u32;
        for x in 4..(width - 4) {
            for y in 4..(height - 4) {
                let t = crate::bfentity::geometry::tile_at(map, x, y);
                if t != 0
                    && crate::bftile::is_in_zoo(t, true)
                    && get_from_memory::<u8>(t + 0x87) != 0
                    && get_from_memory::<u8>(t + 0x80) != 2
                    && (get_from_memory::<u8>(t + 0x83) & 0x0b) == 0
                {
                    paint_tile = t;
                    break;
                }
            }
            if paint_tile != 0 {
                break;
            }
        }
        if paint_tile != 0 {
            let tx: i32 = get_from_memory(paint_tile + 0x34);
            let ty: i32 = get_from_memory(paint_tile + 0x38);
            let pworld = [tx * 64 + 32, ty * 64 + 32, 0];
            let pvirt = bfmap::world_to_virtual(map, pworld);
            let px = screen_pos[0] + pvirt[0] - get_from_memory::<i32>(map + 0x14);
            let py = screen_pos[1] + pvirt[1] - get_from_memory::<i32>(map + 0x18);
            let cash_addr = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
            let saved_cash: f32 = get_from_memory(cash_addr);
            let orig_terrain: u8 = get_from_memory(paint_tile + 0x80);
            let mut csnaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<f32>(cash_addr, 50_000.0);
                save_to_memory::<u8>(tf_mode + 0x04, 0);
                save_to_memory::<u8>(tf_mode + 0x08, 0);
                save_to_memory::<u8>(tf_mode + 0x14, 1);
                save_to_memory::<u32>(tf_mode + 0x18, 2);
                bfmap::sizing::set_selection(map, tx, ty, 1);
                terraform_mode::activate(tf_mode);
                terraform_mode::handle_left_button_down(tf_mode, 1, px, py);
                terraform_mode::handle_left_button_up(tf_mode, 0, px, py);
                let pending_cost: f32 = get_from_memory(map + 0x58);
                match pole {
                    0 => unsafe { COMMIT_TERRAFORM.vanilla()(tf_mode as *const u32, true) },
                    1 => terraform_mode::commit_terraform(tf_mode, true),
                    _ => unsafe { COMMIT_TERRAFORM.hooked()(tf_mode as *const u32, true) },
                }
                let cash_after: f32 = get_from_memory(cash_addr);
                let terrain_after: u8 = get_from_memory(paint_tile + 0x80);
                let active_after: u8 = get_from_memory(tf_mode + 0x04);
                csnaps.push((
                    pending_cost.to_bits(),
                    (50_000.0f32 - cash_after).to_bits(),
                    terrain_after,
                    active_after,
                ));
                crate::ztmapview::undo_last_action::undo_last_action(view);
                crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
            }
            save_to_memory::<f32>(cash_addr, saved_cash);
            if csnaps[0] != csnaps[1] || csnaps[0] != csnaps[2] || csnaps[0].2 == orig_terrain {
                failures.push(format!("commitTerraform(non-zero cost) mismatch: {csnaps:?}"));
            }
        }
    }

    // Restore original state cleanly.
    terraform_mode::exit_override(tf_mode);
    save_to_memory::<i32>(tf_mode + 0x10, saved_brush);
    save_to_memory::<u8>(tf_mode + 0x14, saved_painting);
    save_to_memory::<u32>(tf_mode + 0x18, saved_terrain_idx);
    save_to_memory::<u8>(tf_mode + 0x09, saved_smooth);
    save_to_memory::<u8>(tf_mode + 0x0a, saved_flatten);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    save_to_memory::<u8>(map + 0x34, saved_map_hl);
    unsafe { USE_CURSOR.original()(view as *const u32, 0) };

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE8_BULLDOZER_LIVE`: live real-vs-port comparison for Stage 8 bulldozing
/// (all 13 `ZTBulldozerMode` detours plus `ZTMapView::removeHighlightedEntity` and `ZTMapView::setBulldozer`).
pub(crate) fn run_ztmapview_stage8_bulldozer_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        uielement::GET_SCREEN_POS,
        ztbulldozermode::{
            ACTIVATE, CAN_DELETE, CHECK_MOUSE_OVER_ENTITY, CHECK_TANK_MERGE, EXIT_OVERRIDE, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE,
            HIGHLIGHT_MULTI_SELECTION, REMOVE_LEFTOVER_FENCES, REMOVE_MULTIPLE_ENTITIES, SELECT_TANK_MERGE_FENCE, SET_HIGHLIGHTED_ENTITY as BD_SET_HIGHLIGHTED_ENTITY,
        },
        ztmapview::{REMOVE_HIGHLIGHTED_ENTITY, SET_BULLDOZER, USE_CURSOR},
    };
    use crate::{
        bfmap,
        globals::{get_module_base, globals},
        util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
        ztmapview::bulldozer_mode,
    };

    let test_name = "ZTMAPVIEW_STAGE8_BULLDOZER_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let bd_mode: u32 = get_from_memory(view + 0x3f4);
    let tf_mode: u32 = get_from_memory(view + 0x3f8);
    if bd_mode == 0 || tf_mode == 0 {
        failures.push(format!("ZTMapView mode pointers invalid: bd={bd_mode:#x} tf={tf_mode:#x}"));
        return finish_test(test_name, failures, failure_log);
    }

    let status = bulldozer_mode::detour_status();
    if status.len() != 15 {
        failures.push(format!("expected 15 bulldozer_mode detours, got {}", status.len()));
    }
    for (name, enabled) in &status {
        if !enabled {
            failures.push(format!("bulldozer_mode detour {name} is not enabled"));
        }
    }

    let map: u32 = get_from_memory(view + 0x360);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);
    let saved_map_hl: u8 = get_from_memory(map + 0x34);
    let saved_mouse_over: u32 = get_from_memory(view + 0x424);
    let saved_prev_mouse_over: u32 = get_from_memory(view + 0x428);
    let saved_highlighted: u32 = get_from_memory(view + 0x434);
    let saved_selected: u32 = get_from_memory(view + 0x438);
    let saved_tf_active: u8 = get_from_memory(tf_mode + 0x04);
    let saved_tf_painting: u8 = get_from_memory(tf_mode + 0x14);

    // Find a live scenery/fence/path entity in the zoo for read-only / highlight comparisons.
    let mut sample_entities: Vec<u32> = vec![0];
    let base = get_module_base("zoo.exe") as u32;
    let fence_tag = base + 0x0023_8660;
    let scenery_tag = base + 0x0023_8670;
    let mut found_fence = 0u32;
    let mut found_scenery = 0u32;
    let world_mgr = globals().ztworldmgr() as *const _ as u32;
    let list_head: u32 = get_from_memory(world_mgr + 0x5c);
    if list_head != 0 {
        let mut node: u32 = get_from_memory(list_head);
        while node != list_head && (found_fence == 0 || found_scenery == 0) {
            let ent: u32 = get_from_memory(node + 8);
            if ent != 0 {
                let etype: u32 = get_from_memory(ent + 0x128);
                if etype != 0 {
                    let is_cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(etype, 0x1c) };
                    if found_fence == 0 && low_byte_bool(unsafe { is_cast(etype, fence_tag) }) {
                        found_fence = ent;
                    } else if found_scenery == 0 && low_byte_bool(unsafe { is_cast(etype, scenery_tag) }) {
                        found_scenery = ent;
                    }
                }
            }
            node = get_from_memory(node);
        }
    }
    if found_fence != 0 {
        sample_entities.push(found_fence);
    }
    if found_scenery != 0 {
        sample_entities.push(found_scenery);
    }

    // 1. setBulldozer + activate + exit_override across terraform active/inactive states.
    for &tf_active in &[0u8, 1u8] {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(bd_mode + 0x04, 0);
            save_to_memory::<u8>(tf_mode + 0x04, tf_active);
            save_to_memory::<u8>(tf_mode + 0x14, 0);
            match pole {
                0 => unsafe { SET_BULLDOZER.vanilla()(view as *const u32, 1) },
                1 => bulldozer_mode::set_bulldozer(view, 1),
                _ => unsafe { SET_BULLDOZER.hooked()(view as *const u32, 1) },
            }
            let after_on = (
                get_from_memory::<u8>(bd_mode + 0x04),
                get_from_memory::<u8>(view + 0x454),
                get_from_memory::<u8>(view + 0x458),
            );
            match pole {
                0 => unsafe { SET_BULLDOZER.vanilla()(view as *const u32, 0) },
                1 => bulldozer_mode::set_bulldozer(view, 0),
                _ => unsafe { SET_BULLDOZER.hooked()(view as *const u32, 0) },
            }
            let after_off = (
                get_from_memory::<u8>(bd_mode + 0x04),
                get_from_memory::<u8>(view + 0x454),
                get_from_memory::<u8>(view + 0x45a),
            );
            snaps.push((after_on, after_off));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("setBulldozer(tf_active={tf_active}) mismatch: {snaps:?}"));
        }
    }

    // Direct activate / exit_override comparison (including terraform painting=1 branch).
    for &tf_state in &[(0u8, 0u8), (1u8, 0u8), (1u8, 1u8)] {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(bd_mode + 0x04, 0);
            save_to_memory::<u8>(tf_mode + 0x04, tf_state.0);
            save_to_memory::<u8>(tf_mode + 0x14, tf_state.1);
            match pole {
                0 => {
                    unsafe { ACTIVATE.vanilla()(bd_mode as *const u32) };
                    unsafe { EXIT_OVERRIDE.vanilla()(bd_mode as *const i32) };
                }
                1 => {
                    bulldozer_mode::activate(bd_mode);
                    bulldozer_mode::exit_override(bd_mode);
                }
                _ => {
                    unsafe { ACTIVATE.hooked()(bd_mode as *const u32) };
                    unsafe { EXIT_OVERRIDE.hooked()(bd_mode as *const i32) };
                }
            }
            snaps.push((
                get_from_memory::<u8>(bd_mode + 0x04),
                get_from_memory::<u8>(bd_mode + 0x08),
                get_from_memory::<u8>(view + 0x454),
                get_from_memory::<u8>(view + 0x45a),
                get_from_memory::<f32>(view + 0x45c).to_bits(),
            ));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("activate/exit_override(tf={tf_state:?}) mismatch: {snaps:?}"));
        }
    }
    save_to_memory::<u8>(tf_mode + 0x04, 0);
    save_to_memory::<u8>(tf_mode + 0x14, 0);

    // 2. canDelete, checkTankMerge, selectTankMergeFence, setHighlightedEntity, checkMouseOverEntity.
    for &ent in &sample_entities {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(bd_mode + 0x08, 0);
            save_to_memory::<u32>(view + 0x424, ent);
            save_to_memory::<u32>(view + 0x428, 0);
            save_to_memory::<u32>(view + 0x434, 0);
            let (cd, ctm, set_cnt_after_sel, hl_after_set, cost_after_check, paint_after_check) = match pole {
                0 => {
                    let cd = low_byte_bool(unsafe { CAN_DELETE.vanilla()(bd_mode as *const u32, ent as i32) });
                    let ctm = unsafe { CHECK_TANK_MERGE.vanilla()(bd_mode as *const u32, ent as i32) } as u32;
                    unsafe { SELECT_TANK_MERGE_FENCE.vanilla()(bd_mode as *const u32, ent as *const i32) };
                    let cnt: u32 = get_from_memory(bd_mode + 0x30);
                    unsafe { BD_SET_HIGHLIGHTED_ENTITY.vanilla()(bd_mode as *const u32, ent as *const u32) };
                    let hl: u32 = get_from_memory(view + 0x434);
                    unsafe { CHECK_MOUSE_OVER_ENTITY.vanilla()(bd_mode as *const u32, ent as *const u32) };
                    (cd, ctm, cnt, hl, get_from_memory::<f32>(view + 0x45c).to_bits(), get_from_memory::<u8>(view + 0x45a))
                }
                1 => {
                    let cd = bulldozer_mode::can_delete(bd_mode, ent);
                    let ctm = bulldozer_mode::check_tank_merge(bd_mode, ent);
                    bulldozer_mode::select_tank_merge_fence(bd_mode, ent);
                    let cnt: u32 = get_from_memory(bd_mode + 0x30);
                    bulldozer_mode::set_highlighted_entity(bd_mode, ent);
                    let hl: u32 = get_from_memory(view + 0x434);
                    bulldozer_mode::check_mouse_over_entity(bd_mode, ent);
                    (cd, ctm, cnt, hl, get_from_memory::<f32>(view + 0x45c).to_bits(), get_from_memory::<u8>(view + 0x45a))
                }
                _ => {
                    let cd = low_byte_bool(unsafe { CAN_DELETE.hooked()(bd_mode as *const u32, ent as i32) });
                    let ctm = unsafe { CHECK_TANK_MERGE.hooked()(bd_mode as *const u32, ent as i32) } as u32;
                    unsafe { SELECT_TANK_MERGE_FENCE.hooked()(bd_mode as *const u32, ent as *const i32) };
                    let cnt: u32 = get_from_memory(bd_mode + 0x30);
                    unsafe { BD_SET_HIGHLIGHTED_ENTITY.hooked()(bd_mode as *const u32, ent as *const u32) };
                    let hl: u32 = get_from_memory(view + 0x434);
                    unsafe { CHECK_MOUSE_OVER_ENTITY.hooked()(bd_mode as *const u32, ent as *const u32) };
                    (cd, ctm, cnt, hl, get_from_memory::<f32>(view + 0x45c).to_bits(), get_from_memory::<u8>(view + 0x45a))
                }
            };
            bulldozer_mode::set_highlighted_entity(bd_mode, 0);
            snaps.push((cd, ctm, set_cnt_after_sel, hl_after_set, cost_after_check, paint_after_check));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("entity queries/hover(ent={ent:#x}) mismatch: {snaps:?}"));
        }
    }

    // 3. handleLeftButtonDown -> handleMouseMove (small + drag) -> highlightMultiSelection / removeMultipleEntities(highlight)
    //    -> removeLeftoverFences (empty border rect) -> handleLeftButtonUp (drag cancelled) -> removeHighlightedEntity(null).
    {
        let width: i32 = get_from_memory(map + 0x2c);
        let height: i32 = get_from_memory(map + 0x30);
        let mut screen_pos = [0i32; 2];
        unsafe { GET_SCREEN_POS.original()(view as *const u32, screen_pos.as_mut_ptr()) };
        let mid_world = [(width / 2) * 64 + 32, (height / 2) * 64 + 32, 0];
        let mid_virt = bfmap::world_to_virtual(map, mid_world);
        let click_x = screen_pos[0] + mid_virt[0] - get_from_memory::<i32>(map + 0x14);
        let click_y = screen_pos[1] + mid_virt[1] - get_from_memory::<i32>(map + 0x18);

        let mut snaps = Vec::new();
        for pole in 0..3 {
            save_to_memory::<u8>(bd_mode + 0x04, 0);
            save_to_memory::<u32>(view + 0x424, 0);
            save_to_memory::<u32>(view + 0x434, 0);
            save_to_memory::<u32>(view + 0x438, 0);
            bfmap::sizing::set_selection(map, width / 2, height / 2, 2);
            bulldozer_mode::activate(bd_mode);

            let (r_down, r_move1, r_move2, multi_after_drag, end_xy, cost_hl, r_up, sel_restored) = match pole {
                0 => {
                    let rd = unsafe { HANDLE_LEFT_BUTTON_DOWN.vanilla()(bd_mode as *const u32, 1, click_x, click_y) };
                    let rm1 = unsafe { HANDLE_MOUSE_MOVE.vanilla()(bd_mode as *const u32, 1, click_x + 4, click_y + 4) };
                    let rm2 = unsafe { HANDLE_MOUSE_MOVE.vanilla()(bd_mode as *const u32, 1, click_x + 80, click_y + 40) };
                    let multi: u8 = get_from_memory(bd_mode + 0x08);
                    let exy = (get_from_memory::<i32>(bd_mode + 0x18), get_from_memory::<i32>(bd_mode + 0x1c));
                    unsafe { HIGHLIGHT_MULTI_SELECTION.vanilla()(bd_mode as *const u32, 1) };
                    unsafe { REMOVE_MULTIPLE_ENTITIES.vanilla()(bd_mode as *const u32, 1, 1) };
                    let cost = get_from_memory::<f32>(view + 0x45c).to_bits();
                    unsafe { HIGHLIGHT_MULTI_SELECTION.vanilla()(bd_mode as *const u32, 0) };
                    // Test removeLeftoverFences on an out-of-zoo corner tile (non-destructive).
                    let saved_rect: [i32; 6] = get_from_memory(bd_mode + 0x0c);
                    save_to_memory::<i32>(bd_mode + 0x0c, 0);
                    save_to_memory::<i32>(bd_mode + 0x10, 0);
                    save_to_memory::<i32>(bd_mode + 0x18, 0);
                    save_to_memory::<i32>(bd_mode + 0x1c, 0);
                    unsafe { REMOVE_LEFTOVER_FENCES.vanilla()(bd_mode as i32) };
                    save_to_memory::<[i32; 6]>(bd_mode + 0x0c, saved_rect);
                    // Cancel drag so handleLeftButtonUp does not delete live zoo entities.
                    save_to_memory::<u8>(bd_mode + 0x08, 0);
                    save_to_memory::<u8>(bd_mode + 0x09, 1);
                    let ru = unsafe { HANDLE_LEFT_BUTTON_UP.vanilla()(bd_mode, 0, 0, click_x, click_y as u32) };
                    unsafe { REMOVE_HIGHLIGHTED_ENTITY.vanilla()(view as *const u32, 0) };
                    let sel: [i32; 4] = get_from_memory(map + 0x1c);
                    (rd, rm1, rm2, multi, exy, cost, ru, sel)
                }
                1 => {
                    let rd = bulldozer_mode::handle_left_button_down(bd_mode, 1, click_x, click_y);
                    let rm1 = bulldozer_mode::handle_mouse_move(bd_mode, 1, click_x + 4, click_y + 4);
                    let rm2 = bulldozer_mode::handle_mouse_move(bd_mode, 1, click_x + 80, click_y + 40);
                    let multi: u8 = get_from_memory(bd_mode + 0x08);
                    let exy = (get_from_memory::<i32>(bd_mode + 0x18), get_from_memory::<i32>(bd_mode + 0x1c));
                    bulldozer_mode::highlight_multi_selection(bd_mode, 1);
                    bulldozer_mode::remove_multiple_entities(bd_mode, 1, 1);
                    let cost = get_from_memory::<f32>(view + 0x45c).to_bits();
                    bulldozer_mode::highlight_multi_selection(bd_mode, 0);
                    let saved_rect: [i32; 6] = get_from_memory(bd_mode + 0x0c);
                    save_to_memory::<i32>(bd_mode + 0x0c, 0);
                    save_to_memory::<i32>(bd_mode + 0x10, 0);
                    save_to_memory::<i32>(bd_mode + 0x18, 0);
                    save_to_memory::<i32>(bd_mode + 0x1c, 0);
                    bulldozer_mode::remove_leftover_fences(bd_mode);
                    save_to_memory::<[i32; 6]>(bd_mode + 0x0c, saved_rect);
                    save_to_memory::<u8>(bd_mode + 0x08, 0);
                    save_to_memory::<u8>(bd_mode + 0x09, 1);
                    let ru = bulldozer_mode::handle_left_button_up(bd_mode);
                    bulldozer_mode::remove_highlighted_entity(view, 0);
                    let sel: [i32; 4] = get_from_memory(map + 0x1c);
                    (rd, rm1, rm2, multi, exy, cost, ru, sel)
                }
                _ => {
                    let rd = unsafe { HANDLE_LEFT_BUTTON_DOWN.hooked()(bd_mode as *const u32, 1, click_x, click_y) };
                    let rm1 = unsafe { HANDLE_MOUSE_MOVE.hooked()(bd_mode as *const u32, 1, click_x + 4, click_y + 4) };
                    let rm2 = unsafe { HANDLE_MOUSE_MOVE.hooked()(bd_mode as *const u32, 1, click_x + 80, click_y + 40) };
                    let multi: u8 = get_from_memory(bd_mode + 0x08);
                    let exy = (get_from_memory::<i32>(bd_mode + 0x18), get_from_memory::<i32>(bd_mode + 0x1c));
                    unsafe { HIGHLIGHT_MULTI_SELECTION.hooked()(bd_mode as *const u32, 1) };
                    unsafe { REMOVE_MULTIPLE_ENTITIES.hooked()(bd_mode as *const u32, 1, 1) };
                    let cost = get_from_memory::<f32>(view + 0x45c).to_bits();
                    unsafe { HIGHLIGHT_MULTI_SELECTION.hooked()(bd_mode as *const u32, 0) };
                    let saved_rect: [i32; 6] = get_from_memory(bd_mode + 0x0c);
                    save_to_memory::<i32>(bd_mode + 0x0c, 0);
                    save_to_memory::<i32>(bd_mode + 0x10, 0);
                    save_to_memory::<i32>(bd_mode + 0x18, 0);
                    save_to_memory::<i32>(bd_mode + 0x1c, 0);
                    unsafe { REMOVE_LEFTOVER_FENCES.hooked()(bd_mode as i32) };
                    save_to_memory::<[i32; 6]>(bd_mode + 0x0c, saved_rect);
                    save_to_memory::<u8>(bd_mode + 0x08, 0);
                    save_to_memory::<u8>(bd_mode + 0x09, 1);
                    let ru = unsafe { HANDLE_LEFT_BUTTON_UP.hooked()(bd_mode, 0, 0, click_x, click_y as u32) };
                    unsafe { REMOVE_HIGHLIGHTED_ENTITY.hooked()(view as *const u32, 0) };
                    let sel: [i32; 4] = get_from_memory(map + 0x1c);
                    (rd, rm1, rm2, multi, exy, cost, ru, sel)
                }
            };
            bulldozer_mode::exit_override(bd_mode);
            snaps.push((r_down, r_move1, r_move2, multi_after_drag, end_xy, cost_hl, r_up, sel_restored));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("drag/multi-select workflow mismatch: {snaps:?}"));
        }

        // 4. removeHighlightedEntity on an actual highlighted spawned scenery entity (vanilla vs port vs hooked).
        if found_scenery != 0 {
            let sc_type: u32 = get_from_memory(found_scenery + 0x128);
            let mut open_pos = None;
            'find_bd_open: for x in 4..(width - 4) {
                for y in 4..(height - 4) {
                    let t = crate::bfentity::geometry::tile_at(map, x, y);
                    if t != 0
                        && crate::bftile::is_in_zoo(t, true)
                        && get_from_memory::<u8>(t + 0x81) == 0
                        && (get_from_memory::<u8>(t + 0x83) & 0x0b) == 0
                        && (1..=4u32).all(|s| get_from_memory::<u32>(t + s * 4) == 0)
                    {
                        let head: u32 = get_from_memory(t);
                        if head != 0 && get_from_memory::<u32>(head) == head {
                            open_pos = Some([x * 64 + 16, y * 64 + 16, 0]);
                            break 'find_bd_open;
                        }
                    }
                }
            }
            if let Some(pos) = open_pos {
                let cash_addr = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
                let saved_cash: f32 = get_from_memory(cash_addr);
                let saved_confirms: u8 = get_from_memory(view + MAPVIEW_CONFIRMS);
                save_to_memory::<u8>(view + MAPVIEW_CONFIRMS, 0);
                let mut rsnaps = Vec::new();
                for pole in 0..3 {
                    save_to_memory::<f32>(cash_addr, 50_000.0);
                    let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(sc_type, 0x24) };
                    let ent = unsafe { create(sc_type, 0) };
                    unsafe { crate::bfentity::orientation::set_world_pos(ent, pos.as_ptr() as u32) };
                    let placed = crate::ztmapview::place_entity::place_entity_on_map(view, ent, 0.0, true);
                    crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
                    save_to_memory::<u32>(view + 0x434, placed);
                    match pole {
                        0 => unsafe { REMOVE_HIGHLIGHTED_ENTITY.vanilla()(view as *const u32, 0) },
                        1 => bulldozer_mode::remove_highlighted_entity(view, 0),
                        _ => unsafe { REMOVE_HIGHLIGHTED_ENTITY.hooked()(view as *const u32, 0) },
                    }
                    let still_present = globals().ztworldmgr().entity_array().any(|e| e == placed);
                    let hl_after: u32 = get_from_memory(view + 0x434);
                    let cash_delta = (get_from_memory::<f32>(cash_addr) - 50_000.0).to_bits();
                    crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
                    rsnaps.push((still_present, hl_after, cash_delta));
                }
                save_to_memory::<u8>(view + MAPVIEW_CONFIRMS, saved_confirms);
                save_to_memory::<f32>(cash_addr, saved_cash);
                if rsnaps[0] != rsnaps[1] || rsnaps[0] != rsnaps[2] || rsnaps[0].0 {
                    failures.push(format!("removeHighlightedEntity(live scenery) mismatch: {rsnaps:?}"));
                }
            }
        }
    }

    // Restore original state cleanly.
    bulldozer_mode::exit_override(bd_mode);
    save_to_memory::<u8>(tf_mode + 0x04, saved_tf_active);
    save_to_memory::<u8>(tf_mode + 0x14, saved_tf_painting);
    save_to_memory::<u32>(view + 0x424, saved_mouse_over);
    save_to_memory::<u32>(view + 0x428, saved_prev_mouse_over);
    save_to_memory::<u32>(view + 0x434, saved_highlighted);
    save_to_memory::<u32>(view + 0x438, saved_selected);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    save_to_memory::<u8>(map + 0x34, saved_map_hl);
    unsafe { USE_CURSOR.original()(view as *const u32, 0) };

    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port comparison for Stage 9 (`ZTAssignHabitatMode`, `ZTTankHeightMode`, and `ZTUI::tankmodify`).
pub(crate) fn run_ztmapview_stage9_habitat_assign_and_tank_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        ztassignhabitatmode::{
            ACTIVATE as AH_ACTIVATE, CHECK_MOUSE_OVER_ENTITY as AH_CHECK_MOUSE_OVER, EXIT_OVERRIDE as AH_EXIT_OVERRIDE,
            HANDLE_LEFT_BUTTON_UP as AH_HANDLE_LBUTTON_UP,
        },
        ztmapview::USE_CURSOR,
        zttankheightmode::{
            ACTIVATE as TH_ACTIVATE,
            ADJUST_PRICE as TH_CAN_AFFORD,
            CAN_AFFORD as TH_ADJUST_PRICE,
            EXIT_OVERRIDE as TH_EXIT_OVERRIDE,
            GET_HIT_BUFFER as TH_GET_HIT_BUFFER,
            HANDLE_LEFT_BUTTON_DOWN as TH_HANDLE_LBUTTON_DOWN,
            HANDLE_LEFT_BUTTON_UP as TH_HANDLE_LBUTTON_UP,
            HANDLE_MOUSE_MOVE as TH_HANDLE_MOUSE_MOVE,
        },
        ztui_tankmodify::{ADJUST_TANK_BASE, ADJUST_TANK_HEIGHT, DRAIN_TANK, FILL_TANK, SET_SALINITY},
    };
    use crate::{
        globals::{get_module_base, globals},
        util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
        ztmapview::{assign_habitat_mode, tank_height_mode, tank_modify},
    };

    let test_name = "ZTMAPVIEW_STAGE9_HABITAT_ASSIGN_AND_TANK_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let ah_mode: u32 = get_from_memory(view + 0x3fc);
    let th_mode: u32 = get_from_memory(view + 0x400);
    if ah_mode == 0 || th_mode == 0 {
        failures.push(format!("ZTMapView Stage 9 mode pointers invalid: ah={ah_mode:#x} th={th_mode:#x}"));
        return finish_test(test_name, failures, failure_log);
    }

    // 1. Verify all 19 Stage 9 detours are enabled.
    let ah_status = assign_habitat_mode::detour_status();
    if ah_status.len() != 4 {
        failures.push(format!("expected 4 assign_habitat_mode detours, got {}", ah_status.len()));
    }
    for (name, enabled) in &ah_status {
        if !enabled {
            failures.push(format!("assign_habitat_mode detour {name} is not enabled"));
        }
    }
    let th_status = tank_height_mode::detour_status();
    if th_status.len() != 10 {
        failures.push(format!("expected 10 tank_height_mode detours, got {}", th_status.len()));
    }
    for (name, enabled) in &th_status {
        if !enabled {
            failures.push(format!("tank_height_mode detour {name} is not enabled"));
        }
    }
    let tm_status = tank_modify::detour_status();
    if tm_status.len() != 5 {
        failures.push(format!("expected 5 tank_modify detours, got {}", tm_status.len()));
    }
    for (name, enabled) in &tm_status {
        if !enabled {
            failures.push(format!("tank_modify detour {name} is not enabled"));
        }
    }

    let base = get_module_base("zoo.exe") as u32;
    let map: u32 = get_from_memory(view + 0x360);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);
    let saved_map_hl: u8 = get_from_memory(map + 0x34);
    let saved_map_zoom: i32 = get_from_memory(map + 0xc);
    let saved_selected: u32 = get_from_memory(view + 0x438);
    let saved_view_hl: u8 = get_from_memory(view + 0x454);
    let saved_view_45a: u8 = get_from_memory(view + 0x45a);
    let saved_view_cost: f32 = get_from_memory(view + 0x45c);

    // Find a live staff entity, a live non-tank fence, and a live tank wall fence (and its tank) in the zoo.
    let staff_tag = base + 0x0023_8710;
    let fence_tag = base + 0x0023_8660;
    let mut found_staff = 0u32;
    let mut found_plain_fence = 0u32;
    let mut found_tank_wall = 0u32;
    let mut found_tank = 0u32;
    let world_mgr = globals().ztworldmgr() as *const _ as u32;
    let list_head: u32 = get_from_memory(world_mgr + 0x5c);
    if list_head != 0 {
        let mut node: u32 = get_from_memory(list_head);
        while node != list_head && (found_staff == 0 || found_plain_fence == 0 || found_tank_wall == 0) {
            let ent: u32 = get_from_memory(node + 8);
            if ent != 0 {
                let etype: u32 = get_from_memory(ent + 0x128);
                if etype != 0 {
                    let is_cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(etype, 0x1c) };
                    if found_staff == 0 && low_byte_bool(unsafe { is_cast(etype, staff_tag) }) {
                        found_staff = ent;
                    } else if low_byte_bool(unsafe { is_cast(etype, fence_tag) }) {
                        let is_tank_wall = get_from_memory::<u8>(etype + 0x193) != 0 && get_from_memory::<u8>(ent + 0x464) != 0;
                        if is_tank_wall && found_tank_wall == 0 {
                            let tile = unsafe { crate::bfentity::geometry::get_tile(ent) };
                            if tile != 0 {
                                let hab = globals()
                                    .zthabitatmgr()
                                    .get_habitat_ptr(get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38));
                                if hab != 0 {
                                    let is_tank_fn: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(hab, 0x20) };
                                    if low_byte_bool(unsafe { is_tank_fn(hab) }) {
                                        found_tank_wall = ent;
                                        found_tank = hab;
                                    }
                                }
                            }
                        } else if !is_tank_wall && found_plain_fence == 0 {
                            found_plain_fence = ent;
                        }
                    }
                }
            }
            node = get_from_memory(node);
        }
    }

    // 2. ZTAssignHabitatMode: activate (no staff + with staff), checkMouseOverEntity, handleLeftButtonUp, exit_override.
    {
        for sel_ent in [0u32, found_staff] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                assign_habitat_mode::exit_override(ah_mode);
                save_to_memory::<u32>(ah_mode + 0x08, 0);
                save_to_memory::<u32>(ah_mode + 0x0c, 0);
                save_to_memory::<u8>(ah_mode + 0x04, 0);
                save_to_memory::<u32>(view + 0x438, sel_ent);
                let snap = match pole {
                    0 => {
                        unsafe { AH_ACTIVATE.vanilla()(ah_mode as *const u32) };
                        let s1 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x08),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                        );
                        unsafe { AH_CHECK_MOUSE_OVER.vanilla()(ah_mode as *const u32, std::ptr::null()) };
                        let s2 = (
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                            get_from_memory::<u8>(map + 0x34),
                        );
                        let saved_hab: u32 = get_from_memory(ah_mode + 0x0c);
                        save_to_memory::<u32>(ah_mode + 0x0c, 0);
                        let lbu = unsafe { AH_HANDLE_LBUTTON_UP.vanilla()(ah_mode as *const u32, 0, 0, 0) };
                        save_to_memory::<u32>(ah_mode + 0x0c, saved_hab);
                        unsafe { AH_EXIT_OVERRIDE.vanilla()(ah_mode as *const u32) };
                        let s3 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                        );
                        (s1, s2, lbu, s3)
                    }
                    1 => {
                        assign_habitat_mode::activate(ah_mode);
                        let s1 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x08),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                        );
                        assign_habitat_mode::check_mouse_over_entity(ah_mode, 0);
                        let s2 = (
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                            get_from_memory::<u8>(map + 0x34),
                        );
                        let saved_hab: u32 = get_from_memory(ah_mode + 0x0c);
                        save_to_memory::<u32>(ah_mode + 0x0c, 0);
                        let lbu = assign_habitat_mode::handle_left_button_up(ah_mode);
                        save_to_memory::<u32>(ah_mode + 0x0c, saved_hab);
                        assign_habitat_mode::exit_override(ah_mode);
                        let s3 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                        );
                        (s1, s2, lbu, s3)
                    }
                    _ => {
                        unsafe { AH_ACTIVATE.hooked()(ah_mode as *const u32) };
                        let s1 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x08),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                        );
                        unsafe { AH_CHECK_MOUSE_OVER.hooked()(ah_mode as *const u32, std::ptr::null()) };
                        let s2 = (
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                            get_from_memory::<u8>(map + 0x34),
                        );
                        let saved_hab: u32 = get_from_memory(ah_mode + 0x0c);
                        save_to_memory::<u32>(ah_mode + 0x0c, 0);
                        let lbu = unsafe { AH_HANDLE_LBUTTON_UP.hooked()(ah_mode as *const u32, 0, 0, 0) };
                        save_to_memory::<u32>(ah_mode + 0x0c, saved_hab);
                        unsafe { AH_EXIT_OVERRIDE.hooked()(ah_mode as *const u32) };
                        let s3 = (
                            get_from_memory::<u8>(ah_mode + 0x04),
                            get_from_memory::<u32>(ah_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x454),
                        );
                        (s1, s2, lbu, s3)
                    }
                };
                snaps.push(snap);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("ZTAssignHabitatMode workflow mismatch for sel={sel_ent:#x}: {snaps:?}"));
            }
        }

        // 2b. ZTAssignHabitatMode::handleLeftButtonUp with a real staff member and real habitat.
        if found_staff != 0 {
            let hab_mgr = globals().zthabitatmgr();
            let width: i32 = get_from_memory(map + 0x2c);
            let height: i32 = get_from_memory(map + 0x30);
            let mut target_hab = 0u32;
            'find_ah_hab: for x in 0..width {
                for y in 0..height {
                    let h = hab_mgr.get_habitat_ptr(x, y);
                    if h != 0 && get_from_memory::<u8>(h + 0x2c) == 0 {
                        target_hab = h;
                        break 'find_ah_hab;
                    }
                }
            }
            if target_hab != 0 {
                let mut lbu_snaps = Vec::new();
                for pole in 0..3 {
                    save_to_memory::<u32>(ah_mode + 0x08, found_staff);
                    save_to_memory::<u32>(ah_mode + 0x0c, target_hab);
                    crate::reimplementation_tests::display_message_recorder::begin_capture();
                    let ret = match pole {
                        0 => unsafe { AH_HANDLE_LBUTTON_UP.vanilla()(ah_mode as *const u32, 0, 0, 0) },
                        1 => assign_habitat_mode::handle_left_button_up(ah_mode),
                        _ => unsafe { AH_HANDLE_LBUTTON_UP.hooked()(ah_mode as *const u32, 0, 0, 0) },
                    };
                    let msgs = crate::reimplementation_tests::display_message_recorder::end_capture();
                    let assigned_count = crate::vanilla_list::nodes(get_from_memory::<u32>(found_staff + 0x270)).count();
                    lbu_snaps.push((ret, msgs, assigned_count));
                    crate::ztstaff::ZTStaff(found_staff).remove_assigned_habitat(target_hab);
                }
                save_to_memory::<u32>(ah_mode + 0x0c, 0);
                if lbu_snaps[0] != lbu_snaps[1] || lbu_snaps[0] != lbu_snaps[2] {
                    failures.push(format!("ZTAssignHabitatMode::handleLeftButtonUp(live hab) mismatch: {lbu_snaps:?}"));
                }
            }
        }
    }

    // 3. ZTTankHeightMode: getMousePos, getHitBuffer, checkHitTest, activate, handleLeftButtonDown,
    //    canAfford, adjustPrice, handleMouseMove, handleLeftButtonUp, exit_override.
    {
        let mut p0 = [0i32; 3];
        let mut p1 = [0i32; 3];
        let mut p2 = [0i32; 3];
        let r0 = unsafe { tank_height_mode::GET_MOUSE_POS_LOCAL.vanilla()(p0.as_mut_ptr()) };
        let r1 = tank_height_mode::get_mouse_pos(p1.as_mut_ptr());
        let r2 = unsafe { tank_height_mode::GET_MOUSE_POS_LOCAL.hooked()(p2.as_mut_ptr()) };
        if r0 != p0.as_mut_ptr() || r1 != p1.as_mut_ptr() || r2 != p2.as_mut_ptr() {
            failures.push("ZTTankHeightMode::getMousePos return pointer mismatch".to_string());
        }
        if p0 != p1 || p0 != p2 {
            failures.push(format!("ZTTankHeightMode::getMousePos value mismatch: v={p0:?} p={p1:?} h={p2:?}"));
        }

        for zoom in [-4i32, -2, -1, 0, 1, 2, 4] {
            save_to_memory::<i32>(map + 0xc, zoom);
            let v = unsafe { TH_GET_HIT_BUFFER.vanilla()(20) };
            let p = tank_height_mode::get_hit_buffer(20);
            let h = unsafe { TH_GET_HIT_BUFFER.hooked()(20) };
            if v != p || v != h {
                failures.push(format!("ZTTankHeightMode::getHitBuffer(zoom={zoom}): v={v} p={p} h={h}"));
            }
        }
        save_to_memory::<i32>(map + 0xc, saved_map_zoom);

        for fence in [0u32, found_plain_fence, found_tank_wall] {
            let v = unsafe { tank_height_mode::CHECK_HIT_TEST_LOCAL.vanilla()(th_mode as *const u32, fence as *const u32) };
            let p = tank_height_mode::check_hit_test(th_mode, fence);
            let h = unsafe { tank_height_mode::CHECK_HIT_TEST_LOCAL.hooked()(th_mode as *const u32, fence as *const u32) };
            if v != p || v != h {
                failures.push(format!("ZTTankHeightMode::checkHitTest(fence={fence:#x}): v={v} p={p} h={h}"));
            }
        }

        let mut fences_to_test = vec![0u32];
        if found_tank_wall != 0 {
            fences_to_test.push(found_tank_wall);
        }
        for fence in fences_to_test {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<u8>(th_mode + 0x04, 0);
                save_to_memory::<u32>(th_mode + 0x08, fence);
                save_to_memory::<u32>(th_mode + 0x0c, 0);
                save_to_memory::<i32>(th_mode + 0x10, 0);
                save_to_memory::<i32>(th_mode + 0x14, 0);
                save_to_memory::<f32>(th_mode + 0x18, 0.0);
                let snap = match pole {
                    0 => {
                        unsafe { TH_ACTIVATE.vanilla()(th_mode as *const u32) };
                        let s1 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<i32>(th_mode + 0x10),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        let mut s2 = (0u32, 0i32, 0u32, 0u32, 0u32, 0u32);
                        if s1.0 != 0 {
                            let lbd = unsafe { TH_HANDLE_LBUTTON_DOWN.vanilla()(th_mode as *const u32, 1, 10, 200) };
                            let drag_y: i32 = get_from_memory(th_mode + 0x14);
                            let ca0 = u32::from(low_byte_bool(unsafe { TH_CAN_AFFORD.vanilla()(th_mode as *const u32, 0) }));
                            let ca1 = u32::from(low_byte_bool(unsafe { TH_CAN_AFFORD.vanilla()(th_mode as *const u32, 1) }));
                            unsafe { TH_ADJUST_PRICE.vanilla()(th_mode as *const u32, 0) };
                            let cost_bits = get_from_memory::<f32>(th_mode + 0x18).to_bits();
                            let mm = unsafe { TH_HANDLE_MOUSE_MOVE.vanilla()(th_mode as *const u32, 1, 10, 200) };
                            let lbu = unsafe { TH_HANDLE_LBUTTON_UP.vanilla()(th_mode as *const u32, 0, 10, 200) };
                            s2 = (lbd, drag_y, ca0 | (ca1 << 1), cost_bits, mm, lbu);
                        } else {
                            unsafe { TH_EXIT_OVERRIDE.vanilla()(th_mode as *const u32) };
                        }
                        let s3 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x08),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        (s1, s2, s3)
                    }
                    1 => {
                        tank_height_mode::activate(th_mode);
                        let s1 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<i32>(th_mode + 0x10),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        let mut s2 = (0u32, 0i32, 0u32, 0u32, 0u32, 0u32);
                        if s1.0 != 0 {
                            let lbd = tank_height_mode::handle_left_button_down(th_mode, 1, 10, 200);
                            let drag_y: i32 = get_from_memory(th_mode + 0x14);
                            let ca0 = u32::from(tank_height_mode::can_afford(th_mode, 0));
                            let ca1 = u32::from(tank_height_mode::can_afford(th_mode, 1));
                            tank_height_mode::adjust_price(th_mode, 0);
                            let cost_bits = get_from_memory::<f32>(th_mode + 0x18).to_bits();
                            let mm = tank_height_mode::handle_mouse_move(th_mode, 1, 10, 200);
                            let lbu = tank_height_mode::handle_left_button_up(th_mode);
                            s2 = (lbd, drag_y, ca0 | (ca1 << 1), cost_bits, mm, lbu);
                        } else {
                            tank_height_mode::exit_override(th_mode);
                        }
                        let s3 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x08),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        (s1, s2, s3)
                    }
                    _ => {
                        unsafe { TH_ACTIVATE.hooked()(th_mode as *const u32) };
                        let s1 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<i32>(th_mode + 0x10),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        let mut s2 = (0u32, 0i32, 0u32, 0u32, 0u32, 0u32);
                        if s1.0 != 0 {
                            let lbd = unsafe { TH_HANDLE_LBUTTON_DOWN.hooked()(th_mode as *const u32, 1, 10, 200) };
                            let drag_y: i32 = get_from_memory(th_mode + 0x14);
                            let ca0 = u32::from(low_byte_bool(unsafe { TH_CAN_AFFORD.hooked()(th_mode as *const u32, 0) }));
                            let ca1 = u32::from(low_byte_bool(unsafe { TH_CAN_AFFORD.hooked()(th_mode as *const u32, 1) }));
                            unsafe { TH_ADJUST_PRICE.hooked()(th_mode as *const u32, 0) };
                            let cost_bits = get_from_memory::<f32>(th_mode + 0x18).to_bits();
                            let mm = unsafe { TH_HANDLE_MOUSE_MOVE.hooked()(th_mode as *const u32, 1, 10, 200) };
                            let lbu = unsafe { TH_HANDLE_LBUTTON_UP.hooked()(th_mode as *const u32, 0, 10, 200) };
                            s2 = (lbd, drag_y, ca0 | (ca1 << 1), cost_bits, mm, lbu);
                        } else {
                            unsafe { TH_EXIT_OVERRIDE.hooked()(th_mode as *const u32) };
                        }
                        let s3 = (
                            get_from_memory::<u8>(th_mode + 0x04),
                            get_from_memory::<u32>(th_mode + 0x08),
                            get_from_memory::<u32>(th_mode + 0x0c),
                            get_from_memory::<u8>(view + 0x45a),
                        );
                        (s1, s2, s3)
                    }
                };
                snaps.push(snap);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("ZTTankHeightMode workflow mismatch for fence={fence:#x}: {snaps:?}"));
            }
        }
    }

    // 4. ZTUI::tankmodify: setSalinity, adjustTankHeight, adjustTankBase, drainTank, fillTank.
    {
        let sal_elem = crate::bfuimgr::get_element(0x1304);
        for sal in [0u32, 1u32] {
            let mut ssnaps = Vec::new();
            for pole in 0..3 {
                match pole {
                    0 => unsafe { SET_SALINITY.vanilla()(sal) },
                    1 => tank_modify::set_salinity(sal),
                    _ => unsafe { SET_SALINITY.hooked()(sal) },
                }
                let text = if sal_elem != 0 {
                    let s = crate::vanilla_string::VanillaString::new("");
                    let get_text: unsafe extern "thiscall" fn(u32, u32) -> bool = unsafe { virtual_method(sal_elem, 0xcc) };
                    let ok = unsafe { get_text(sal_elem, s.as_ptr() as u32) };
                    (ok, s.bytes())
                } else {
                    (false, Vec::new())
                };
                ssnaps.push(text);
            }
            if ssnaps[0] != ssnaps[1] || ssnaps[0] != ssnaps[2] {
                failures.push(format!("ZTUI::tankmodify::setSalinity({sal}) mismatch: {ssnaps:?}"));
            }
        }

        if found_tank != 0 {
            let tank_ptr_addr = base + 0x0023_9158;
            let base_cost_addr = base + 0x0023_e454;
            let fresh_cost_addr = base + 0x0023_e464;
            let salt_cost_addr = base + 0x0023_e468;
            let saved_tank_ptr: u32 = get_from_memory(tank_ptr_addr);
            let saved_base_cost: f32 = get_from_memory(base_cost_addr);
            let saved_fresh_cost: f32 = get_from_memory(fresh_cost_addr);
            let saved_salt_cost: f32 = get_from_memory(salt_cost_addr);
            let cash_addr = (globals().ztgamemgr() as *const _ as u32) + 0x0c;
            let saved_cash: f32 = get_from_memory(cash_addr);

            save_to_memory::<u32>(tank_ptr_addr, found_tank);
            // 4a. Unaffordable path (cash = 0.0 -> early-out with 0x2712).
            let mut snaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<f32>(cash_addr, 0.0);
                save_to_memory::<f32>(base_cost_addr, 500.0);
                save_to_memory::<f32>(fresh_cost_addr, 500.0);
                save_to_memory::<f32>(salt_cost_addr, 500.0);
                match pole {
                    0 => {
                        unsafe { ADJUST_TANK_HEIGHT.vanilla()(0) };
                        unsafe { ADJUST_TANK_HEIGHT.vanilla()(1) };
                        unsafe { ADJUST_TANK_BASE.vanilla()(1) };
                        unsafe { FILL_TANK.vanilla()(0) };
                        unsafe { FILL_TANK.vanilla()(1) };
                    }
                    1 => {
                        tank_modify::adjust_tank_height(0);
                        tank_modify::adjust_tank_height(1);
                        tank_modify::adjust_tank_base(1);
                        tank_modify::fill_tank(0);
                        tank_modify::fill_tank(1);
                    }
                    _ => {
                        unsafe { ADJUST_TANK_HEIGHT.hooked()(0) };
                        unsafe { ADJUST_TANK_HEIGHT.hooked()(1) };
                        unsafe { ADJUST_TANK_BASE.hooked()(1) };
                        unsafe { FILL_TANK.hooked()(0) };
                        unsafe { FILL_TANK.hooked()(1) };
                    }
                }
                let h: i32 = get_from_memory(found_tank + 0x184);
                let filled: u8 = get_from_memory(found_tank + 0x198);
                let cash_bits = get_from_memory::<f32>(cash_addr).to_bits();
                snaps.push((h, filled, cash_bits));
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("ZTUI::tankmodify(unaffordable) mismatch: {snaps:?}"));
            }

            // 4b. Affordable path (cash = 50,000.0 -> real height change and fill/drain mutations).
            let orig_h: i32 = get_from_memory(found_tank + 0x184);
            let orig_filled: u8 = get_from_memory(found_tank + 0x198);
            let mut aff_snaps = Vec::new();
            for pole in 0..3 {
                save_to_memory::<f32>(cash_addr, 50_000.0);
                save_to_memory::<f32>(fresh_cost_addr, 100.0);
                save_to_memory::<f32>(salt_cost_addr, 100.0);
                let delta = if orig_h < 6 { 1 } else { -1 };
                match pole {
                    0 => {
                        unsafe { ADJUST_TANK_HEIGHT.vanilla()(delta) };
                        let h1: i32 = get_from_memory(found_tank + 0x184);
                        let c1: u32 = get_from_memory::<f32>(cash_addr).to_bits();
                        unsafe { ADJUST_TANK_HEIGHT.vanilla()(-delta) };
                        if orig_filled == 0 {
                            unsafe { FILL_TANK.vanilla()(0) };
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            unsafe { DRAIN_TANK.vanilla()() };
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        } else {
                            unsafe { DRAIN_TANK.vanilla()() };
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            unsafe { FILL_TANK.vanilla()(0) };
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        }
                    }
                    1 => {
                        tank_modify::adjust_tank_height(delta);
                        let h1: i32 = get_from_memory(found_tank + 0x184);
                        let c1: u32 = get_from_memory::<f32>(cash_addr).to_bits();
                        tank_modify::adjust_tank_height(-delta);
                        if orig_filled == 0 {
                            tank_modify::fill_tank(0);
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            tank_modify::drain_tank();
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        } else {
                            tank_modify::drain_tank();
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            tank_modify::fill_tank(0);
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        }
                    }
                    _ => {
                        unsafe { ADJUST_TANK_HEIGHT.hooked()(delta) };
                        let h1: i32 = get_from_memory(found_tank + 0x184);
                        let c1: u32 = get_from_memory::<f32>(cash_addr).to_bits();
                        unsafe { ADJUST_TANK_HEIGHT.hooked()(-delta) };
                        if orig_filled == 0 {
                            unsafe { FILL_TANK.hooked()(0) };
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            unsafe { DRAIN_TANK.hooked()() };
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        } else {
                            unsafe { DRAIN_TANK.hooked()() };
                            let f1: u8 = get_from_memory(found_tank + 0x198);
                            unsafe { FILL_TANK.hooked()(0) };
                            let f2: u8 = get_from_memory(found_tank + 0x198);
                            aff_snaps.push((h1, c1, f1, f2));
                        }
                    }
                }
                crate::ztmapview::undo_buffer::clear_undo_actions(view, 0);
            }
            if aff_snaps[0] != aff_snaps[1] || aff_snaps[0] != aff_snaps[2] {
                failures.push(format!("ZTUI::tankmodify(affordable) mismatch: {aff_snaps:?}"));
            }

            save_to_memory::<f32>(cash_addr, saved_cash);
            save_to_memory::<f32>(base_cost_addr, saved_base_cost);
            save_to_memory::<f32>(fresh_cost_addr, saved_fresh_cost);
            save_to_memory::<f32>(salt_cost_addr, saved_salt_cost);
            save_to_memory::<u32>(tank_ptr_addr, saved_tank_ptr);
        }
    }

    // Restore original state cleanly.
    assign_habitat_mode::exit_override(ah_mode);
    tank_height_mode::exit_override(th_mode);
    save_to_memory::<u32>(view + 0x438, saved_selected);
    save_to_memory::<u8>(view + 0x454, saved_view_hl);
    save_to_memory::<u8>(view + 0x45a, saved_view_45a);
    save_to_memory::<f32>(view + 0x45c, saved_view_cost);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    save_to_memory::<u8>(map + 0x34, saved_map_hl);
    save_to_memory::<i32>(map + 0xc, saved_map_zoom);
    unsafe { USE_CURSOR.original()(view as *const u32, 0) };

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE18_PLACE_ENTITY_LIVE`: live real-vs-port comparison for `ZTMapView::placeEntityOnMap`
/// (`0x004d9088`) across new scenery/animal/staff placements, undo refunds, fence replacement, path over water,
/// path over existing path, and putting down moved entities (animal + building rotation adjustment).
pub(crate) fn run_ztmapview_stage18_place_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bfmap::TILE_TO_WORLD,
        ztmapview::PLACE_ENTITY_ON_MAP,
    };
    use crate::{
        bfentity::geometry,
        bfmap, bftile,
        globals::{get_module_base, globals},
        leaf_queries,
        type_setters::is_cast_class,
        util::{get_from_memory, save_to_memory, virtual_method},
        ztmapview::{place_entity, placement_preview, removal, selection, undo_buffer},
    };

    let test_name = "ZTMAPVIEW_STAGE18_PLACE_ENTITY_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let status = place_entity::detour_status();
    if status.len() != 1 || !status[0].1 {
        failures.push(format!("expected 1 enabled place_entity detour, got {status:?}"));
    }

    let base = get_module_base("zoo.exe") as u32;
    let map: u32 = get_from_memory(view + 0x360);
    let game_mgr: u32 = get_from_memory(base + 0x0023_8048);
    let zoo_status: u32 = game_mgr + 0x10;
    let world = globals().ztworldmgr_ptr() as u32;

    let saved_cash: f32 = get_from_memory(game_mgr + 0xc);
    let saved_selected: u32 = get_from_memory(view + 0x438);
    let saved_is_moving: u8 = get_from_memory(view + 0x40c);
    let saved_map_dir_field: i32 = get_from_memory(view + 0x420);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);

    let snap_finance = || -> [u32; 9] {
        [
            get_from_memory::<f32>(game_mgr + 0xc).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x10dc).to_bits(), // buy_animal
            get_from_memory::<f32>(zoo_status + 0x10e0).to_bits(), // spend_construction
            get_from_memory::<f32>(zoo_status + 0x10f8).to_bits(), // refund_construction
            get_from_memory::<f32>(zoo_status + 0x10fc).to_bits(), // refund_animal_cost
            get_from_memory::<f32>(zoo_status + 0x1100).to_bits(), // spend_keeper_wages
            get_from_memory::<f32>(zoo_status + 0x1104).to_bits(), // spend_guide_wages
            get_from_memory::<f32>(zoo_status + 0x1108).to_bits(), // spend_maint_wages
            get_from_memory::<f32>(zoo_status + 0x110c).to_bits(), // shared net
        ]
    };

    let restore_finance = |snap: [u32; 9]| {
        save_to_memory::<f32>(game_mgr + 0xc, f32::from_bits(snap[0]));
        save_to_memory::<f32>(zoo_status + 0x10dc, f32::from_bits(snap[1]));
        save_to_memory::<f32>(zoo_status + 0x10e0, f32::from_bits(snap[2]));
        save_to_memory::<f32>(zoo_status + 0x10f8, f32::from_bits(snap[3]));
        save_to_memory::<f32>(zoo_status + 0x10fc, f32::from_bits(snap[4]));
        save_to_memory::<f32>(zoo_status + 0x1100, f32::from_bits(snap[5]));
        save_to_memory::<f32>(zoo_status + 0x1104, f32::from_bits(snap[6]));
        save_to_memory::<f32>(zoo_status + 0x1108, f32::from_bits(snap[7]));
        save_to_memory::<f32>(zoo_status + 0x110c, f32::from_bits(snap[8]));
    };

    let finance_baseline = snap_finance();

    let call_pole = |pole: usize, ent: u32, cost: f32, is_undo: bool| -> u32 {
        match pole {
            0 => unsafe { PLACE_ENTITY_ON_MAP.vanilla()(view as *const u32, ent as *const u32, cost, i32::from(is_undo)) as u32 },
            1 => place_entity::place_entity_on_map(view, ent, cost, is_undo),
            _ => unsafe { PLACE_ENTITY_ON_MAP.hooked()(view as *const u32, ent as *const u32, cost, i32::from(is_undo)) as u32 },
        }
    };

    let create_entity = |etype: u32| -> u32 {
        let create: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(etype, 0x24) };
        unsafe { create(etype, 0) }
    };

    let place_at_tile = |ent: u32, tile: u32, rot: i32| {
        let centre = [32i32, 32, 0];
        let mut world_pos = [0i32; 3];
        unsafe {
            TILE_TO_WORLD.vanilla()(
                map as *const u32,
                world_pos.as_mut_ptr(),
                (tile + 0x34) as *const i32,
                centre.as_ptr(),
            );
        }
        save_to_memory::<[i32; 3]>(ent + 0x114, world_pos);
        save_to_memory::<i32>(ent + 0x12c, rot);
    };

    // Find a clear flat in-zoo land tile with no entities, no fences, no path, not in water/tank.
    let width: i32 = get_from_memory(map + 0x2c);
    let height: i32 = get_from_memory(map + 0x30);
    let mut clear_tile = 0u32;
    'find_tile: for ty in 4..(height - 4) {
        for tx in 4..(width - 4) {
            let t = geometry::tile_at(map, tx, ty);
            if t == 0 {
                continue;
            }
            let in_zoo = bftile::is_in_zoo(t, false);
            let flags: u8 = get_from_memory(t + 0x83);
            let hab_flags: u8 = get_from_memory(t + 0x85);
            let slope: u8 = get_from_memory(t + 0x81);
            let paintable: u8 = get_from_memory(t + 0x86);
            let occ0: u32 = get_from_memory(t + 0x4);
            let occ1: u32 = get_from_memory(t + 0x8);
            let occ2: u32 = get_from_memory(t + 0xc);
            let occ3: u32 = get_from_memory(t + 0x10);
            let f0: u32 = get_from_memory(t + 0x14);
            let f1: u32 = get_from_memory(t + 0x18);
            let f2: u32 = get_from_memory(t + 0x1c);
            let f3: u32 = get_from_memory(t + 0x20);
            let head: u32 = get_from_memory(t);
            let empty_units = head == 0 || get_from_memory::<u32>(head) == head;
            if in_zoo
                && (flags & 0xb) == 0
                && (hab_flags & 0x20) == 0
                && slope == 0
                && paintable != 0
                && (occ0 | occ1 | occ2 | occ3 | f0 | f1 | f2 | f3) == 0
                && empty_units
            {
                clear_tile = t;
                break 'find_tile;
            }
        }
    }

    // Collect representative entity types and live entities from the loaded zoo.
    let ent_begin: u32 = get_from_memory(world + 0x80);
    let ent_end: u32 = get_from_memory(world + 0x84);
    let mut scenery_type = 0u32;
    let mut animal_type = 0u32;
    let mut staff_type = 0u32;
    let mut fence_type = 0u32;
    let mut path_types = Vec::new();
    let mut live_animal = 0u32;
    let mut live_building = 0u32;

    let mut cur = ent_begin;
    while cur < ent_end {
        let ent: u32 = get_from_memory(cur);
        if ent != 0 {
            let etype: u32 = get_from_memory(ent + 0x128);
            if etype != 0 {
                if scenery_type == 0
                    && is_cast_class(etype, 0x0023_8670)
                    && !is_cast_class(etype, 0x0023_8660)
                    && !is_cast_class(etype, 0x0023_86a0)
                    && !is_cast_class(etype, 0x0023_8680)
                    && get_from_memory::<u8>(etype + 0x129) != 0
                {
                    scenery_type = etype;
                }
                if animal_type == 0 && is_cast_class(etype, 0x0023_8690) {
                    animal_type = etype;
                    live_animal = ent;
                }
                if staff_type == 0
                    && is_cast_class(etype, 0x0023_8710)
                    && !is_cast_class(etype, 0x0023_8790)
                {
                    staff_type = etype;
                }
                if fence_type == 0
                    && is_cast_class(etype, 0x0023_8660)
                    && get_from_memory::<u8>(etype + 0x193) == 0
                    && !is_cast_class(etype, 0x0023_8720)
                {
                    fence_type = etype;
                }
                if is_cast_class(etype, 0x0023_86a0) && !path_types.contains(&etype) {
                    path_types.push(etype);
                }
                if live_building == 0
                    && is_cast_class(etype, 0x0023_8680)
                    && get_from_memory::<u8>(etype + 0x129) != 0
                {
                    live_building = ent;
                }
            }
        }
        cur += 4;
    }

    if clear_tile == 0 {
        failures.push("could not find a clear in-zoo land tile".to_string());
    }

    // 1. New scenery (is_undo=false, cost=123.0) and undo refund (is_undo=true, cost=75.0).
    if clear_tile != 0 && scenery_type != 0 {
        for &(label, cost, is_undo) in &[("scenery_new", 123.0f32, false), ("scenery_undo", 75.0f32, true)] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                restore_finance(finance_baseline);
                undo_buffer::clear_undo_actions(view, 1);
                let ent = create_entity(scenery_type);
                place_at_tile(ent, clear_tile, 0);
                let placed = call_pole(pole, ent, cost, is_undo);
                let has_undo = leaf_queries::has_undo_action(view, 1, placed as i32);
                let fin = snap_finance();
                snaps.push((placed == ent, has_undo, fin));
                if placed != 0 {
                    removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
                }
                undo_buffer::clear_undo_actions(view, 1);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("{label} mismatch: {snaps:?}"));
            }
        }
    }

    // 2. Animal buy (is_undo=false, cost=250.0) and animal undo refund (is_undo=true, cost=250.0).
    if clear_tile != 0 && animal_type != 0 {
        for &(label, cost, is_undo) in &[("animal_buy", 250.0f32, false), ("animal_undo", 250.0f32, true)] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                restore_finance(finance_baseline);
                undo_buffer::clear_undo_actions(view, 1);
                let ent = create_entity(animal_type);
                place_at_tile(ent, clear_tile, 0);
                let placed = call_pole(pole, ent, cost, is_undo);
                let has_undo = leaf_queries::has_undo_action(view, 1, placed as i32);
                let fin = snap_finance();
                snaps.push((placed == ent, has_undo, fin));
                if placed != 0 {
                    removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
                }
                undo_buffer::clear_undo_actions(view, 1);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("{label} mismatch: {snaps:?}"));
            }
        }
    }

    // 3. Staff hire (clears undo, charges wages) and staff undo (no refund).
    if clear_tile != 0 && staff_type != 0 {
        for &(label, cost, is_undo) in &[("staff_hire", 100.0f32, false), ("staff_undo", 100.0f32, true)] {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                restore_finance(finance_baseline);
                undo_buffer::clear_undo_actions(view, 1);
                // Seed an undo entry to verify staff hire clears it.
                let (sb, se, sc) = crate::ztmapview::empty_pool_string();
                undo_buffer::add_undo_action(view, 3, 0, 0, 0, u32::MAX, 0, 0, 0, 0, 0, sb, se, sc);
                let ent = create_entity(staff_type);
                place_at_tile(ent, clear_tile, 0);
                let placed = call_pole(pole, ent, cost, is_undo);
                let still_has_seed = leaf_queries::has_undo_action(view, 3, 0);
                let fin = snap_finance();
                snaps.push((placed == ent, still_has_seed, fin));
                if placed != 0 {
                    removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
                }
                undo_buffer::clear_undo_actions(view, 1);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("{label} mismatch: {snaps:?}"));
            }
        }
    }

    // 4. Fence replacement: place an existing fence on edge 0, then place a second fence on edge 0.
    if clear_tile != 0 && fence_type != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let f1 = create_entity(fence_type);
            place_at_tile(f1, clear_tile, 0);
            let placed1 = place_entity::place_entity_on_map(view, f1, 0.0, true);

            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let f2 = create_entity(fence_type);
            place_at_tile(f2, clear_tile, 0);
            let placed2 = call_pole(pole, f2, 40.0, false);
            let fin = snap_finance();
            snaps.push((placed2 == placed1, placed2 != f2, fin));

            if placed2 != 0 {
                removal::remove_entity_from_map(view, placed2, 0.0, 1, 0, 0);
            } else if placed1 != 0 {
                removal::remove_entity_from_map(view, placed1, 0.0, 1, 0, 0);
            }
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("fence_replace mismatch: {snaps:?}"));
        }
    }

    // 5. Path over water (paints water -> land, adds undo kind 3) and path over existing path (morphs existing path).
    if clear_tile != 0 && !path_types.is_empty() {
        let ptype_a = path_types[0];
        let ptype_b = *path_types.get(1).unwrap_or(&ptype_a);
        let terrain_mgr: u32 = get_from_memory(base + 0x0023_8058);
        let t_begin: u32 = get_from_memory(terrain_mgr + 0x10);
        let t_end: u32 = get_from_memory(terrain_mgr + 0x14);
        let t_count = ((t_end.wrapping_sub(t_begin)) / 0x30) as usize;
        let orig_terrain_idx = get_from_memory::<u8>(clear_tile + 0x80) as usize;
        let orig_terrain_info = if orig_terrain_idx < t_count {
            t_begin + (orig_terrain_idx as u32) * 0x30
        } else {
            0
        };
        // Find a water terrain type info (water_depth at +0x10 != 0).
        let mut water_info = 0u32;
        for idx in 0..t_count {
            let info = t_begin + (idx as u32) * 0x30;
            if get_from_memory::<u32>(info + 0x10) != 0 {
                water_info = info;
                break;
            }
        }

        if water_info != 0 && orig_terrain_info != 0 {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                restore_finance(finance_baseline);
                undo_buffer::clear_undo_actions(view, 1);
                bftile::set_terrain_type(clear_tile, water_info);
                let sel_before = bfmap::selection(map);

                let p1 = create_entity(ptype_a);
                place_at_tile(p1, clear_tile, 0);
                let placed1 = call_pole(pole, p1, 20.0, false);
                let flags_after_water: u8 = get_from_memory(clear_tile + 0x83);
                let sel_after = bfmap::selection(map);
                let has_terrain_undo = leaf_queries::has_undo_action(view, 3, 0);
                let fin1 = snap_finance();

                // Now place a second path over the existing path.
                undo_buffer::clear_undo_actions(view, 1);
                let p2 = create_entity(ptype_b);
                place_at_tile(p2, clear_tile, 0);
                let placed2 = call_pole(pole, p2, 30.0, false);
                let tile_path_type: u32 = get_from_memory(clear_tile + 0x4c);
                let fin2 = snap_finance();

                snaps.push((
                    placed1 == p1,
                    flags_after_water & 0x3,
                    flags_after_water & 0x8,
                    sel_before == sel_after,
                    has_terrain_undo,
                    fin1,
                    placed2 == placed1,
                    tile_path_type == ptype_b,
                    fin2,
                ));

                if placed1 != 0 {
                    removal::remove_entity_from_map(view, placed1, 0.0, 1, 0, 0);
                }
                bftile::set_terrain_type(clear_tile, orig_terrain_info);
                undo_buffer::clear_undo_actions(view, 1);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("path_water_and_replace mismatch: {snaps:?}"));
            }
        }
    }

    // 6. Putting down a moved entity (animal: clears +0x143, re-selects; building: adjusts rotation).
    if live_animal != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            selection::set_selected_entity(view, 0, true);
            let remove_from_map: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(live_animal, 0x78) };
            unsafe { remove_from_map(live_animal, 0) };
            save_to_memory::<u8>(live_animal + 0x143, 1);
            placement_preview::set_temp_entity(view, live_animal, 0, false, false, false);
            save_to_memory::<u8>(view + 0x40c, 1);

            let placed = call_pole(pole, live_animal, 0.0, false);
            let picked_up: u8 = get_from_memory(live_animal + 0x143);
            let sel: u32 = get_from_memory(view + 0x438);
            let fin = snap_finance();
            snaps.push((placed == live_animal, picked_up, sel == live_animal, fin));

            // Clear temp slot without destroying live_animal.
            let head: u32 = get_from_memory(view + 0x36c);
            let first: u32 = get_from_memory(head);
            if first != head {
                let item: u32 = get_from_memory(first + 8);
                if item != 0 {
                    save_to_memory::<u32>(item + 0x10, 0);
                }
            }
            save_to_memory::<u8>(view + 0x40c, 0);
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("moved_animal mismatch: {snaps:?}"));
        }
    }

    if live_building != 0 {
        let orig_rot: i32 = get_from_memory(live_building + 0x12c);
        let map_dir: i32 = get_from_memory(map + 0x10);
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            save_to_memory::<i32>(live_building + 0x12c, orig_rot);
            let remove_from_map: unsafe extern "thiscall" fn(u32, u32) =
                unsafe { virtual_method(live_building, 0x78) };
            unsafe { remove_from_map(live_building, 1) };
            save_to_memory::<u8>(live_building + 0x143, 1);
            placement_preview::set_temp_entity(view, live_building, 0, false, false, false);
            save_to_memory::<u8>(view + 0x40c, 1);
            save_to_memory::<i32>(view + 0x420, map_dir.wrapping_add(1));

            let placed = call_pole(pole, live_building, 0.0, false);
            let new_rot: i32 = get_from_memory(live_building + 0x12c);
            let picked_up: u8 = get_from_memory(live_building + 0x143);
            snaps.push((placed == live_building, new_rot, picked_up));

            let head: u32 = get_from_memory(view + 0x36c);
            let first: u32 = get_from_memory(head);
            if first != head {
                let item: u32 = get_from_memory(first + 8);
                if item != 0 {
                    save_to_memory::<u32>(item + 0x10, 0);
                }
            }
            save_to_memory::<u8>(view + 0x40c, 0);
            placement_preview::set_temp_entity(view, 0, 0, false, true, true);
        }
        save_to_memory::<i32>(live_building + 0x12c, orig_rot);
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("moved_building mismatch: {snaps:?}"));
        }
    }

    // Restore original state cleanly.
    restore_finance(finance_baseline);
    save_to_memory::<f32>(game_mgr + 0xc, saved_cash);
    save_to_memory::<u8>(view + 0x40c, saved_is_moving);
    save_to_memory::<i32>(view + 0x420, saved_map_dir_field);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    selection::set_selected_entity(view, saved_selected, true);
    undo_buffer::clear_undo_actions(view, 1);

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAPVIEW_STAGE19_UNDO_LAST_ACTION_LIVE`: live real-vs-port comparison for `ZTMapView::undoLastAction`
/// (`0x004de527`, subsuming split tail `0x005b6710`) across all 11 action kinds (`1..=11`) plus the failed
/// removal undo that displays dialog string `0x9f` and returns early without clearing the undo buffer.
pub(crate) fn run_ztmapview_stage19_undo_last_action_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        bfmap::TILE_TO_WORLD,
        ztmapview::UNDO_LAST_ACTION_0,
    };
    use crate::{
        bfentity::geometry,
        bfmap, bftile,
        bfuimgr::get_element,
        globals::{get_module_base, globals},
        reimplementation_tests::scenario_dialog_recorder,
        type_setters::is_cast_class,
        util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
        vanilla_string::object_bytes,
        zthabitat::tank_exhibit::ZTTankExhibit,
        zthabitatmgr::ZTHabitat,
        ztmapview::{
            empty_pool_string, fences_and_habitats, is_tank_habitat, map_tile_ptr, place_entity, removal, selection,
            tile_habitat, undo_buffer, undo_last_action,
        },
    };

    let test_name = "ZTMAPVIEW_STAGE19_UNDO_LAST_ACTION_LIVE";
    let mut failures = Vec::new();

    let view = unsafe { openzt_detour::generated::ztui_general::GET_MAPVIEW.hooked()() } as u32;
    if view == 0 {
        failures.push("GET_MAPVIEW returned null".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let status = undo_last_action::detour_status();
    if status.len() != 1 || !status[0].1 {
        failures.push(format!("expected 1 enabled undo_last_action detour, got {status:?}"));
    }

    let base = get_module_base("zoo.exe") as u32;
    let map: u32 = get_from_memory(view + 0x360);
    let game_mgr: u32 = get_from_memory(base + 0x0023_8048);
    let zoo_status: u32 = game_mgr + 0x10;
    let world = globals().ztworldmgr_ptr() as u32;

    let saved_cash: f32 = get_from_memory(game_mgr + 0xc);
    let saved_selected: u32 = get_from_memory(view + 0x438);
    let saved_map_sel: [i32; 4] = get_from_memory(map + 0x1c);

    let snap_finance = || -> [u32; 9] {
        [
            get_from_memory::<f32>(game_mgr + 0xc).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x5c).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x60).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x64).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x68).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x6c).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x70).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x74).to_bits(),
            get_from_memory::<f32>(zoo_status + 0x78).to_bits(),
        ]
    };
    let restore_finance = |f: [u32; 9]| {
        save_to_memory::<f32>(game_mgr + 0xc, f32::from_bits(f[0]));
        save_to_memory::<f32>(zoo_status + 0x5c, f32::from_bits(f[1]));
        save_to_memory::<f32>(zoo_status + 0x60, f32::from_bits(f[2]));
        save_to_memory::<f32>(zoo_status + 0x64, f32::from_bits(f[3]));
        save_to_memory::<f32>(zoo_status + 0x68, f32::from_bits(f[4]));
        save_to_memory::<f32>(zoo_status + 0x6c, f32::from_bits(f[5]));
        save_to_memory::<f32>(zoo_status + 0x70, f32::from_bits(f[6]));
        save_to_memory::<f32>(zoo_status + 0x74, f32::from_bits(f[7]));
        save_to_memory::<f32>(zoo_status + 0x78, f32::from_bits(f[8]));
    };
    let finance_baseline = snap_finance();

    let undo_count = || -> usize {
        let head: u32 = get_from_memory(view + 0x37c);
        let mut count = 0usize;
        let mut node: u32 = get_from_memory(head);
        while node != 0 && node != head && count < 10_000 {
            count += 1;
            node = get_from_memory(node);
        }
        count
    };

    let call_pole = |pole: usize| match pole {
        0 => unsafe { UNDO_LAST_ACTION_0.vanilla()(view as *const u32) },
        1 => undo_last_action::undo_last_action(view),
        _ => unsafe { UNDO_LAST_ACTION_0.hooked()(view as *const u32) },
    };

    // Find entity types (plain scenery, animal, fence, path) and live map fixtures (clear tile, tank, habitat).
    let mut scenery_type = 0u32;
    let mut animal_type = 0u32;
    let mut fence_types: Vec<u32> = Vec::new();
    let mut path_types: Vec<u32> = Vec::new();
    let types_begin: u32 = get_from_memory(world + 0x20);
    let types_end: u32 = get_from_memory(world + 0x24);
    let mut cur = types_begin;
    while cur < types_end {
        let et: u32 = get_from_memory(cur);
        if et != 0 {
            let is_fence = is_cast_class(et, 0x0023_8660);
            let is_path = is_cast_class(et, 0x0023_86a0);
            let is_building = is_cast_class(et, 0x0023_8680);
            let is_scenery = is_cast_class(et, 0x0023_8670);
            let is_animal = is_cast_class(et, 0x0023_8690);
            let is_tank_wall = is_cast_class(et, 0x0023_8720);
            if is_scenery && !is_fence && !is_path && !is_building && scenery_type == 0 {
                // Single-tile land scenery (no water-only flag at +0x165, footprint <= 1).
                let is_water_only: u8 = get_from_memory(et + 0x165);
                if is_water_only == 0 {
                    scenery_type = et;
                }
            } else if is_animal && animal_type == 0 {
                animal_type = et;
            } else if is_fence && !is_tank_wall && fence_types.len() < 2 {
                fence_types.push(et);
            } else if is_path && path_types.len() < 2 {
                path_types.push(et);
            }
        }
        cur += 4;
    }

    let map_w: i32 = get_from_memory(map + 0x2c);
    let map_h: i32 = get_from_memory(map + 0x30);
    let mut clear_tile = 0u32;
    let mut clear_xy = (0i32, 0i32);
    let mut tank_ptr = 0u32;
    let mut tank_xy = (0i32, 0i32);
    let mut normal_hab = 0u32;
    let mut normal_hab_xy = (0i32, 0i32);

    for ty in 4..(map_h - 4) {
        for tx in 4..(map_w - 4) {
            let tile = map_tile_ptr(map, tx, ty);
            if tile == 0 {
                continue;
            }
            let hab = tile_habitat(tile);
            if tank_ptr == 0 && is_tank_habitat(hab) {
                tank_ptr = hab;
                tank_xy = (tx, ty);
            }
            if normal_hab == 0 && hab != 0 && !is_tank_habitat(hab) && get_from_memory::<u8>(hab + 0x2c) == 0 {
                normal_hab = hab;
                normal_hab_xy = (tx, ty);
            }
            if clear_tile == 0 {
                let flags: u8 = get_from_memory(tile + 0x83);
                let slope: u8 = get_from_memory(tile + 0x81);
                let head: u32 = get_from_memory(tile);
                let empty_list = head == 0 || get_from_memory::<u32>(head) == head;
                let no_fences = (0..4u32).all(|e| get_from_memory::<u32>(tile + 0x14 + e * 4) == 0);
                if (flags & 0xb) == 0 && slope == 0 && empty_list && no_fences && hab != 0 && get_from_memory::<u8>(hab + 0x2c) != 0 {
                    clear_tile = tile;
                    clear_xy = (tx, ty);
                }
            }
        }
    }

    let create_entity = |et: u32| -> u32 {
        let create_fn: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(et, 0x24) };
        unsafe { create_fn(et, 0) }
    };
    let place_at_tile = |ent: u32, tile: u32, rot: i32| {
        let tile_pos: [i32; 3] = get_from_memory(tile + 0x34);
        let snap = [32i32, 32, 0];
        let mut world_pos = [0i32; 3];
        unsafe { TILE_TO_WORLD.vanilla()(map as *const u32, world_pos.as_mut_ptr(), tile_pos.as_ptr(), snap.as_ptr()) };
        unsafe { crate::bfentity::orientation::set_world_pos(ent, world_pos.as_ptr() as u32) };
        save_to_memory::<i32>(ent + 0x12c, rot);
    };

    // --- Kind 1a: Undo normal placement (entity != 0, selected + highlighted cleared, finance refunded). ---
    if clear_tile != 0 && scenery_type != 0 {
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let ent = create_entity(scenery_type);
            place_at_tile(ent, clear_tile, 0);
            let placed = place_entity::place_entity_on_map(view, ent, 50.0, false);
            selection::set_selected_entity(view, placed, true);
            save_to_memory::<u32>(view + 0x434, placed);

            call_pole(pole);

            let sel_after: u32 = get_from_memory(view + 0x438);
            let hl_after: u32 = get_from_memory(view + 0x434);
            let fin = snap_finance();
            snaps.push((undo_count(), sel_after == 0, hl_after == 0, fin));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 1a (placement undo) mismatch: {snaps:?}"));
        }
    }

    // --- Kind 1b: Undo placement skipped when selected unit has building-use goal. ---
    if clear_tile != 0 && animal_type != 0 {
        fn always_has_goal(_unit: u32) -> Option<bool> {
            Some(true)
        }
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let ent = create_entity(animal_type);
            place_at_tile(ent, clear_tile, 0);
            let placed = place_entity::place_entity_on_map(view, ent, 100.0, false);
            selection::set_selected_entity(view, placed, true);

            *crate::ztunit::live_support::intercept::HAS_BUILDING_USE_GOAL.lock().unwrap() = Some(always_has_goal);
            call_pole(pole);
            *crate::ztunit::live_support::intercept::HAS_BUILDING_USE_GOAL.lock().unwrap() = None;

            let sel_after: u32 = get_from_memory(view + 0x438);
            let fin = snap_finance();
            snaps.push((undo_count(), sel_after == placed, fin));

            selection::set_selected_entity(view, 0, true);
            if placed != 0 {
                removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
            }
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 1b (selected unit building-use goal) mismatch: {snaps:?}"));
        }
    }

    // --- Kind 1c: Undo replaced entity (entity == 0, path morphed from ptype_a -> ptype_b). ---
    if clear_tile != 0 && path_types.len() >= 2 {
        let ptype_a = path_types[0];
        let ptype_b = path_types[1];
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let p1 = create_entity(ptype_a);
            place_at_tile(p1, clear_tile, 0);
            let placed1 = place_entity::place_entity_on_map(view, p1, 0.0, true);
            let p2 = create_entity(ptype_b);
            place_at_tile(p2, clear_tile, 0);
            let _placed2 = place_entity::place_entity_on_map(view, p2, 30.0, false);

            call_pole(pole);

            let restored_path_type: u32 = get_from_memory(clear_tile + 0x4c);
            let fin = snap_finance();
            snaps.push((undo_count(), restored_path_type == ptype_a, fin));

            if placed1 != 0 {
                removal::remove_entity_from_map(view, placed1, 0.0, 1, 0, 0);
            }
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 1c (entity==0 path morph undo) mismatch: {snaps:?}"));
        }
    }

    // --- Kind 2a (successful removal undo) & Kind 2b (failed removal undo -> dialog 0x9f + early return). ---
    if clear_tile != 0 && scenery_type != 0 {
        let mut snaps_ok = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let ent = create_entity(scenery_type);
            place_at_tile(ent, clear_tile, 0);
            let placed = place_entity::place_entity_on_map(view, ent, 0.0, true);
            removal::remove_entity_from_map(view, placed, 40.0, 0, 0, 0);

            call_pole(pole);

            let tile_after = unsafe { geometry::get_tile(placed) };
            let fin = snap_finance();
            snaps_ok.push((undo_count(), tile_after == clear_tile, fin));

            removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps_ok[0] != snaps_ok[1] || snaps_ok[0] != snaps_ok[2] {
            failures.push(format!("kind 2a (removal undo ok) mismatch: {snaps_ok:?}"));
        }

        // Kind 2b: Failed removal undo (target tile blocked -> confirmDialog 0x9f, buffer remains non-empty & unlocked).
        let text_id = u32::from(get_from_memory::<u16>(base + 0x0023_b944))
            + u32::from(get_from_memory::<u16>(base + 0x0023_b950));
        let text_elem = get_element(text_id as i32);
        let mut snaps_fail = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let ent_a = create_entity(scenery_type);
            place_at_tile(ent_a, clear_tile, 0);
            let placed_a = place_entity::place_entity_on_map(view, ent_a, 0.0, true);
            removal::remove_entity_from_map(view, placed_a, 40.0, 0, 0, 0);

            // Occupy clear_tile with a blocker using is_undo=true so ent_a stays in the undo buffer.
            let blocker = create_entity(scenery_type);
            place_at_tile(blocker, clear_tile, 0);
            let placed_b = place_entity::place_entity_on_map(view, blocker, 0.0, true);

            scenario_dialog_recorder::begin_capture();
            call_pole(pole);
            let dialogs = scenario_dialog_recorder::end_capture();

            let remaining = undo_count();
            let locked: u8 = get_from_memory(view + 0x374 + 0x4);
            let dialog_text = if text_elem != 0 { object_bytes(text_elem + 0xc) } else { Vec::new() };
            snaps_fail.push((dialogs, remaining, locked, dialog_text));

            removal::remove_entity_from_map(view, placed_b, 0.0, 1, 0, 0);
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps_fail[0] != snaps_fail[1] || snaps_fail[0] != snaps_fail[2] {
            failures.push(format!("kind 2b (failed removal undo 0x9f) mismatch: {snaps_fail:?}"));
        } else if snaps_fail[0].0.is_empty() || snaps_fail[0].1 == 0 || snaps_fail[0].2 != 0 {
            failures.push(format!(
                "kind 2b (failed removal undo 0x9f) did not hit failure path: dialogs={:?} remaining={} locked={}",
                snaps_fail[0].0, snaps_fail[0].1, snaps_fail[0].2
            ));
        }
    }

    // --- Kind 3: Terrain change undo (cost != 0.0 refund and cost == 0.0 money-text path). ---
    if clear_tile != 0 {
        let terrain_mgr: u32 = get_from_memory(base + 0x0023_8058);
        let t_begin: u32 = get_from_memory(terrain_mgr + 0x10);
        let t_end: u32 = get_from_memory(terrain_mgr + 0x14);
        let t_count = ((t_end.wrapping_sub(t_begin)) / 0x30) as usize;
        let orig_idx = get_from_memory::<u8>(clear_tile + 0x80) as usize;
        let alt_idx = if orig_idx == 0 { 1 } else { 0 };
        if orig_idx < t_count && alt_idx < t_count {
            let orig_info = t_begin + (orig_idx as u32) * 0x30;
            let alt_info = t_begin + (alt_idx as u32) * 0x30;
            for &cost in &[25.0f32, 0.0f32] {
                let mut snaps = Vec::new();
                for pole in 0..3 {
                    restore_finance(finance_baseline);
                    undo_buffer::clear_undo_actions(view, 1);
                    bftile::set_terrain_type(clear_tile, orig_info);
                    bfmap::save_tile_terrain(map, clear_tile);
                    bfmap::sizing::set_selection(map, clear_xy.0, clear_xy.1, 1);
                    let _ = bfmap::painting::paint_cell(map, alt_info);
                    let (sb, se, sc) = empty_pool_string();
                    undo_buffer::add_undo_action(view, 3, 0, 0, 0, u32::MAX, cost.to_bits(), 0, 0, 0, 0, sb, se, sc);

                    call_pole(pole);

                    let restored_idx: u8 = get_from_memory(clear_tile + 0x80);
                    let fin = snap_finance();
                    snaps.push((undo_count(), restored_idx == orig_idx as u8, fin));
                }
                if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                    failures.push(format!("kind 3 (terrain undo, cost={cost}) mismatch: {snaps:?}"));
                }
            }
            bftile::set_terrain_type(clear_tile, orig_info);
        }
    }

    // --- Kinds 4, 5, 6, 7, 8: Tank exhibit undo actions. ---
    if tank_ptr != 0 {
        let orig_height: i32 = get_from_memory(tank_ptr + 0x184);
        let orig_base: i32 = get_from_memory(tank_ptr + 0x188);
        let orig_wl_18c: u32 = get_from_memory(tank_ptr + 0x18c);
        let orig_wl_190: u32 = get_from_memory(tank_ptr + 0x190);
        let orig_purity: i32 = get_from_memory(tank_ptr + 0x194);
        let orig_filled: u8 = get_from_memory(tank_ptr + 0x198);

        let tank_cases: &[(i32, u32, f32, &str)] = &[
            (4, orig_height as u32, 100.0, "kind 4 (tank height)"),
            (5, orig_base as u32, 50.0, "kind 5 (tank base level)"),
            (6, orig_wl_18c.wrapping_add(1), 20.0, "kind 6 (tank water level)"),
            (7, orig_purity.clamp(0, 100) as u32, 15.0, "kind 7 (tank water purity)"),
            (8, u32::from(orig_filled != 0), 30.0, "kind 8 (tank fill/drain)"),
        ];

        for &(kind, val, cost, label) in tank_cases {
            let mut snaps = Vec::new();
            for pole in 0..3 {
                restore_finance(finance_baseline);
                undo_buffer::clear_undo_actions(view, 1);
                if kind == 6 {
                    save_to_memory::<u32>(tank_ptr + 0x18c, orig_wl_18c);
                    save_to_memory::<u32>(tank_ptr + 0x190, orig_wl_190);
                } else if kind == 7 {
                    let t = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr) };
                    t.set_water_purity(if orig_purity > 50 { 50 } else { 80 });
                }
                let (sb, se, sc) = empty_pool_string();
                undo_buffer::add_undo_action(
                    view,
                    kind,
                    0,
                    0,
                    0,
                    u32::MAX,
                    cost.to_bits(),
                    tank_xy.0 as u32,
                    tank_xy.1 as u32,
                    val,
                    0,
                    sb,
                    se,
                    sc,
                );

                call_pole(pole);

                let snap = (
                    undo_count(),
                    get_from_memory::<i32>(tank_ptr + 0x184),
                    get_from_memory::<i32>(tank_ptr + 0x188),
                    get_from_memory::<u32>(tank_ptr + 0x18c),
                    get_from_memory::<u32>(tank_ptr + 0x190),
                    get_from_memory::<i32>(tank_ptr + 0x194),
                    get_from_memory::<u8>(tank_ptr + 0x198),
                    snap_finance(),
                );
                snaps.push(snap);
            }
            if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
                failures.push(format!("{label} mismatch: {snaps:?}"));
            }
        }

        // Restore original tank fields.
        let t = unsafe { ref_from_memory::<ZTTankExhibit>(tank_ptr) };
        t.set_tank_height(orig_height);
        t.set_base_level(orig_base);
        save_to_memory::<u32>(tank_ptr + 0x18c, orig_wl_18c);
        save_to_memory::<u32>(tank_ptr + 0x190, orig_wl_190);
        t.set_water_purity(orig_purity);
        if orig_filled != 0 {
            t.fill();
        } else {
            t.drain();
        }
    }

    // --- Kind 9: Fence replacement pair undo. ---
    if clear_tile != 0 && fence_types.len() >= 2 {
        let ftype_a = fence_types[0];
        let ftype_b = fence_types[1];
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let f1 = create_entity(ftype_a);
            place_at_tile(f1, clear_tile, 0);
            let placed1 = place_entity::place_entity_on_map(view, f1, 0.0, true);
            let f2 = create_entity(ftype_b);
            place_at_tile(f2, clear_tile, 0);
            // Manually push a kind-9 pair (node2 = old fence info, node1 = current fence + cost) just as
            // cross-class replaceFence does, then undo it.
            let replaced = fences_and_habitats::replace_fence(view, placed1, f2, 60.0, false);
            let destroy: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(f2, 0x18) };
            unsafe { destroy(f2, 1) };
            // If same-class replace_fence pushed kind 1 instead of kind 9, seed a direct kind-9 pair.
            let had_kind_9 = crate::leaf_queries::has_undo_action(view, 9, replaced as i32);
            if !had_kind_9 {
                undo_buffer::clear_undo_actions(view, 1);
                let old_clone = create_entity(ftype_a);
                place_at_tile(old_clone, clear_tile, 0);
                let (sb2, se2, sc2) = empty_pool_string();
                undo_buffer::add_undo_action(view, 9, old_clone as i32, 0, 0, u32::MAX, 0, 0, 0, 0, 0, sb2, se2, sc2);
                let (sb1, se1, sc1) = empty_pool_string();
                undo_buffer::add_undo_action(
                    view,
                    9,
                    replaced as i32,
                    0,
                    0,
                    u32::MAX,
                    60.0f32.to_bits(),
                    0,
                    0,
                    0,
                    0,
                    sb1,
                    se1,
                    sc1,
                );
            }

            call_pole(pole);

            let edge_fence: u32 = get_from_memory(clear_tile + 0x14);
            let edge_type: u32 = if edge_fence != 0 { get_from_memory(edge_fence + 0x128) } else { 0 };
            let fin = snap_finance();
            snaps.push((undo_count(), edge_type == ftype_a, fin));

            if edge_fence != 0 {
                removal::remove_entity_from_map(view, edge_fence, 0.0, 1, 0, 0);
            }
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 9 (fence replacement pair undo) mismatch: {snaps:?}"));
        }
    }

    // --- Kind 10: Fence jumpTileEdge undo. ---
    if clear_tile != 0 && !fence_types.is_empty() {
        let ftype = fence_types[0];
        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            let f = create_entity(ftype);
            place_at_tile(f, clear_tile, 0);
            let placed = place_entity::place_entity_on_map(view, f, 0.0, true);
            let (sb, se, sc) = empty_pool_string();
            undo_buffer::add_undo_action(
                view,
                10,
                0,
                0,
                0,
                0,
                0,
                clear_xy.0 as u32,
                clear_xy.1 as u32,
                0,
                0,
                sb,
                se,
                sc,
            );

            call_pole(pole);

            let new_tile = unsafe { geometry::get_tile(placed) };
            let new_rot: i32 = get_from_memory(placed + 0x12c);
            snaps.push((undo_count(), new_tile != clear_tile, new_rot));

            removal::remove_entity_from_map(view, placed, 0.0, 1, 0, 0);
            undo_buffer::clear_undo_actions(view, 1);
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 10 (fence jumpTileEdge undo) mismatch: {snaps:?}"));
        }
    }

    // --- Kind 11: Habitat name & gate restore undo. ---
    if normal_hab != 0 {
        let hab_name_off = std::mem::offset_of!(ZTHabitat, exhibit_name) as u32;
        let orig_name_bytes = object_bytes(normal_hab + hab_name_off);
        let gate_fence: u32 = unsafe { ref_from_memory::<ZTHabitat>(normal_hab) }.get_gate();
        let (gate_rot, gx, gy) = if gate_fence != 0 {
            let gt = unsafe { geometry::get_tile(gate_fence) };
            let rot: i32 = get_from_memory(gate_fence + 0x12c);
            if gt != 0 {
                (rot, get_from_memory::<i32>(gt + 0x34), get_from_memory::<i32>(gt + 0x38))
            } else {
                (-1, 0, 0)
            }
        } else {
            (-1, 0, 0)
        };

        let mut snaps = Vec::new();
        for pole in 0..3 {
            restore_finance(finance_baseline);
            undo_buffer::clear_undo_actions(view, 1);
            // Temporarily rename habitat to a sentinel string.
            let temp_str = b"UndoTempHab";
            let (tb, te, tc) = undo_buffer::copy_pool_string(temp_str.as_ptr() as u32, temp_str.as_ptr() as u32 + temp_str.len() as u32);
            let temp_vstr = [tb, te, tc];
            unsafe { ref_from_memory::<ZTHabitat>(normal_hab) }.set_name(temp_vstr.as_ptr() as u32);
            crate::vanilla_pool::free(tb, tc.wrapping_sub(tb));

            let (sb, se, sc) = undo_buffer::copy_pool_string(
                orig_name_bytes.as_ptr() as u32,
                orig_name_bytes.as_ptr() as u32 + orig_name_bytes.len() as u32,
            );
            undo_buffer::add_undo_action(
                view,
                11,
                0,
                0,
                0,
                gate_rot as u32,
                0,
                normal_hab_xy.0 as u32,
                normal_hab_xy.1 as u32,
                gx as u32,
                gy as u32,
                sb,
                se,
                sc,
            );

            call_pole(pole);

            let restored_name = object_bytes(normal_hab + hab_name_off);
            let gate_after: u32 = unsafe { ref_from_memory::<ZTHabitat>(normal_hab) }.get_gate();
            snaps.push((undo_count(), restored_name == orig_name_bytes, gate_after != 0));
        }
        if snaps[0] != snaps[1] || snaps[0] != snaps[2] {
            failures.push(format!("kind 11 (habitat name & gate undo) mismatch: {snaps:?}"));
        }
    }

    // Restore original state cleanly.
    restore_finance(finance_baseline);
    save_to_memory::<f32>(game_mgr + 0xc, saved_cash);
    save_to_memory::<[i32; 4]>(map + 0x1c, saved_map_sel);
    selection::set_selected_entity(view, saved_selected, true);
    undo_buffer::clear_undo_actions(view, 1);

    finish_test(test_name, failures, failure_log)
}
