//! Compares `ZTFence` (production file `openzt/src/ztfence.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `ztfence::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTFENCE_DETOURS_ENABLED`: every detour is installed.
//! - `ZTFENCE_FAKE`: the nine queries over standalone entities with random fake fence types, with dirty bytes above the
//!   booleans `isCastClass` answers.
//! - `ZTFENCE_LIVE`: the nine queries over the live world's fences.
//! - `ZTFENCE_STATE_LIVE`: `getMWTile`, `setAnimation`, `updateAnimation`, `openGate`/`closeGate`,
//!   `dirtyHabitatEscapability` and `setHealthy` over the live world's fences, with the game RNG pinned.
//! - `ZTFENCE_MAP_FIXTURE`: `addToMap`, `removeFromMap`, `jumpTileEdge`, `morph` and `validatePosition` over standalone
//!   fences on a bare tile of the live map, comparing the raw bytes of the tiles around it.
//! - `ZTFENCE_MAP_VIEWING_AREAS_LIVE`: `addToMap` and `removeFromMap` of a fence inside a habitat mark its viewing areas
//!   for recreation.
//! - `ZTFENCE_MAP_LIVE`: `validatePosition`, `makeFence` and `makeGate` over the live world's fences.
//! - `ZTFENCE_TICK_LIVE`: `update` over the live world's fences, with the tiles around each edited in turn to reach every
//!   branch of the deterioration step.
//! - `ZTFENCE_LIFECYCLE`: constructor, `setBroken`, `initAfterLoad`, `save`, `load` and the destructor over standalone
//!   fences of every live fence type. Their vtable is a copy of `ZTFence`'s with `sendEvent` recorded instead of sent.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::io::Write;
use std::sync::Mutex;

use openzt_detour::generated::{
    bfmap::GET_NEIGHBOR_0 as MAP_GET_NEIGHBOR,
    ztfence::{
        CAN_DETERIORATE, CLOSE_GATE, CONSTRUCTOR, DESTRUCTOR_0, DIRTY_HABITAT_ESCAPABILITY, GET_DETERIORATION, GET_DOES_NOT_DETERIORATE, GET_ESTHETIC_BONUS, GET_HEIGHT, GET_MWTILE, GET_SELL_PRICE,
        ADD_TO_MAP, HAS_EDGE_NEIGHBOR, IS_ELECTRIFIED, IS_WORTH_FIXING, JUMP_TILE_EDGE, LOAD, MAKE_FENCE, MAKE_GATE, MORPH, OPEN_GATE, REMOVE_FROM_MAP, SAVE, SET_ANIMATION, SET_BROKEN, SET_HEALTHY, UPDATE,
        UPDATE_ANIMATION, VALIDATE_POSITION,
    },
};
use tracing::error;

use crate::bfentity::geometry::{get_tile, world_map};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::zthabitat::viewing_areas;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::ztfence::{live_support as ztfence_live_support, test_real as real, VTABLE_ZTFENCE, ZTFENCE_SIZE};
use crate::ztscenery::habitat_at;
use crate::ztmegatilemgr::entity_type_matches;

const FENCE_TAG_RVA: u32 = 0x0023_8660;
const GAME_RNG: u32 = 0x0063_8060;
const ID_COUNTER: u32 = 0x0063_8738;
const MAX_FAILURES: usize = 40;
/// A byte of the fake type that `isCastClass` answers.
const FAKE_CAST_RESULT: u32 = 0x1f0;

pub(crate) fn run_ztfence_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztfence_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

/// Answers the byte at type `+0x1f0`, with dirty upper bytes.
extern "thiscall" fn fake_is_cast_class(this: u32, _tag: u32) -> u32 {
    0xabcd_ef00 | get_from_memory::<u8>(this + FAKE_CAST_RESULT) as u32
}

extern "thiscall" fn fake_purchase_cost(this: u32) -> f32 {
    get_from_memory::<f32>(this + 0x1f4)
}

/// The type's virtual `+0x30`, which `isZooGate` searches through: no name list.
extern "thiscall" fn fake_no_gate_list(_this: u32) -> u32 {
    0
}

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }
}

/// A fake fence entity with a random type. The buffers are leaked.
fn make_random_fence(rng: &mut Lcg, cast_ok: bool) -> u32 {
    let mut type_vtable = vec![0u32; 0x80];
    type_vtable[0x1c / 4] = fake_is_cast_class as *const () as usize as u32;
    type_vtable[0x30 / 4] = fake_no_gate_list as *const () as usize as u32;
    type_vtable[0xa4 / 4] = fake_purchase_cost as *const () as usize as u32;
    let type_vtable = Box::leak(type_vtable.into_boxed_slice());
    let fence_type = FakeObject::<class::AnyEntityType>::new().leak();
    save_to_memory(fence_type, type_vtable.as_ptr() as u32);
    save_to_memory(fence_type + FAKE_CAST_RESULT, cast_ok as u8);
    save_to_memory(fence_type + 0x1f4, [0.0f32, 12.5, 480.25][(rng.next() % 3) as usize]);
    save_to_memory(fence_type + 0x64, [0i32, 5, 50][(rng.next() % 3) as usize]);
    save_to_memory(fence_type + 0x16c, [1i32, 10, 500][(rng.next() % 3) as usize]);
    save_to_memory(fence_type + 0x170, [0i32, 3, 100][(rng.next() % 3) as usize]);
    for offset in [0x190u32, 0x191, 0x192, 0x193, 0x197, 0x198] {
        save_to_memory(fence_type + offset, (rng.next() % 3 == 0) as u8);
    }
    let fence = Box::leak(vec![0u8; ZTFENCE_SIZE].into_boxed_slice()).as_mut_ptr() as u32;
    save_to_memory(fence + 0x128, fence_type);
    save_to_memory(fence + 0x160, [-2i32, 0, 1, 3, 4, 50, 100, 500, 501][(rng.next() % 9) as usize]);
    save_to_memory(fence + 0x164, (rng.next() % 3 == 0) as u8);
    fence
}

fn compare_queries(failures: &mut Vec<String>, label: &str, fence: u32, with_cast_dependent: bool) {
    let this = fence as *const u32;
    compare(failures, &format!("{label} getHeight"), real::get_height(fence), unsafe { GET_HEIGHT.hooked()(this) });
    if !with_cast_dependent {
        return;
    }
    compare(failures, &format!("{label} getSellPrice"), real::get_sell_price(fence).to_bits(), unsafe { GET_SELL_PRICE.hooked()(this) }.to_bits());
    compare(failures, &format!("{label} getDeterioration"), real::get_deterioration(fence), unsafe { GET_DETERIORATION.hooked()(this as *const std::ffi::c_void) });
    compare(failures, &format!("{label} getDoesNotDeteriorate"), real::get_does_not_deteriorate(fence), unsafe { GET_DOES_NOT_DETERIORATE.hooked()(fence as *const u32) });
    compare(failures, &format!("{label} canDeteriorate"), real::can_deteriorate(fence), unsafe { CAN_DETERIORATE.hooked()(this) });
    compare(failures, &format!("{label} isWorthFixing"), real::is_worth_fixing(fence), unsafe { IS_WORTH_FIXING.hooked()(this) });
    compare(failures, &format!("{label} isElectrified"), real::is_electrified(fence), unsafe { IS_ELECTRIFIED.hooked()(this as *const std::ffi::c_void) });
}

