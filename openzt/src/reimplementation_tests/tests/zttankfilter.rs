//! Compares `ZTTankFilter` (production file `openzt/src/zttankfilter.rs`) against vanilla. The "real" pole runs the
//! pre-detour body through `zttankfilter::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTTANKFILTER_DETOURS_ENABLED`: every detour is installed.
//! - `ZTTANKFILTER_LIVE`: over live tank filter types, standalone entities: the constructor, `getSellPrice` over a health
//!   sweep, `resetInfo`, the destructor with scripted sounds, `save`/`load` round trips of every version boundary (whole and
//!   truncated), `initAfterLoad` (the ported body against the original's events) and `createName` on a filter.
//! - `ZTTANKFILTER_HABITAT_FIXTURE`: `isStillAttached` and `checkCanPlace` over a live map site whose habitat cells are
//!   replaced by scripted tanks and non-tanks, scripted filters and a scripted `getEntity`.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    bfmap::GET_NEIGHBOR_0 as MAP_GET_NEIGHBOR,
    zttankfilter::{CHECK_CAN_PLACE, CONSTRUCTOR, DESTRUCTOR_0, GET_SELL_PRICE, IS_STILL_ATTACHED, LOAD, RESET_INFO, SAVE},
};
use tracing::error;

use super::ztbuilding_lifecycle::Patches;
use super::ztbuilding_users::scripted_vtable;
use super::ztfood::observe;
use crate::bfentity::geometry::{tile_at, world_manager, world_map};
use crate::globals::globals;
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::object_bytes;
use crate::zttankfilter::{init_after_load, live_support as zttankfilter_live_support, test_real as real, VTABLE_ZTTANKFILTER, ZTTANKFILTER_SIZE};

const TANK_FILTER_TYPE_VTABLE: u32 = 0x0063_0694;
const FILTER_SCALARS_START: u32 = 0x158;
const SOUND_FIELDS: [u32; 2] = [0x194, 0x198];
const HEALTH: u32 = 0x15c;
const DATE_FIELDS: [u32; 8] = [0x168, 0x16c, 0x170, 0x178, 0x17c, 0x180, 0x184, 0x188];
const TYPE_STARTING_HEALTH: u32 = 0x168;
const TYPE_DECAYED_HEALTH: u32 = 0x16c;
const ENTITY_NAME: u32 = 0x108;
const TYPE_NUMBERED_NAME: u32 = 0x5b;
const MAX_FAILURES: usize = 40;
const MAX_TYPES: usize = 6;

pub(crate) fn run_zttankfilter_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = zttankfilter_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn types_with_vtable(vtable: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0 && word(entity_type) == vtable).collect()
}

fn allocate(size: usize) -> u32 {
    Box::leak(vec![0xcdcd_cdcdu32; size / 4].into_boxed_slice()).as_mut_ptr() as u32
}

/// The words a constructor or a state change decides, with the sound pointers reduced to whether they are set.
fn scalars(entity: u32) -> Vec<u32> {
    std::iter::once(0)
        .chain((0x114..ZTTANKFILTER_SIZE as u32).step_by(4))
        .map(|offset| {
            let value = word(entity + offset);
            if SOUND_FIELDS.contains(&offset) {
                u32::from(value != 0)
            } else {
                value
            }
        })
        .collect()
}

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }
    fn below(&mut self, bound: u32) -> u32 {
        self.next() % bound
    }
}

// ---- scripted sounds -----------------------------------------------------------------------------------------------

static SOUND_LOG: Mutex<Vec<(u32, &'static str)>> = Mutex::new(Vec::new());
static PLAYING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_sound_delete(this: u32, _flag: u32) {
    SOUND_LOG.lock().unwrap().push((this, "delete"));
}

extern "thiscall" fn fake_sound_is_playing(this: u32) -> u32 {
    SOUND_LOG.lock().unwrap().push((this, "isPlaying"));
    if PLAYING.lock().unwrap().contains(&this) {
        0xdead_be01
    } else {
        0xdead_be00
    }
}

extern "thiscall" fn fake_sound_stop(this: u32) {
    SOUND_LOG.lock().unwrap().push((this, "stop"));
}

fn fake_sound() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let table = *TABLE.get_or_init(|| {
        let mut words = vec![0u32; 0x20];
        words[0] = fake_sound_delete as *const () as u32;
        words[0x50 / 4] = fake_sound_is_playing as *const () as u32;
        words[0x60 / 4] = fake_sound_stop as *const () as u32;
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    });
    Box::leak({ let mut o = Box::new([0u32; vanilla::DX8_SOUND / 4]); o[0] = table; o }).as_ptr() as u32
}

// ---- scripted events -----------------------------------------------------------------------------------------------

static EVENTS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_send_event(_this: u32, kind: u32, _a: u32, _tag: u32, tile: u32, _b: u32, _c: u32) -> u32 {
    EVENTS.lock().unwrap().push((kind, tile));
    0
}

fn event_vtable() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *TABLE.get_or_init(|| {
        let mut words: Vec<u32> = (0..78).map(|slot| word(VTABLE_ZTTANKFILTER + slot * 4)).collect();
        words[0] = fake_send_event as *const () as u32;
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    })
}

fn take_events() -> Vec<(u32, u32)> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

fn fill_random(entity: u32, rng: &mut Lcg) {
    save_to_memory(entity + HEALTH, rng.next() as i32 as u32);
    for offset in DATE_FIELDS {
        save_to_memory(entity + offset, rng.next().wrapping_mul(0x9e37_79b1));
    }
}

