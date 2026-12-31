//! Real-vs-port comparisons for the game queries and actions: `ZTMaint`'s trash and fence queues, the zoo wall and
//! gate predicates, fence repair, line of sight, trash and dung, the gawk string, listable objects, the animal
//! satisfiers, the species list, show tricks, the world's `sendEvent` and the force research cheat. Each case runs
//! vanilla through `.vanilla()`, the Rust function directly and the address through `.hooked()` (the detour glue).

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    fmt::Debug,
    mem::offset_of,
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};

use openzt_detour::generated::{
    standalone::{
        FIX_FENCE_ON_TILE, FORCE_RESEARCH, IS_ANIMAL_BUILDING_SATISFIER, IS_ANIMAL_REST_SATISFIER, IS_ZOO_GATE, IS_ZOO_WALL, LISTABLE_OBJECT, VIEW_NEARBY_EXHIBIT,
    },
    ztgamemgr::REMOVED_ZOO_DOO,
    ztguest::{GET_GAWK_OBJECT_STRING, THROW_TRASH},
    ztmaint::{GET_FENCE_LIST, TRASH_IN_TILE},
    ztobservablearea::GET_SPECIES_LIST,
    ztshowinfo::VALIDATE_TRICK,
    ztvisibilitytesting::TEST_LOS,
    ztworldmgr::SEND_EVENT,
};

use crate::{
    bfentity::geometry::get_tile,
    bfentitytype::ZTBuildingType,
    bfmap::get_tile_at,
    globals::{get_module_base, globals},
    reimplementation_tests::{
        fake_object::{class, global, FakeObject, GlobalOverride},
        harness::{finish_test, write_battery_marker},
    },
    ztbuilding::building_offsets,
    ztresearch::research_save_reimplementation::live_support as research_support,
    ztshowscriptmgr::ZTShowScriptItemRaw,
    util::{get_from_memory, ref_from_memory, save_to_memory},
    vanilla_string::{object_bytes, VanillaString},
    ztgame::mgr::ZTGameMgr,
    zthabitat::habitat::ZTHabitat,
    ztworld::mgr::stores::building_map,
};

const MAX_FAILURES: usize = 30;
const SEED_RVA: u32 = 0x0023_8060;
const ENTITY_ID_COUNTER_RVA: u32 = 0x0023_8738;
const FENCE_QUEUE_RVA: u32 = 0x0024_1870;
const RESEARCH_MGR_RVA: u32 = 0x0023_9010;
const FENCE_TAG_RVA: u32 = 0x0023_8660;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const GUEST_TAG_RVA: u32 = 0x0023_8700;
const NEED_REST_RVA: u32 = 0x0023_afc8;
const NEED_BUILDING_RVA: u32 = 0x0024_63a0;

const ENTITY_TYPE: u32 = 0x128;
const HABITAT_ARRAY_BEGIN: u32 = 0x1c;
const HABITAT_ARRAY_END: u32 = 0x20;
const WORLD_REMOVE_ENTITY_SLOT: u32 = 0x1c;

/// Fake entity type words: the two class tags `isCastClass` accepts, the type id and the class name string.
const TYPE_CLASS_A: u32 = 0x4;
const TYPE_CLASS_B: u32 = 0x8;
const TYPE_ID: u32 = 0xc;
const TYPE_CLASS_NAME: u32 = 0x200;
/// A fake scenery entity's gawk rating.
const ENTITY_RATING: u32 = 0x20;

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

fn compare_poles<T: PartialEq + Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) -> T {
    let vanilla = case(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let other = case(pole);
        if other != vanilla && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: {pole:?} {other:x?} != vanilla {vanilla:x?}"));
        }
    }
    vanilla
}

fn require(failures: &mut Vec<String>, label: &str, condition: bool) {
    if !condition && failures.len() < MAX_FAILURES {
        failures.push(label.to_string());
    }
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

fn world_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).filter(|&entity| entity != 0).collect()
}

/// Calls the entity type's `isCastClass` with the tag at `tag_rva`.
fn casts(entity: u32, tag_rva: u32) -> bool {
    let entity_type = word(entity + ENTITY_TYPE);
    entity_type != 0 && crate::type_setters::is_cast_class(entity_type, tag_rva)
}

// ---- Fakes -----------------------------------------------------------------------------------------------------------

unsafe extern "thiscall" fn fake_is_cast_class(this: u32, tag: u32) -> u32 {
    // Vanilla callers read only the low byte.
    0xabcd_ef00 | u32::from(word(this + TYPE_CLASS_A) == tag || word(this + TYPE_CLASS_B) == tag)
}

unsafe extern "thiscall" fn fake_type_id(this: u32) -> u32 {
    word(this + TYPE_ID)
}

unsafe extern "thiscall" fn fake_class_name(this: u32) -> u32 {
    this + TYPE_CLASS_NAME
}

static RATING_ARGUMENTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

unsafe extern "thiscall" fn fake_gawk_rating(this: u32, type_id: u32) -> u32 {
    RATING_ARGUMENTS.lock().unwrap().push(type_id);
    word(this + ENTITY_RATING)
}

struct Fakes {
    type_vtable: Box<[u32; 16]>,
    entity_vtable: Box<[u32; 0x80]>,
}

impl Fakes {
    fn new() -> Self {
        let mut type_vtable = Box::new([0u32; 16]);
        type_vtable[0x14 / 4] = fake_class_name as *const () as u32;
        type_vtable[0x1c / 4] = fake_is_cast_class as *const () as u32;
        type_vtable[0x20 / 4] = fake_type_id as *const () as u32;
        let mut entity_vtable = Box::new([0u32; 0x80]);
        entity_vtable[0x11c / 4] = fake_gawk_rating as *const () as u32;
        Self { type_vtable, entity_vtable }
    }

    fn entity_type(&self, tag_rva: u32, id: u32) -> FakeObject<class::AnyEntityType> {
        let mut entity_type = FakeObject::<class::AnyEntityType>::new();
        entity_type[0] = self.type_vtable.as_ptr() as u32;
        save_to_memory(entity_type.addr() + TYPE_CLASS_A, base() + tag_rva);
        save_to_memory(entity_type.addr() + TYPE_ID, id);
        entity_type
    }

    fn entity(&self, entity_type: &FakeObject<class::AnyEntityType>) -> FakeObject<class::AnyEntity> {
        let mut entity = FakeObject::<class::AnyEntity>::new();
        entity[0] = self.entity_vtable.as_ptr() as u32;
        save_to_memory(entity.addr() + ENTITY_TYPE, entity_type.addr());
        entity
    }
}

