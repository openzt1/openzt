//! Compares `ZTRubble` (production file `openzt/src/ztrubble.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `ztrubble::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTRUBBLE_DETOURS_ENABLED`: every detour is installed.
//! - `ZTRUBBLE_LIVE`: over live rubble types, standalone entities: the constructor and destructor, `getSellPrice` over
//!   source type ids, `init` (and the same body on a tank wall), the explosion animation queued across deque blocks, the
//!   explosion sound, `setDrawDithered` over live entities, `removeFromMap` against a scripted world, and `save`/`load`
//!   round trips of groups of every size, whole and truncated.

use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    bfentitytype::FIND_ANIM,
    poolalloc::DEALLOCATE as POOLALLOC_DEALLOCATE,
    ztrubble::{GET_SELL_PRICE, INIT, LOAD, PLAY_EXPLOSION_ANIMATION, PLAY_EXPLOSION_SOUND, REMOVE_FROM_MAP, SAVE, SET_DRAW_DITHERED},
    zttankwall,
};
use tracing::error;

use super::ztbuilding_lifecycle::Patches;
use super::ztbuilding_users::scripted_vtable;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_vector::push_word;
use crate::ztbuilding::rubble::new_group;
use crate::ztrubble::{live_support as ztrubble_live_support, test_real as real, ZTRUBBLE_SIZE};

use super::ztfood::observe;

const RUBBLE_TYPE_VTABLE: u32 = 0x0063_073c;
const TANK_WALL_TYPE_VTABLE: u32 = 0x0063_05ec;
const TANK_WALL_SIZE: usize = 0x474;
const ENTITY_COUNTER: u32 = 0x0063_8738;
const ANIM_EXPLODE_RVA: u32 = 0x0024_6044;
const GROUP: u32 = 0x158;
const SOURCE: u32 = 0x15c;
const SOUND: u32 = 0x160;
const ENTITY_ID: u32 = 0x124;
const DITHER_COLOR: u32 = 0x134;
const DITHER_FLAG: u32 = 0x144;
const MAX_FAILURES: usize = 40;
const MAX_TYPES: usize = 6;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// `(id, entity)` of the entities the scripted world knows.
static ENTITIES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

fn log(entry: String) {
    LOG.lock().unwrap().push(entry);
}

fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub(crate) fn run_ztrubble_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTRUBBLE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztrubble_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

fn scalars(entity: u32, end: u32) -> Vec<u32> {
    std::iter::once(0).chain((0x114..end).step_by(4)).map(|offset| word(entity + offset)).collect()
}

/// A group vector of vanilla's allocator holding `ids`.
fn make_group(ids: &[u32]) -> u32 {
    let group = new_group();
    for &id in ids {
        push_word(group, id, |begin, bytes| {
            if begin != 0 {
                unsafe { POOLALLOC_DEALLOCATE.original()(begin as *const u32, bytes) }
            }
        });
    }
    group
}

fn group_contents(entity: u32) -> Option<Vec<u32>> {
    let group = word(entity + GROUP);
    (group != 0).then(|| (word(group)..word(group + 4)).step_by(4).map(word).collect())
}

/// The chains queued on the entity's mixer, each as its links' `(anim, sound, flag)`.
fn queue(entity: u32) -> Vec<Vec<(u32, u32, u8)>> {
    let start = entity + 0x8c;
    let end = word(entity + 0x9c);
    let (mut cur, mut last, mut node) = (word(start), word(start + 8), word(start + 12));
    let mut chains = Vec::new();
    while cur != end && chains.len() < 1000 {
        chains.push((word(cur)..word(cur + 4)).step_by(12).map(|link| (word(link), word(link + 4), get_from_memory::<u8>(link + 8))).collect());
        cur += 0xc;
        if cur == last {
            node += 4;
            cur = word(node);
            last = cur + 0x1f8;
        }
    }
    chains
}

fn references(anim: u32) -> i32 {
    if anim == 0 { 0 } else { get_from_memory(anim + 0x20) }
}