/// `ZTTANKFILTER_LIVE`.
pub(crate) fn run_zttankfilter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types: Vec<u32> = types_with_vtable(TANK_FILTER_TYPE_VTABLE).into_iter().take(MAX_TYPES).collect();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let (mut sounds, mut bubbles, mut priced, mut loaded, mut events, mut named, mut numbered) = (0u32, 0u32, 0u32, 0u32, 0usize, 0u32, 0u32);
    let mut rng = Lcg(0x5eed_f117);

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let build = || {
            let entity = allocate(ZTTANKFILTER_SIZE);
            real::constructor(entity, entity_type);
            entity
        };
        let (starting, decayed) = (word(entity_type + TYPE_STARTING_HEALTH) as i32, word(entity_type + TYPE_DECAYED_HEALTH) as i32);

        // Constructor.
        let (r, p) = (allocate(ZTTANKFILTER_SIZE), allocate(ZTTANKFILTER_SIZE));
        real::constructor(r, entity_type);
        unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as *const u32) };
        compare(&mut failures, &format!("{label} constructor"), scalars(r), scalars(p));
        for field in SOUND_FIELDS {
            let (real_sound, port_sound) = (word(r + field), word(p + field));
            if real_sound != 0 && port_sound != 0 {
                compare(&mut failures, &format!("{label} sound {field:#x} vtable"), word(real_sound), word(port_sound));
                compare(&mut failures, &format!("{label} sound {field:#x} field"), word(real_sound + 4), word(port_sound + 4));
                sounds += 1;
            }
        }
        bubbles += u32::from(word(r + 0x19c) != 0);
        real::destructor(r);
        real::destructor(p);

        // getSellPrice over a health sweep.
        let (r, p) = (build(), build());
        for health in [i32::MIN, -1, 0, 1, decayed - 1, decayed, decayed.wrapping_add(1), starting, starting.wrapping_add(1), i32::MAX] {
            save_to_memory(r + HEALTH, health as u32);
            save_to_memory(p + HEALTH, health as u32);
            let (real_price, port_price) = (real::get_sell_price(r).to_bits(), unsafe { GET_SELL_PRICE.hooked()(p as *const u32) }.to_bits());
            compare(&mut failures, &format!("{label} health {health} getSellPrice"), real_price, port_price);
            priced += u32::from(real_price != 0);
        }
        real::destructor(r);
        real::destructor(p);

        // resetInfo over poisoned state.
        let (r, p) = (build(), build());
        for entity in [r, p] {
            for offset in DATE_FIELDS {
                save_to_memory(entity + offset, 0xdead_beefu32);
            }
        }
        real::reset_info(r);
        unsafe { RESET_INFO.hooked()(p as *const u32) };
        compare(&mut failures, &format!("{label} resetInfo"), scalars(r), scalars(p));
        real::destructor(r);
        real::destructor(p);

        // Destructor over scripted sounds.
        for (decayed_sound, healthy_sound) in [(false, false), (true, false), (false, true), (true, true)] {
            for playing in [(false, false), (true, false), (false, true), (true, true)] {
                let run = |use_real: bool| {
                    let entity = build();
                    // The constructor's own sounds are real; replace them with scripted ones.
                    for field in SOUND_FIELDS {
                        let existing = word(entity + field);
                        if existing != 0 {
                            real_sound_delete(existing);
                        }
                        save_to_memory(entity + field, 0u32);
                    }
                    let (decayed_address, healthy_address) = (if decayed_sound { fake_sound() } else { 0 }, if healthy_sound { fake_sound() } else { 0 });
                    save_to_memory(entity + 0x194, decayed_address);
                    save_to_memory(entity + 0x198, healthy_address);
                    *PLAYING.lock().unwrap() = [(decayed_address, playing.0), (healthy_address, playing.1)].iter().filter(|(address, on)| *on && *address != 0).map(|&(address, _)| address).collect();
                    SOUND_LOG.lock().unwrap().clear();
                    if use_real {
                        real::destructor(entity);
                    } else {
                        unsafe { DESTRUCTOR_0.hooked()(entity as *const u32) };
                    }
                    let log: Vec<(&str, &str)> = std::mem::take(&mut *SOUND_LOG.lock().unwrap())
                        .into_iter()
                        .map(|(sound, operation)| (if sound == decayed_address { "decayed" } else { "healthy" }, operation))
                        .collect();
                    (log, word(entity + 0x194), word(entity + 0x198), word(entity))
                };
                let label = format!("{label} destructor decayed {decayed_sound} healthy {healthy_sound} playing {playing:?}");
                compare(&mut failures, &label, run(true), run(false));
            }
        }

        // save and load round trips.
        for round in 0..3 {
            let seed = rng.next();
            let saved = [true, false].map(|use_real| {
                let entity = build();
                fill_random(entity, &mut Lcg(seed));
                io_redirect::begin_capture();
                let ok = if use_real { real::save(entity, std::ptr::null()) } else { unsafe { SAVE.hooked()(entity as *const u32, std::ptr::null()) } };
                (ok, io_redirect::end_capture())
            });
            compare(&mut failures, &format!("{label} round {round} save"), saved[0].clone(), saved[1].clone());
            let bytes = saved[1].1.clone();
            for version in [0x5eu32, 0x5f, 0x60] {
                for cut in [bytes.len(), bytes.len().saturating_sub(4), bytes.len().saturating_sub(12), bytes.len() / 2, 0] {
                    let results = [true, false].map(|use_real| {
                        let entity = build();
                        for offset in DATE_FIELDS {
                            save_to_memory(entity + offset, 0xfeed_f00du32);
                        }
                        io_redirect::begin_replay(bytes[..cut].to_vec());
                        let ok = if use_real { real::load(entity, std::ptr::null(), version) } else { unsafe { LOAD.hooked()(entity as *const u32, std::ptr::null(), version) } };
                        io_redirect::end_replay();
                        (ok, scalars(entity), observe(entity))
                    });
                    loaded += u32::from(results[0].0);
                    compare(&mut failures, &format!("{label} round {round} version {version:#x} load of {cut} of {} bytes", bytes.len()), results[0].clone(), results[1].clone());
                }
            }
        }

        // initAfterLoad: the ported body against the original's events.
        for health in [i32::MIN, -1, 0, 1, decayed - 1, decayed, decayed.wrapping_add(1), starting, i32::MAX] {
            let results = [true, false].map(|use_real| {
                let entity = build();
                save_to_memory(entity, event_vtable());
                save_to_memory(entity + HEALTH, health as u32);
                take_events();
                if use_real {
                    real::init_after_load(entity);
                } else {
                    unsafe { init_after_load(entity) };
                }
                take_events()
            });
            events += results[0].len();
            compare(&mut failures, &format!("{label} health {health} initAfterLoad events"), results[0].clone(), results[1].clone());
        }

        // createName on a filter: the shared `ZTBuilding::createName` body reads the type's numbering flag and name.
        let (r, p) = (build(), build());
        crate::ztbuilding::live_support::lifecycle_real::create_name(r);
        crate::ztbuilding::ZTBuilding(p).create_name();
        let strip = |entity: u32| -> Vec<u8> {
            let name = object_bytes(entity + ENTITY_NAME);
            name.iter().copied().take_while(|byte| !byte.is_ascii_digit()).collect()
        };
        compare(&mut failures, &format!("{label} createName"), strip(r), strip(p));
        named += u32::from(!strip(r).is_empty());
        numbered += u32::from(get_from_memory::<u8>(entity_type + TYPE_NUMBERED_NAME) != 0);
        real::destructor(r);
        real::destructor(p);
    }
    if !types.is_empty() && (priced == 0 || loaded == 0 || events == 0 || named == 0) {
        failures.push(format!("a branch was never exercised (priced {priced}, loaded {loaded}, events {events}, named {named})"));
    }
    tracing::info!("{test_name}: types={} sounds={sounds} bubbles={bubbles} priced={priced} loaded={loaded} events={events} named={named} numbered={numbered}", types.len());
    finish_test(test_name, failures, failure_log)
}

/// Deletes a real `SNDSound` through its vtable.
fn real_sound_delete(sound: u32) {
    let delete: unsafe extern "thiscall" fn(u32, u32) = unsafe { crate::util::virtual_method(sound, 0) };
    unsafe { delete(sound, 1) };
}

// ---- habitat fixture -----------------------------------------------------------------------------------------------

const TILE_X: u32 = 0x34;
const TILE_Y: u32 = 0x38;
const TILE_EDGES: u32 = 0x14;
const HABITAT_MGR_TABLE: u32 = 0x28;
const TANK_FILTER_ID: u32 = 0x1b0;
const FACING_TILE: u32 = 0x158;

static ENTITIES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_get_entity(_world: u32, id: u32, _flag: u32) -> u32 {
    ENTITIES.lock().unwrap().iter().find(|&&(known, _)| known == id).map_or(0, |&(_, entity)| entity)
}

extern "thiscall" fn fake_is_tank(_this: u32) -> u32 {
    0xdead_be01
}

extern "thiscall" fn fake_is_not_tank(_this: u32) -> u32 {
    0xdead_be00
}

fn habitat_vtable(is_tank: bool) -> u32 {
    static TABLES: std::sync::OnceLock<[u32; 2]> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        [fake_is_not_tank as *const () as u32, fake_is_tank as *const () as u32].map(|function| {
            let mut words = vec![0u32; 0x40];
            words[0x20 / 4] = function;
            Box::leak(words.into_boxed_slice()).as_ptr() as u32
        })
    })[usize::from(is_tank)]
}

fn fake_habitat(is_tank: bool) -> u32 {
    let habitat = allocate(0x200);
    save_to_memory(habitat, habitat_vtable(is_tank));
    save_to_memory(habitat + TANK_FILTER_ID, 0xffff_ffffu32);
    habitat
}

/// The address of the habitat table's cell for `tile`.
fn habitat_cell(tile: u32) -> u32 {
    let manager = globals().zthabitatmgr_ptr() as u32;
    word(word(manager + HABITAT_MGR_TABLE) + word(tile + TILE_X) * 12) + word(tile + TILE_Y) * 0x28
}

/// A site in the live map with all four neighbours present: `(site, [neighbour tiles for rotations 0, 2, 4, 6])`.
fn find_site(map: u32) -> Option<(u32, [u32; 4])> {
    let (width, height) = (word(map + 0x2c) as i32, word(map + 0x30) as i32);
    for y in (height / 3..height).step_by(3) {
        for x in (width / 3..width).step_by(3) {
            let site = tile_at(map, x, y);
            if site == 0 {
                continue;
            }
            let neighbours = [0u32, 2, 4, 6].map(|rotation| unsafe { MAP_GET_NEIGHBOR.hooked()(map as *const u32, site as *const u32, rotation) } as u32);
            if neighbours.iter().all(|&tile| tile != 0) {
                return Some((site, neighbours));
            }
        }
    }
    None
}