/// Places a fake entity in the middle of the map tile `(x, y)`.
fn place(entity: u32, x: i32, y: i32) {
    save_to_memory(entity + 0x114, x * 64 + 32);
    save_to_memory(entity + 0x118, y * 64 + 32);
}

/// Swaps in a building map holding `lists`, restoring the previous one on drop.
struct BuildingMapGuard(BTreeMap<Vec<u8>, Vec<u32>>);

impl BuildingMapGuard {
    fn install(lists: &[(&[u8], &[u32])]) -> Self {
        let saved = building_map::rust_snapshot();
        building_map::replace_rust_store(lists.iter().map(|(need, buildings)| (need.to_vec(), buildings.to_vec())).collect());
        Self(saved)
    }
}

impl Drop for BuildingMapGuard {
    fn drop(&mut self) {
        building_map::replace_rust_store(std::mem::take(&mut self.0));
    }
}

// ---- Fixtures --------------------------------------------------------------------------------------------------------

pub(crate) fn run_game_queries_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut status = crate::ztmaint::live_support::detour_status();
    status.extend(crate::ztfence::live_support::detour_status());
    status.extend(crate::ztguest::live_support::detour_status());
    status.extend(crate::ztgame::mgr::live_support::zoo_doo_detour_status());
    status.extend(crate::ztvisibility::live_support::detour_status());
    status.extend(crate::ztresearch::research_cheat_reimplementation::detour_status());
    status.extend(crate::ztworld::mgr::live_support::detour_status());
    status.extend(crate::ztanimal::live_support::detour_status());
    status.extend(crate::zthabitat::viewing_area::live_support::detour_status());
    status.extend(crate::ztaimgr::live_support::detour_status());
    status.extend(crate::ztshow::info::live_support::detour_status());
    status.extend(crate::ztscenery::live_support::detour_status());

    let mut failures = Vec::new();
    for name in [
        "TRASH_IN_TILE",
        "GET_FENCE_LIST",
        "IS_ZOO_WALL",
        "IS_ZOO_GATE",
        "FIX_FENCE_ON_TILE",
        "THROW_TRASH",
        "GET_GAWK_OBJECT_STRING",
        "REMOVED_ZOO_DOO",
        "TEST_LOS",
        "STANDALONE_VIEW_NEARBY_EXHIBIT",
        "FORCE_RESEARCH",
        "ZTWorldMgr::sendEvent",
        "IS_ANIMAL_REST_SATISFIER",
        "IS_ANIMAL_BUILDING_SATISFIER",
        "GET_SPECIES_LIST",
        "F_PLAY_SET_TANK_F",
        "VALIDATE_TRICK",
        "LISTABLE_OBJECT",
    ] {
        if !status.iter().any(|&(entry, enabled)| entry == name && enabled) {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test("GAME_QUERIES_DETOURS_ENABLED", failures, failure_log)
}

fn trash_and_walls(failures: &mut Vec<String>, fakes: &Fakes) {
    let building_type = fakes.entity_type(BUILDING_TAG_RVA, 1);
    let other_type = fakes.entity_type(SCENERY_TAG_RVA, 2);
    let mut buildings = [fakes.entity(&building_type), fakes.entity(&building_type)];
    save_to_memory(buildings[0].addr() + 0x19c, 5);
    save_to_memory(buildings[1].addr() + 0x19c, -3);
    let other = fakes.entity(&other_type);
    save_to_memory(other.addr() + 0x19c, 100);
    let choices = [0, buildings[0].addr(), buildings.last_mut().unwrap().addr(), other.addr()];
    let tile = FakeObject::<class::BfTile>::new();
    for combination in 0..256u32 {
        for quarter in 0..4 {
            save_to_memory(tile.addr() + 4 + quarter * 4, choices[((combination >> (quarter * 2)) & 3) as usize]);
        }
        compare_poles(failures, &format!("trashInTile {combination:#x}"), |pole| match pole {
            Pole::Vanilla => unsafe { TRASH_IN_TILE.vanilla()(tile.addr() as *const u32) },
            Pole::Port => crate::ztmaint::trash_in_tile(tile.addr()),
            Pole::Hooked => unsafe { TRASH_IN_TILE.hooked()(tile.addr() as *const u32) },
        });
    }

    let fence_type = fakes.entity_type(FENCE_TAG_RVA, 3);
    let fence = fakes.entity(&fence_type);
    let mut walls = 0;
    for flag in [0u8, 1] {
        save_to_memory(fence_type.addr() + 0x190, flag);
        for entity in [0, fence.addr(), other.addr()] {
            let answer = compare_poles(failures, &format!("isZooWall {entity:#x} flag {flag}"), |pole| match pole {
                Pole::Vanilla => unsafe { IS_ZOO_WALL.vanilla()(entity as *const u32) },
                Pole::Port => crate::ztfence::is_zoo_wall(entity),
                Pole::Hooked => unsafe { IS_ZOO_WALL.hooked()(entity as *const u32) },
            });
            walls += usize::from(answer);
        }
    }
    require(failures, "one fixture fence is a zoo wall", walls == 1);
}

fn listable(failures: &mut Vec<String>, fakes: &Fakes) {
    let mut listed = 0;
    for id in [0x17ae, 0x17ce, 0x18a6, 0x1779, 0x1000] {
        for name in ["dinopoo", "poo", "dinopoop", "trash", ""] {
            let entity_type = fakes.entity_type(SCENERY_TAG_RVA, id);
            let strings = [VanillaString::new("objects"), VanillaString::new("other"), VanillaString::new(name)];
            for (offset, string) in [TYPE_CLASS_NAME, 0x98, 0xa4].into_iter().zip(&strings) {
                save_to_memory(entity_type.addr() + offset, string.words());
            }
            let entity = fakes.entity(&entity_type);
            let (answer, _, _) = compare_poles(failures, &format!("listableObject {id:#x} {name:?}"), |pole| {
                let out = VanillaString::new("previous value");
                let answer = match pole {
                    Pole::Vanilla => unsafe { LISTABLE_OBJECT.vanilla()(entity.addr() as i32, out.as_ptr()) & 0xff != 0 },
                    Pole::Port => crate::ztscenery::listable_object(entity.addr(), out.as_ptr() as u32),
                    Pole::Hooked => unsafe { LISTABLE_OBJECT.hooked()(entity.addr() as i32, out.as_ptr()) & 0xff != 0 },
                };
                let [begin, _, capacity_end] = out.words();
                (answer, out.bytes(), capacity_end - begin)
            });
            listed += usize::from(answer);
        }
    }
    require(failures, "the four listed ids are listed", listed == 20);
}

fn gawk_strings(failures: &mut Vec<String>, fakes: &Fakes) {
    let guest_type = fakes.entity_type(GUEST_TAG_RVA, 0x2345);
    let scenery_type = fakes.entity_type(SCENERY_TAG_RVA, 7);
    let building_type = fakes.entity_type(BUILDING_TAG_RVA, 8);
    let scenery = fakes.entity(&scenery_type);
    let building = fakes.entity(&building_type);
    let tile = FakeObject::<class::BfTile>::new();
    let mut guest = FakeObject::<class::ZtGuest>::new();
    save_to_memory(guest.addr() + 0x234, tile.addr());
    let mut names = BTreeSet::new();
    for rating in [-7i32, -1, 0, 5, 6, 10, 11, 15, 16, 25, 26, 100, 101] {
        save_to_memory(scenery.addr() + ENTITY_RATING, rating);
        for (on_cell, typed, position) in [(scenery.addr(), true, -1), (scenery.addr(), true, 40), (scenery.addr(), false, 5), (building.addr(), true, 5), (0, true, 5)] {
            for quarter in 0..4 {
                save_to_memory(tile.addr() + 4 + quarter * 4, on_cell);
            }
            guest.write(ENTITY_TYPE as usize, if typed { guest_type.addr() } else { 0 });
            guest.write(0x214, position);
            guest.write(0x218, position);
            let observed = compare_poles(failures, &format!("getGawkObjectString rating {rating} cell {on_cell:#x} typed {typed}"), |pole| {
                RATING_ARGUMENTS.lock().unwrap().clear();
                let out = VanillaString::rvo_target();
                match pole {
                    Pole::Vanilla => unsafe {
                        GET_GAWK_OBJECT_STRING.vanilla()(guest.addr() as *const u32, out.as_ptr());
                    },
                    Pole::Port => {
                        crate::ztguest::ZTGuest(guest.addr()).get_gawk_object_string(out.as_ptr() as u32);
                    }
                    Pole::Hooked => unsafe {
                        GET_GAWK_OBJECT_STRING.hooked()(guest.addr() as *const u32, out.as_ptr());
                    },
                }
                let [begin, _, capacity_end] = out.words();
                (out.bytes(), capacity_end - begin, RATING_ARGUMENTS.lock().unwrap().clone())
            });
            names.insert(observed.0);
        }
    }
    require(failures, &format!("all six gawk strings are reached: {}", names.len()), names.len() == 6);
}

static LISTENER_CALLS: Mutex<Vec<[u32; 9]>> = Mutex::new(Vec::new());

#[allow(clippy::too_many_arguments)]
unsafe extern "thiscall" fn record_listener(this: u32, a: u32, b: u32, c: u32, d: u32, e: u32, f: u32, g: u32, h: u32) {
    // The 16- and 8-bit parameters leave the rest of their word undefined.
    LISTENER_CALLS.lock().unwrap().push([this, a & 0xffff, b, c & 0xff, d, e, f, g & 0xffff, h & 0xffff]);
}

fn world_send_event(failures: &mut Vec<String>) {
    let mut listener_vtable = Box::new([0u32; 4]);
    listener_vtable[1] = record_listener as *const () as u32;
    let mut ai_manager = FakeObject::<class::ZtAiMgr>::new();
    ai_manager[2] = listener_vtable.as_ptr() as u32;
    let world = FakeObject::<class::ZtWorldMgr>::new();
    let mut forwarded = 0;
    for installed in [ai_manager.addr(), 0] {
        let _ai = GlobalOverride::install_addr(global::ZT_AI_MGR, installed);
        for (kind, target, flag, value, extra, count) in [(0x2736u16, 0u32, b'W', 5u32, 0u16, 0x87u16), (0xffff, 0xffff_ffff, 0xff, 0x8000_0000, 0x1234, 0)] {
            let calls = compare_poles(failures, &format!("sendEvent {kind:#x} manager {installed:#x}"), |pole| {
                LISTENER_CALLS.lock().unwrap().clear();
                let this = world.addr() as *const u32;
                match pole {
                    Pole::Vanilla => unsafe { SEND_EVENT.vanilla()(this, kind, target, flag, value, extra, count) },
                    Pole::Port => crate::ztworld::mgr::update_and_events::send_event(kind, target, flag, value, extra, count),
                    Pole::Hooked => unsafe { SEND_EVENT.hooked()(this, kind, target, flag, value, extra, count) },
                }
                LISTENER_CALLS.lock().unwrap().clone()
            });
            forwarded += calls.len();
        }
    }
    require(failures, &format!("sendEvent forwards only with a manager: {forwarded}"), forwarded == 2);
}

fn species_list(failures: &mut Vec<String>) {
    let area = FakeObject::<class::ZtObservableArea>::new();
    for count in [0usize, 1, 7, 32, 33, 60] {
        let species: Vec<u32> = (0..count as u32).map(|index| 0x1000 + index * 3).collect();
        let begin = species.as_ptr() as u32;
        save_to_memory(area.addr() + 0x24, [begin, begin + count as u32 * 4, begin + count as u32 * 4]);
        compare_poles(failures, &format!("getSpeciesList of {count}"), |pole| {
            let mut out = [0xffff_ffffu32; 3];
            let out_address = out.as_mut_ptr() as u32;
            let returned = match pole {
                Pole::Vanilla => unsafe { GET_SPECIES_LIST.vanilla()(area.addr() as *const u32, out_address as *const c_void) as u32 },
                Pole::Port => crate::zthabitat::viewing_area::observable_area_species_list(area.addr(), out_address),
                Pole::Hooked => unsafe { GET_SPECIES_LIST.hooked()(area.addr() as *const u32, out_address as *const c_void) as u32 },
            };
            let [first, end, capacity_end]: [u32; 3] = get_from_memory(out_address);
            let elements: Vec<u32> = (first..end).step_by(4).map(word).collect();
            crate::std_vectors::free_buffer(out_address, 4);
            (returned == out_address, elements, capacity_end.wrapping_sub(first))
        });
    }
}

static AVAILABLE: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

unsafe extern "thiscall" fn record_set_available(this: u32, available: u32) {
    AVAILABLE.lock().unwrap().push((this, available));
}

fn force_research(failures: &mut Vec<String>) {
    let mut type_vtable = Box::new([0u32; 32]);
    type_vtable[0x3c / 4] = record_set_available as *const () as u32;
    let mut types = [FakeObject::<class::AnyEntityType>::new(), FakeObject::<class::AnyEntityType>::new()];
    for entity_type in &mut types {
        entity_type[0] = type_vtable.as_ptr() as u32;
    }
    let pointers: Vec<u32> = types.iter().map(FakeObject::addr).collect();
    let mut world = FakeObject::<class::ZtWorldMgr>::new();
    world.write(0x98, pointers.as_ptr() as u32);
    world.write(0x9c, pointers.as_ptr() as u32 + 8);
    let _world = GlobalOverride::install(global::ZT_WORLD_MGR, &world);
    let saved_manager = word(base() + RESEARCH_MGR_RVA);

    let calls = compare_poles(failures, "forceResearch", |pole| {
        research_support::with_standalone_mgr(&[], |manager| {
            research_support::with_global_ztresearchmgr_ptr(manager, |_| {
                AVAILABLE.lock().unwrap().clear();
                match pole {
                    Pole::Vanilla => unsafe { FORCE_RESEARCH.vanilla()() },
                    Pole::Port => crate::ztresearch::force_research_cheat(),
                    Pole::Hooked => unsafe { FORCE_RESEARCH.hooked()() },
                }
                AVAILABLE.lock().unwrap().clone()
            })
        })
    });
    require(failures, "forceResearch makes both types available", calls == vec![(pointers[0], 1), (pointers[1], 1)]);
    require(failures, "the research manager global is restored", word(base() + RESEARCH_MGR_RVA) == saved_manager);
}

/// `GAME_QUERIES_FIXTURE`: the queries over fake objects.
pub(crate) fn run_game_queries_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let fakes = Fakes::new();
    trash_and_walls(&mut failures, &fakes);
    listable(&mut failures, &fakes);
    gawk_strings(&mut failures, &fakes);
    world_send_event(&mut failures);
    species_list(&mut failures);
    force_research(&mut failures);
    finish_test("GAME_QUERIES_FIXTURE", failures, failure_log)
}

