//! Compares `ZTScenery` (production file `openzt/src/ztscenery.rs`) against vanilla. The "real" pole runs the pre-detour
//! body through `ztscenery::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTSCENERY_DETOURS_ENABLED`: every detour is installed.
//! - `ZTSCENERY_FAKE`: the constructor, the type readers, `setAmountFoodUnitsDelta`, `setFoodUnits` on a non-poo type and
//!   `checkDeadState` on a type that is not a scenery type, over standalone entities with a fake type.
//! - `ZTSCENERY_LIVE`: the readers, `getHabitat`/`getTank`, `checkDeadState`, `getGawkTile` (with the game RNG pinned) and
//!   `save`'s bytes over the live world's scenery entities.

use std::io::Write;

use openzt_detour::generated::ztscenery::{
    CHECK_DEAD_STATE, CONSTRUCTOR, GET_GAWK_TILE, GET_HABITAT, GET_HEIGHT, GET_SELL_PRICE, GET_TANK, IS_SELECTABLE, SAVE, SET_AMOUNT_FOOD_UNITS_DELTA, SET_FOOD_UNITS,
};
use tracing::error;

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::reimplementation_tests::io_redirect;
use crate::util::{get_from_memory, save_to_memory};
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztscenery::{live_support as ztscenery_live_support, test_real as real, ZTSCENERY_SIZE};

const GAME_RNG: u32 = 0x0063_8060;
const SCENERY_TAG_RVA: u32 = 0x0023_8670;
const MAX_FAILURES: usize = 40;

pub(crate) fn run_ztscenery_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztscenery_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

extern "thiscall" fn fake_is_cast_class(_this: u32, _tag: u32) -> u32 {
    0
}

extern "thiscall" fn fake_purchase_cost(_this: u32) -> f32 {
    12.5
}

/// A fake type: `isCastClass` says no, the purchase cost is `12.5`, `+0x118` holds the initial food units and `+0xa4` a
/// string object for `name`.
fn build_type(seed: u32, name: &'static [u8]) -> u32 {
    let mut vtable = vec![0u32; 0x80];
    vtable[0x1c / 4] = fake_is_cast_class as *const () as usize as u32;
    vtable[0xa4 / 4] = fake_purchase_cost as *const () as usize as u32;
    let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
    let mut words = vec![0u32; 0x80];
    words[0] = vtable;
    words[0x118 / 4] = seed;
    words[0xa4 / 4] = name.as_ptr() as u32;
    words[0xa8 / 4] = name.as_ptr() as u32 + name.len() as u32;
    words[0x64 / 4] = 33 + seed;
    words[0x124 / 4] = 77 + seed;
    let type_object = Box::leak(words.into_boxed_slice()).as_ptr() as u32;
    unsafe { ((type_object + 0x128) as *mut u8).write((seed & 1) as u8) };
    type_object
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `ZTSCENERY_FAKE`.
pub(crate) fn run_ztscenery_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_FAKE";
    let mut failures: Vec<String> = Vec::new();
    let words = |entity: u32, offsets: &[u32]| -> Vec<u32> { offsets.iter().map(|offset| get_from_memory::<u32>(entity + offset)).collect() };

    for seed in [0u32, 1, 7] {
        let entity_type = build_type(seed, b"rock");
        let alloc = || Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
        let (r, p) = (alloc(), alloc());
        real::constructor(r, entity_type);
        unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32) };
        // The vtable, the scalar block, the type and the food units.
        let scalars: Vec<u32> = std::iter::once(0).chain((0x114..0x158).step_by(4)).chain([0x13c]).collect();
        compare(&mut failures, &format!("seed {seed} constructor"), words(r, &scalars), words(p, &scalars));

        let this = p as *const std::ffi::c_void;
        for dead in [0u8, 1] {
            unsafe { ((r + 0x11) as *mut u8).write(dead) };
            unsafe { ((p + 0x11) as *mut u8).write(dead) };
            compare(&mut failures, &format!("seed {seed} dead {dead} getHeight"), real::get_height(r), unsafe { GET_HEIGHT.hooked()(this) });
        }
        compare(&mut failures, &format!("seed {seed} isSelectable"), real::is_selectable(r), unsafe { IS_SELECTABLE.hooked()(this) });
        compare(&mut failures, &format!("seed {seed} getSellPrice"), real::get_sell_price(r).to_bits(), unsafe { GET_SELL_PRICE.hooked()(this) }.to_bits());
        compare(&mut failures, &format!("seed {seed} checkDeadState"), real::check_dead_state(r), unsafe { CHECK_DEAD_STATE.hooked()(this) });

        for delta in [3, -1, -50, 0, i32::MAX, i32::MIN] {
            real::set_amount_food_units_delta(r, delta);
            unsafe { SET_AMOUNT_FOOD_UNITS_DELTA.hooked()(p as *const u32, delta) };
            compare(&mut failures, &format!("seed {seed} delta {delta}"), get_from_memory::<u32>(r + 0x154), get_from_memory::<u32>(p + 0x154));
        }
        for units in [0, 1, 2, 5, -4] {
            real::set_food_units(r, units);
            unsafe { SET_FOOD_UNITS.hooked()(this, units) };
            compare(&mut failures, &format!("seed {seed} setFoodUnits {units}"), get_from_memory::<u32>(r + 0x154), get_from_memory::<u32>(p + 0x154));
        }

        // A transient type saves nothing.
        unsafe { ((entity_type + 0x6d) as *mut u8).write(1) };
        io_redirect::begin_capture();
        let real_ok = real::save(r, std::ptr::null());
        let real_bytes = io_redirect::end_capture();
        io_redirect::begin_capture();
        let port_ok = unsafe { SAVE.hooked()(this, std::ptr::null()) };
        let port_bytes = io_redirect::end_capture();
        compare(&mut failures, &format!("seed {seed} transient save"), (real_ok, real_bytes), (port_ok, port_bytes));
    }

    finish_test(test_name, failures, failure_log)
}