/// `ZTTANKFILTER_HABITAT_FIXTURE`.
pub(crate) fn run_zttankfilter_habitat_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_HABITAT_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some((site, neighbours)) = find_site(map) else {
        failures.push("no site with four neighbours in the live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let world = world_manager();
    let mut world_patch = Patches::default();
    world_patch.set(world, scripted_vtable(world, 40, &[(0x24, fake_get_entity as *const () as u32)]));

    let mut rng = Lcg(0x7a9c_0de5);
    let mut attached_hits = 0u32;
    let mut outcomes = [0u32; 6];
    let mut cleared = 0u32;

    // isStillAttached.
    for round in 0..300 {
        let mut patches = Patches::default();
        let tiles = [site, neighbours[0], neighbours[1], neighbours[2], neighbours[3]];
        let habitats: Vec<u32> = tiles.iter().map(|_| fake_habitat(rng.below(2) == 1)).collect();
        for (&tile, &habitat) in tiles.iter().zip(&habitats) {
            patches.set(habitat_cell(tile), habitat);
        }
        let filter = allocate(0x1a8);
        let filter_tile = match rng.below(7) {
            0 => 0,
            n => tiles[(n as usize - 1) % tiles.len()],
        };
        save_to_memory(filter + FACING_TILE, filter_tile);
        let tank_param = match rng.below(7) {
            0 => 0,
            n => habitats[(n as usize - 1) % habitats.len()],
        };
        let real_result = real::is_still_attached(filter, tank_param);
        let port_result = unsafe { IS_STILL_ATTACHED.hooked()(filter as *const u32, tank_param as *const u32) };
        attached_hits += u32::from(real_result);
        compare(&mut failures, &format!("isStillAttached round {round} tile {filter_tile:#x} tank {tank_param:#x}"), real_result, port_result);
    }
    if unsafe { crate::zttankfilter::is_still_attached(0, 0x1234) } {
        failures.push("isStillAttached on a null filter answered true".to_string());
    }

    // checkCanPlace.
    for round in 0..500 {
        let seed = rng.next();
        let results = [true, false].map(|use_real| {
            let mut scenario = Lcg(seed);
            let mut patches = Patches::default();
            let tiles = [site, neighbours[0], neighbours[1], neighbours[2], neighbours[3]];
            let tanks: Vec<u32> = tiles.iter().enumerate().map(|(index, _)| fake_habitat(if index == 0 { scenario.below(4) == 0 } else { scenario.below(5) != 0 })).collect();
            for (&tile, &habitat) in tiles.iter().zip(&tanks) {
                patches.set(habitat_cell(tile), habitat);
            }
            for edge in 0..4 {
                patches.set(site + TILE_EDGES + edge * 4, if scenario.below(3) == 0 { 0x1234 } else { 0 });
            }
            let mut known = Vec::new();
            for (index, &tank) in tanks.iter().enumerate().skip(1) {
                match scenario.below(4) {
                    0 => {}
                    1 => save_to_memory(tank + TANK_FILTER_ID, 900 + index as u32),
                    state => {
                        let filter = allocate(0x1a8);
                        let attached_tile = if state == 2 { tiles[index] } else { tiles[0] };
                        save_to_memory(filter + FACING_TILE, attached_tile);
                        let id = 700 + index as u32;
                        save_to_memory(tank + TANK_FILTER_ID, id);
                        known.push((id, filter));
                    }
                }
            }
            *ENTITIES.lock().unwrap() = known;
            let direction = [0u32, 2, 4, 6, 0xffff_ffff, 1, 3, 100][scenario.below(8) as usize];
            let result = if use_real { real::check_can_place(site, direction) } else { unsafe { CHECK_CAN_PLACE.hooked()(site as *const u32, direction) } };
            let ids: Vec<u32> = tanks.iter().map(|&tank| word(tank + TANK_FILTER_ID)).collect();
            drop(patches);
            (result, ids)
        });
        let index = match results[0].0 {
            0xffff_ffff => 0,
            direction => 1 + (direction / 2) as usize,
        };
        outcomes[index.min(5)] += 1;
        cleared += results[0].1.iter().filter(|&&id| id == 0xffff_ffff).count() as u32;
        compare(&mut failures, &format!("checkCanPlace round {round} seed {seed:#x}"), results[0].clone(), results[1].clone());
    }
    ENTITIES.lock().unwrap().clear();
    if unsafe { crate::zttankfilter::check_can_place(0, 0) } != 0xffff_ffff {
        failures.push("checkCanPlace with no tile did not answer no direction".to_string());
    }
    drop(world_patch);
    if attached_hits == 0 || outcomes[..5].iter().any(|&count| count == 0) {
        failures.push(format!("a branch was never exercised (attached {attached_hits}, outcomes {outcomes:?}, cleared {cleared})"));
    }
    tracing::info!("{test_name}: attached={attached_hits} outcomes={outcomes:?} cleared={cleared}");
    finish_test(test_name, failures, failure_log)
}

// ---- condition, sounds, tick, bubbles and map: stages 2 and 3 --------------------------------------------------------

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use openzt_detour::generated::{
    zttankfilter::{
        ADD_BUBBLES, ADD_TO_MAP, CHARGE_UPKEEP, DECAY, FILTER, REMOVE_BUBBLES, REMOVE_FROM_MAP, SERVICE, SET_BROKEN, SET_CURRENT_ANIMATION, SET_DECAYED, SET_HEALTHY, START_APPROPRIATE_SOUND,
        START_DECAYED_SOUND, START_HEALTHY_SOUND, STOP_ALL_SOUNDS, UPDATE, UPDATE_SOUND_VOLUMES, VERIFY_BUBBLES_POSITION,
    },
};

use crate::globals::get_module_base;
use crate::reimplementation_tests::map_view_recorder::{self, MapViewCall};
use crate::util::function_at;

const POSITION: u32 = 0x114;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE_FIELD: u32 = 0x128;
const ROTATION: u32 = 0x12c;
const SWITCHED_OFF: u32 = 0x190;
const FILTER_TIMER: u32 = 0x164;
const DECAY_TIMER: u32 = 0x160;
const DATE_TIMER: u32 = 0x18c;
const BUBBLES_ID: u32 = 0x1a0;
const BUBBLES_TIMER: u32 = 0x1a4;
const PURCHASE_DATE: u32 = 0x178;
const AGE_MONTHS: u32 = 0x188;
const VIRTUAL_POSITION: u32 = 0xb4;
const SOUND_MGR_RVA: u32 = 0x0023_80a8;
const APP_RVA: u32 = 0x0023_8148;
const APP_LOAD_IN_PROGRESS: u32 = 0x441;
const SOUND_ROLES: [(u32, &str); 2] = [(0x194, "healthy"), (0x198, "decayed")];

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn health_sweep(starting: i32, decayed: i32) -> [i32; 10] {
    [i32::MIN, -1, 0, 1, decayed.wrapping_sub(1), decayed, decayed.wrapping_add(1), starting, starting.wrapping_add(1), i32::MAX]
}

fn live_types() -> Vec<u32> {
    types_with_vtable(TANK_FILTER_TYPE_VTABLE).into_iter().take(MAX_TYPES).collect()
}

/// The types the scenario-heavy tests cover: their fixtures are never freed, and the whole battery shares one 32-bit
/// address space.
fn heavy_types() -> Vec<u32> {
    live_types().into_iter().take(2).collect()
}

/// A filter built by the real constructor with the type's real sounds dropped (the sound tests script their own).
fn bare_filter(entity_type: u32) -> u32 {
    let entity = allocate(ZTTANKFILTER_SIZE);
    real::constructor(entity, entity_type);
    for field in SOUND_FIELDS {
        let existing = word(entity + field);
        if existing != 0 {
            real_sound_delete(existing);
        }
        save_to_memory(entity + field, 0u32);
    }
    entity
}

fn destroy_filter(entity: u32) {
    real::destructor(entity);
}

// ---- condition ------------------------------------------------------------------------------------------------------

const CONDITION_OPS: [&str; 6] = ["setCurrentAnimation", "setHealthy", "setDecayed", "setBroken", "service", "decay"];

fn condition_op(op: usize, use_real: bool, entity: u32) {
    let this = entity as *const u32;
    unsafe {
        match (op, use_real) {
            (0, true) => real::set_current_animation(entity),
            (0, false) => SET_CURRENT_ANIMATION.hooked()(this),
            (1, true) => real::set_healthy(entity),
            (1, false) => SET_HEALTHY.hooked()(this),
            (2, true) => real::set_decayed(entity),
            (2, false) => SET_DECAYED.hooked()(this),
            (3, true) => real::set_broken(entity),
            (3, false) => SET_BROKEN.hooked()(this),
            (4, true) => real::service(entity),
            (4, false) => SERVICE.hooked()(this),
            (5, true) => real::decay(entity),
            (5, false) => DECAY.hooked()(this),
            _ => unreachable!(),
        }
    }
}

/// `ZTTANKFILTER_CONDITION_LIVE`: `setCurrentAnimation`, `setHealthy`, `setDecayed`, `setBroken`, `service` and `decay`
/// over a health sweep, switched on and off, with the type present and absent; the mixer, every field and the events.
pub(crate) fn run_zttankfilter_condition_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_CONDITION_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_types();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let (mut compared, mut event_runs, mut mixer_runs) = (0u32, 0usize, 0u32);
    for &entity_type in &types {
        let (starting, decayed) = (word(entity_type + TYPE_STARTING_HEALTH) as i32, word(entity_type + TYPE_DECAYED_HEALTH) as i32);
        for (op, name) in CONDITION_OPS.iter().enumerate() {
            for health in health_sweep(starting, decayed) {
                for (off, null_type) in [(false, false), (true, false), (false, true)] {
                    let results = [true, false].map(|use_real| {
                        let entity = bare_filter(entity_type);
                        save_to_memory(entity, event_vtable());
                        save_to_memory(entity + HEALTH, health as u32);
                        save_to_memory(entity + SWITCHED_OFF, u8::from(off));
                        if null_type {
                            save_to_memory(entity + ENTITY_TYPE_FIELD, 0u32);
                        }
                        take_events();
                        condition_op(op, use_real, entity);
                        let observed = (scalars(entity), observe(entity), take_events());
                        if !null_type {
                            destroy_filter(entity);
                        }
                        observed
                    });
                    compared += 1;
                    event_runs += results[0].2.len();
                    mixer_runs += u32::from(!results[0].1.iter().all(Vec::is_empty));
                    compare(&mut failures, &format!("type {entity_type:#x} {name} health {health} off {off} null type {null_type}"), results[0].clone(), results[1].clone());
                }
            }
        }
    }
    if !types.is_empty() && (event_runs == 0 || mixer_runs == 0) {
        failures.push(format!("a branch was never exercised (events {event_runs}, mixers {mixer_runs})"));
    }
    tracing::info!("{test_name}: types={} compared={compared} events={event_runs} mixers={mixer_runs}", types.len());
    finish_test(test_name, failures, failure_log)
}