// ---- Live zoo --------------------------------------------------------------------------------------------------------

/// `GAME_QUERIES_ENTITIES_LIVE`: the wall, gate and listable predicates over every live entity.
pub(crate) fn run_game_queries_entities_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let (mut walls, mut gates, mut listed) = (0, 0, 0);
    for entity in world_entities() {
        walls += usize::from(compare_poles(&mut failures, &format!("isZooWall {entity:#x}"), |pole| match pole {
            Pole::Vanilla => unsafe { IS_ZOO_WALL.vanilla()(entity as *const u32) },
            Pole::Port => crate::ztfence::is_zoo_wall(entity),
            Pole::Hooked => unsafe { IS_ZOO_WALL.hooked()(entity as *const u32) },
        }));
        gates += usize::from(compare_poles(&mut failures, &format!("isZooGate {entity:#x}"), |pole| match pole {
            Pole::Vanilla => unsafe { IS_ZOO_GATE.vanilla()(entity as *const u32) },
            Pole::Port => crate::ztfence::is_zoo_gate(entity),
            Pole::Hooked => unsafe { IS_ZOO_GATE.hooked()(entity as *const u32) },
        }));
        let (answer, _) = compare_poles(&mut failures, &format!("listableObject {entity:#x}"), |pole| {
            let out = VanillaString::new("");
            let answer = match pole {
                Pole::Vanilla => unsafe { LISTABLE_OBJECT.vanilla()(entity as i32, out.as_ptr()) & 0xff != 0 },
                Pole::Port => crate::ztscenery::listable_object(entity, out.as_ptr() as u32),
                Pole::Hooked => unsafe { LISTABLE_OBJECT.hooked()(entity as i32, out.as_ptr()) & 0xff != 0 },
            };
            (answer, out.bytes())
        });
        listed += usize::from(answer);
    }
    require(&mut failures, &format!("vacuous run: walls={walls} gates={gates}"), walls > 0 && gates > 0);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_ENTITIES_LIVE coverage: walls={walls} gates={gates} listable={listed}"));
    finish_test("GAME_QUERIES_ENTITIES_LIVE", failures, failure_log)
}

