//! Compares `BFEntity`'s field readers, writers and type forwards (production file `openzt/src/bfentity/leaves.rs`)
//! against vanilla on standalone entity buffers. The "real" pole runs the pre-detour body through
//! `leaf_real`, the "port" pole runs the address through `.hooked()`.

use openzt_detour::generated::bfentity::{
    CALC_SHADOW_WORLD_POSITION, GET_DEPTH, GET_ENTITY_TYPE, GET_HEIGHT, GET_ICON_ANIM, GET_ICON_ZOOM, GET_IDLE_ANIM, IS_REMOVED, IS_REMOVED_UNDO, IS_SNAP_TO_GROUND, IS_WALKABLE,
    SET_DRAW_DITHERED, SET_IS_REMOVED, SET_SELECTED, SET_STOP_AT_END, SET_VISIBLE,
};

use crate::bfentity::{leaves::test_real as real, BFENTITY_SIZE};
use crate::reimplementation_tests::harness::finish_test;
use crate::util::get_from_memory;

extern "thiscall" fn fake_type_is_walkable_by(_this: u32, other: u32) -> u32 {
    other.wrapping_add(0x77)
}

extern "thiscall" fn fake_get_idle_anim(_this: u32, flag: u32) -> u32 {
    0xabcd_0000 | (flag & 0xff)
}

/// An entity whose type and vtable are leaked fakes: every type word is distinct, and the vtable's `getIdleAnim`
/// slot answers a marker.
fn build_entity(seed: u32) -> u32 {
    let type_words: Vec<u32> = (0..0x40u32).map(|i| seed.wrapping_mul(0x9e37_79b9).wrapping_add(i * 0x0101_0101) | 0x0100_0001).collect();
    let type_object = Box::leak(type_words.into_boxed_slice()).as_ptr() as u32;
    let mut type_vtable = vec![0u32; 0x40];
    type_vtable[0x40 / 4] = fake_type_is_walkable_by as *const () as usize as u32;
    unsafe { (type_object as *mut u32).write(Box::leak(type_vtable.into_boxed_slice()).as_ptr() as u32) };
    // The walkable byte is a real `bool`, so it holds 0 or 1.
    unsafe { ((type_object + 0x56) as *mut u8).write((seed & 1) as u8) };
    let mut vtable = vec![0u32; 0x40];
    vtable[0x8c / 4] = fake_get_idle_anim as *const () as usize as u32;
    let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
    let mut words: Vec<u32> = (0..BFENTITY_SIZE as u32 / 4).map(|i| seed.wrapping_add(i).wrapping_mul(0x85eb_ca6b)).collect();
    words[0] = vtable;
    words[0x128 / 4] = type_object;
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn snapshot(entity: u32) -> Vec<u32> {
    (0..BFENTITY_SIZE as u32 / 4).map(|i| get_from_memory::<u32>(entity + i * 4)).collect()
}

fn compare(seed: u32, what: &str, real_value: u64, port_value: u64, failures: &mut Vec<String>) {
    if real_value != port_value {
        failures.push(format!("seed={seed:#x} {what}: real={real_value:#x} port={port_value:#x}"));
    }
}

/// `BFENTITY_LEAVES` - every leaf's return value and the entity's bytes afterwards.
pub(crate) fn run_bfentity_leaves_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITY_LEAVES";
    let mut failures: Vec<String> = Vec::new();

    for seed in [1u32, 2, 0x5555] {
        let (r, p) = (build_entity(seed), build_entity(seed));
        // Types differ between the poles, so compare answers by the type's own words, not by address.
        let type_word = |entity: u32, offset: u32| get_from_memory::<u32>(get_from_memory::<u32>(entity + 0x128) + offset);
        macro_rules! check {
            ($what:expr, $real:expr, $port:expr) => {
                compare(seed, $what, $real, $port, &mut failures)
            };
        }
        check!("isWalkable", real::is_walkable(r) as u64, unsafe { IS_WALKABLE.hooked()(p as *const u32) } as u64);
        check!("isRemoved", real::is_removed(r) as u64, unsafe { IS_REMOVED.hooked()(p as *const u32) } as u64);
        check!("isRemovedUndo", real::is_removed_undo(r) as u64, unsafe { IS_REMOVED_UNDO.hooked()(p as *const u32) } as u64);
        check!("isSnapToGround", real::is_snap_to_ground(r) as u64, unsafe { IS_SNAP_TO_GROUND.hooked()(p as *const u32) } as u64);
        check!("getIconZoom", real::get_icon_zoom(r) as u64, unsafe { GET_ICON_ZOOM.hooked()(p as *const u32) } as u64);
        check!("getHeight", real::get_height(r) as u64, unsafe { GET_HEIGHT.hooked()(p as *const u32) } as u64);
        check!("getDepth", real::get_depth(r, 0x1234) as u64, unsafe { GET_DEPTH.hooked()(p as *const u32, 0x1234 as *const u32) } as u64);
        check!("getIdleAnim", real::get_idle_anim(r, true) as u64, unsafe { GET_IDLE_ANIM.hooked()(p as *const u32, true) } as u64);
        check!("getIconAnim", real::get_icon_anim(r) as u64, unsafe { GET_ICON_ANIM.hooked()(p as *const u32) } as u64);
        check!("getEntityType word", type_word(r, 0x50) as u64, type_word(p, 0x50) as u64);
        let (real_type, port_type) = (real::get_entity_type(r), unsafe { GET_ENTITY_TYPE.hooked()(p as *const u32) });
        check!("getEntityType", (real_type == get_from_memory::<u32>(r + 0x128)) as u64, (port_type == get_from_memory::<u32>(p + 0x128)) as u64);

        check!("isWalkableBy", real::is_walkable_by(r, 0x40) as u64, unsafe { crate::bfentity::leaves::is_walkable_by(p, 0x40) } as u64);

        for (a, b) in [(false, false), (true, false), (false, true), (true, true)] {
            real::set_is_removed(r, a, b);
            unsafe { SET_IS_REMOVED.hooked()(p as *const u32, a, b) };
            real::set_visible(r, a);
            unsafe { SET_VISIBLE.hooked()(p as *const u32, a) };
            real::set_stop_at_end(r, b);
            unsafe { SET_STOP_AT_END.hooked()(p as *const u32, b) };
            real::set_selected(r, a);
            unsafe { SET_SELECTED.hooked()(p as *const u32, a) };
            real::set_draw_dithered(r, b, 0xdead_beef);
            unsafe { SET_DRAW_DITHERED.hooked()(p as *const u32, b, 0xdead_beef as *const u32) };
            let (rs, ps) = (snapshot(r), snapshot(p));
            for (i, (rw, pw)) in rs.iter().zip(&ps).enumerate() {
                // Words 0 and 0x128/4 are the per-pole vtable and type pointers.
                if i != 0 && i != 0x128 / 4 && rw != pw {
                    failures.push(format!("seed={seed:#x} writers ({a},{b}): +{:#x} real={rw:#x} port={pw:#x}", i * 4));
                }
            }
        }

        let (mut rx, mut ry, mut px, mut py) = (7i32, 9i32, 7i32, 9i32);
        real::calc_shadow_world_position(r, &mut rx, &mut ry);
        unsafe { CALC_SHADOW_WORLD_POSITION.hooked()(p as *const u32, &mut px, &mut py) };
        check!("calcShadowWorldPosition", ((rx as u32 as u64) << 32) | ry as u32 as u64, ((px as u32 as u64) << 32) | py as u32 as u64);
    }

    finish_test(test_name, failures, failure_log)
}