/// `ZTFENCE_FAKE`.
pub(crate) fn run_ztfence_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let mut rng = Lcg(0x5eed_f00d);
    for case in 0..400 {
        // A type that is not a fence type: only `getHeight` is defined in vanilla.
        let cast_ok = case % 8 != 0;
        let fence = make_random_fence(&mut rng, cast_ok);
        compare_queries(&mut failures, &format!("case {case}"), fence, cast_ok);
    }
    // No type at all: `getHeight` answers `1`.
    let typeless = Box::leak(vec![0u8; ZTFENCE_SIZE].into_boxed_slice()).as_mut_ptr() as u32;
    compare(&mut failures, "typeless getHeight", real::get_height(typeless), unsafe { GET_HEIGHT.hooked()(typeless as *const u32) });
    finish_test(test_name, failures, failure_log)
}

fn world_fences() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0 && unsafe { entity_type_matches(entity, FENCE_TAG_RVA) })
        .collect()
}

/// `ZTFENCE_LIVE`.
pub(crate) fn run_ztfence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let fences = world_fences();
    if fences.is_empty() {
        failures.push("no live fences".to_string());
    }
    let _ = get_module_base("zoo.exe");
    let (mut broken, mut electrified, mut worth_fixing, mut neighbours, mut deteriorating) = (0, 0, 0, 0, 0);
    for fence in fences.into_iter().take(2000) {
        let label = format!("fence {fence:#x}");
        compare_queries(&mut failures, &label, fence, true);
        for category in [0x251f, 0x2520, 0x2521, 0x2522, 0, 1, 0x2523] {
            compare(&mut failures, &format!("{label} getEstheticBonus {category:#x}"), real::get_esthetic_bonus(fence, category), unsafe { GET_ESTHETIC_BONUS.hooked()(fence as *const u32, category) } as usize as i32);
        }
        let real_neighbour = real::has_edge_neighbor(fence);
        compare(&mut failures, &format!("{label} hasEdgeNeighbor"), real_neighbour, unsafe { HAS_EDGE_NEIGHBOR.hooked()(fence as *const std::ffi::c_void) });
        broken += usize::from(get_from_memory::<u8>(fence + 0x164) != 0);
        electrified += usize::from(real::is_electrified(fence));
        worth_fixing += usize::from(real::is_worth_fixing(fence));
        deteriorating += usize::from(real::can_deteriorate(fence));
        neighbours += usize::from(real_neighbour);
    }
    tracing::info!("{test_name}: broken={broken} electrified={electrified} worthFixing={worth_fixing} deteriorating={deteriorating} edgeNeighbours={neighbours}");
    finish_test(test_name, failures, failure_log)
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn is_gate(entity: u32) -> bool {
    let entity_type = word(entity + 0x128);
    entity_type != 0 && {
        let (begin, end) = (word(entity_type + 0xa4), word(entity_type + 0xa8));
        begin != 0 && end != begin && get_from_memory::<u8>(begin) == b'g'
    }
}

/// Everything a fence method can change: the entity's scalars and mixer (as `ztfood::observe` reads them), the fence's
/// own fields, the mixer's end-of-animation and stop-at-end flags, and the game RNG.
fn observe_fence(entity: u32) -> Vec<Vec<u32>> {
    let mut parts = super::ztfood::observe(entity);
    parts.push((0x158..0x178).step_by(4).map(|offset| word(entity + offset)).collect());
    parts.push(vec![word(GAME_RNG), u32::from(get_from_memory::<u8>(entity + 0xd5)), u32::from(get_from_memory::<u8>(entity + 0x146))]);
    parts
}

fn compare_parts(failures: &mut Vec<String>, label: &str, real_parts: Vec<Vec<u32>>, port_parts: Vec<Vec<u32>>) {
    for (index, (real_part, port_part)) in real_parts.into_iter().zip(port_parts).enumerate() {
        compare(failures, &format!("{label} part {index}"), real_part, port_part);
    }
}

fn call_slot(this: u32, offset: u32, argument: u32) {
    let slot: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(this, offset) };
    unsafe { slot(this, argument) };
}

/// Runs `real_call` then `port_call` from the same RNG seed, comparing everything `observe_fence` reads after each.
fn compare_call(failures: &mut Vec<String>, label: &str, entity: u32, seed: u32, real_call: impl FnOnce(), port_call: impl FnOnce()) {
    save_to_memory(GAME_RNG, seed);
    real_call();
    let real_parts = observe_fence(entity);
    save_to_memory(GAME_RNG, seed);
    port_call();
    compare_parts(failures, label, real_parts, observe_fence(entity));
}

/// `ZTFENCE_STATE_LIVE`.
pub(crate) fn run_ztfence_state_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_STATE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let fences = world_fences();
    if fences.is_empty() {
        failures.push("no live fences".to_string());
    }
    let world = globals().ztworldmgr();
    let others: Vec<u32> = (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && word(entity + 0x128) != 0 && !fences.contains(&entity))
        .take(3)
        .collect();
    let (mut gates, mut worn, mut dirtied, mut tiles) = (0, 0, 0, std::collections::BTreeSet::new());
    let saved_seed = word(GAME_RNG);

    for (index, fence) in fences.iter().copied().enumerate() {
        let gate = is_gate(fence);
        if index >= 250 && !gate {
            continue;
        }
        let label = format!("fence {fence:#x}");
        let this = fence as *const u32;
        let seed = 0x2468_ace1 ^ fence;
        gates += usize::from(gate);
        worn += usize::from(real::is_worth_fixing(fence));
        let original: Vec<u32> = (0x158..0x178).step_by(4).map(|offset| word(fence + offset)).collect();

        for maint in std::iter::once(0).chain(others.iter().copied()) {
            let (real_tile, port_tile) = (real::get_mw_tile(fence, maint), unsafe { GET_MWTILE.hooked()(this, maint as i32) } as usize as u32);
            compare(&mut failures, &format!("{label} getMWTile maint {maint:#x}"), real_tile, port_tile);
            tiles.insert(real_tile);
        }

        for flag in [0u8, 1] {
            compare_call(&mut failures, &format!("{label} setAnimation flag {flag}"), fence, seed, || real::set_animation(fence, flag, 0), || unsafe { SET_ANIMATION.hooked()(this, flag, 0) });
        }

        // Habitats around the fence: the dirty byte each call leaves.
        if let (Some(map), tile @ 1..) = (world_map(), unsafe { get_tile(fence) }) {
            let mut habitats = vec![habitat_at(tile)];
            habitats.extend([0u32, 2, 4, 6].into_iter().map(|rotation| habitat_at(unsafe { MAP_GET_NEIGHBOR.hooked()(map as *const u32, tile as *const u32, rotation) })));
            habitats.retain(|&habitat| habitat != 0);
            habitats.sort_unstable();
            habitats.dedup();
            let dirty_bytes = |habitats: &[u32]| -> Vec<u8> { habitats.iter().map(|&habitat| get_from_memory::<u8>(habitat + 0x30)).collect() };
            let before = dirty_bytes(&habitats);
            let set_all = |value: u8| habitats.iter().for_each(|&habitat| save_to_memory(habitat + 0x30, value));
            for broken in [0u8, 1] {
                save_to_memory(fence + 0x164, broken);
                set_all(0);
                real::dirty_habitat_escapability(fence);
                let real_dirty = dirty_bytes(&habitats);
                set_all(0);
                unsafe { DIRTY_HABITAT_ESCAPABILITY.hooked()(this) };
                let port_dirty = dirty_bytes(&habitats);
                compare(&mut failures, &format!("{label} dirtyHabitatEscapability broken {broken}"), real_dirty.clone(), port_dirty);
                dirtied += usize::from(real_dirty.contains(&1));
            }
            for (&habitat, &byte) in habitats.iter().zip(&before) {
                save_to_memory(habitat + 0x30, byte);
            }
        }
        for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
            save_to_memory(fence + offset, value);
        }

        compare_call(&mut failures, &format!("{label} setHealthy"), fence, seed, || real::set_healthy(fence), || unsafe { SET_HEALTHY.hooked()(this) });

        if gate {
            compare_call(&mut failures, &format!("{label} openGate"), fence, seed, || real::open_gate(fence), || unsafe { OPEN_GATE.hooked()(fence as *const std::ffi::c_void) });
            compare_call(&mut failures, &format!("{label} closeGate"), fence, seed, || real::close_gate(fence), || unsafe { CLOSE_GATE.hooked()(fence as *const std::ffi::c_void) });
        }
        // `updateAnimation` over every gate state, with a step long enough to reach the end of the animation.
        for (open, animating) in [(0u8, 0u8), (0, 1), (1, 1), (1, 0)] {
            for step in [0u32, 33, 5_000_000] {
                let establish = || {
                    save_to_memory(fence + 0x158, open);
                    save_to_memory(fence + 0x159, animating);
                    save_to_memory(fence + 0xd5, 0u8);
                    real::set_animation(fence, open, 0);
                };
                save_to_memory(GAME_RNG, seed);
                establish();
                real::update_animation(fence, step);
                let real_parts = observe_fence(fence);
                save_to_memory(GAME_RNG, seed);
                establish();
                unsafe { UPDATE_ANIMATION.hooked()(this, step) };
                compare_parts(&mut failures, &format!("{label} updateAnimation open {open} animating {animating} step {step}"), real_parts, observe_fence(fence));
            }
        }

        for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
            save_to_memory(fence + offset, value);
        }
        call_slot(fence, 0x84, 1);
    }
    save_to_memory(GAME_RNG, saved_seed);
    if gates == 0 {
        failures.push("no live gate: openGate, closeGate and updateAnimation's gate path went untested".to_string());
    }
    tracing::info!("{test_name}: gates={gates} worthFixing={worn} dirtied={dirtied} mwTiles={}", tiles.len());
    finish_test(test_name, failures, failure_log)
}