/// Every live fence with the tile and edge direction it stands on.
fn live_fences() -> Vec<(u32, u32, u32)> {
    world_entities()
        .into_iter()
        .filter(|&entity| casts(entity, FENCE_TAG_RVA))
        .filter_map(|fence| {
            let tile = unsafe { get_tile(fence) };
            if tile == 0 {
                return None;
            }
            (0..4u32).find(|slot| word(tile + 0x14 + slot * 4) == fence).map(|slot| (fence, tile, slot * 2))
        })
        .collect()
}

struct Lcg(u32);

impl Lcg {
    fn below(&mut self, bound: i32) -> i32 {
        self.0 = crate::game_rand::advance(self.0);
        ((self.0 >> 16) % bound.max(1) as u32) as i32
    }
}

/// `GAME_QUERIES_LOS_LIVE`: `testLOS` between random points, half of them beside fences.
pub(crate) fn run_game_queries_los_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let map = globals().ztworldmgr_ptr() as u32 + 8;
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let fences = live_fences();
    let mut rng = Lcg(0x1234_5678);
    let (mut visible, mut blocked, mut cases) = (0, 0, 0);
    for case in 0..6000 {
        let (x, y) = if case % 2 == 0 && !fences.is_empty() {
            let tile = fences[rng.below(fences.len() as i32) as usize].1;
            (get_from_memory::<i32>(tile + 0x34), get_from_memory::<i32>(tile + 0x38))
        } else {
            (rng.below(width), rng.below(height))
        };
        let reach = if case % 3 == 0 { 2 } else { 9 };
        let point = |rng: &mut Lcg, x: i32, y: i32| -> Option<[i32; 3]> {
            // Short of the last half tile, which the steep walk reads one step past.
            let half_x = (x * 2 + rng.below(2)).clamp(0, width * 2 - 2);
            let half_y = (y * 2 + rng.below(2)).clamp(0, height * 2 - 2);
            let tile = get_tile_at(map, half_x >> 1, half_y >> 1);
            (tile != 0).then(|| [half_x, half_y, get_from_memory::<i32>(tile + 0x3c) * 2 + rng.below(10) - 2])
        };
        let (dx, dy) = (rng.below(reach * 2 + 1) - reach, rng.below(reach * 2 + 1) - reach);
        let (Some(from), Some(mut to)) = (point(&mut rng, x, y), point(&mut rng, x + dx, y + dy)) else { continue };
        if case % 11 == 0 {
            to[2] += 40;
        }
        cases += 1;
        let answer = compare_poles(&mut failures, &format!("testLOS {from:?} {to:?}"), |pole| match pole {
            Pole::Vanilla => unsafe { TEST_LOS.vanilla()(from[0], from[1], from[2], to[0], to[1], to[2]) & 0xff != 0 },
            Pole::Port => crate::ztvisibility::test_los(from, to),
            Pole::Hooked => unsafe { TEST_LOS.hooked()(from[0], from[1], from[2], to[0], to[1], to[2]) & 0xff != 0 },
        });
        if answer {
            visible += 1;
        } else {
            blocked += 1;
        }
    }
    require(&mut failures, &format!("vacuous run: cases={cases} visible={visible} blocked={blocked}"), visible > 100 && blocked > 100);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_LOS_LIVE coverage: visible={visible} blocked={blocked}"));
    finish_test("GAME_QUERIES_LOS_LIVE", failures, failure_log)
}