// ---- sounds ---------------------------------------------------------------------------------------------------------

static SOUND_OPS: Mutex<Vec<(u32, &'static str, u32)>> = Mutex::new(Vec::new());
/// `(sound, valid, playing)`.
static SOUND_FLAGS: Mutex<Vec<(u32, bool, bool)>> = Mutex::new(Vec::new());
static ACQUIRE_LOADS: AtomicBool = AtomicBool::new(true);

fn sound_op(sound: u32, op: &'static str, arg: u32) {
    SOUND_OPS.lock().unwrap().push((sound, op, arg));
}

fn sound_flag(sound: u32, which: usize) -> bool {
    SOUND_FLAGS.lock().unwrap().iter().find(|entry| entry.0 == sound).is_some_and(|entry| if which == 0 { entry.1 } else { entry.2 })
}

fn set_sound_flag(sound: u32, which: usize, value: bool) {
    if let Some(entry) = SOUND_FLAGS.lock().unwrap().iter_mut().find(|entry| entry.0 == sound) {
        if which == 0 {
            entry.1 = value;
        } else {
            entry.2 = value;
        }
    }
}

extern "thiscall" fn script_valid(this: u32) -> u32 {
    sound_op(this, "valid", 0);
    0xdead_be00 | u32::from(sound_flag(this, 0))
}
extern "thiscall" fn script_playing(this: u32) -> u32 {
    sound_op(this, "isPlaying", 0);
    0xdead_be00 | u32::from(sound_flag(this, 1))
}
extern "thiscall" fn script_stop(this: u32) {
    sound_op(this, "stop", 0);
    set_sound_flag(this, 1, false);
}
extern "thiscall" fn script_set_attenuation(this: u32, value: u32) {
    sound_op(this, "setAttenuation", value);
}
extern "thiscall" fn script_set_volume(this: u32, value: u32) {
    sound_op(this, "setVolume", value);
}
extern "thiscall" fn script_play_at(this: u32, position: u32) {
    sound_op(this, "playAt", position);
    set_sound_flag(this, 1, true);
}
extern "thiscall" fn script_update_position(this: u32, position: u32) {
    sound_op(this, "updatePosition", position);
}
extern "thiscall" fn script_acquire(_manager: u32, sound: u32, name: u32) {
    sound_op(sound, "acquire", name);
    if ACQUIRE_LOADS.load(Ordering::SeqCst) {
        set_sound_flag(sound, 0, true);
    }
}

fn script_sound() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let table = *TABLE.get_or_init(|| {
        let mut words = vec![0u32; 0x20];
        words[0] = fake_sound_delete as *const () as u32;
        for (offset, function) in [
            (0x14u32, script_valid as *const ()),
            (0x30, script_update_position as *const ()),
            (0x34, script_play_at as *const ()),
            (0x40, script_set_volume as *const ()),
            (0x48, script_set_attenuation as *const ()),
            (0x50, script_playing as *const ()),
            (0x60, script_stop as *const ()),
        ] {
            words[(offset / 4) as usize] = function as u32;
        }
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    });
    Box::leak({ let mut o = Box::new([0u32; vanilla::DX8_SOUND / 4]); o[0] = table; o }).as_ptr() as u32
}

fn script_manager() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let table = *TABLE.get_or_init(|| {
        let mut words = vec![0u32; 0x10];
        words[0x10 / 4 - 0] = script_acquire as *const () as u32;
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    });
    Box::leak({ let mut o = Box::new([0u32; vanilla::DX_SND_MGR / 4]); o[0] = table; o }).as_ptr() as u32
}

const SOUND_OPS_COUNT: usize = 5;
const SOUND_OP_NAMES: [&str; SOUND_OPS_COUNT] = ["startAppropriateSound", "startHealthySound", "startDecayedSound", "stopAllSounds", "updateSoundVolumes"];

fn sound_op_call(op: usize, use_real: bool, entity: u32) {
    let this = entity as *const u32;
    unsafe {
        match (op, use_real) {
            (0, true) => real::start_appropriate_sound(entity),
            (0, false) => START_APPROPRIATE_SOUND.hooked()(this),
            (1, true) => real::start_healthy_sound(entity),
            (1, false) => START_HEALTHY_SOUND.hooked()(this),
            (2, true) => real::start_decayed_sound(entity),
            (2, false) => START_DECAYED_SOUND.hooked()(this),
            (3, true) => real::stop_all_sounds(entity),
            (3, false) => STOP_ALL_SOUNDS.hooked()(this),
            (4, true) => real::update_sound_volumes(entity),
            (4, false) => UPDATE_SOUND_VOLUMES.hooked()(this),
            _ => unreachable!(),
        }
    }
}

type SoundRun = (Vec<(&'static str, &'static str, u32)>, Vec<(bool, bool)>, u32);

fn sound_scenario(entity_type: u32, seed: u32, op: usize, use_real: bool) -> SoundRun {
    let mut rng = Lcg(seed);
    let (starting, decayed) = (word(entity_type + TYPE_STARTING_HEALTH) as i32, word(entity_type + TYPE_DECAYED_HEALTH) as i32);
    let health = health_sweep(starting, decayed)[rng.below(10) as usize];
    let off = rng.below(4) == 0;
    let setups: Vec<(bool, bool, bool)> = (0..2).map(|_| (rng.below(5) != 0, rng.below(2) == 0, rng.below(2) == 0)).collect();
    let manager_present = rng.below(5) != 0;
    ACQUIRE_LOADS.store(rng.below(4) != 0, Ordering::SeqCst);

    let entity = bare_filter(entity_type);
    save_to_memory(entity + HEALTH, health as u32);
    save_to_memory(entity + SWITCHED_OFF, u8::from(off));
    let mut flags = Vec::new();
    let mut sounds = [0u32; 2];
    for (index, &(present, valid, playing)) in setups.iter().enumerate() {
        if present {
            let sound = script_sound();
            sounds[index] = sound;
            flags.push((sound, valid, playing));
            save_to_memory(entity + SOUND_ROLES[index].0, sound);
        }
    }
    *SOUND_FLAGS.lock().unwrap() = flags;
    let mut patches = Patches::default();
    patches.set(base() + SOUND_MGR_RVA, if manager_present { script_manager() } else { 0 });
    SOUND_OPS.lock().unwrap().clear();
    sound_op_call(op, use_real, entity);
    drop(patches);
    let log = std::mem::take(&mut *SOUND_OPS.lock().unwrap())
        .into_iter()
        .map(|(sound, operation, arg)| {
            let role = if sound == sounds[0] { "healthy" } else { "decayed" };
            (role, operation, if arg == entity + VIRTUAL_POSITION { 1 } else { arg })
        })
        .collect();
    let states = sounds.iter().map(|&sound| (sound != 0 && sound_flag(sound, 0), sound != 0 && sound_flag(sound, 1))).collect();
    for field in SOUND_FIELDS {
        save_to_memory(entity + field, 0u32);
    }
    destroy_filter(entity);
    (log, states, word(entity + HEALTH))
}

/// `ZTTANKFILTER_SOUND_LIVE`: the five sound functions over scripted sounds and a scripted sound manager.
pub(crate) fn run_zttankfilter_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_SOUND_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = heavy_types();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let mut rng = Lcg(0x50_0d_f1_17);
    let (mut acquires, mut plays, mut stops, mut updates) = (0usize, 0usize, 0usize, 0usize);
    for &entity_type in &types {
        for round in 0..150 {
            let seed = rng.next();
            for op in 0..SOUND_OPS_COUNT {
                let results = [true, false].map(|use_real| sound_scenario(entity_type, seed, op, use_real));
                let count = |name: &str| results[0].0.iter().filter(|entry| entry.1 == name).count();
                acquires += count("acquire");
                plays += count("playAt");
                stops += count("stop");
                updates += count("updatePosition");
                compare(&mut failures, &format!("type {entity_type:#x} {} round {round} seed {seed:#x}", SOUND_OP_NAMES[op]), results[0].clone(), results[1].clone());
            }
        }
    }
    if !types.is_empty() && (acquires == 0 || plays == 0 || stops == 0 || updates == 0) {
        failures.push(format!("a branch was never exercised (acquires {acquires}, plays {plays}, stops {stops}, updates {updates})"));
    }
    tracing::info!("{test_name}: types={} acquires={acquires} plays={plays} stops={stops} updates={updates}", types.len());
    finish_test(test_name, failures, failure_log)
}