/// The `sendEvent` calls the fake vtable received: `(this, kind, tile)`.
static EVENTS: Mutex<Vec<(u32, u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_send_event(this: u32, kind: u32, _a: u32, _tag: u32, tile: u32, _b: u32, _c: u32) -> u32 {
    EVENTS.lock().unwrap().push((this, kind, tile));
    0
}

/// A copy of `ZTFence`'s vtable whose `sendEvent` is recorded. Both poles share it.
fn fake_vtable() -> u32 {
    static TABLE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *TABLE.get_or_init(|| {
        let mut words: Vec<u32> = (0..82).map(|slot| word(VTABLE_ZTFENCE + slot * 4)).collect();
        words[0] = fake_send_event as *const () as usize as u32;
        Box::leak(words.into_boxed_slice()).as_ptr() as u32
    })
}

fn take_events() -> Vec<(u32, u32, u32)> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

/// Fence types of the live world: the first few that are not gates and up to two gates.
fn live_fence_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let tag = get_module_base("zoo.exe") as u32 + FENCE_TAG_RVA;
    let types: Vec<u32> = (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity_type| {
            entity_type != 0 && {
                let is_cast_class: extern "thiscall" fn(u32, u32) -> bool = unsafe { virtual_method(entity_type, 0x1c) };
                is_cast_class(entity_type, tag)
            }
        })
        .collect();
    let named_gate = |&entity_type: &u32| {
        let (begin, end) = (word(entity_type + 0xa4), word(entity_type + 0xa8));
        begin != 0 && end != begin && get_from_memory::<u8>(begin) == b'g'
    };
    let mut chosen: Vec<u32> = types.iter().copied().filter(|entity_type| !named_gate(entity_type)).take(6).collect();
    chosen.extend(types.iter().copied().filter(named_gate).take(2));
    chosen
}

/// `ZTFENCE_LIFECYCLE`.
pub(crate) fn run_ztfence_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_LIFECYCLE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_fence_types();
    if types.is_empty() {
        failures.push("no live fence type".to_string());
    }
    let allocate = || Box::leak(vec![0xcdcd_cdcdu32; ZTFENCE_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    let saved_seed = word(GAME_RNG);
    let saved_id = word(ID_COUNTER);
    let (mut broken, mut worn_events, mut streams) = (0, 0, 0);
    take_events();

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let seed = 0x1357_9bdf ^ entity_type;
        let (r, p) = (allocate(), allocate());
        compare_call_pair(&mut failures, &format!("{label} constructor"), (r, p), seed, || real::constructor(r, entity_type), || {unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32) };});
        save_to_memory(r, fake_vtable());
        save_to_memory(p, fake_vtable());

        let (life, decayed) = (word(entity_type + 0x16c) as i32, word(entity_type + 0x170) as i32);
        for condition in [life, decayed + 1, decayed, 1, 0, -1] {
            // Without the sound: it needs the sound manager, so interactive play covers it.
            for entity in [r, p] {
                save_to_memory(entity + 0x160, condition as u32);
                save_to_memory(entity + 0x164, 0u8);
            }
            compare_call_pair(&mut failures, &format!("{label} condition {condition} setBroken"), (r, p), seed, || real::set_broken(r, false), || unsafe { SET_BROKEN.hooked()(p as *const u32, false) });
            let (real_events, port_events) = split_events(r, p);
            compare(&mut failures, &format!("{label} condition {condition} setBroken events"), real_events, port_events);
            broken += usize::from(get_from_memory::<u8>(r + 0x164) != 0);
            for entity in [r, p] {
                save_to_memory(entity + 0x160, condition as u32);
                save_to_memory(entity + 0x164, 0u8);
            }
            compare_call_pair(&mut failures, &format!("{label} condition {condition} initAfterLoad"), (r, p), seed, || {real::init_after_load(r);}, || {unsafe { openzt_detour::generated::ztfence::INIT_AFTER_LOAD.hooked()(p as *const u32, 0) };});
            let (real_events, port_events) = split_events(r, p);
            worn_events += real_events.len();
            compare(&mut failures, &format!("{label} condition {condition} initAfterLoad events"), real_events, port_events);
        }

        // Save: the bytes and the result, for broken and healthy fixtures.
        for condition in [life, 0] {
            for entity in [r, p] {
                save_to_memory(entity + 0x160, condition as u32);
                save_to_memory(entity + 0x15c, 7u32);
                save_to_memory(entity + 0x168, 11u32);
                save_to_memory(entity + 0x16c, 13u32);
            }
            io_redirect::begin_capture();
            let real_ok = real::save(r, std::ptr::null());
            let real_bytes = io_redirect::end_capture();
            io_redirect::begin_capture();
            let port_ok = unsafe { SAVE.hooked()(p as *const u32, std::ptr::null()) };
            let port_bytes = io_redirect::end_capture();
            compare(&mut failures, &format!("{label} condition {condition} save"), (real_ok, real_bytes.clone()), (port_ok, port_bytes));

            // Load the same bytes back into two new fixtures, at the version that carries the fence fields and one before.
            for version in [0x36u32, 0x37, 0x43] {
                for cut in [0usize, 4, 8, 12, 16, 20] {
                    if real_bytes.len() < cut {
                        continue;
                    }
                    let bytes = real_bytes[..real_bytes.len() - cut].to_vec();
                    let (lr, lp) = (allocate(), allocate());
                    for entity in [lr, lp] {
                        save_to_memory(GAME_RNG, seed);
                        real::constructor(entity, entity_type);
                        save_to_memory(entity, fake_vtable());
                    }
                    take_events();
                    save_to_memory(GAME_RNG, seed);
                    save_to_memory(ID_COUNTER, 1000u32);
                    io_redirect::begin_replay(bytes.clone());
                    let real_ok = real::load(lr, std::ptr::null(), version);
                    let real_used = io_redirect::replay_position();
                    io_redirect::end_replay();
                    let real_parts = observe_fence(lr);
                    let real_counter = word(ID_COUNTER);
                    save_to_memory(GAME_RNG, seed);
                    save_to_memory(ID_COUNTER, 1000u32);
                    io_redirect::begin_replay(bytes);
                    let port_ok = unsafe { LOAD.hooked()(lp as *const u32, std::ptr::null(), version) };
                    let port_used = io_redirect::replay_position();
                    io_redirect::end_replay();
                    let load_label = format!("{label} condition {condition} load v={version:#x} cut={cut}");
                    compare(&mut failures, &format!("{load_label} result/consumed/counter"), (real_ok, real_used, real_counter), (port_ok, port_used, word(ID_COUNTER)));
                    compare_parts(&mut failures, &load_label, real_parts, observe_fence(lp));
                    streams += 1;
                    real::destructor(lr);
                    real::destructor(lp);
                    take_events();
                }
            }
        }

        real::destructor(r);
        unsafe { DESTRUCTOR_0.hooked()(p as *const u32) };
        compare(&mut failures, &format!("{label} destructor vtable"), word(r), word(p));
    }
    save_to_memory(GAME_RNG, saved_seed);
    save_to_memory(ID_COUNTER, saved_id);
    if broken == 0 {
        failures.push("no fixture was broken by setBroken".to_string());
    }
    tracing::info!("{test_name}: types={} broken={broken} initAfterLoadEvents={worn_events} loads={streams}", types.len());
    finish_test(test_name, failures, failure_log)
}