const FENCE_SIZE: usize = 0x178;

fn fence_bytes(fence: u32) -> [u8; FENCE_SIZE] {
    std::array::from_fn(|offset| byte(fence + offset as u32))
}

fn restore_bytes(address: u32, bytes: &[u8]) {
    for (offset, &value) in bytes.iter().enumerate() {
        save_to_memory(address + offset as u32, value);
    }
}

fn fix_fences(failures: &mut Vec<String>, fences: &[(u32, u32, u32)]) -> usize {
    let seed = base() + SEED_RVA;
    let saved_seed = word(seed);
    let all: Vec<u32> = fences.iter().map(|&(fence, _, _)| fence).collect();
    let mut healed = 0;
    for &(fence, tile, direction) in fences.iter().step_by((fences.len() / 40).max(1)) {
        let neighbour = crate::bfmap::get_neighbor(globals().ztworldmgr_ptr() as u32 + 8, tile, direction);
        let mut touched = vec![fence];
        if neighbour != 0 {
            let facing = word(neighbour + 0x14 + ((direction.wrapping_sub(4) & 7) / 2) * 4);
            if all.contains(&facing) {
                touched.push(facing);
            }
        }
        for (tile, direction) in [(tile, direction), (tile, u32::MAX), (0, direction)] {
            let saved: Vec<[u8; FENCE_SIZE]> = touched.iter().map(|&fence| fence_bytes(fence)).collect();
            let observed = compare_poles(failures, &format!("fixFenceOnTile {tile:#x} {direction}"), |pole| {
                for &fence in &touched {
                    save_to_memory(fence + 0x15c, 3u32);
                    save_to_memory(fence + 0x160, 1u32);
                    save_to_memory(fence + 0x164, 1u8);
                }
                save_to_memory(seed, 0x55aau32);
                match pole {
                    Pole::Vanilla => unsafe { FIX_FENCE_ON_TILE.vanilla()(tile as *const u32, direction) },
                    Pole::Port => unsafe { crate::ztfence::fix_fence_on_tile(tile, direction) },
                    Pole::Hooked => unsafe { FIX_FENCE_ON_TILE.hooked()(tile as *const u32, direction) },
                }
                let state: Vec<_> = touched.iter().map(|&fence| (word(fence + 0x15c), word(fence + 0x160), byte(fence + 0x164), word(fence + 0x168), word(fence + 0x16c))).collect();
                for (&fence, bytes) in touched.iter().zip(&saved) {
                    restore_bytes(fence, bytes);
                }
                (state, word(seed))
            });
            healed += observed.0.iter().filter(|state| state.2 == 0).count();
        }
    }
    save_to_memory(seed, saved_seed);
    healed
}

fn fence_lists(failures: &mut Vec<String>, fences: &[(u32, u32, u32)]) -> usize {
    let key = |tile: u32, direction: u32| {
        (get_from_memory::<i32>(tile + 0x34) * 64) * 0x25990 + (get_from_memory::<i32>(tile + 0x38) * 64) * 16 + direction as i32
    };
    let mut longest = 0;
    for count in [0usize, 2, 5, 40] {
        // Fences queued for repair, every third already claimed, then an edge of a fence's tile that has none.
        let mut entries: Vec<(i32, u32)> = fences.iter().take(count).enumerate().map(|(index, &(_, tile, direction))| (key(tile, direction), u32::from(index % 3 == 2))).collect();
        if count > 0
            && let Some(&(_, tile, _)) = fences.iter().find(|&&(_, tile, _)| (0..4).any(|slot| word(tile + 0x14 + slot * 4) == 0))
        {
            let empty = (0..4u32).find(|slot| word(tile + 0x14 + slot * 4) == 0).unwrap_or(0);
            entries.push((key(tile, empty * 2), 0));
        }
        entries.sort();
        // A right-leaning chain: `{colour, parent, left, right, key, value}`.
        let mut head = Box::new([0u32; 6]);
        let mut nodes: Vec<Box<[u32; 6]>> = entries.iter().map(|&(key, value)| Box::new([1, 0, 0, 0, key as u32, value])).collect();
        let head_address = head.as_ptr() as u32;
        let addresses: Vec<u32> = nodes.iter().map(|node| node.as_ptr() as u32).collect();
        for (index, node) in nodes.iter_mut().enumerate() {
            node[1] = if index == 0 { head_address } else { addresses[index - 1] };
            node[3] = addresses.get(index + 1).copied().unwrap_or(0);
        }
        head[1] = addresses.first().copied().unwrap_or(0);
        head[2] = addresses.first().copied().unwrap_or(head_address);
        head[3] = addresses.last().copied().unwrap_or(head_address);
        let _queue = GlobalOverride::install_addr(FENCE_QUEUE_RVA, head_address);
        let listed = compare_poles(failures, &format!("getFenceList of {count}"), |pole| {
            let mut out = [0xffff_ffffu32; 3];
            let out_address = out.as_mut_ptr() as u32;
            let returned = match pole {
                Pole::Vanilla => unsafe { GET_FENCE_LIST.vanilla()(out_address as *const c_void) as u32 },
                Pole::Port => crate::ztmaint::get_fence_list(out_address),
                Pole::Hooked => unsafe { GET_FENCE_LIST.hooked()(out_address as *const c_void) as u32 },
            };
            let [first, end, capacity_end]: [u32; 3] = get_from_memory(out_address);
            let elements: Vec<u32> = (first..end).step_by(4).map(word).collect();
            crate::std_vectors::free_buffer(out_address, 4);
            (returned == out_address, elements, capacity_end.wrapping_sub(first))
        });
        longest = longest.max(listed.1.len());
    }
    longest
}