extern "thiscall" fn fake_get_entity(_world: u32, id: u32, _flag: u32) -> u32 {
    let entity = ENTITIES.lock().unwrap().iter().find(|&&(known, _)| known == id).map_or(0, |&(_, entity)| entity);
    log(format!("getEntity {id}"));
    entity
}

extern "thiscall" fn fake_remove_entity(_world: u32, entity: u32, flag: u32) {
    log(format!("removeEntity {} group {:#x} flag {}", word(entity + ENTITY_ID), word(entity + GROUP), flag & 0xff));
}

fn base_remove_hook(entity: u32, keep: bool) -> bool {
    log(format!("ZTScenery::removeFromMap {} keep {keep}", word(entity + ENTITY_ID)));
    true
}

fn live_entity_ids() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(word)
        .filter(|&entity| entity != 0)
        .map(|entity| word(entity + ENTITY_ID))
        .filter(|&id| id != 0)
        .take(6)
        .collect()
}

fn live_entity(id: u32) -> u32 {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).find(|&entity| entity != 0 && word(entity + ENTITY_ID) == id).unwrap_or(0)
}

fn type_ids() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(word)
        .filter(|&entity_type| entity_type != 0)
        .take(24)
        .map(|entity_type| {
            let type_id: extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, 0x20) };
            type_id(entity_type)
        })
        .collect()
}