/// `compare_call` for a pair of fixtures: the real call runs on `entities.0`, the port call on `entities.1`.
fn compare_call_pair(failures: &mut Vec<String>, label: &str, entities: (u32, u32), seed: u32, real_call: impl FnOnce(), port_call: impl FnOnce()) {
    save_to_memory(GAME_RNG, seed);
    real_call();
    let real_parts = observe_fence(entities.0);
    save_to_memory(GAME_RNG, seed);
    port_call();
    compare_parts(failures, label, real_parts, observe_fence(entities.1));
}

/// The events recorded for each fixture since the last call, as `(kind, tile)`.
fn split_events(real_entity: u32, port_entity: u32) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let events = take_events();
    let of = |entity: u32| events.iter().filter(|event| event.0 == entity).map(|event| (event.1, event.2)).collect::<Vec<_>>();
    (of(real_entity), of(port_entity))
}

// ---------------------------------------------------------------------------------------------------------------------
// Map (`addToMap`, `removeFromMap`, `validatePosition`, `morph`, `makeFence`, `makeGate`, `jumpTileEdge`) and `update`.
// ---------------------------------------------------------------------------------------------------------------------

const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const TILE_BYTES: u32 = 0x8c;
/// The `NeedsOrderRecalculate` byte `setNeedsOrderRecalculate` (`0x40f15b`) stores to.
const NEEDS_ORDER_RECALCULATE_RVA: u32 = 0x0023_ae34;

/// A copy of `original_vtable` (a `ZTFence` or `ZTTankWall` vtable) whose `sendEvent` is recorded.
fn recording_vtable_for(original_vtable: u32) -> u32 {
    static TABLES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    let mut tables = TABLES.lock().unwrap();
    if let Some(&(_, copy)) = tables.iter().find(|(original, _)| *original == original_vtable) {
        return copy;
    }
    let mut words: Vec<u32> = (0..82).map(|slot| word(original_vtable + slot * 4)).collect();
    words[0] = fake_send_event as *const () as usize as u32;
    let copy = Box::leak(words.into_boxed_slice()).as_ptr() as u32;
    tables.push((original_vtable, copy));
    copy
}

/// The marker standing for the fixture's own address in a snapshot.
const ENTITY_MARK: u32 = 0xe711_e711;

/// The tile at `(x, y)` of the live map with its five-by-five neighbourhood as raw bytes. A word that is `entity` reads as
/// [`ENTITY_MARK`] so the two poles' fixtures compare equal.
fn area_snapshot(map: u32, site: u32, entity: u32) -> Vec<Vec<u8>> {
    let (x, y) = (word(site + 0x34) as i32, word(site + 0x38) as i32);
    let mut tiles = Vec::new();
    for dy in -2..=2 {
        for dx in -2..=2 {
            let tile = crate::bfentity::geometry::tile_at(map, x + dx, y + dy);
            tiles.push(if tile == 0 {
                Vec::new()
            } else {
                let mut bytes: Vec<u8> = (0..TILE_BYTES).map(|offset| get_from_memory::<u8>(tile + offset)).collect();
                for slot in [0x14usize, 0x18, 0x1c, 0x20] {
                    if entity != 0 && u32::from_le_bytes(bytes[slot..slot + 4].try_into().unwrap()) == entity {
                        bytes[slot..slot + 4].copy_from_slice(&ENTITY_MARK.to_le_bytes());
                    }
                }
                bytes
            });
        }
    }
    tiles
}

/// The first of the diverging bytes between two snapshots, as text.
fn tile_difference(real_tiles: &[Vec<u8>], port_tiles: &[Vec<u8>]) -> Option<String> {
    for (index, (r, p)) in real_tiles.iter().zip(port_tiles).enumerate() {
        if let Some(offset) = r.iter().zip(p).position(|(a, b)| a != b) {
            return Some(format!("tile {index} +{offset:#x}: real={:#x} port={:#x}", r[offset], p[offset]));
        }
    }
    None
}

/// Writes a snapshot taken by [`area_snapshot`] (with no fixture on the map) back over the tiles.
fn restore_area(map: u32, site: u32, snapshot: &[Vec<u8>]) {
    let (x, y) = (word(site + 0x34) as i32, word(site + 0x38) as i32);
    let mut tiles = snapshot.iter();
    for dy in -2..=2 {
        for dx in -2..=2 {
            let tile = crate::bfentity::geometry::tile_at(map, x + dx, y + dy);
            let bytes = tiles.next().unwrap();
            if tile != 0 {
                for (offset, &byte) in bytes.iter().enumerate() {
                    save_to_memory(tile + offset as u32, byte);
                }
            }
        }
    }
}

/// A tile with no fence on any of its edges, in a three-by-three area that is the same.
fn find_isolated_site(map: u32) -> Option<u32> {
    let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
    let bare = |tile: u32| tile != 0 && (0x14..=0x20).step_by(4).all(|slot| word(tile + slot) == 0);
    for y in 3..height - 3 {
        for x in 3..width - 3 {
            if (-1..=1).all(|dy| (-1..=1).all(|dx| bare(crate::bfentity::geometry::tile_at(map, x + dx, y + dy)))) {
                return Some(crate::bfentity::geometry::tile_at(map, x, y));
            }
        }
    }
    None
}

fn needs_order_recalculate_address() -> u32 {
    get_module_base("zoo.exe") as u32 + NEEDS_ORDER_RECALCULATE_RVA
}

#[derive(Clone, Copy, Debug)]
enum MapOp {
    Add,
    Remove(bool),
    Jump,
    Morph(u32, bool),
    Validate(bool),
}

#[derive(Debug, PartialEq)]
struct MapObservation {
    parts: Vec<Vec<u32>>,
    entity_type: u32,
    name: Vec<u8>,
    needs_order: u8,
    id_counter: u32,
    result: Option<bool>,
    events: Vec<(u32, u32)>,
    habitats: Vec<u32>,
}

const ENTITY_NAME_POINTER: u32 = 0x108;

/// Where `rotation` puts a fence on `tile`, in world units.
fn edge_position(map: u32, tile: u32, rotation: u32) -> [i32; 3] {
    let mut snapped = [0i32; 3];
    unsafe { openzt_detour::generated::bftile::SNAP_TO_EDGE.vanilla()(snapped.as_mut_ptr() as *const i32, rotation) };
    let mut world = [0i32; 3];
    unsafe { openzt_detour::generated::bfmap::TILE_TO_WORLD.hooked()(map as *const u32, world.as_mut_ptr(), (tile + 0x34) as *const i32, snapped.as_ptr()) };
    world
}