/// `GAME_QUERIES_FENCES_LIVE`: fence repair over live fences, and the repair queue over a queue built from them.
pub(crate) fn run_game_queries_fences_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let fences = live_fences();
    let healed = fix_fences(&mut failures, &fences);
    let listed = fence_lists(&mut failures, &fences);
    require(&mut failures, &format!("vacuous run: fences={} healed={healed} listed={listed}", fences.len()), healed > 0 && listed > 10);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_FENCES_LIVE coverage: fences={} healed={healed} listed={listed}", fences.len()));
    finish_test("GAME_QUERIES_FENCES_LIVE", failures, failure_log)
}

/// Removes the entities added since `before` through the world manager, and describes them.
fn take_new_entities(before: &[u32]) -> Vec<(u32, [u32; 3], u32)> {
    let world = globals().ztworldmgr_ptr() as u32;
    let created: Vec<u32> = world_entities().into_iter().filter(|entity| !before.contains(entity)).collect();
    created
        .into_iter()
        .map(|entity| {
            let described = (word(entity + ENTITY_TYPE), get_from_memory(entity + 0x114), word(entity + 0x12c));
            let remove: unsafe extern "thiscall" fn(u32, u32, u32) = unsafe { crate::util::virtual_method(world, WORLD_REMOVE_ENTITY_SLOT) };
            unsafe { remove(world, entity, 1) };
            described
        })
        .collect()
}

/// `GAME_QUERIES_TRASH_LIVE`: live guests drop trash on their own tile, and on the same tile marked against litter.
pub(crate) fn run_game_queries_trash_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let (seed, counter) = (base() + SEED_RVA, base() + ENTITY_ID_COUNTER_RVA);
    let (saved_seed, mut dropped, mut refused) = (word(seed), 0, 0);
    for (guest, _) in crate::ztguest::live_support::find_live_guests().into_iter().take(8) {
        let items = word(guest + 0x26c);
        let tile = unsafe { get_tile(guest) };
        if items == 0 || tile == 0 {
            continue;
        }
        let saved_item = word(items + 16);
        let saved_marker = byte(guest + 0x33d);
        let saved_flags = byte(tile + 0x85);
        for marked in [false, true] {
            let (placed, ..) = compare_poles(&mut failures, &format!("throwTrash {guest:#x} marked {marked}"), |pole| {
                save_to_memory(items + 16, 0x18a6u32);
                save_to_memory(guest + 0x33d, 0x77u8);
                save_to_memory(tile + 0x85, if marked { saved_flags | 0x20 } else { saved_flags & !0x20 });
                save_to_memory(seed, 0x0bad_f00du32);
                let saved_counter = word(counter);
                let before = world_entities();
                let placed = match pole {
                    Pole::Vanilla => unsafe { THROW_TRASH.vanilla()(guest as *const u32, std::ptr::null()) & 0xff != 0 },
                    Pole::Port => crate::ztguest::ZTGuest(guest).throw_trash(0),
                    Pole::Hooked => unsafe { THROW_TRASH.hooked()(guest as *const u32, std::ptr::null()) & 0xff != 0 },
                };
                let observed = (placed, word(items + 16), byte(guest + 0x33d), take_new_entities(&before), word(seed));
                save_to_memory(counter, saved_counter);
                observed
            });
            if placed {
                dropped += 1;
            } else {
                refused += 1;
            }
        }
        save_to_memory(items + 16, saved_item);
        save_to_memory(guest + 0x33d, saved_marker);
        save_to_memory(tile + 0x85, saved_flags);
    }
    save_to_memory(seed, saved_seed);
    require(&mut failures, &format!("vacuous run: dropped={dropped} refused={refused}"), dropped > 0 && refused > 0);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_TRASH_LIVE coverage: dropped={dropped} refused={refused}"));
    finish_test("GAME_QUERIES_TRASH_LIVE", failures, failure_log)
}

/// `GAME_QUERIES_ZOO_DOO_LIVE`: `removedZooDoo` over fake dung and compost buildings on the live map.
pub(crate) fn run_game_queries_zoo_doo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let fakes = Fakes::new();
    let building_type = fakes.entity_type(BUILDING_TAG_RVA, 1);
    save_to_memory(building_type.addr() + offset_of!(ZTBuildingType, price_factor) as u32, 1.5f32);
    let dino_type = crate::ztunittype::dino_dirt_type() as u32;
    let dirt_type = fakes.entity_type(SCENERY_TAG_RVA, 2);
    let mut buildings = [fakes.entity(&building_type), fakes.entity(&building_type), fakes.entity(&building_type)];
    for (index, building) in buildings.iter_mut().enumerate() {
        building.write(building_offsets::PRICE as usize, 10.0f32 * (index + 1) as f32);
    }
    let addresses: Vec<u32> = buildings.iter().map(FakeObject::addr).collect();
    let mut dung = fakes.entity(&dirt_type);
    let mut game_mgr = FakeObject::<class::ZtGameMgr>::new();
    let mut incomes = BTreeSet::new();
    // Positions of the three buildings and the dung, in tiles; `-1` is off the map.
    for (layout, dung_at) in [
        ([(10, 10), (20, 20), (12, 11)], (11, 11)),
        ([(10, 10), (12, 12), (12, 10)], (11, 11)),
        ([(-1, -1), (30, 30), (-1, -1)], (5, 5)),
        ([(8, 8), (9, 9), (10, 10)], (-1, -1)),
    ] {
        for (&building, (x, y)) in addresses.iter().zip(layout) {
            place(building, x, y);
        }
        place(dung.addr(), dung_at.0, dung_at.1);
        for (listed, dinosaur) in [(0usize, false), (1, false), (3, false), (3, true)] {
            dung.write(ENTITY_TYPE as usize, if dinosaur { dino_type } else { dirt_type.addr() });
            let _map = BuildingMapGuard::install(&[(b"compost", &addresses[..listed])]);
            let observed = compare_poles(&mut failures, &format!("removedZooDoo {layout:?} {dung_at:?} listed {listed} dinosaur {dinosaur}"), |pole| {
                game_mgr.reset();
                game_mgr.write(0x0c, 1000.0f32);
                game_mgr.write(0x117c, 50.0f32);
                for &building in &addresses {
                    save_to_memory(building + building_offsets::TOTAL_INCOME, 0u32);
                    save_to_memory(building + building_offsets::THIS_MONTH_INCOME, 0u32);
                }
                let this = game_mgr.addr() as *const u32;
                match pole {
                    Pole::Vanilla => unsafe { REMOVED_ZOO_DOO.vanilla()(this, dung.addr() as *const u32) },
                    Pole::Port => unsafe { ref_from_memory::<ZTGameMgr>(this) }.removed_zoo_doo(dung.addr()),
                    Pole::Hooked => unsafe { REMOVED_ZOO_DOO.hooked()(this, dung.addr() as *const u32) },
                }
                let incomes: Vec<u32> = addresses.iter().map(|&building| word(building + building_offsets::TOTAL_INCOME)).collect();
                (incomes, game_mgr.bytes().to_vec())
            });
            incomes.insert(observed.0);
        }
    }
    require(&mut failures, &format!("vacuous run: {} distinct incomes", incomes.len()), incomes.len() > 3);
    finish_test("GAME_QUERIES_ZOO_DOO_LIVE", failures, failure_log)
}

