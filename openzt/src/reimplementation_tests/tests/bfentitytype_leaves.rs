//! Compares `BFEntityType`'s leaf methods (production file `openzt/src/bfentitytype/leaves.rs`) against vanilla. The
//! "real" pole runs the pre-detour body through `bfentitytype::live_support::real`, the "port" pole runs the address
//! through `.hooked()`.
//!
//! - `BFENTITYTYPE_DETOURS_ENABLED`: every detour is installed.
//! - `BFENTITYTYPE_LEAVES`: the id helpers over a dense sweep, then every method over fake types whose vtable slots are
//!   leaked fakes, plus the port's safe answers where vanilla would read null.
//! - `BFENTITYTYPE_LEAVES_LIVE`: every method over the live world's entity types.

use std::io::Write;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use openzt_detour::generated::{
    bfentitytype::{GET_BASE_ANIM, GET_BASE_USER_ID, GET_ICON_NAME, GET_USER_DATA, GET_USER_DATA_INDEX, IS_USER_TYPE, IS_USER_TYPE_ID, IS_WALKABLE_BY, NUM_ICONS, SET_AVAILABLE, SET_CHARACTERISTIC},
    poolalloc::DEALLOCATE as POOL_DEALLOCATE,
};
use tracing::error;

use crate::bfentitytype::{live_support as bfentitytype_live_support, live_support::real};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::ztunit::UNIT_TYPE_TAG_RVA;

const TYPE_WORDS: usize = 0x40;
const ENTITY_WORDS: usize = 0x1d0 / 4;
const MAX_FAILURES: usize = 40;
const NO_USER_DATA_RVA: u32 = 0x0023_8084;

static NUM_ICONS_CALLS: AtomicU32 = AtomicU32::new(0);
static FAKE_NAME_ID: AtomicI32 = AtomicI32::new(0);

extern "thiscall" fn fake_num_icons(_this: u32) -> i32 {
    NUM_ICONS_CALLS.fetch_add(1, Ordering::SeqCst);
    0x77
}

extern "thiscall" fn fake_get_name_id(_this: u32) -> i32 {
    FAKE_NAME_ID.load(Ordering::SeqCst)
}

fn unit_tag() -> u32 {
    get_module_base("zoo.exe") as u32 + UNIT_TYPE_TAG_RVA
}

/// The low byte says whether the tag is the unit tag; the upper bytes are garbage, as in vanilla.
extern "thiscall" fn fake_cast_true(_this: u32, tag: u32) -> u32 {
    0x5a5a_5a00 | (tag == unit_tag()) as u32
}

extern "thiscall" fn fake_cast_false(_this: u32, _tag: u32) -> u32 {
    0x5a5a_5a00
}

