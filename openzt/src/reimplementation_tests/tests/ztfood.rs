//! Compares `ZTFood` (production file `openzt/src/ztfood.rs`) against vanilla. The "real" pole runs the pre-detour body
//! through `ztfood::test_real`, the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTFOOD_DETOURS_ENABLED`: every detour is installed.
//! - `ZTFOOD_LIVE`: over each live food type, standalone entities: the constructor, `getFullness` over a sweep of unit
//!   counts and maximums, `createName`, `setAnimation` and `changedFoodValue`, then the destructor.

use std::io::Write;

use openzt_detour::generated::ztfood::{CHANGED_FOOD_VALUE, CONSTRUCTOR, CREATE_NAME, DESTRUCTOR_1, GET_FULLNESS, SET_ANIMATION};
use tracing::error;

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::object_bytes;
use crate::ztfood::{live_support as ztfood_live_support, test_real as real};
use crate::ztscenery::ZTSCENERY_SIZE;

const FOOD_TAG_RVA: u32 = 0x0023_86c0;
const TYPE_MAX_UNITS: u32 = 0x118;
const NAME: u32 = 0x108;
const MIXER: u32 = 0x74;
const MAX_FAILURES: usize = 40;
const MAX_TYPES: usize = 12;

pub(crate) fn run_ztfood_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFOOD_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = ztfood_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

pub(super) fn food_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let tag = get_module_base("zoo.exe") as u32 + FOOD_TAG_RVA;
    (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity_type| {
            entity_type != 0 && {
                let is_cast_class: extern "thiscall" fn(u32, u32) -> bool = unsafe { crate::util::virtual_method(entity_type, 0x1c) };
                is_cast_class(entity_type, tag)
            }
        })
        .take(MAX_TYPES)
        .collect()
}

pub(super) fn allocate() -> u32 {
    Box::leak(vec![0xcdcd_cdcdu32; ZTSCENERY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32
}

/// The words a constructor or an animation change decides: the vtable, the scalar block, the name, and the first entry of
/// each of the mixer's two link arrays.
pub(super) fn observe(entity: u32) -> Vec<Vec<u32>> {
    let scalars: Vec<u32> = std::iter::once(0).chain((0x114..0x158).step_by(4)).chain([0x13c]).map(|offset| get_from_memory::<u32>(entity + offset)).collect();
    let name: Vec<u32> = object_bytes(entity + NAME).into_iter().map(u32::from).collect();
    let mixer = entity + MIXER;
    let first_entry = |begin_offset: u32| -> Vec<u32> {
        let (begin, end) = (get_from_memory::<u32>(mixer + begin_offset), get_from_memory::<u32>(mixer + begin_offset + 4));
        if begin == 0 || end <= begin {
            Vec::new()
        } else {
            vec![get_from_memory(begin), get_from_memory(begin + 4), u32::from(get_from_memory::<u8>(begin + 8)), (end - begin) / 12]
        }
    };
    let flags: Vec<u32> = [0x58u32, 0x4c, 0x61, 0x62, 0x63].iter().map(|&offset| u32::from(get_from_memory::<u8>(mixer + offset))).collect();
    vec![scalars, name, first_entry(0), first_entry(0x0c), flags]
}

/// `ZTFOOD_LIVE`.
pub(crate) fn run_ztfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTFOOD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = food_types();
    if types.is_empty() {
        failures.push("no live food type".to_string());
    }
    let (mut levels, mut animated) = ([0u32; 3], 0u32);

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let (r, p) = (allocate(), allocate());
        real::constructor(r, entity_type);
        unsafe { CONSTRUCTOR.hooked()(p as *const u32, entity_type as i32) };
        for (index, (real_part, port_part)) in observe(r).into_iter().zip(observe(p)).enumerate() {
            compare(&mut failures, &format!("{label} constructor part {index}"), real_part, port_part);
        }
        animated += u32::from(!observe(r)[2].is_empty());

        let original_max = get_from_memory::<u32>(entity_type + TYPE_MAX_UNITS);
        for max in [original_max, 0, 1, 2, 3, 7, 100, (-4i32) as u32] {
            save_to_memory(entity_type + TYPE_MAX_UNITS, max);
            let span = (max as i32).clamp(1, 100) * 2 + 4;
            for units in (-3..=span).chain([i32::MAX, i32::MIN]) {
                save_to_memory(r + crate::ztscenery::FOOD_UNITS, units as u32);
                save_to_memory(p + crate::ztscenery::FOOD_UNITS, units as u32);
                let (real_level, port_level) = (real::get_fullness(r), unsafe { GET_FULLNESS.hooked()(p as *const u32) });
                compare(&mut failures, &format!("{label} max {} units {units} getFullness", max as i32), real_level, port_level);
                levels[(real_level as usize).min(2)] += 1;
            }
        }
        save_to_memory(entity_type + TYPE_MAX_UNITS, original_max);

        for units in [0, 1, 2, original_max as i32 / 2, original_max as i32, original_max as i32 + 3] {
            save_to_memory(r + crate::ztscenery::FOOD_UNITS, units as u32);
            save_to_memory(p + crate::ztscenery::FOOD_UNITS, units as u32);
            real::create_name(r);
            unsafe { CREATE_NAME.hooked()(p as *const u32) };
            compare(&mut failures, &format!("{label} units {units} createName"), object_bytes(r + NAME), object_bytes(p + NAME));
            for flag in [0u8, 1] {
                real::set_animation(r, flag);
                unsafe { SET_ANIMATION.hooked()(p as *const u32, flag) };
                for (index, (real_part, port_part)) in observe(r).into_iter().zip(observe(p)).enumerate() {
                    compare(&mut failures, &format!("{label} units {units} flag {flag} setAnimation part {index}"), real_part, port_part);
                }
            }
            real::changed_food_value(r);
            unsafe { CHANGED_FOOD_VALUE.hooked()(p as *const u32) };
            for (index, (real_part, port_part)) in observe(r).into_iter().zip(observe(p)).enumerate() {
                compare(&mut failures, &format!("{label} units {units} changedFoodValue part {index}"), real_part, port_part);
            }
        }

        real::destructor(r);
        unsafe { DESTRUCTOR_1.hooked()(p as *const u32) };
        compare(&mut failures, &format!("{label} destructor vtable"), get_from_memory::<u32>(r), get_from_memory::<u32>(p));
    }
    if animated == 0 {
        failures.push("no food type put an animation on the mixer".to_string());
    }
    if levels.contains(&0) {
        failures.push(format!("a fullness level was never reached: {levels:?}"));
    }
    tracing::info!("{test_name}: types={} animated={animated} levels={levels:?}", types.len());
    finish_test(test_name, failures, failure_log)
}