fn world_scenery() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0 && unsafe { entity_type_matches(entity, SCENERY_TAG_RVA) })
        .collect()
}

/// `ZTSCENERY_LIVE`.
pub(crate) fn run_ztscenery_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let entities = world_scenery();
    if entities.is_empty() {
        failures.push("no live scenery".to_string());
    }
    let base = get_module_base("zoo.exe") as u32;
    let _ = base;
    let (mut with_tank, mut with_habitat, mut dead, mut gawk) = (0, 0, 0, 0);

    for entity in entities.into_iter().take(600) {
        let label = format!("entity {entity:#x}");
        let this = entity as *const std::ffi::c_void;
        compare(&mut failures, &format!("{label} getHeight"), real::get_height(entity), unsafe { GET_HEIGHT.hooked()(this) });
        compare(&mut failures, &format!("{label} isSelectable"), real::is_selectable(entity), unsafe { IS_SELECTABLE.hooked()(this) });
        compare(&mut failures, &format!("{label} getSellPrice"), real::get_sell_price(entity).to_bits(), unsafe { GET_SELL_PRICE.hooked()(this) }.to_bits());
        let (real_habitat, port_habitat) = (real::get_habitat(entity), unsafe { GET_HABITAT.hooked()(this) });
        compare(&mut failures, &format!("{label} getHabitat"), real_habitat, port_habitat);
        let (real_tank, port_tank) = (real::get_tank(entity), unsafe { GET_TANK.hooked()(this) } as u32);
        compare(&mut failures, &format!("{label} getTank"), real_tank, port_tank);
        let (real_dead, port_dead) = (real::check_dead_state(entity), unsafe { CHECK_DEAD_STATE.hooked()(this) });
        compare(&mut failures, &format!("{label} checkDeadState"), real_dead, port_dead);
        with_habitat += usize::from(real_habitat != 0);
        with_tank += usize::from(real_tank != 0);
        dead += usize::from(real_dead);

        if get_from_memory::<u32>(entity + 0x128) != 0 {
            // `getGawkTile` is only defined for an entity that stands on a tile.
            let tile = unsafe { openzt_detour::generated::bfentity::GET_TILE.hooked()(entity as *const u32) };
            if tile != 0 {
                let seed = 0x1357_9bdfu32 ^ entity;
                save_to_memory(GAME_RNG, seed);
                let real_tile = real::get_gawk_tile(entity);
                let real_rng = get_from_memory::<u32>(GAME_RNG);
                save_to_memory(GAME_RNG, seed);
                let port_tile = unsafe { GET_GAWK_TILE.hooked()(this) } as u32;
                compare(&mut failures, &format!("{label} getGawkTile"), (real_tile, real_rng), (port_tile, get_from_memory::<u32>(GAME_RNG)));
                gawk += usize::from(real_tile != 0);
            }
        }

        io_redirect::begin_capture();
        let real_ok = real::save(entity, std::ptr::null());
        let real_bytes = io_redirect::end_capture();
        io_redirect::begin_capture();
        let port_ok = unsafe { SAVE.hooked()(this, std::ptr::null()) };
        let port_bytes = io_redirect::end_capture();
        compare(&mut failures, &format!("{label} save"), (real_ok, real_bytes), (port_ok, port_bytes));
    }
    if gawk == 0 {
        failures.push("no entity had a gawk tile".to_string());
    }
    tracing::info!("{test_name}: habitats={with_habitat} tanks={with_tank} dead={dead} gawk={gawk}");
    finish_test(test_name, failures, failure_log)
}