/// `GAME_QUERIES_SATISFIERS_LIVE`: the two animal satisfiers over a fake tile and buildings listed under the live need
/// strings.
pub(crate) fn run_game_queries_satisfiers_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let fakes = Fakes::new();
    let building_type = fakes.entity_type(BUILDING_TAG_RVA, 1);
    let other_type = fakes.entity_type(SCENERY_TAG_RVA, 2);
    let rest = fakes.entity(&building_type);
    let second = fakes.entity(&building_type);
    let other = fakes.entity(&other_type);
    let (rest_need, building_need) = (object_bytes(base() + NEED_REST_RVA), object_bytes(base() + NEED_BUILDING_RVA));
    require(&mut failures, "the two needs are named and differ", !rest_need.is_empty() && !building_need.is_empty() && rest_need != building_need);
    let _map = BuildingMapGuard::install(&[(&rest_need, &[rest.addr(), other.addr()]), (&building_need, &[second.addr()])]);
    let tile = FakeObject::<class::BfTile>::new();
    for (quarter, entity) in [rest.addr(), second.addr(), other.addr(), 0].into_iter().enumerate() {
        save_to_memory(tile.addr() + 4 + quarter as u32 * 4, entity);
    }
    let mut satisfied = 0;
    for x in [-1i32, 0, 31, 32, 63, 64] {
        for y in [-1i32, 0, 31, 32, 63, 64] {
            for tile_address in [tile.addr(), 0] {
                let position = [x, y];
                let pointer = position.as_ptr() as *const u32;
                satisfied += usize::from(compare_poles(&mut failures, &format!("isAnimalRestSatisfier {tile_address:#x} {position:?}"), |pole| match pole {
                    Pole::Vanilla => unsafe { IS_ANIMAL_REST_SATISFIER.vanilla()(tile_address as *const u32, pointer) },
                    Pole::Port => crate::ztanimal::is_animal_rest_satisfier(tile_address, position),
                    Pole::Hooked => unsafe { IS_ANIMAL_REST_SATISFIER.hooked()(tile_address as *const u32, pointer) },
                }));
                satisfied += usize::from(compare_poles(&mut failures, &format!("isAnimalBuildingSatisfier {tile_address:#x} {position:?}"), |pole| match pole {
                    Pole::Vanilla => unsafe { IS_ANIMAL_BUILDING_SATISFIER.vanilla()(tile_address as *const u32, pointer) },
                    Pole::Port => crate::ztanimal::is_animal_building_satisfier(tile_address, position),
                    Pole::Hooked => unsafe { IS_ANIMAL_BUILDING_SATISFIER.hooked()(tile_address as *const u32, pointer) },
                }));
            }
        }
    }
    require(&mut failures, &format!("each satisfier holds on one quarter: {satisfied}"), satisfied == 8);
    finish_test("GAME_QUERIES_SATISFIERS_LIVE", failures, failure_log)
}

fn live_habitats() -> Vec<u32> {
    let manager = globals().zthabitatmgr_ptr() as u32;
    (word(manager + HABITAT_ARRAY_BEGIN)..word(manager + HABITAT_ARRAY_END)).step_by(4).map(word).filter(|&habitat| habitat != 0).collect()
}

static FACED_HABITAT: AtomicU32 = AtomicU32::new(0);

fn faced_habitat(_unit: u32) -> Option<u32> {
    Some(FACED_HABITAT.load(Ordering::SeqCst))
}

/// `GAME_QUERIES_VIEW_EXHIBIT_LIVE`: `viewNearbyExhibit` for live guests facing each live habitat, and for other units.
pub(crate) fn run_game_queries_view_exhibit_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let seed = base() + SEED_RVA;
    let saved_seed = word(seed);
    let guests: Vec<u32> = crate::ztguest::live_support::find_live_guests().into_iter().take(4).map(|(guest, _)| guest).collect();
    let others: Vec<u32> = world_entities().into_iter().filter(|&entity| word(entity + ENTITY_TYPE) != 0 && !casts(entity, GUEST_TAG_RVA)).take(4).collect();
    let mut changed = 0;
    *crate::ztguest::live_support::viewing_overrides::HABITAT_FACING.lock().unwrap() = Some(faced_habitat);
    for habitat in live_habitats() {
        FACED_HABITAT.store(habitat, Ordering::SeqCst);
        for unit in guests.iter().chain(&others).copied().chain([0]) {
            let is_guest = guests.contains(&unit);
            let saved = if is_guest { word(unit + 0x2ac) } else { 0 };
            let (delta, _) = compare_poles(&mut failures, &format!("viewNearbyExhibit {unit:#x} habitat {habitat:#x}"), |pole| {
                if is_guest {
                    save_to_memory(unit + 0x2ac, 0u32);
                }
                save_to_memory(seed, 0x1357_9bdfu32);
                match pole {
                    Pole::Vanilla => unsafe { VIEW_NEARBY_EXHIBIT.vanilla()(unit as *const u32) },
                    Pole::Port => crate::ztguest::view_nearby_exhibit(unit),
                    Pole::Hooked => unsafe { VIEW_NEARBY_EXHIBIT.hooked()(unit as *const u32) },
                }
                (if is_guest { word(unit + 0x2ac) } else { 0 }, word(seed))
            });
            if is_guest {
                save_to_memory(unit + 0x2ac, saved);
            }
            changed += usize::from(delta != 0);
        }
    }
    *crate::ztguest::live_support::viewing_overrides::HABITAT_FACING.lock().unwrap() = None;
    save_to_memory(seed, saved_seed);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_VIEW_EXHIBIT_LIVE coverage: guests={} happier={changed}", guests.len()));
    require(&mut failures, "a live guest is available", !guests.is_empty());
    finish_test("GAME_QUERIES_VIEW_EXHIBIT_LIVE", failures, failure_log)
}