extern "thiscall" fn fake_no_animations_config(_this: u32) -> u32 {
    0
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn write_word(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

/// A fake type: every word distinct and non-zero, with a vtable of leaked fakes.
fn build_type(seed: u32, cast: extern "thiscall" fn(u32, u32) -> u32) -> u32 {
    let words: Vec<u32> = (0..TYPE_WORDS as u32).map(|i| seed.wrapping_mul(0x9e37_79b9).wrapping_add(i * 0x0101_0101) | 0x0100_0001).collect();
    let this = leak_words(words);
    let mut vtable = vec![0u32; 0x40];
    vtable[0x00 / 4] = fake_num_icons as *const () as usize as u32;
    vtable[0x1c / 4] = cast as *const () as usize as u32;
    vtable[0x20 / 4] = fake_get_name_id as *const () as usize as u32;
    vtable[0x30 / 4] = fake_no_animations_config as *const () as usize as u32;
    write_word(this, leak_words(vtable));
    // Booleans hold 0 or 1 like the real fields.
    for offset in [0x56u32, 0x57, 0xcc] {
        save_to_memory::<u8>(this + offset, ((seed >> (offset & 7)) & 1) as u8);
    }
    this
}

fn snapshot(address: u32, words: usize) -> Vec<u32> {
    (0..words as u32).map(|i| get_from_memory::<u32>(address + i * 4)).collect()
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        fail(failures, format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

pub(crate) fn run_bfentitytype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfentitytype_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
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

/// `BFENTITYTYPE_SET_CHARACTERISTIC`: every change type (and two unknown ones) over values that wrap and truncate, real
/// body against the port and the hooked address.
pub(crate) fn run_bfentitytype_set_characteristic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_SET_CHARACTERISTIC";
    let mut failures: Vec<String> = Vec::new();
    const VALUES: [i32; 11] = [0, 1, -1, 7, 50, -50, 99, 101, 250_000, i32::MAX, i32::MIN];
    let mut changed = 0u32;
    for start in VALUES {
        for value in VALUES {
            for change_type in [0u32, 1, 2, 3, u32::MAX] {
                let (mut by_real, mut by_port, mut by_hooked) = (start, start, start);
                real::set_characteristic(&mut by_real, value, change_type);
                unsafe {
                    crate::bfentitytype::set_characteristic(&mut by_port as *mut i32 as u32, value, change_type);
                    SET_CHARACTERISTIC.hooked()(&mut by_hooked as *mut i32 as *const i32, value, change_type as i32);
                }
                if (by_port != by_real || by_hooked != by_real) && failures.len() < MAX_FAILURES {
                    failures.push(format!("{start} change {change_type} by {value}: real {by_real} port {by_port} hooked {by_hooked}"));
                }
                changed += u32::from(by_real != start);
            }
        }
    }
    if changed == 0 {
        failures.push("no case changed the value".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

fn id_sweep() -> Vec<i32> {
    let base = get_from_memory::<i32>(get_module_base("zoo.exe") as u32 + 0x0023_8090);
    let mut ids: Vec<i32> = (0..=0x1_0000).collect();
    let pivots = [0, base, 55000, 22000 + 55000];
    for pivot in pivots {
        for delta in [-1, 0, 1, 18999, 19000, 19001, 21998, 21999, 22000, 22001, 55000, -19000, -21999, -22000] {
            ids.push(pivot.wrapping_add(delta));
            ids.push(pivot.wrapping_add(delta).wrapping_add(1));
            ids.push(pivot.wrapping_add(delta).wrapping_sub(1));
        }
    }
    ids.extend(74000..=77000);
    ids.extend([0xd6d8, 0xd6d9, -1, -2, -19000, -55000, i32::MIN, i32::MAX, 0x0100_0000, 0x00ff_ffff, 0x7f00_0000, 0xff00_0000u32 as i32, u32::MAX as i32, i32::MIN + 1]);
    ids
}

fn run_id_helpers(failures: &mut Vec<String>) {
    for id in id_sweep() {
        compare(failures, &format!("isUserTypeID({id})"), real::is_user_type_id(id), unsafe { IS_USER_TYPE_ID.hooked()(id) });
        compare(failures, &format!("getBaseUserID({id})"), real::get_base_user_id(id), unsafe { GET_BASE_USER_ID.hooked()(id) });
        compare(failures, &format!("getUserDataIndex({id:#x})"), real::get_user_data_index(id as u32), unsafe { GET_USER_DATA_INDEX.hooked()(id as u32) });
    }
}

fn run_icon_names(failures: &mut Vec<String>) {
    for count in [0usize, 1, 5] {
        let this = build_type(count as u32 + 1, fake_cast_false);
        let names: Vec<u32> = (0..count as u32).map(|i| 0xa000_0000 + i * 0x10).collect();
        let begin = if count == 0 { 0 } else { leak_words(names) };
        write_word(this + 0x1c, begin);
        write_word(this + 0x20, begin + count as u32 * 4);
        write_word(this + 0x24, begin + count as u32 * 4);
        compare(failures, &format!("numIcons count={count}"), real::num_icons(this), unsafe { NUM_ICONS.hooked()(this as *const u32) });
        for index in 0..count as i32 {
            NUM_ICONS_CALLS.store(0, Ordering::SeqCst);
            let real_name = real::get_icon_name(this, index);
            let real_calls = NUM_ICONS_CALLS.swap(0, Ordering::SeqCst);
            let port_name = unsafe { GET_ICON_NAME.hooked()(this as *const u32, index) };
            let port_calls = NUM_ICONS_CALLS.swap(0, Ordering::SeqCst);
            compare(failures, &format!("getIconName count={count} index={index}"), real_name, port_name);
            compare(failures, &format!("getIconName numIcons calls count={count} index={index}"), real_calls, port_calls);
            if real_calls != 1 {
                fail(failures, format!("getIconName count={count} index={index}: real called numIcons {real_calls} times"));
            }
        }
        for index in [count as i32, count as i32 + 3, -1, i32::MIN] {
            let answer = unsafe { GET_ICON_NAME.hooked()(this as *const u32, index) };
            if answer != 0 {
                fail(failures, format!("getIconName count={count} out-of-range index={index}: port={answer:#x}, expected 0"));
            }
        }
    }
}

fn run_user_data(failures: &mut Vec<String>) {
    let fallback = get_module_base("zoo.exe") as u32 + NO_USER_DATA_RVA;
    for count in [0usize, 1, 2, 5] {
        let this = build_type(count as u32 + 10, fake_cast_false);
        let thoughts: Vec<u32> = (0..count as u32).map(|i| 0xb000_0000 + i * 0x10).collect();
        let vector = leak_words(vec![if count == 0 { 0x1000 } else { leak_words(thoughts.clone()) }, 0, 0]);
        write_word(vector + 4, get_from_memory::<u32>(vector) + count as u32 * 4);
        write_word(vector + 8, get_from_memory::<u32>(vector) + count as u32 * 4);
        let block = leak_words(vec![vector, 0xc000_0001, 0xc000_0002, 0xc000_0003, 0xc000_0004]);
        let n = count as u32;
        for with_block in [true, false] {
            write_word(this + 0x78, if with_block { block } else { 0 });
            for kind in 0..=6u32 {
                for param2 in [0u32, 1 << 24, 2 << 24, n << 24, (n + 3) << 24, 0xff << 24, 0x00ff_ffff, 0xffff_ffff] {
                    let real_value = real::get_user_data(this, kind, param2 as i32);
                    let port_value = unsafe { GET_USER_DATA.hooked()(this as *const u32, kind, param2 as i32) } as u32;
                    compare(failures, &format!("getUserData count={count} block={with_block} kind={kind} param2={param2:#x}"), real_value, port_value);
                }
            }
        }
        if count == 0 {
            // Real vanilla returns the fallback address for an empty vector.
            let value = unsafe { GET_USER_DATA.hooked()(this as *const u32, 4, 1 << 24) } as u32;
            write_word(this + 0x78, block);
            let value_with_block = unsafe { GET_USER_DATA.hooked()(this as *const u32, 4, 1 << 24) } as u32;
            if value != fallback || value_with_block != fallback {
                fail(failures, format!("getUserData empty vector: {value:#x}/{value_with_block:#x}, expected {fallback:#x}"));
            }
        }
    }
    let this = build_type(99, fake_cast_false);
    write_word(this + 0x78, leak_words(vec![0, 1, 2, 3, 4]));
    let value = unsafe { GET_USER_DATA.hooked()(this as *const u32, 4, 1 << 24) } as u32;
    if value != fallback {
        fail(failures, format!("getUserData null usedThoughts: port={value:#x}, expected {fallback:#x}"));
    }
}

fn run_user_type_and_available(failures: &mut Vec<String>) {
    let base = get_from_memory::<i32>(get_module_base("zoo.exe") as u32 + 0x0023_8090);
    for name_id in [0, 100, 19000, 21999, 22000, base + 19000, 55000 + 20000, 55000, 74000, -1] {
        FAKE_NAME_ID.store(name_id, Ordering::SeqCst);
        let (r, p) = (build_type(7, fake_cast_false), build_type(7, fake_cast_false));
        compare(failures, &format!("isUserType id={name_id}"), real::is_user_type(r), unsafe { IS_USER_TYPE.hooked()(p as *const u32) });
        for seeded in [0u8, 1] {
            for available in [false, true] {
                save_to_memory::<u8>(r + 0xcc, seeded);
                save_to_memory::<u8>(p + 0xcc, seeded);
                real::set_available(r, available);
                unsafe { SET_AVAILABLE.hooked()(p as *const u32, available) };
                // Word 0 is the per-pole vtable pointer.
                let (rs, ps) = (snapshot(r, TYPE_WORDS), snapshot(p, TYPE_WORDS));
                for (i, (rw, pw)) in rs.iter().zip(&ps).enumerate() {
                    if i != 0 && rw != pw {
                        fail(failures, format!("setAvailable id={name_id} seeded={seeded} available={available}: +{:#x} real={rw:#x} port={pw:#x}", i * 4));
                    }
                }
            }
        }
    }
    FAKE_NAME_ID.store(0, Ordering::SeqCst);
}

fn build_other(cast: extern "thiscall" fn(u32, u32) -> u32, tall: u8, mode: u32) -> u32 {
    let other_type = build_type(0x21, cast);
    save_to_memory::<u8>(other_type + 0x58, tall);
    let mut words = vec![0x1111_1111u32; ENTITY_WORDS];
    words[0x128 / 4] = other_type;
    words[0x1bc / 4] = mode;
    leak_words(words)
}

fn run_is_walkable_by(failures: &mut Vec<String>) {
    let mut others = vec![(0u32, "null".to_string())];
    for (cast_name, cast) in [("unit", fake_cast_true as extern "thiscall" fn(u32, u32) -> u32), ("other", fake_cast_false)] {
        for mode in [0u32, 1, 2, 0x1_0001] {
            for tall in [0u8, 1, 0x80] {
                others.push((build_other(cast, tall, mode), format!("{cast_name} mode={mode} tall={tall:#x}")));
            }
        }
    }
    // A type that is not a unit type answers false from isCastClass in both poles; a null-typed `other` is port-only.
    for walkable in [0u8, 1] {
        for walkable_by_tall in [0u8, 1] {
            let this = build_type(3, fake_cast_false);
            save_to_memory::<u8>(this + 0x56, walkable);
            save_to_memory::<u8>(this + 0x57, walkable_by_tall);
            for (other, label) in &others {
                let real_value = real::is_walkable_by(this, *other) as u8;
                let port_value = unsafe { IS_WALKABLE_BY.hooked()(this as *const u32, *other as *const u32) } as u8;
                compare(failures, &format!("isWalkableBy walkable={walkable} byTall={walkable_by_tall} other={label}"), real_value, port_value);
            }
            let typeless = leak_words(vec![0x2222_2222u32; ENTITY_WORDS]);
            write_word(typeless + 0x128, 0);
            let value = unsafe { IS_WALKABLE_BY.hooked()(this as *const u32, typeless as *const u32) } as u32;
            if value != walkable as u32 {
                fail(failures, format!("isWalkableBy typeless other: port={value:#x}, expected {walkable}"));
            }
        }
    }
}

fn run_base_anim_port_only(failures: &mut Vec<String>) {
    let this = build_type(5, fake_cast_false);
    write_word(this + 0xd4, 0);
    let value = unsafe { GET_BASE_ANIM.hooked()(this as *const u32) } as u32;
    if value != 0 {
        fail(failures, format!("getBaseAnim null animations config: port={value:#x}, expected 0"));
    }
}

/// `BFENTITYTYPE_LEAVES`
pub(crate) fn run_bfentitytype_leaves_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LEAVES";
    let mut failures: Vec<String> = Vec::new();
    run_id_helpers(&mut failures);
    run_icon_names(&mut failures);
    run_user_data(&mut failures);
    run_user_type_and_available(&mut failures);
    run_is_walkable_by(&mut failures);
    run_base_anim_port_only(&mut failures);
    finish_test(test_name, failures, failure_log)
}

/// Whether vanilla `getBaseAnim` is safe to run on this type: it dereferences a null animations config and an empty key
/// list.
fn base_anim_is_safe(entity_type: u32) -> bool {
    if get_from_memory::<u32>(entity_type + 0xd4) != 0 {
        return true;
    }
    let animations_config: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, 0x30) };
    let config = unsafe { animations_config(entity_type) };
    let section = get_from_memory::<u32>(entity_type + 0xdc);
    if config == 0 || section == 0 {
        return false;
    }
    let mut keys = [0u32; 3];
    crate::bfconfigfile::get_keys(config, keys.as_mut_ptr() as u32, section);
    let (begin, end, capacity_end) = (keys[0], keys[1], keys[2]);
    if begin != 0 {
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, ((capacity_end.wrapping_sub(begin) as i32) >> 2 << 2) as u32) };
    }
    begin != 0 && begin != end
}

/// `BFENTITYTYPE_LEAVES_LIVE`
pub(crate) fn run_bfentitytype_leaves_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LEAVES_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();

    let others: Vec<u32> = std::iter::once(0)
        .chain((world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0 && get_from_memory::<u32>(entity + 0x128) != 0).take(40))
        .collect();

    let (mut types, mut icon_names, mut walkable_pairs, mut base_anims, mut base_anims_from_config, mut user_types) = (0, 0, 0, 0, 0, 0);
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type == 0 {
            continue;
        }
        types += 1;
        let label = format!("type {entity_type:#x}");
        let this = entity_type as *const u32;

        compare(&mut failures, &format!("{label} numIcons"), real::num_icons(entity_type), unsafe { NUM_ICONS.hooked()(this) });
        for index in 0..real::num_icons(entity_type).clamp(0, 64) {
            icon_names += 1;
            compare(&mut failures, &format!("{label} getIconName({index})"), real::get_icon_name(entity_type, index), unsafe { GET_ICON_NAME.hooked()(this, index) });
        }

        let real_is_user = real::is_user_type(entity_type);
        user_types += real_is_user as u32;
        compare(&mut failures, &format!("{label} isUserType"), real_is_user, unsafe { IS_USER_TYPE.hooked()(this) });

        if get_from_memory::<u32>(entity_type + 0x78) != 0 && get_from_memory::<u32>(get_from_memory::<u32>(entity_type + 0x78)) != 0 {
            for kind in 0..=5u32 {
                for param2 in [0u32, 1 << 24, 2 << 24, 3 << 24, 0xff << 24] {
                    compare(
                        &mut failures,
                        &format!("{label} getUserData({kind}, {param2:#x})"),
                        real::get_user_data(entity_type, kind, param2 as i32),
                        unsafe { GET_USER_DATA.hooked()(this, kind, param2 as i32) } as u32,
                    );
                }
            }
        } else {
            for kind in 0..=3u32 {
                compare(&mut failures, &format!("{label} getUserData({kind})"), real::get_user_data(entity_type, kind, 0), unsafe { GET_USER_DATA.hooked()(this, kind, 0) } as u32);
            }
        }

        let original = get_from_memory::<u8>(entity_type + 0xcc);
        for seeded in [0u8, 1] {
            for available in [false, true] {
                save_to_memory::<u8>(entity_type + 0xcc, seeded);
                real::set_available(entity_type, available);
                let real_byte = get_from_memory::<u8>(entity_type + 0xcc);
                save_to_memory::<u8>(entity_type + 0xcc, seeded);
                unsafe { SET_AVAILABLE.hooked()(this, available) };
                compare(&mut failures, &format!("{label} setAvailable(seed={seeded}, {available})"), real_byte, get_from_memory::<u8>(entity_type + 0xcc));
            }
        }
        save_to_memory::<u8>(entity_type + 0xcc, original);

        for &other in &others {
            walkable_pairs += 1;
            compare(
                &mut failures,
                &format!("{label} isWalkableBy(other={other:#x})"),
                real::is_walkable_by(entity_type, other) as u8,
                unsafe { IS_WALKABLE_BY.hooked()(this, other as *const u32) } as u8,
            );
        }

        if base_anims < 300 && base_anim_is_safe(entity_type) {
            base_anims += 1;
            base_anims_from_config += (get_from_memory::<u32>(entity_type + 0xd4) == 0) as u32;
            compare(&mut failures, &format!("{label} getBaseAnim"), real::get_base_anim(entity_type), unsafe { GET_BASE_ANIM.hooked()(this) } as u32);
        }
    }

    if types == 0 {
        fail(&mut failures, "no live entity types".to_string());
    }
    if walkable_pairs == 0 || base_anims == 0 {
        fail(&mut failures, format!("vacuous run: walkable_pairs={walkable_pairs} base_anims={base_anims}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={types} icon_names={icon_names} user_types={user_types} walkable_pairs={walkable_pairs} base_anims={base_anims} (via config {base_anims_from_config})"),
    );
    finish_test(test_name, failures, failure_log)
}