/// Builds a fixture of `entity_type` at `rotation` on `site`, runs `op` on it through one pole, observes everything it
/// can change, then takes the fixture off the map and destroys it.
fn run_map_scenario(map: u32, site: u32, baseline: &[Vec<u8>], entity_type: u32, rotation: u32, op: MapOp, port_pole: bool, seed: u32) -> (MapObservation, Vec<Vec<u8>>, Vec<Vec<u8>>) {
    restore_area(map, site, baseline);
    let entity = Box::leak(vec![0xcdcd_cdcdu32; ZTFENCE_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    save_to_memory(GAME_RNG, seed);
    real::constructor(entity, entity_type);
    let original_vtable = word(entity);
    save_to_memory(entity, recording_vtable_for(original_vtable));
    save_to_memory(entity + 0x12c, rotation);
    let position = edge_position(map, site, rotation);
    unsafe { crate::bfentity::orientation::set_world_pos(entity, position.as_ptr() as u32) };
    if !matches!(op, MapOp::Add | MapOp::Validate(_)) {
        assert!(real::add_to_map(entity), "setup addToMap");
    }
    let before = area_snapshot(map, site, entity);
    take_events();
    save_to_memory(GAME_RNG, seed);
    save_to_memory(ID_COUNTER, 5000u32);
    save_to_memory(needs_order_recalculate_address(), 0u8);
    let this = entity as *const u32;
    let mut result = None;
    match (op, port_pole) {
        (MapOp::Add, false) => result = Some(real::add_to_map(entity)),
        (MapOp::Add, true) => result = Some(unsafe { ADD_TO_MAP.hooked()(this) }),
        (MapOp::Remove(keep), false) => real::remove_from_map(entity, keep),
        (MapOp::Remove(keep), true) => unsafe { REMOVE_FROM_MAP.hooked()(this, keep) },
        (MapOp::Jump, false) => real::jump_tile_edge(entity),
        (MapOp::Jump, true) => unsafe { JUMP_TILE_EDGE.hooked()(this) },
        (MapOp::Morph(new_type, replace), false) => real::morph(entity, new_type, replace),
        (MapOp::Morph(new_type, replace), true) => unsafe { MORPH.hooked()(this, new_type as *const u32, replace) },
        (MapOp::Validate(snap), false) => real::validate_position(entity, snap),
        (MapOp::Validate(snap), true) => unsafe { VALIDATE_POSITION.hooked()(this, snap) },
    }
    let name_begin = word(entity + ENTITY_NAME_POINTER);
    let name_end = word(entity + ENTITY_NAME_POINTER + 4);
    let name = if name_begin == 0 || name_end <= name_begin { Vec::new() } else { (name_begin..name_end).map(get_from_memory::<u8>).collect() };
    let tile = unsafe { get_tile(entity) };
    let habitats = if tile == 0 { Vec::new() } else { vec![habitat_at(tile)] };
    let observation = MapObservation {
        parts: observe_fence(entity),
        entity_type: word(entity + 0x128),
        name,
        needs_order: get_from_memory::<u8>(needs_order_recalculate_address()),
        id_counter: word(ID_COUNTER),
        result,
        events: take_events().into_iter().filter(|event| event.0 == entity).map(|event| (event.1, event.2)).collect(),
        habitats,
    };
    let after = area_snapshot(map, site, entity);
    // Teardown: off the map (the keep-contents form leaves the habitat manager alone), then the destructor.
    for slot in [0x14u32, 0x18, 0x1c, 0x20] {
        for dy in -2..=2i32 {
            for dx in -2..=2i32 {
                let t = crate::bfentity::geometry::tile_at(map, word(site + 0x34) as i32 + dx, word(site + 0x38) as i32 + dy);
                if t != 0 && word(t + slot) == entity {
                    real::remove_from_map(entity, true);
                }
            }
        }
    }
    real::destructor(entity);
    restore_area(map, site, baseline);
    (observation, before, after)
}

/// `ZTFENCE_MAP_FIXTURE`: `addToMap`, `removeFromMap`, `jumpTileEdge`, `morph` and `validatePosition` over standalone fences
/// on a bare tile of the live map.
pub(crate) fn run_ztfence_map_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_MAP_FIXTURE";
    let mut failures: Vec<String> = Vec::new();
    let Some(map) = world_map() else {
        failures.push("no world".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let Some(site) = find_isolated_site(map) else {
        let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
        let (mut nonnull, mut no_fence, mut no_habitat) = (0, 0, 0);
        for y in 0..height {
            for x in 0..width {
                let tile = crate::bfentity::geometry::tile_at(map, x, y);
                nonnull += usize::from(tile != 0);
                if tile != 0 {
                    no_fence += usize::from((0x14..=0x20).step_by(4).all(|slot| word(tile + slot) == 0));
                    no_habitat += usize::from(habitat_at(tile) == 0);
                }
            }
        }
        failures.push(format!("no bare tile in the live map {width}x{height}: tiles={nonnull} noFence={no_fence} noHabitat={no_habitat}"));
        return finish_test(test_name, failures, failure_log);
    };
    let types = live_fence_types();
    let saved_seed = word(GAME_RNG);
    let saved_id = word(ID_COUNTER);
    let saved_order = get_from_memory::<u8>(needs_order_recalculate_address());
    let is_habitat_type = |entity_type: u32| get_from_memory::<u8>(entity_type + 0x192) != 0;
    let gate_types: Vec<u32> = types.iter().copied().filter(|&t| is_gate_type_of(t)).collect();
    let plain: Vec<u32> = types.iter().copied().filter(|&t| !is_gate_type_of(t)).collect();
    let habitat_type = plain.iter().copied().find(|&t| is_habitat_type(t));
    let other_type = plain.iter().copied().find(|&t| !is_habitat_type(t));
    let (mut compared, mut moved) = (0, 0);

    let mut check = |failures: &mut Vec<String>, label: String, entity_type: u32, rotation: u32, op: MapOp| {
        let seed = 0x0bad_cafe ^ entity_type ^ rotation;
        let baseline = area_snapshot(map, site, 0);
        // Adding a fence can load its animation, which sets the tile bounds the next add writes, so one pole is run and
        // discarded before the two that are compared.
        run_map_scenario(map, site, &baseline, entity_type, rotation, op, false, seed);
        let (real_observed, real_before, real_after) = run_map_scenario(map, site, &baseline, entity_type, rotation, op, false, seed);
        let (port_observed, port_before, port_after) = run_map_scenario(map, site, &baseline, entity_type, rotation, op, true, seed);
        if real_observed != port_observed && failures.len() < MAX_FAILURES {
            failures.push(format!("{label} observation: real={real_observed:?} port={port_observed:?}"));
        }
        if let Some(difference) = tile_difference(&real_after, &port_after) {
            failures.push(format!("{label} tiles after: {difference}"));
        }
        if let Some(difference) = tile_difference(&real_before, &port_before) {
            failures.push(format!("{label} tiles before: {difference}"));
        }
        compared += 1;
        moved += usize::from(real_before != real_after);
    };

    for &entity_type in types.iter().take(8) {
        for rotation in [0u32, 2, 4, 6] {
            let label = format!("type {entity_type:#x} rotation {rotation}");
            check(&mut failures, format!("{label} add"), entity_type, rotation, MapOp::Add);
            check(&mut failures, format!("{label} remove keep"), entity_type, rotation, MapOp::Remove(true));
            check(&mut failures, format!("{label} remove"), entity_type, rotation, MapOp::Remove(false));
            check(&mut failures, format!("{label} jump"), entity_type, rotation, MapOp::Jump);
            check(&mut failures, format!("{label} validate snap"), entity_type, rotation, MapOp::Validate(true));
            check(&mut failures, format!("{label} validate"), entity_type, rotation, MapOp::Validate(false));
        }
    }
    // Morph between every kind of pair: habitat to other, other to habitat, gate to either, and a type to itself.
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for &from in habitat_type.iter().chain(other_type.iter()).chain(gate_types.first()) {
        for &to in habitat_type.iter().chain(other_type.iter()).chain(gate_types.first()) {
            pairs.push((from, to));
        }
    }
    for (from, to) in pairs {
        for replace in [false, true] {
            check(&mut failures, format!("morph {from:#x} -> {to:#x} replace {replace}"), from, 0, MapOp::Morph(to, replace));
        }
    }
    // A type that is not a fence type changes nothing.
    if let Some(from) = other_type {
        let not_fence = globals().ztworldmgr().entity_type_array_start;
        let not_fence = get_from_memory::<u32>(not_fence);
        if not_fence != 0 && !types.contains(&not_fence) {
            check(&mut failures, "morph to a non fence type".to_string(), from, 0, MapOp::Morph(not_fence, true));
        }
    }
    save_to_memory(GAME_RNG, saved_seed);
    save_to_memory(ID_COUNTER, saved_id);
    save_to_memory(needs_order_recalculate_address(), saved_order);
    tracing::info!("{test_name}: types={} scenarios={compared} changedTiles={moved}", types.len());
    if moved == 0 {
        failures.push("no scenario changed a tile".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// A tile inside a habitat that has viewing areas, with no fence in its three-by-three area.
fn find_habitat_interior_site(map: u32) -> Option<(u32, u32)> {
    let (width, height) = (word(map + MAP_WIDTH) as i32, word(map + MAP_HEIGHT) as i32);
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            let tile = crate::bfentity::geometry::tile_at(map, x, y);
            let habitat = if tile == 0 { 0 } else { habitat_at(tile) };
            if habitat == 0 || get_from_memory::<u8>(habitat + 0x2c) != 0 || viewing_areas::viewing_areas(habitat).is_empty() {
                continue;
            }
            let interior = (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    let other = crate::bfentity::geometry::tile_at(map, x + dx, y + dy);
                    other != 0 && habitat_at(other) == habitat && (0x14..=0x20).step_by(4).all(|slot| word(other + slot) == 0)
                })
            });
            if interior {
                return Some((tile, habitat));
            }
        }
    }
    None
}

/// `ZTFENCE_MAP_VIEWING_AREAS_LIVE`: `addToMap` and `removeFromMap` mark the habitat's viewing areas for recreation.
/// Vanilla walks the habitat's own vector (`+0x34`/`+0x38`), so the real pole gets that vector filled with the areas the
/// port keeps in its store.
pub(crate) fn run_ztfence_map_viewing_areas_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_MAP_VIEWING_AREAS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let found = world_map().and_then(|map| find_habitat_interior_site(map).map(|site| (map, site)));
    let fence_type = live_fence_types().into_iter().find(|&t| !is_gate_type_of(t) && get_from_memory::<u8>(t + 0x192) != 0);
    let (Some((map, (site, habitat))), Some(fence_type)) = (found, fence_type) else {
        failures.push("no habitat interior with viewing areas, or no habitat fence type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let areas = viewing_areas::viewing_areas(habitat);
    let original_flags: Vec<u8> = areas.iter().map(|&area| get_from_memory::<u8>(area + 0x25)).collect();
    let original_vector = [word(habitat + 0x34), word(habitat + 0x38)];
    let saved_seed = word(GAME_RNG);
    let saved_id = word(ID_COUNTER);
    let saved_order = get_from_memory::<u8>(needs_order_recalculate_address());
    let baseline = area_snapshot(map, site, 0);
    let clear = || areas.iter().for_each(|&area| save_to_memory(area + 0x25, 0u8));
    let flags = || -> Vec<u8> { areas.iter().map(|&area| get_from_memory::<u8>(area + 0x25)).collect() };

    let observe = |port: bool| {
        let entity = Box::leak(vec![0xcdcd_cdcdu32; ZTFENCE_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
        real::constructor(entity, fence_type);
        save_to_memory(entity, recording_vtable_for(word(entity)));
        save_to_memory(entity + 0x12c, 0u32);
        let position = edge_position(map, site, 0);
        unsafe { crate::bfentity::orientation::set_world_pos(entity, position.as_ptr() as u32) };
        if !port {
            save_to_memory(habitat + 0x34, areas.as_ptr() as u32);
            save_to_memory(habitat + 0x38, areas.as_ptr() as u32 + areas.len() as u32 * 4);
        }
        clear();
        let added = if port { unsafe { ADD_TO_MAP.hooked()(entity as *const u32) } } else { real::add_to_map(entity) };
        let after_add = flags();
        clear();
        if port {
            unsafe { REMOVE_FROM_MAP.hooked()(entity as *const u32, false) };
        } else {
            real::remove_from_map(entity, false);
        }
        let after_remove = flags();
        save_to_memory(habitat + 0x34, original_vector[0]);
        save_to_memory(habitat + 0x38, original_vector[1]);
        real::destructor(entity);
        restore_area(map, site, &baseline);
        take_events();
        (added, after_add, after_remove)
    };
    let real_observed = observe(false);
    let port_observed = observe(true);
    compare(&mut failures, "added, recreate bytes after add and after remove", real_observed.clone(), port_observed);
    if real_observed != (true, vec![1; areas.len()], vec![1; areas.len()]) {
        failures.push(format!("vanilla did not mark every area: {real_observed:?}"));
    }

    for (&area, &flag) in areas.iter().zip(&original_flags) {
        save_to_memory(area + 0x25, flag);
    }
    save_to_memory(GAME_RNG, saved_seed);
    save_to_memory(ID_COUNTER, saved_id);
    save_to_memory(needs_order_recalculate_address(), saved_order);
    finish_test(test_name, failures, failure_log)
}

fn is_gate_type_of(entity_type: u32) -> bool {
    let (begin, end) = (word(entity_type + 0xa4), word(entity_type + 0xa8));
    begin != 0 && end != begin && get_from_memory::<u8>(begin) == b'g'
}

fn observe_with_type(entity: u32) -> Vec<Vec<u32>> {
    let mut parts = observe_fence(entity);
    parts.push(vec![word(entity + 0x128)]);
    parts
}

/// `ZTFENCE_MAP_LIVE`: `validatePosition`, `makeFence` and `makeGate` over the live world's fences.
pub(crate) fn run_ztfence_map_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_MAP_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let fences = world_fences();
    if fences.is_empty() {
        failures.push("no live fences".to_string());
    }
    let saved_seed = word(GAME_RNG);
    let (mut gates, mut converted_fences, mut converted_gates) = (0, 0, 0);
    for (index, fence) in fences.iter().copied().enumerate() {
        let gate = is_gate(fence);
        if index >= 250 && !gate {
            continue;
        }
        let label = format!("fence {fence:#x}");
        let this = fence as *const u32;
        let seed = 0x7a11_ed00 ^ fence;
        gates += usize::from(gate);
        let original: Vec<u32> = (0x158..0x178).step_by(4).map(|offset| word(fence + offset)).collect();
        let original_type = word(fence + 0x128);
        let restore = || {
            save_to_memory(fence + 0x128, original_type);
            for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
                save_to_memory(fence + offset, value);
            }
            call_slot(fence, 0x84, 1);
        };

        for snap in [false, true] {
            for (open, animating) in [(0u8, 0u8), (1, 0), (0, 1), (1, 1)] {
                let establish = || {
                    save_to_memory(fence + 0x158, open);
                    save_to_memory(fence + 0x159, animating);
                };
                save_to_memory(GAME_RNG, seed);
                establish();
                real::validate_position(fence, snap);
                let real_parts = observe_with_type(fence);
                save_to_memory(GAME_RNG, seed);
                establish();
                unsafe { VALIDATE_POSITION.hooked()(this, snap) };
                compare_parts(&mut failures, &format!("{label} validatePosition snap {snap} open {open} animating {animating}"), real_parts, observe_with_type(fence));
            }
        }
        restore();

        let before_type = word(fence + 0x128);
        save_to_memory(GAME_RNG, seed);
        real::make_fence(fence);
        let real_parts = observe_with_type(fence);
        let real_changed = word(fence + 0x128) != before_type;
        restore();
        save_to_memory(GAME_RNG, seed);
        unsafe { MAKE_FENCE.hooked()(this) };
        compare_parts(&mut failures, &format!("{label} makeFence"), real_parts, observe_with_type(fence));
        converted_fences += usize::from(real_changed);
        restore();

        save_to_memory(GAME_RNG, seed);
        real::make_gate(fence);
        let real_parts = observe_with_type(fence);
        let real_changed = word(fence + 0x128) != before_type;
        restore();
        save_to_memory(GAME_RNG, seed);
        unsafe { MAKE_GATE.hooked()(this) };
        compare_parts(&mut failures, &format!("{label} makeGate"), real_parts, observe_with_type(fence));
        converted_gates += usize::from(real_changed);
        restore();
    }
    save_to_memory(GAME_RNG, saved_seed);
    if gates == 0 {
        failures.push("no live gate".to_string());
    }
    tracing::info!("{test_name}: gates={gates} makeFenceChanged={converted_fences} makeGateChanged={converted_gates}");
    finish_test(test_name, failures, failure_log)
}

extern "thiscall" fn fake_not_walkable(_this: u32) -> u32 {
    0xabcd_ef00
}

/// An entity that is never walkable, to fill a tile's four slots.
fn blocking_entity() -> u32 {
    static ENTITY: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ENTITY.get_or_init(|| {
        let mut vtable = vec![0u32; 0x80];
        vtable[0xb4 / 4] = fake_not_walkable as *const () as usize as u32;
        let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
        let entity = FakeObject::<class::BfEntity>::new().leak();
        save_to_memory(entity, vtable);
        entity
    })
}

static FAKE_SOUND_PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The `(sound, flags)` of each delete call the fake sound received.
static FAKE_SOUND_DELETES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_sound_delete(this: u32, flags: u32) {
    FAKE_SOUND_DELETES.lock().unwrap().push((this, flags));
}

extern "thiscall" fn fake_sound_is_playing(_this: u32) -> u32 {
    0xabcd_ef00 | u32::from(FAKE_SOUND_PLAYING.load(std::sync::atomic::Ordering::SeqCst))
}

/// A `DX8Sound` stand-in: `update` only calls its delete (slot `0`) and is-playing (`+0x54`) slots.
fn fake_sound() -> u32 {
    static SOUND: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *SOUND.get_or_init(|| {
        let mut vtable = vec![0u32; 0x40];
        vtable[0] = fake_sound_delete as *const () as usize as u32;
        vtable[0x54 / 4] = fake_sound_is_playing as *const () as usize as u32;
        let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
        let sound = FakeObject::<class::Dx8Sound>::new().leak();
        save_to_memory(sound, vtable);
        sound
    })
}

/// `ZTFENCE_TICK_LIVE`: `update` over the live world's fences. Their `sendEvent` is recorded, and the tiles around each are
/// edited in turn (wet, blocked, wet across, a zoo wall beside) to reach every branch of the deterioration step.
pub(crate) fn run_ztfence_tick_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFENCE_TICK_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let fences = world_fences();
    if fences.is_empty() {
        failures.push("no live fences".to_string());
    }
    let zoo_wall = fences.iter().copied().find(|&fence| {
        let entity_type = word(fence + 0x128);
        get_from_memory::<u8>(entity_type + 0x190) != 0
    });
    let saved_seed = word(GAME_RNG);
    let Some(map) = world_map() else {
        failures.push("no world".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    take_events();
    let (mut aged, mut worn_events, mut broke, mut sound_cleared) = (0, 0, 0, 0);
    let mut reasons = [0usize; 8];
    let (mut ran, mut timer_moved, mut forced_ran) = (0usize, 0usize, 0usize);
    let (mut sound_deleted, mut sound_kept) = (0usize, 0usize);
    for &fence in &fences {
        let tile = unsafe { get_tile(fence) };
        let entity_type = word(fence + 0x128);
        let in_zoo = tile != 0 && unsafe { openzt_detour::generated::bftile::IS_IN_ZOO.hooked()(tile as *const u32, 1) } & 0xff != 0;
        for (index, hit) in [in_zoo, get_from_memory::<u8>(entity_type + 0x190) != 0, is_gate(fence), word(entity_type + 0x168) == 500, get_from_memory::<u8>(fence + 0x164) != 0, get_from_memory::<u8>(entity_type + 0x193) != 0, true, false].into_iter().enumerate() {
            reasons[index] += usize::from(hit);
        }
    }
    tracing::info!("{test_name}: fences={} inZoo={} zooWall={} gate={} strength500={} broken={} tankFence={}", reasons[6], reasons[0], reasons[1], reasons[2], reasons[3], reasons[4], reasons[5]);

    // The fences in the zoo first (the others only reach the early return), a few of each kind.
    let in_zoo = |fence: u32| {
        let tile = unsafe { get_tile(fence) };
        tile != 0 && unsafe { openzt_detour::generated::bftile::IS_IN_ZOO.hooked()(tile as *const u32, 1) } & 0xff != 0
    };
    let (inside, outside): (Vec<u32>, Vec<u32>) = fences.iter().copied().partition(|&fence| in_zoo(fence));
    let chosen: Vec<u32> = inside.into_iter().take(150).chain(outside.into_iter().take(30)).collect();
    for fence in chosen {
        let tile = unsafe { get_tile(fence) };
        if tile == 0 {
            continue;
        }
        // Vanilla faults on a type that lacks one of the nine animations `setAnimation` picks from.
        let animation_table = get_module_base("zoo.exe") as u32 + 0x0023_87b0;
        let fence_has_all_animations = (0..9u32).all(|index| unsafe {
            openzt_detour::generated::bfentitytype::FIND_ANIM.hooked()(word(fence + 0x128) as *const u32, word(animation_table + index * 4) as *const i8) as usize != 0
        });
        if !fence_has_all_animations {
            continue;
        }
        let label = format!("fence {fence:#x}");
        let seed = 0x5eed_0041 ^ fence;
        let original: Vec<u32> = (0x158..0x178).step_by(4).map(|offset| word(fence + offset)).collect();
        let original_vtable = word(fence);
        save_to_memory(fence, recording_vtable_for(original_vtable));
        let entity_type = word(fence + 0x128);
        let decayed = word(entity_type + 0x170) as i32;
        let rotation = word(fence + 0x12c);
        let across = unsafe { MAP_GET_NEIGHBOR.hooked()(map as *const u32, tile as *const u32, rotation) };
        let beside_slot = if rotation == u32::MAX { 0 } else { across + 0x14 + (rotation.wrapping_sub(4) & 7) / 2 * 4 };

        // (own wet, own blocked, across wet, across blocked, zoo wall beside)
        let scenarios: [(bool, bool, bool, bool, bool); 7] = [
            (false, false, false, false, false),
            (true, false, false, false, false),
            (false, true, false, false, false),
            (true, false, true, false, false),
            (true, false, false, true, false),
            (true, false, false, false, true),
            (false, true, true, true, false),
        ];
        // Most of the live fences never wear (zoo walls, tank fences, strength 500): `force` makes the type an ordinary
        // wearing one for the call, so the aging path runs for them too.
        let type_patch: [(u32, u32); 3] = [(entity_type + 0x190, 0), (entity_type + 0x193, 0), (entity_type + 0x168, 499)];
        let type_saved: [u32; 3] = [u32::from(get_from_memory::<u8>(type_patch[0].0)), u32::from(get_from_memory::<u8>(type_patch[1].0)), word(type_patch[2].0)];
        for (force, (own_wet, own_blocked, across_wet, across_blocked, beside_wall)) in [false, true].into_iter().flat_map(|force| scenarios.into_iter().map(move |scenario| (force, scenario))) {
            if force && is_gate(fence) {
                continue;
            }
            if (across == 0 && (across_wet || across_blocked || beside_wall)) || (beside_wall && (zoo_wall.is_none() || beside_slot == 0)) {
                continue;
            }
            let tile_bytes: Vec<(u32, u8)> = [tile, across].into_iter().filter(|&t| t != 0).map(|t| (t + 0x83, get_from_memory::<u8>(t + 0x83))).collect();
            let slots: Vec<(u32, u32)> = [tile, across].into_iter().filter(|&t| t != 0).flat_map(|t| (0x4..=0x10).step_by(4).map(move |slot| (t + slot, word(t + slot)))).collect();
            let beside_before = if beside_slot != 0 { word(beside_slot) } else { 0 };
            let apply_tiles = || {
                if force {
                    save_to_memory(type_patch[0].0, 0u8);
                    save_to_memory(type_patch[1].0, 0u8);
                    save_to_memory(type_patch[2].0, 499u32);
                    save_to_memory(fence + 0x164, 0u8);
                }
                if own_wet {
                    save_to_memory(tile + 0x83, get_from_memory::<u8>(tile + 0x83) | 1);
                }
                if own_blocked {
                    for slot in (0x4..=0x10).step_by(4) {
                        save_to_memory(tile + slot, blocking_entity());
                    }
                }
                if across != 0 {
                    if across_wet {
                        save_to_memory(across + 0x83, get_from_memory::<u8>(across + 0x83) | 1);
                    }
                    if across_blocked {
                        for slot in (0x4..=0x10).step_by(4) {
                            save_to_memory(across + slot, blocking_entity());
                        }
                    }
                }
                if beside_wall {
                    save_to_memory(beside_slot, zoo_wall.unwrap_or(0));
                }
            };
            let restore_tiles = || {
                save_to_memory(type_patch[0].0, type_saved[0] as u8);
                save_to_memory(type_patch[1].0, type_saved[1] as u8);
                save_to_memory(type_patch[2].0, type_saved[2]);
                for &(address, value) in &tile_bytes {
                    save_to_memory(address, value);
                }
                for &(address, value) in &slots {
                    save_to_memory(address, value);
                }
                if beside_slot != 0 {
                    save_to_memory(beside_slot, beside_before);
                }
            };
            for (timer, condition_offset, playing_sound, step) in [(1i32, 0i32, false, 0u32), (0, 0, false, 0), (0, -1, false, 0), (-5, 1, true, 0), (50, 0, true, 33)] {
                let condition = if condition_offset == 0 { word(fence + 0x160) as i32 } else if condition_offset == -1 { decayed + 1 } else { 1 };
                let establish = || {
                    for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
                        save_to_memory(fence + offset, value);
                    }
                    save_to_memory(fence + 0x16c, timer as u32);
                    save_to_memory(fence + 0x160, condition as u32);
                    save_to_memory(fence + 0x174, u8::from(playing_sound));
                    save_to_memory(fence + 0x170, 0u32);
                    apply_tiles();
                };
                let scenario_label = format!("{label} force={force} wet={own_wet} blocked={own_blocked} acrossWet={across_wet} acrossBlocked={across_blocked} wall={beside_wall} timer={timer} condition={condition} sound={playing_sound} step={step}");
                take_events();
                save_to_memory(GAME_RNG, seed);
                establish();
                real::update(fence, step);
                let real_condition = word(fence + 0x160) as i32;
                ran += 1;
                forced_ran += usize::from(force);
                timer_moved += usize::from(word(fence + 0x16c) as i32 != timer);
                let real_parts = observe_with_type(fence);
                let real_events: Vec<(u32, u32)> = take_events().into_iter().filter(|e| e.0 == fence).map(|e| (e.1, e.2)).collect();
                restore_tiles();
                save_to_memory(GAME_RNG, seed);
                establish();
                unsafe { UPDATE.hooked()(fence as *const u32, step) };
                let port_parts = observe_with_type(fence);
                if step == 0 {
                    compare_parts(&mut failures, &scenario_label, real_parts.clone(), port_parts);
                } else {
                    // A step moves the entity's own animation clock, which the second call starts from.
                    compare_parts(&mut failures, &scenario_label, real_parts[1..].to_vec(), port_parts[1..].to_vec());
                }
                let port_events: Vec<(u32, u32)> = take_events().into_iter().filter(|e| e.0 == fence).map(|e| (e.1, e.2)).collect();
                compare(&mut failures, &format!("{scenario_label} events"), real_events.clone(), port_events);
                restore_tiles();
                aged += usize::from(real_condition != condition);
                worn_events += real_events.len();
                broke += usize::from(get_from_memory::<u8>(fence + 0x164) != 0 && condition > 0);
                sound_cleared += usize::from(playing_sound && get_from_memory::<u8>(fence + 0x174) == 0);
            }
        }
        // The break sound's upkeep with a sound object present: still playing, or finished (deleted and forgotten).
        for (playing, flag) in [(true, 1u8), (false, 1), (false, 0), (true, 0)] {
            let establish = || {
                for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
                    save_to_memory(fence + offset, value);
                }
                save_to_memory(fence + 0x16c, 1u32);
                save_to_memory(fence + 0x170, fake_sound());
                save_to_memory(fence + 0x174, flag);
                FAKE_SOUND_PLAYING.store(playing, std::sync::atomic::Ordering::SeqCst);
                FAKE_SOUND_DELETES.lock().unwrap().clear();
            };
            let scenario_label = format!("{label} fake sound playing={playing} flag={flag}");
            save_to_memory(GAME_RNG, seed);
            establish();
            real::update(fence, 0);
            let real_parts = observe_with_type(fence);
            let real_deletes = std::mem::take(&mut *FAKE_SOUND_DELETES.lock().unwrap());
            save_to_memory(GAME_RNG, seed);
            establish();
            unsafe { UPDATE.hooked()(fence as *const u32, 0) };
            compare_parts(&mut failures, &scenario_label, real_parts, observe_with_type(fence));
            let port_deletes = std::mem::take(&mut *FAKE_SOUND_DELETES.lock().unwrap());
            compare(&mut failures, &format!("{scenario_label} deletes"), real_deletes.clone(), port_deletes);
            sound_deleted += real_deletes.len();
            sound_kept += usize::from(!playing && flag == 1 && real_deletes.is_empty());
        }
        for (offset, &value) in (0x158..0x178).step_by(4).zip(&original) {
            save_to_memory(fence + offset, value);
        }
        save_to_memory(fence, original_vtable);
        call_slot(fence, 0x84, 1);
    }
    save_to_memory(GAME_RNG, saved_seed);
    tracing::info!("{test_name}: aged={aged} events={worn_events} broke={broke} soundCleared={sound_cleared}");
    if sound_deleted == 0 {
        failures.push("no scenario deleted the fake break sound".to_string());
    }
    if sound_kept != 0 {
        failures.push("a finished break sound was not deleted".to_string());
    }
    if aged == 0 {
        failures.push(format!("no scenario aged a fence: reasons={reasons:?} ran={ran} forced={forced_ran} timerMoved={timer_moved}"));
    }
    finish_test(test_name, failures, failure_log)
}