/// The distinct viewing areas the habitat grid records.
fn live_viewing_areas() -> BTreeSet<u32> {
    let manager = globals().zthabitatmgr();
    let world = globals().ztworldmgr();
    let mut areas = BTreeSet::new();
    for x in 0..world.map_x_size as i32 {
        for y in 0..world.map_y_size as i32 {
            if let Some(cell) = manager.get_habitat_cell_addr(x, y) {
                areas.extend((0..8).map(|slot| word(cell + 4 + slot * 4)).filter(|&area| area != 0));
            }
        }
    }
    areas
}

/// `GAME_QUERIES_SPECIES_LIVE`: `getSpeciesList` of every live observable area marked for recalculation.
pub(crate) fn run_game_queries_species_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let seed = base() + SEED_RVA;
    let saved_seed = word(seed);
    let areas = live_viewing_areas();
    let mut species = 0;
    for &area in &areas {
        let observable = area + 4;
        let listed = compare_poles(&mut failures, &format!("getSpeciesList of area {area:#x}"), |pole| {
            save_to_memory(observable + 0x20, 1u8);
            save_to_memory(seed, 0x2468_ace0u32);
            let mut out = [0u32; 3];
            let out_address = out.as_mut_ptr() as u32;
            match pole {
                Pole::Vanilla => unsafe {
                    GET_SPECIES_LIST.vanilla()(observable as *const u32, out_address as *const c_void);
                },
                Pole::Port => {
                    crate::zthabitat::viewing_area::observable_area_species_list(observable, out_address);
                }
                Pole::Hooked => unsafe {
                    GET_SPECIES_LIST.hooked()(observable as *const u32, out_address as *const c_void);
                },
            }
            let [first, end, _]: [u32; 3] = get_from_memory(out_address);
            let elements: Vec<u32> = (first..end).step_by(4).map(word).collect();
            crate::std_vectors::free_buffer(out_address, 4);
            (elements, byte(observable + 0x20), word(seed))
        });
        species += listed.0.len();
    }
    save_to_memory(seed, saved_seed);
    require(&mut failures, &format!("vacuous run: areas={} species={species}", areas.len()), species > 0);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_SPECIES_LIVE coverage: areas={} species={species}", areas.len()));
    finish_test("GAME_QUERIES_SPECIES_LIVE", failures, failure_log)
}

/// `GAME_QUERIES_TRICK_LIVE`: `validateTrick` for a show in each live habitat, over items of every kind and buildings
/// inside and outside the habitat.
pub(crate) fn run_game_queries_trick_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let fakes = Fakes::new();
    let building_type = fakes.entity_type(BUILDING_TAG_RVA, 0x1234);
    let building = fakes.entity(&building_type);
    let _map = BuildingMapGuard::install(&[(b"showtrick", &[building.addr()])]);
    let habitats = live_habitats();
    let tiles: Vec<Vec<u32>> = habitats.iter().map(|&habitat| unsafe { ref_from_memory::<ZTHabitat>(habitat) }.owned_tiles()).collect();
    let mut show_info = FakeObject::<class::ZtShowInfo>::new();
    // Zeroed strings are empty and own nothing.
    let mut item: Box<ZTShowScriptItemRaw> = Box::new(unsafe { std::mem::zeroed() });
    let item_address = &raw mut *item as u32;
    let (mut valid, mut invalid, mut tanks) = (0, 0, 0);
    for (index, &habitat) in habitats.iter().enumerate().take(24) {
        show_info.write(0xa0, habitat);
        let is_tank: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::virtual_method(habitat, 0x20) };
        let tank = unsafe { is_tank(habitat) } & 0xff != 0;
        tanks += usize::from(tank);
        let depth: i32 = if tank { get_from_memory(habitat + 0x188) } else { 0 };
        let elsewhere = tiles[(index + 1) % tiles.len()].first().copied();
        for (place_on, placed_here) in [(tiles[index].first().copied(), true), (elsewhere, false)] {
            let Some(tile) = place_on else { continue };
            place(building.addr(), get_from_memory(tile + 0x34), get_from_memory(tile + 0x38));
            for (available, visible, needs, minimum) in [
                (0u8, 1u8, 0u32, 0i32),
                (1, 0, 0, 0),
                (1, 1, 0, depth),
                (1, 1, 0, depth + 1),
                (1, 1, 0x1234, i32::MIN),
                (1, 1, 0x4321, i32::MIN),
            ] {
                save_to_memory(item_address + 0x4, available);
                save_to_memory(item_address + 0x5, visible);
                save_to_memory(item_address + 0x40, needs);
                save_to_memory(item_address + 0x58, minimum);
                let this = show_info.addr();
                let answer = compare_poles(&mut failures, &format!("validateTrick habitat {habitat:#x} here {placed_here} {available} {visible} {needs:#x} {minimum}"), |pole| match pole {
                    Pole::Vanilla => unsafe { VALIDATE_TRICK.vanilla()(this as *const u32, item_address as *const u32) & 0xff != 0 },
                    Pole::Port => crate::ztshow::validate_trick(this, item_address),
                    Pole::Hooked => unsafe { VALIDATE_TRICK.hooked()(this as *const u32, item_address as *const u32) & 0xff != 0 },
                });
                if answer {
                    valid += 1;
                } else {
                    invalid += 1;
                }
            }
        }
    }
    require(&mut failures, &format!("vacuous run: valid={valid} invalid={invalid}"), valid > 0 && invalid > 0);
    write_battery_marker(failure_log, &format!("GAME_QUERIES_TRICK_LIVE coverage: valid={valid} invalid={invalid} tanks={tanks}"));
    finish_test("GAME_QUERIES_TRICK_LIVE", failures, failure_log)
}