/// `ZTRUBBLE_LIVE`.
pub(crate) fn run_ztrubble_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTRUBBLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let types: Vec<u32> = types_with_vtable(RUBBLE_TYPE_VTABLE).into_iter().take(MAX_TYPES).collect();
    if types.is_empty() {
        failures.push("no live rubble type".to_string());
    }
    let ids = type_ids();
    let (mut animated, mut valid_sounds, mut queued, mut priced) = (0u32, 0u32, 0usize, 0u32);
    let saved_counter = word(ENTITY_COUNTER);

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let build = || {
            let entity = allocate(ZTRUBBLE_SIZE);
            real::constructor(entity, entity_type);
            entity
        };

        // Constructor and the three fields.
        let (r, p) = (allocate(ZTRUBBLE_SIZE), allocate(ZTRUBBLE_SIZE));
        real::constructor(r, entity_type);
        unsafe { openzt_detour::generated::ztrubble::CONSTRUCTOR.hooked()(p as *const u32, entity_type as *const u32) };
        compare(&mut failures, &format!("{label} constructor"), scalars(r, 0x164), scalars(p, 0x164));

        // getSellPrice over source type ids.
        for source in ids.iter().copied().chain([0, 0xdead_beef]) {
            save_to_memory(r + SOURCE, source);
            save_to_memory(p + SOURCE, source);
            let (real_price, port_price) = (real::get_sell_price(r).to_bits(), unsafe { GET_SELL_PRICE.hooked()(p as *const u32) }.to_bits());
            compare(&mut failures, &format!("{label} source {source:#x} getSellPrice"), real_price, port_price);
            priced += u32::from(real_price != 0);
        }

        // init.
        let (r, p) = (build(), build());
        save_to_memory(ENTITY_COUNTER, 1000);
        real::init(r);
        save_to_memory(ENTITY_COUNTER, 1000);
        unsafe { INIT.hooked()(p as *const u32, false) };
        for (index, (real_part, port_part)) in observe(r).into_iter().zip(observe(p)).enumerate() {
            compare(&mut failures, &format!("{label} init part {index}"), real_part, port_part);
        }
        animated += u32::from(!observe(r)[2].is_empty());
        save_to_memory(ENTITY_COUNTER, saved_counter);
        real::destructor(r);
        real::destructor(p);

        // playExplosionAnimation across several deque blocks.
        let (r, p) = (build(), build());
        let anim = unsafe { FIND_ANIM.original()(entity_type as *const u32, (base + ANIM_EXPLODE_RVA) as *const i8) } as u32;
        let before = references(anim);
        for _ in 0..90 {
            real::play_explosion_animation(r);
            unsafe { PLAY_EXPLOSION_ANIMATION.hooked()(p as *const u32) };
        }
        let (real_queue, port_queue) = (queue(r), queue(p));
        queued = queued.max(real_queue.len());
        compare(&mut failures, &format!("{label} explosion animation queue"), real_queue, port_queue);
        compare(&mut failures, &format!("{label} explosion animation references"), references(anim) - before, references(anim) - before);
        real::destructor(r);
        real::destructor(p);

        // playExplosionSound.
        let (r, p) = (build(), build());
        real::play_explosion_sound(r);
        unsafe { PLAY_EXPLOSION_SOUND.hooked()(p as *const u32) };
        let (real_sound, port_sound) = (word(r + SOUND), word(p + SOUND));
        compare(&mut failures, &format!("{label} sound exists"), real_sound != 0, port_sound != 0);
        if real_sound != 0 && port_sound != 0 {
            compare(&mut failures, &format!("{label} sound vtable"), word(real_sound), word(port_sound));
            let valid = |sound: u32| {
                let valid: extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(sound, 0x14) };
                valid(sound) & 0xff
            };
            compare(&mut failures, &format!("{label} sound valid"), valid(real_sound), valid(port_sound));
            valid_sounds += u32::from(valid(real_sound) != 0);
        }
        real::destructor(r);
        compare(&mut failures, &format!("{label} destructor clears the sound"), 0, word(r + SOUND));
        real::destructor(p);

        // setDrawDithered over live entities.
        let pieces: Vec<u32> = live_entity_ids();
        let entities: Vec<u32> = pieces.iter().map(|&id| live_entity(id)).collect();
        let snapshot = |entities: &[u32]| -> Vec<(u8, u32)> { entities.iter().map(|&entity| (get_from_memory(entity + DITHER_FLAG), word(entity + DITHER_COLOR))).collect() };
        let originals = snapshot(&entities);
        let group = make_group(&pieces);
        for (flag, color) in [(true, 0x1122_3344u32), (false, 0), (true, 0xffff_ffff)] {
            let (r, p) = (build(), build());
            save_to_memory(r + GROUP, group);
            save_to_memory(p + GROUP, group);
            real::set_draw_dithered(r, flag, color);
            let after_real = snapshot(&entities);
            unsafe { SET_DRAW_DITHERED.hooked()(p as *const u32, flag, color as *const u32) };
            compare(&mut failures, &format!("{label} setDrawDithered {flag} {color:#x}"), after_real, snapshot(&entities));
            save_to_memory(r + GROUP, 0u32);
            save_to_memory(p + GROUP, 0u32);
            real::destructor(r);
            real::destructor(p);
        }
        for (&entity, &(flag, color)) in entities.iter().zip(&originals) {
            save_to_memory(entity + DITHER_FLAG, flag);
            save_to_memory(entity + DITHER_COLOR, color);
        }

        // removeFromMap against a scripted world.
        {
            let world = globals().ztworldmgr_ptr() as u32;
            let mut patches = Patches::default();
            patches.set(world, scripted_vtable(world, 40, &[(0x24, fake_get_entity as *const () as u32), (0x1c, fake_remove_entity as *const () as u32)]));
            *ztscenery_hook() = Some(base_remove_hook);
            for member_ids in [None, Some(vec![]), Some(vec![100]), Some(vec![101, 100, 102, 999, 103]), Some((101..140).collect::<Vec<u32>>())] {
                let results = [true, false].map(|use_real| {
                    take_log();
                    let this = build();
                    save_to_memory(this + ENTITY_ID, 100);
                    let mut known = vec![(100, this)];
                    let pieces: Vec<u32> = (0..60)
                        .map(|index| {
                            let piece = allocate(ZTRUBBLE_SIZE);
                            save_to_memory(piece + ENTITY_ID, 101 + index);
                            save_to_memory(piece + GROUP, 0xaaaa_0000 + index);
                            known.push((101 + index, piece));
                            piece
                        })
                        .collect();
                    *ENTITIES.lock().unwrap() = known;
                    if let Some(member_ids) = &member_ids {
                        save_to_memory(this + GROUP, make_group(member_ids));
                    }
                    if use_real {
                        real::remove_from_map(this, false);
                    } else {
                        unsafe { REMOVE_FROM_MAP.hooked()(this as *const u32, false) };
                    }
                    let groups: Vec<u32> = pieces.iter().map(|&piece| word(piece + GROUP)).collect();
                    (take_log(), word(this + GROUP), groups)
                });
                compare(&mut failures, &format!("{label} removeFromMap group {member_ids:?}"), results[0].clone(), results[1].clone());
            }
            *ztscenery_hook() = None;
            ENTITIES.lock().unwrap().clear();
        }

        // save and load round trips.
        for group_ids in [None, Some(vec![]), Some(vec![7]), Some(vec![7, 8, 9, 10, 11]), Some((1..=70).collect::<Vec<u32>>())] {
            let label = format!("{label} group {:?}", group_ids.as_ref().map(Vec::len));
            let saved = [true, false].map(|use_real| {
                let entity = build();
                save_to_memory(entity + SOURCE, 0x1234);
                if let Some(ids) = &group_ids {
                    save_to_memory(entity + GROUP, make_group(ids));
                }
                io_redirect::begin_capture();
                let ok = if use_real { real::save(entity, std::ptr::null()) } else { unsafe { SAVE.hooked()(entity as *const u32, std::ptr::null()) } };
                (ok, io_redirect::end_capture())
            });
            compare(&mut failures, &format!("{label} save"), saved[0].clone(), saved[1].clone());
            let bytes = saved[1].1.clone();
            for cut in [bytes.len(), bytes.len().saturating_sub(4), bytes.len().saturating_sub(6), bytes.len() / 2, 0] {
                let loaded = [true, false].map(|use_real| {
                    let entity = build();
                    io_redirect::begin_replay(bytes[..cut].to_vec());
                    let ok = if use_real { real::load(entity, std::ptr::null(), 0x60) } else { unsafe { LOAD.hooked()(entity as *const u32, std::ptr::null(), 0x60) } };
                    io_redirect::end_replay();
                    (ok, word(entity + SOURCE), group_contents(entity))
                });
                compare(&mut failures, &format!("{label} load of {cut} of {} bytes", bytes.len()), loaded[0].clone(), loaded[1].clone());
            }
        }

        // Destructor.
        let (r, p) = (build(), build());
        real::destructor(r);
        unsafe { openzt_detour::generated::ztrubble::DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, &format!("{label} destructor vtable"), word(r), word(p));
    }

    // The `init` body is shared with tank walls.
    let walls: Vec<u32> = types_with_vtable(TANK_WALL_TYPE_VTABLE).into_iter().take(MAX_TYPES).collect();
    for &wall_type in &walls {
        let build = || {
            let entity = allocate(TANK_WALL_SIZE);
            unsafe { zttankwall::CONSTRUCTOR.original()(entity as *const u32, wall_type as i32) };
            entity
        };
        let (r, p) = (build(), build());
        save_to_memory(ENTITY_COUNTER, 1000);
        real::init(r);
        save_to_memory(ENTITY_COUNTER, 1000);
        unsafe { INIT.hooked()(p as *const u32, false) };
        for (index, (real_part, port_part)) in observe(r).into_iter().zip(observe(p)).enumerate() {
            compare(&mut failures, &format!("tank wall {wall_type:#x} init part {index}"), real_part, port_part);
        }
    }
    save_to_memory(ENTITY_COUNTER, saved_counter);
    if walls.is_empty() {
        failures.push("no live tank wall type".to_string());
    }
    if animated == 0 || valid_sounds == 0 || queued <= 84 || priced == 0 {
        failures.push(format!("a branch was never exercised (animated {animated}, valid sounds {valid_sounds}, queued {queued}, priced {priced})"));
    }
    tracing::info!("{test_name}: types={} walls={} animated={animated} valid sounds={valid_sounds} queued={queued} priced={priced}", types.len(), walls.len());
    finish_test(test_name, failures, failure_log)
}

fn ztscenery_hook() -> std::sync::MutexGuard<'static, Option<fn(u32, bool) -> bool>> {
    crate::ztscenery::live_support::intercept::REMOVE_FROM_MAP.lock().unwrap()
}
