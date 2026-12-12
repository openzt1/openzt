//! Compares `BFEntity`'s facing, position and animation functions (production file `openzt/src/bfentity/orientation.rs`)
//! and `GXMixer::getCurrentFrame` against vanilla. The "real" pole runs the pre-detour body, the "port" pole runs the
//! address through `.hooked()`.
//!
//! - `BFENTITY_DIR_TO_SET_FAKE`: `dirToSet` over fake animation records of several view counts and every direction and
//!   rotation.
//! - `GXMIXER_GET_CURRENT_FRAME_FAKE`: `getCurrentFrame` over fake mixers, both flag states and out-of-range set indices.
//! - `BFENTITY_ORIENTATION_LIVE`: `dirToSet`, `setWorldPos`, `snapToGrid`, `validatePosition` and `setDirection` over live
//!   entities, each run against the entity's saved bytes for both poles and compared afterwards; and `forceAnim` between
//!   same-type pairs.

use openzt_detour::generated::bfentity::{DIR_TO_SET, FORCE_ANIM, SET_DIRECTION, SET_WORLD_POS, SNAP_TO_GRID, VALIDATE_POSITION};

use crate::bfentity::{orientation::test_real as real, BFENTITY_SIZE};
use crate::globals::globals;
use crate::gxmixer::live_support::{build_fake_mixer, real as mixer_real};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::VanillaString;

const MAX_FAILURES: usize = 40;
const ENTITY_TYPE: u32 = 0x128;
const MIXER: u32 = 0x74;

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

/// `BFENTITY_DIR_TO_SET_FAKE`.
pub(crate) fn run_bfentity_dir_to_set_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_DIR_TO_SET_FAKE";
    let mut failures: Vec<String> = Vec::new();

    let entity = Box::leak(vec![0u32; BFENTITY_SIZE / 4].into_boxed_slice()).as_mut_ptr() as u32;
    for views in [0u32, 1, 3, 4, 5, 8] {
        let record = Box::leak(vec![0u32; 8].into_boxed_slice()).as_mut_ptr() as u32;
        save_to_memory(record + 0x10, 0x4000u32);
        save_to_memory(record + 0x14, 0x4000 + views * 0x1c);
        for view_rotation in 0..4u32 {
            let rotation = Box::leak(Box::new(view_rotation)) as *mut u32 as u32;
            for direction in (0..9u32).chain([u32::MAX, 100]) {
                let label = format!("views={views} rotation={view_rotation} direction={direction}");
                let (mut real_mirrored, mut port_mirrored) = (0x55u8, 0x55u8);
                let real_view = real::dir_to_set(entity, direction, &mut real_mirrored, record, rotation);
                let port_view = unsafe { DIR_TO_SET.hooked()(entity as *const u32, direction, &mut port_mirrored as *mut u8 as *const bool, record as *const u32, rotation as *const u32) };
                compare(&mut failures, &format!("{label} view"), real_view, port_view);
                compare(&mut failures, &format!("{label} mirrored"), real_mirrored, port_mirrored);
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `GXMIXER_GET_CURRENT_FRAME_FAKE`.
pub(crate) fn run_gxmixer_get_current_frame_fake_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "GXMIXER_GET_CURRENT_FRAME_FAKE";
    let mut failures: Vec<String> = Vec::new();

    for entries in 0..3usize {
        for anims in [&[][..], &[(10u32, 2u8, true)][..], &[(6, 0, true), (9, 3, true)][..]] {
            for flag in [0u8, 1, 0x7f] {
                for set_index in [0u32, 1, 5] {
                    for frame in [0u32, 1, 3, 11] {
                        for anim_index in [0u32, 1] {
                            let label = format!("entries={entries} anims={} flag={flag} set_index={set_index} frame={frame} anim_index={anim_index}", anims.len());
                            let fake = build_fake_mixer(entries, anims, 0);
                            for entry in 0..entries as u32 {
                                save_to_memory(get_from_memory::<u32>(fake.mixer) + entry * 12 + 8, flag);
                            }
                            save_to_memory(fake.mixer + 0x58, set_index);
                            save_to_memory(fake.mixer + 0x5c, frame);
                            save_to_memory(fake.mixer + 0x4c, anim_index);
                            let real_frame = mixer_real::get_current_frame(fake.mixer);
                            let port_frame = unsafe { crate::gxmixer::get_current_frame(fake.mixer) };
                            compare(&mut failures, &label, real_frame, port_frame);
                        }
                    }
                }
            }
        }
    }

    finish_test(test_name, failures, failure_log)
}

fn world_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0).collect()
}

fn snapshot(entity: u32) -> Vec<u32> {
    (0..BFENTITY_SIZE as u32 / 4).map(|index| get_from_memory::<u32>(entity + index * 4)).collect()
}

fn restore(entity: u32, bytes: &[u32]) {
    for (index, word) in bytes.iter().enumerate() {
        save_to_memory(entity + index as u32 * 4, *word);
    }
}

fn diff(label: &str, real_state: &[u32], port_state: &[u32], failures: &mut Vec<String>) {
    for (index, (r, p)) in real_state.iter().zip(port_state).enumerate() {
        if r != p && failures.len() < MAX_FAILURES {
            failures.push(format!("{label}: +{:#x} real={r:#x} port={p:#x}", index * 4));
        }
    }
}