// ---- tick, upkeep and bubbles fixtures --------------------------------------------------------------------------------

static REAL_GET_ENTITY_SLOT: AtomicU32 = AtomicU32::new(0);
static SCRIPTED_ENTITIES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
/// `(entity, flags)` of every `setIsRemoved`.
static REMOVED: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());
static UPDATE_CALLS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
static MAP_CALLS: Mutex<Vec<(&'static str, u32, u32)>> = Mutex::new(Vec::new());
/// Entities `addTransient` was handed.
static TRANSIENTS: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn world_get_entity(this: u32, id: u32, flag: u32) -> u32 {
    if let Some(&(_, entity)) = SCRIPTED_ENTITIES.lock().unwrap().iter().find(|&&(known, _)| known == id) {
        return entity;
    }
    let real: extern "thiscall" fn(u32, u32, u32) -> u32 = unsafe { function_at(REAL_GET_ENTITY_SLOT.load(Ordering::SeqCst)) };
    real(this, id, flag)
}

extern "thiscall" fn world_add_transient(_this: u32, entity: u32, tile: u32) -> u32 {
    TRANSIENTS.lock().unwrap().push((entity, tile));
    let id = word(entity + ENTITY_ID);
    SCRIPTED_ENTITIES.lock().unwrap().push((id, entity));
    0xdead_be01
}

extern "thiscall" fn script_set_is_removed(this: u32, flag: u32, second: u32) {
    REMOVED.lock().unwrap().push((this, flag & 0xff, second & 0xff));
}

fn tick_vtable(entity: u32) -> u32 {
    scripted_vtable(entity, 78, &[(0, fake_send_event as *const () as u32), (0xa8, script_set_is_removed as *const () as u32)])
}

fn update_hook(entity: u32, step: u32) -> bool {
    UPDATE_CALLS.lock().unwrap().push((entity, step));
    true
}

fn add_to_map_hook(entity: u32) -> Option<bool> {
    MAP_CALLS.lock().unwrap().push(("addToMap", entity, 0));
    Some(true)
}

fn remove_from_map_hook(entity: u32, keep: bool) -> bool {
    MAP_CALLS.lock().unwrap().push(("removeFromMap", entity, u32::from(keep)));
    true
}

struct Hooks;

impl Hooks {
    fn install() -> Hooks {
        use crate::ztscenery::live_support::intercept;
        *intercept::UPDATE.lock().unwrap() = Some(update_hook);
        *intercept::ADD_TO_MAP.lock().unwrap() = Some(add_to_map_hook);
        *intercept::REMOVE_FROM_MAP.lock().unwrap() = Some(remove_from_map_hook);
        Hooks
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        use crate::ztscenery::live_support::intercept;
        *intercept::UPDATE.lock().unwrap() = None;
        *intercept::ADD_TO_MAP.lock().unwrap() = None;
        *intercept::REMOVE_FROM_MAP.lock().unwrap() = None;
    }
}

/// Patches the world's `getEntity` and `addTransient` for the life of the value.
struct ScriptedWorld {
    _patches: Patches,
}

impl ScriptedWorld {
    fn new() -> ScriptedWorld {
        let world = world_manager();
        let original_vtable = word(world);
        REAL_GET_ENTITY_SLOT.store(word(original_vtable + 0x24), Ordering::SeqCst);
        let mut patches = Patches::default();
        patches.set(world, scripted_vtable(world, 40, &[(0x24, world_get_entity as *const () as u32), (0x30, world_add_transient as *const () as u32)]));
        SCRIPTED_ENTITIES.lock().unwrap().clear();
        TRANSIENTS.lock().unwrap().clear();
        ScriptedWorld { _patches: patches }
    }
}

/// `scalars` without the vtable word, which each scripted vtable makes different.
fn state_words(entity: u32) -> Vec<u32> {
    scalars(entity).split_off(1)
}

/// `observe` without the vtable word.
fn observe_state(entity: u32) -> Vec<Vec<u32>> {
    let mut observed = observe(entity);
    observed[0].remove(0);
    observed
}

fn clear_logs() {
    REMOVED.lock().unwrap().clear();
    UPDATE_CALLS.lock().unwrap().clear();
    MAP_CALLS.lock().unwrap().clear();
    take_events();
}

/// A block standing in for a habitat or entity: `0x200` bytes of zero, the given vtable.
fn scripted_block(vtable: u32) -> u32 {
    let block = allocate(0x200);
    for offset in (4..0x200).step_by(4) {
        save_to_memory(block + offset, 0u32);
    }
    save_to_memory(block, vtable);
    block
}

fn centre_of(tile: u32) -> [i32; 3] {
    [word(tile + TILE_X) as i32 * 64 + 32, word(tile + TILE_Y) as i32 * 64 + 32, -100_000]
}

fn place_at(entity: u32, tile: u32, rotation: u32) {
    for (index, value) in centre_of(tile).into_iter().enumerate() {
        save_to_memory(entity + POSITION + index as u32 * 4, value as u32);
    }
    save_to_memory(entity + ROTATION, rotation);
}

fn game_date_words() -> [u32; 2] {
    let manager = globals().ztgamemgr_ptr() as u32;
    let mut out = [0u32; 2];
    let stamp = unsafe { openzt_detour::generated::ztgamemgr::GET_DATE.hooked()(manager as *const u32, out.as_mut_ptr() as *const _) } as u32;
    [word(stamp), word(stamp + 4)]
}

// ---- update ---------------------------------------------------------------------------------------------------------

const TANK_WATER_LEVEL: u32 = 0x188;

type UpdateRun = (Vec<u32>, Vec<Vec<u32>>, Vec<(u32, u32)>, Vec<(u32, u32, u32)>, Vec<u32>, Vec<(u32, u32)>, Vec<Vec<u32>>);

/// The map view calls of one run with the entity under test written as `1`.
fn normalised_map_view_calls(calls: Vec<MapViewCall>, entity: u32) -> Vec<Vec<u32>> {
    calls
        .into_iter()
        .map(|call| match call {
            MapViewCall::GetMapView => vec![0],
            MapViewCall::PrepareToDelete { entity: who } => vec![1, u32::from(who == entity)],
            MapViewCall::Undo { mut args, label, spare } => {
                args[1] = u32::from(args[1] == entity);
                args.extend(label.into_iter().map(u32::from));
                args.push(spare);
                [vec![2], args].concat()
            }
        })
        .collect()
}

fn update_scenario(map: u32, site: u32, neighbours: [u32; 4], entity_type: u32, seed: u32, use_real: bool) -> UpdateRun {
    let mut rng = Lcg(seed);
    let (starting, decayed) = (word(entity_type + TYPE_STARTING_HEALTH) as i32, word(entity_type + TYPE_DECAYED_HEALTH) as i32);
    let tiles = [site, neighbours[0], neighbours[1], neighbours[2], neighbours[3]];
    let own_id = 600u32;
    let mut patches = Patches::default();
    let habitats: Vec<u32> = tiles
        .iter()
        .enumerate()
        .map(|(index, &tile)| {
            let is_tank = if index == 0 { rng.below(6) == 0 } else { rng.below(10) < 7 };
            let habitat = scripted_block(habitat_vtable(is_tank));
            save_to_memory(habitat + TANK_FILTER_ID, 0xffff_ffffu32);
            save_to_memory(habitat + TANK_WATER_LEVEL, [0u32, 3][rng.below(2) as usize]);
            patches.set(habitat_cell(tile), habitat);
            habitat
        })
        .collect();

    let entity = bare_filter(entity_type);
    save_to_memory(entity, tick_vtable(entity));
    save_to_memory(entity + ENTITY_ID, own_id);
    let rotation = [0u32, 2, 4, 6][rng.below(4) as usize];
    place_at(entity, site, rotation);
    let facing = match rng.below(4) {
        0 => 0,
        1 => tiles[1 + rng.below(4) as usize],
        _ => neighbours[(rotation / 2) as usize],
    };
    save_to_memory(entity + FACING_TILE, facing);
    save_to_memory(entity + HEALTH, health_sweep(starting, decayed)[rng.below(10) as usize] as u32);
    save_to_memory(entity + SWITCHED_OFF, u8::from(rng.below(3) == 0));
    save_to_memory(entity + FILTER_TIMER, 100_000u32);
    let timer = |rng: &mut Lcg| [100_000u32, 1, 40, 0xffff_fff0][rng.below(4) as usize];
    save_to_memory(entity + DECAY_TIMER, timer(&mut rng));
    save_to_memory(entity + DATE_TIMER, timer(&mut rng));
    save_to_memory(entity + BUBBLES_TIMER, [0u32, 100_000, 1, 40, 0xffff_ff00][rng.below(5) as usize]);
    let date = game_date_words();
    let ticks = ((u64::from(date[1]) << 32) | u64::from(date[0])).wrapping_sub(rng.below(400) as u64 * 864_000_000_000 + rng.below(3) as u64 * 5_000_000_000);
    save_to_memory(entity + PURCHASE_DATE, ticks as u32);
    save_to_memory(entity + PURCHASE_DATE + 4, (ticks >> 32) as u32);
    save_to_memory(entity + AGE_MONTHS, rng.below(14));
    for field in [0x168u32, 0x16c, 0x170] {
        save_to_memory(entity + field, rng.below(500));
    }

    // Other filters and a bubbles entity the world knows by id.
    let mut known = Vec::new();
    let other = bare_filter(entity_type);
    save_to_memory(other + ENTITY_ID, 700u32);
    known.push((700, other));
    for index in 1..5 {
        let id = match rng.below(6) {
            0 => continue,
            1 => own_id,
            2 => {
                save_to_memory(other + FACING_TILE, tiles[index]);
                700
            }
            3 => {
                save_to_memory(other + FACING_TILE, tiles[(index % 4) + 1]);
                700
            }
            4 => 700 + 99,
            _ => 700,
        };
        save_to_memory(habitats[index] + TANK_FILTER_ID, id);
    }
    if rng.below(3) == 0 {
        let bubbles = scripted_block(scripted_vtable(entity, 78, &[(0xa8, script_set_is_removed as *const () as u32)]));
        save_to_memory(bubbles + ENTITY_ID, 800u32);
        save_to_memory(bubbles + POSITION + 8, word(entity + POSITION + 8));
        known.push((800, bubbles));
        save_to_memory(entity + BUBBLES_ID, 800u32);
    }
    *SCRIPTED_ENTITIES.lock().unwrap() = known;
    let elapsed = [1u32, 16, 50, 1000, 4000][rng.below(5) as usize];

    clear_logs();
    map_view_recorder::begin_capture();
    if use_real {
        real::update(entity, elapsed);
    } else {
        unsafe { UPDATE.hooked()(entity as *const u32, elapsed) };
    }
    let map_view_calls = normalised_map_view_calls(map_view_recorder::end_capture(), entity);
    let _ = map;
    let observed = (
        state_words(entity),
        observe_state(entity),
        take_events(),
        REMOVED.lock().unwrap().iter().map(|&(who, a, b)| (if who == entity { 1 } else { 2 }, a, b)).collect::<Vec<_>>(),
        habitats.iter().map(|&habitat| word(habitat + TANK_FILTER_ID)).collect::<Vec<_>>(),
        UPDATE_CALLS.lock().unwrap().iter().map(|&(who, step)| (u32::from(who == entity), step)).collect::<Vec<_>>(),
        map_view_calls,
    );
    drop(patches);
    for field in SOUND_FIELDS {
        save_to_memory(entity + field, 0u32);
    }
    observed
}

/// `ZTTANKFILTER_UPDATE_FIXTURE`: `update` over scripted habitats, a scripted `getEntity` and an intercepted
/// `ZTScenery::update`: the removal paths, the claim of the tank's filter slot, the switched-off state, every timer, the
/// month count and the bubbles.
pub(crate) fn run_zttankfilter_update_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_UPDATE_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some((site, neighbours)) = find_site(map) else {
        failures.push("no site with four neighbours in the live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let types = heavy_types();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let _world = ScriptedWorld::new();
    let _hooks = Hooks::install();
    let mut rng = Lcg(0x0bd8_71c3);
    let (mut removals, mut months, mut decays, mut offs, mut claims, mut bubbles_removed, mut undos) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    for &entity_type in &types {
        for round in 0..200 {
            let seed = rng.next();
            let results = [true, false].map(|use_real| update_scenario(map, site, neighbours, entity_type, seed, use_real));
            removals += usize::from(!results[0].3.is_empty());
            undos += results[0].6.iter().filter(|call| call[0] == 2).count();
            months += usize::from(results[0].0[(AGE_MONTHS / 4 - 0x114 / 4) as usize] != 0);
            decays += results[0].2.len();
            offs += usize::from(results[0].0[(SWITCHED_OFF / 4 - 0x114 / 4) as usize] & 0xff != 0);
            claims += results[0].4.iter().filter(|&&id| id == 600).count();
            bubbles_removed += results[0].3.iter().filter(|entry| entry.0 == 2).count();
            compare(&mut failures, &format!("type {entity_type:#x} round {round} seed {seed:#x}"), results[0].clone(), results[1].clone());
        }
    }
    if !types.is_empty() && (removals == 0 || undos == 0 || decays == 0 || offs == 0 || claims == 0 || bubbles_removed == 0) {
        failures.push(format!("a branch was never exercised (removals {removals}, undos {undos}, decays {decays}, off {offs}, claims {claims}, bubbles removed {bubbles_removed})"));
    }
    tracing::info!("{test_name}: removals={removals} months={months} decays={decays} off={offs} claims={claims} bubbles removed={bubbles_removed}");
    finish_test(test_name, failures, failure_log)
}

// ---- upkeep, filter, bubbles and map -----------------------------------------------------------------------------------

const ID_COUNTER_RVA: u32 = 0x0023_8738;
const GAME_MGR_CASH: u32 = 0x0c;
const GAME_MGR_REGION: usize = 0x1154;
const TILE_EDGES_OFFSET: u32 = 0x14;
const TANK_OWNED_TILES: u32 = 0x40;
const TANK_PURITY: u32 = 0x1a8;
const TYPE_UPKEEP: u32 = 0x178;
const FILTER_BUBBLES_TYPE: u32 = 0x19c;

fn game_mgr_region() -> Vec<u8> {
    let manager = globals().ztgamemgr_ptr() as u32;
    (0..GAME_MGR_REGION as u32).map(|offset| get_from_memory::<u8>(manager + GAME_MGR_CASH + offset)).collect()
}

fn restore_game_mgr_region(bytes: &[u8]) {
    let manager = globals().ztgamemgr_ptr() as u32;
    for (offset, &byte) in bytes.iter().enumerate() {
        save_to_memory(manager + GAME_MGR_CASH + offset as u32, byte);
    }
}

fn live_tank_ptrs() -> Vec<u32> {
    let habitat_mgr = globals().zthabitatmgr();
    (0..habitat_mgr.exhibit_array().len())
        .map(|i| habitat_mgr.exhibit_array().get_ptr(i))
        .filter(|&ptr| ptr != 0 && unsafe { crate::util::ref_from_memory::<crate::zthabitatmgr::ZTHabitat>(ptr) }.is_tank())
        .collect()
}

/// The first tile a live tank owns.
fn first_owned_tile(tank: u32) -> u32 {
    let sentinel = word(tank + TANK_OWNED_TILES);
    let node = word(sentinel);
    if node == sentinel {
        0
    } else {
        word(node + 8)
    }
}

fn save_id_counter() -> u32 {
    word(base() + ID_COUNTER_RVA)
}

fn reset_id_counter(value: u32) {
    save_to_memory(base() + ID_COUNTER_RVA, value);
}

/// `ZTTANKFILTER_UPKEEP_LIVE`: `chargeUpkeep` over several upkeep amounts: the cash, the zoo status accumulators and the
/// filter's upkeep totals.
pub(crate) fn run_zttankfilter_upkeep_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_UPKEEP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_types();
    if types.is_empty() || globals().ztgamemgr_ptr() as u32 == 0 {
        failures.push("no live tank filter type or game manager".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let saved = game_mgr_region();
    let mut charged = 0u32;
    for &entity_type in &types {
        for upkeep in [0i32, 1, 350, -5, 123_456, i32::MAX] {
            let mut patches = Patches::default();
            patches.set(entity_type + TYPE_UPKEEP, upkeep as u32);
            let results = [true, false].map(|use_real| {
                restore_game_mgr_region(&saved);
                let entity = bare_filter(entity_type);
                for field in [0x168u32, 0x16c, 0x170] {
                    save_to_memory(entity + field, 1000 + field);
                }
                if use_real {
                    real::charge_upkeep(entity);
                } else {
                    unsafe { CHARGE_UPKEEP.hooked()(entity as *const u32) };
                }
                let observed = (state_words(entity), game_mgr_region());
                destroy_filter(entity);
                observed
            });
            restore_game_mgr_region(&saved);
            drop(patches);
            charged += u32::from(results[0].1 != saved);
            compare(&mut failures, &format!("type {entity_type:#x} upkeep {upkeep}"), results[0].clone(), results[1].clone());
        }
    }
    if charged == 0 {
        failures.push("no upkeep changed the game manager".to_string());
    }
    tracing::info!("{test_name}: charged={charged}");
    finish_test(test_name, failures, failure_log)
}

/// A scripted tank: the owned tile list's first tile has height `height`, and the water is at `water`.
fn scripted_tank(water: u32, height: u32) -> u32 {
    let tank = scripted_block(habitat_vtable(true));
    let (sentinel, node, tile) = (scripted_block(0), scripted_block(0), scripted_block(0));
    save_to_memory(sentinel, node);
    save_to_memory(node, sentinel);
    save_to_memory(node + 4, sentinel);
    save_to_memory(node + 8, tile);
    save_to_memory(tile + 0x3c, height);
    save_to_memory(tank + TANK_OWNED_TILES, sentinel);
    save_to_memory(tank + TANK_WATER_LEVEL, water);
    save_to_memory(tank + TANK_FILTER_ID, 0xffff_ffffu32);
    tank
}

/// A real bubbles entity from the filter's bubbles type, or `0`.
fn real_bubbles(filter: u32) -> u32 {
    let bubbles_type = word(filter + FILTER_BUBBLES_TYPE);
    if bubbles_type == 0 {
        return 0;
    }
    let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { crate::util::virtual_method(bubbles_type, 0x24) };
    unsafe { create(bubbles_type, 0) }
}

/// The words of a bubbles entity the filter decides: rotation, position and screen position.
fn bubbles_words(bubbles: u32) -> Vec<u32> {
    [ROTATION, POSITION, POSITION + 4, POSITION + 8, VIRTUAL_POSITION, VIRTUAL_POSITION + 4, VIRTUAL_POSITION + 8].iter().map(|&offset| word(bubbles + offset)).collect()
}

type BubblesRun = (Vec<u32>, Vec<Vec<u32>>, Vec<(u32, u32, u32)>, u8);

fn bubbles_scenario(site: u32, neighbours: [u32; 4], entity_type: u32, seed: u32, op: usize, use_real: bool) -> Option<BubblesRun> {
    let mut rng = Lcg(seed);
    let counter = save_id_counter();
    let mut patches = Patches::default();
    let tiles = [site, neighbours[0], neighbours[1], neighbours[2], neighbours[3]];
    let facing_index = rng.below(6) as usize;
    let facing = if facing_index == 5 { 0 } else { tiles[facing_index] };
    if facing != 0 {
        let habitat = match rng.below(4) {
            0 => scripted_block(habitat_vtable(false)),
            _ => scripted_tank([0u32, 2, 7][rng.below(3) as usize], [0u32, 3, 0x100][rng.below(3) as usize]),
        };
        patches.set(habitat_cell(facing), habitat);
    }
    let fence = scripted_block(0);
    for (index, value) in [rng.below(2) as i32 * 777, 4321, -99_999].into_iter().enumerate() {
        save_to_memory(fence + POSITION + index as u32 * 4, value as u32);
    }
    for edge in 0..4 {
        patches.set(facing.max(site) + TILE_EDGES_OFFSET + edge * 4, if facing != 0 && rng.below(2) == 0 { fence } else { 0 });
    }
    let entity = bare_filter(entity_type);
    save_to_memory(entity, tick_vtable(entity));
    save_to_memory(entity + FACING_TILE, facing);
    let rotation = [0u32, 1, 2, 3, 4, 5, 6, 7, 0xffff_ffff, 9][rng.below(10) as usize];
    place_at(entity, site, rotation);
    save_to_memory(entity + POSITION + 8, [-100_000i32, -5, 0, 40, 1_000_000][rng.below(5) as usize] as u32);
    if rng.below(8) == 0 {
        save_to_memory(entity + FILTER_BUBBLES_TYPE, 0u32);
    }
    let mut bubbles = 0;
    let mut known = Vec::new();
    let existing_id = match rng.below(4) {
        0 => 0,
        1 => 9999,
        _ => {
            bubbles = real_bubbles(entity);
            if bubbles == 0 {
                drop(patches);
                destroy_filter(entity);
                return None;
            }
            for (index, value) in [rng.below(300) as i32 - 100, rng.below(300) as i32 - 100, rng.below(200_000) as i32 - 100_000].into_iter().enumerate() {
                save_to_memory(bubbles + POSITION + index as u32 * 4, value as u32);
            }
            let id = word(bubbles + ENTITY_ID);
            known.push((id, bubbles));
            id
        }
    };
    save_to_memory(entity + BUBBLES_ID, existing_id);
    if existing_id == 0 && op == 1 {
        // `removeBubbles` of a scripted entity.
        let scripted = scripted_block(scripted_vtable(entity, 78, &[(0xa8, script_set_is_removed as *const () as u32)]));
        save_to_memory(scripted + ENTITY_ID, 4242u32);
        known.push((4242, scripted));
        save_to_memory(entity + BUBBLES_ID, 4242u32);
    }
    save_to_memory(entity + BUBBLES_TIMER, rng.below(5000));
    *SCRIPTED_ENTITIES.lock().unwrap() = known;
    TRANSIENTS.lock().unwrap().clear();
    clear_logs();
    let manager = globals().zthabitatmgr_ptr() as u32;
    save_to_memory(manager + 0x6d, 0u8);
    reset_id_counter(counter);
    let this = entity as *const u32;
    unsafe {
        match (op, use_real) {
            (0, true) => real::add_bubbles(entity),
            (0, false) => ADD_BUBBLES.hooked()(this),
            (1, true) => real::remove_bubbles(entity),
            (1, false) => REMOVE_BUBBLES.hooked()(this),
            (_, true) => real::verify_bubbles_position(entity),
            (_, false) => VERIFY_BUBBLES_POSITION.hooked()(this),
        }
    }
    let dirty = get_from_memory::<u8>(manager + 0x6d);
    let created: Vec<Vec<u32>> = TRANSIENTS.lock().unwrap().iter().map(|&(created, tile)| [vec![tile], bubbles_words(created)].concat()).collect();
    let mut observed_bubbles = created;
    if bubbles != 0 {
        observed_bubbles.push(bubbles_words(bubbles));
    }
    let removed = REMOVED.lock().unwrap().iter().map(|&(who, a, b)| (if who == entity { 1 } else { 2 }, a, b)).collect();
    let observed = (state_words(entity), observed_bubbles, removed, dirty);
    drop(patches);
    reset_id_counter(counter);
    Some(observed)
}

/// `ZTTANKFILTER_BUBBLES_FIXTURE`: `addBubbles`, `removeBubbles` and `verifyBubblesPosition` over scripted tanks and fences
/// and real bubbles entities, against a scripted `addTransient`.
pub(crate) fn run_zttankfilter_bubbles_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_BUBBLES_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some((site, neighbours)) = find_site(map) else {
        failures.push("no site with four neighbours in the live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let types = heavy_types();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let _world = ScriptedWorld::new();
    let mut rng = Lcg(0xb0bb_1e55);
    let (mut created, mut moved, mut removed, mut skipped) = (0usize, 0usize, 0usize, 0usize);
    for &entity_type in &types {
        for round in 0..150 {
            let seed = rng.next();
            for (op, name) in ["addBubbles", "removeBubbles", "verifyBubblesPosition"].into_iter().enumerate() {
                let results = [true, false].map(|use_real| bubbles_scenario(site, neighbours, entity_type, seed, op, use_real));
                let (Some(real_run), Some(port_run)) = (results[0].clone(), results[1].clone()) else {
                    skipped += 1;
                    continue;
                };
                created += usize::from(op == 0 && real_run.1.iter().any(|words| words.len() == 8));
                removed += usize::from(op == 1 && !real_run.2.is_empty());
                moved += usize::from(op == 2 && real_run.1.iter().any(|words| words[3] != 0));
                compare(&mut failures, &format!("type {entity_type:#x} {name} round {round} seed {seed:#x}"), real_run, port_run);
            }
        }
    }
    if !types.is_empty() && (created == 0 || removed == 0 || moved == 0) {
        failures.push(format!("a branch was never exercised (created {created}, removed {removed}, moved {moved}, skipped {skipped})"));
    }
    tracing::info!("{test_name}: created={created} removed={removed} moved={moved} skipped={skipped}");
    finish_test(test_name, failures, failure_log)
}

type FilterRun = (Vec<u32>, Vec<u8>, i32, Vec<Vec<u32>>);

/// `filter` against the habitat at `tile` (a live tank's first tile, a scripted non-tank, or none).
fn filter_scenario(entity_type: u32, tile: u32, health: i32, tank: Option<u32>, use_real: bool) -> FilterRun {
    let counter = save_id_counter();
    let saved = game_mgr_region();
    let purity: i32 = tank.map_or(0, |tank| word(tank + TANK_PURITY) as i32);
    let entity = bare_filter(entity_type);
    save_to_memory(entity, tick_vtable(entity));
    save_to_memory(entity + HEALTH, health as u32);
    save_to_memory(entity + FACING_TILE, tile);
    if tile != 0 {
        place_at(entity, tile, 0);
    }
    SCRIPTED_ENTITIES.lock().unwrap().clear();
    TRANSIENTS.lock().unwrap().clear();
    clear_logs();
    reset_id_counter(counter);
    if use_real {
        real::filter(entity);
    } else {
        unsafe { FILTER.hooked()(entity as *const u32) };
    }
    let created: Vec<Vec<u32>> = TRANSIENTS.lock().unwrap().iter().map(|&(created, tile)| [vec![tile], bubbles_words(created)].concat()).collect();
    let observed = (state_words(entity), game_mgr_region(), tank.map_or(0, |tank| word(tank + TANK_PURITY) as i32), created);
    restore_game_mgr_region(&saved);
    if let Some(tank) = tank {
        save_to_memory(tank + TANK_PURITY, purity as u32);
        unsafe { openzt_detour::generated::zttankexhibit::SET_WATER_PURITY.hooked()(tank as *const u32, purity) };
    }
    reset_id_counter(counter);
    destroy_filter(entity);
    observed
}

/// `ZTTANKFILTER_FILTER_LIVE`: `filter` over every health, with no facing tile, a scripted non-tank and every live tank.
pub(crate) fn run_zttankfilter_filter_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_FILTER_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_types();
    let Some(map) = world_map() else {
        failures.push("no live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some((site, _)) = find_site(map) else {
        failures.push("no site in the live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let _world = ScriptedWorld::new();
    let tanks: Vec<u32> = live_tank_ptrs().into_iter().filter(|&tank| first_owned_tile(tank) != 0).take(3).collect();
    let (mut cleaned, mut bubbles) = (0usize, 0usize);
    for &entity_type in &types {
        let (starting, decayed) = (word(entity_type + TYPE_STARTING_HEALTH) as i32, word(entity_type + TYPE_DECAYED_HEALTH) as i32);
        let mut targets: Vec<(String, u32, Option<u32>)> = vec![("no tile".to_string(), 0, None)];
        {
            let mut patches = Patches::default();
            patches.set(habitat_cell(site), scripted_block(habitat_vtable(false)));
            for health in health_sweep(starting, decayed) {
                let results = [true, false].map(|use_real| filter_scenario(entity_type, site, health, None, use_real));
                compare(&mut failures, &format!("type {entity_type:#x} non-tank health {health}"), results[0].clone(), results[1].clone());
            }
        }
        for &tank in &tanks {
            targets.push((format!("tank {tank:#x}"), first_owned_tile(tank), Some(tank)));
        }
        for (label, tile, tank) in &targets {
            for health in health_sweep(starting, decayed) {
                let results = [true, false].map(|use_real| filter_scenario(entity_type, *tile, health, *tank, use_real));
                cleaned += usize::from(results[0].2 != tank.map_or(0, |tank| word(tank + TANK_PURITY) as i32));
                bubbles += results[0].3.len();
                compare(&mut failures, &format!("type {entity_type:#x} {label} health {health}"), results[0].clone(), results[1].clone());
            }
        }
    }
    tracing::info!("{test_name}: live tanks={} cleaned={cleaned} bubbles={bubbles}", tanks.len());
    finish_test(test_name, failures, failure_log)
}

type MapRun = (Option<bool>, Vec<u32>, Vec<Vec<u32>>, Vec<u32>, Vec<(&'static str, u32, u32)>, Vec<(u32, u32, u32)>, Vec<(&'static str, &'static str, u32)>);

fn map_scenario(site: u32, neighbours: [u32; 4], entity_type: u32, seed: u32, add: bool, use_real: bool) -> MapRun {
    let mut rng = Lcg(seed);
    let tiles = [site, neighbours[0], neighbours[1], neighbours[2], neighbours[3]];
    let own_id = 600u32;
    let mut patches = Patches::default();
    let habitats: Vec<u32> = tiles
        .iter()
        .map(|&tile| {
            let habitat = scripted_block(habitat_vtable(rng.below(10) < 7));
            save_to_memory(habitat + TANK_FILTER_ID, 0xffff_ffffu32);
            patches.set(habitat_cell(tile), habitat);
            habitat
        })
        .collect();
    patches.set_byte(base() + APP_RVA + APP_LOAD_IN_PROGRESS, u8::from(rng.below(2) == 0));
    let entity = bare_filter(entity_type);
    save_to_memory(entity, tick_vtable(entity));
    save_to_memory(entity + ENTITY_ID, own_id);
    let rotation = [0u32, 2, 4, 6][rng.below(4) as usize];
    place_at(entity, site, rotation);
    let facing = if rng.below(3) == 0 { tiles[1 + rng.below(4) as usize] } else { neighbours[(rotation / 2) as usize] };
    save_to_memory(entity + FACING_TILE, if add { 0 } else { facing });
    let mut known = Vec::new();
    let other = bare_filter(entity_type);
    save_to_memory(other + ENTITY_ID, 700u32);
    known.push((700, other));
    for index in 1..5 {
        let id = match rng.below(6) {
            0 => continue,
            1 => own_id,
            2 => {
                save_to_memory(other + FACING_TILE, tiles[index]);
                700
            }
            3 => {
                save_to_memory(other + FACING_TILE, tiles[(index % 4) + 1]);
                700
            }
            4 => 799,
            _ => 700,
        };
        save_to_memory(habitats[index] + TANK_FILTER_ID, id);
    }
    if !add {
        // `removeFromMap`: scripted sounds and a scripted bubbles entity.
        let mut flags = Vec::new();
        for (field, _) in SOUND_ROLES {
            if rng.below(3) != 0 {
                let sound = script_sound();
                flags.push((sound, true, rng.below(2) == 0));
                save_to_memory(entity + field, sound);
            }
        }
        *SOUND_FLAGS.lock().unwrap() = flags;
        if rng.below(2) == 0 {
            let bubbles = scripted_block(scripted_vtable(entity, 78, &[(0xa8, script_set_is_removed as *const () as u32)]));
            save_to_memory(bubbles + ENTITY_ID, 800u32);
            known.push((800, bubbles));
            save_to_memory(entity + BUBBLES_ID, 800u32);
        }
    }
    if rng.below(8) == 0 {
        save_to_memory(entity + ENTITY_TYPE_FIELD, 0u32);
    }
    *SCRIPTED_ENTITIES.lock().unwrap() = known;
    SOUND_OPS.lock().unwrap().clear();
    clear_logs();
    let result = if add {
        Some(if use_real { real::add_to_map(entity) } else { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } })
    } else {
        if use_real {
            real::remove_from_map(entity, rng.below(2) == 0);
        } else {
            unsafe { REMOVE_FROM_MAP.hooked()(entity as *const u32, rng.below(2) == 0) };
        }
        None
    };
    let sounds: Vec<(u32, &'static str, u32)> = std::mem::take(&mut *SOUND_OPS.lock().unwrap());
    let sound_log = sounds.into_iter().map(|(sound, op, arg)| (if word(entity + 0x194) == sound { "healthy" } else { "decayed" }, op, arg)).collect();
    let observed = (
        result,
        state_words(entity),
        observe_state(entity),
        habitats.iter().map(|&habitat| word(habitat + TANK_FILTER_ID)).collect(),
        MAP_CALLS.lock().unwrap().iter().map(|&(name, who, keep)| (name, u32::from(who == entity), keep)).collect(),
        REMOVED.lock().unwrap().iter().map(|&(who, a, b)| (if who == entity { 1 } else { 2 }, a, b)).collect(),
        sound_log,
    );
    drop(patches);
    observed
}

/// `ZTTANKFILTER_MAP_FIXTURE`: `addToMap` and `removeFromMap` over scripted habitats and an intercepted `ZTScenery` map
/// entry: facing, the tank's filter slot, a tank that already has a working filter, the load flag and the sounds and
/// bubbles a removal silences.
pub(crate) fn run_zttankfilter_map_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTTANKFILTER_MAP_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some((site, neighbours)) = find_site(map) else {
        failures.push("no site with four neighbours in the live map".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let types = heavy_types();
    if types.is_empty() {
        failures.push("no live tank filter type".to_string());
    }
    let _world = ScriptedWorld::new();
    let _hooks = Hooks::install();
    let mut rng = Lcg(0x3a9_b0ca);
    let (mut refused, mut accepted, mut released, mut sounds_stopped) = (0usize, 0usize, 0usize, 0usize);
    for &entity_type in &types {
        for round in 0..150 {
            let seed = rng.next();
            for add in [true, false] {
                let results = [true, false].map(|use_real| map_scenario(site, neighbours, entity_type, seed, add, use_real));
                if add {
                    refused += usize::from(results[0].0 == Some(false));
                    accepted += usize::from(results[0].0 == Some(true));
                } else {
                    released += usize::from(results[0].3.iter().any(|&id| id == 0xffff_ffff) && results[0].1.len() > 1);
                    sounds_stopped += results[0].6.iter().filter(|entry| entry.1 == "stop").count();
                }
                compare(&mut failures, &format!("type {entity_type:#x} {} round {round} seed {seed:#x}", if add { "addToMap" } else { "removeFromMap" }), results[0].clone(), results[1].clone());
            }
        }
    }
    if !types.is_empty() && (refused == 0 || accepted == 0 || released == 0 || sounds_stopped == 0) {
        failures.push(format!("a branch was never exercised (refused {refused}, accepted {accepted}, released {released}, sounds stopped {sounds_stopped})"));
    }
    tracing::info!("{test_name}: refused={refused} accepted={accepted} released={released} sounds stopped={sounds_stopped}");
    finish_test(test_name, failures, failure_log)
}