/// The `{anim, sound, flag}` entries of the entity's mixer links (`+0x74`).
fn mixer_links(entity: u32) -> Vec<[u32; 3]> {
    let (begin, end) = (get_from_memory::<u32>(entity + MIXER), get_from_memory::<u32>(entity + MIXER + 4));
    (begin..end).step_by(12).map(|link| [get_from_memory::<u32>(link), get_from_memory::<u32>(link + 4), get_from_memory::<u8>(link + 8) as u32]).collect()
}

/// `BFENTITY_ORIENTATION_LIVE`.
pub(crate) fn run_bfentity_orientation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_ORIENTATION_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let candidates: Vec<u32> = world_entities().into_iter().filter(|&entity| get_from_memory::<u32>(entity + ENTITY_TYPE) != 0).take(500).collect();
    if candidates.is_empty() {
        failures.push("no live entities".to_string());
    }
    let mut mirrored_seen = false;

    for &entity in &candidates {
        let this = entity as *const u32;
        let saved = snapshot(entity);
        let label = format!("entity {entity:#x}");

        // `dirToSet` with no animation set: the type's idle animation decides the view count.
        for direction in 0..9u32 {
            let (mut real_mirrored, mut port_mirrored) = (0x55u8, 0x55u8);
            let real_view = real::dir_to_set(entity, direction, &mut real_mirrored, 0, 0);
            let port_view = unsafe { DIR_TO_SET.hooked()(this, direction, &mut port_mirrored as *mut u8 as *const bool, std::ptr::null(), std::ptr::null()) };
            compare(&mut failures, &format!("{label} dirToSet({direction}) view"), real_view, port_view);
            compare(&mut failures, &format!("{label} dirToSet({direction}) mirrored"), real_mirrored, port_mirrored);
            mirrored_seen |= real_mirrored == 1;
        }

        let position = get_from_memory::<[i32; 3]>(entity + 0x114);
        let moved = [position[0] + 13, position[1] - 7, position[2] + 3];
        let mut scenarios: Vec<(String, Box<dyn Fn(bool)>)> = Vec::new();
        scenarios.push((
            "setWorldPos".to_string(),
            Box::new(move |port| {
                if port {
                    unsafe { SET_WORLD_POS.hooked()(this, moved.as_ptr() as *const glam::IVec3) }
                } else {
                    real::set_world_pos(entity, moved.as_ptr() as u32)
                }
            }),
        ));
        scenarios.push((
            "snapToGrid".to_string(),
            Box::new(move |port| {
                if port {
                    unsafe { SNAP_TO_GRID.hooked()(this) }
                } else {
                    real::snap_to_grid(entity)
                }
            }),
        ));
        for snap in [true, false] {
            scenarios.push((
                format!("validatePosition({snap})"),
                Box::new(move |port| {
                    if port {
                        unsafe { VALIDATE_POSITION.hooked()(this, snap) }
                    } else {
                        real::validate_position(entity, snap)
                    }
                }),
            ));
        }
        for direction in [0u32, 1, 3, 4, 6, 7, 8, u32::MAX] {
            scenarios.push((
                format!("setDirection({direction})"),
                Box::new(move |port| {
                    if port {
                        unsafe { SET_DIRECTION.hooked()(this, direction) }
                    } else {
                        real::set_direction(entity, direction)
                    }
                }),
            ));
        }
        for (name, run) in &scenarios {
            run(false);
            let real_state = snapshot(entity);
            restore(entity, &saved);
            run(true);
            let port_state = snapshot(entity);
            restore(entity, &saved);
            diff(&format!("{label} {name}"), &real_state, &port_state, &mut failures);
        }
    }
    if !mirrored_seen {
        failures.push("no entity produced a mirrored view".to_string());
    }

    // `forceAnim` changes the mixer's buffers, so it runs on two entities of one type rather than on a saved copy.
    let mut forced = 0;
    for name in ["", "idle", "no such animation"] {
        let text = VanillaString::new(name);
        let pairs = candidates.iter().enumerate().filter_map(|(index, &first)| {
            candidates[index + 1..].iter().find(|&&second| get_from_memory::<u32>(first + ENTITY_TYPE) == get_from_memory::<u32>(second + ENTITY_TYPE)).map(|&second| (first, second))
        });
        for (first, second) in pairs.take(4) {
            let real_result = real::force_anim(first, text.as_ptr() as u32);
            let port_result = unsafe { FORCE_ANIM.hooked()(second as *const u32, text.as_ptr() as *const u32) };
            let label = format!("forceAnim({name:?}) on {first:#x}/{second:#x}");
            compare(&mut failures, &format!("{label} result"), real_result, port_result);
            if real_result {
                forced += 1;
                compare(&mut failures, &format!("{label} links"), mixer_links(first), mixer_links(second));
                compare(&mut failures, &format!("{label} links-changed byte"), get_from_memory::<u8>(first + 0xd6), get_from_memory::<u8>(second + 0xd6));
            }
        }
    }
    if forced == 0 {
        failures.push("forceAnim never found an animation: only its failure paths were compared".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
