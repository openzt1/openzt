//! `UNIT_TYPE_VIRTUALS_LIVE`: the `ZTUnitType` and `ZTAnimalType` virtuals other than the characteristic loaders, each
//! dispatched through the object's own vtable with the ports off (vanilla) and on (port): the anim symbol getters,
//! `getAnimRoot`, `setIdleAnimationWater`, `setAvailable` (its `updateDisplayLists` call recorded) and the three
//! resource loader forwards. Runs over every live unit-family type, plus standalone `ZTUnitType` and `ZTStaffType`
//! instances, which the zoo has none of.

use openzt_detour::generated::ztunittype::{LOAD_ANIMATIONS, LOAD_BSFUNCTIONS, LOAD_ICONS_NOARGS, SET_AVAILABLE};

use super::bfentitytype_config::{class_fixture_vtable, set_string};
use super::ztunittypes_config::{clone_unit_type, live_unit_family_types};
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::display_lists_recorder;
use crate::reimplementation_tests::harness::{finish_test, with_ports_off, write_battery_marker};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};

const MAX_FAILURES: usize = 40;

/// The ports a vanilla pole would otherwise reach by address: these virtuals jump into `BFUnitType`'s and
/// `BFEntityType`'s.
const PORTS: [&str; 4] = ["bfunittype", "bfentitytype", "ztunittype", "ztanimaltype"];

const UNIT_SLOTS: [(u32, &str); 6] =
    [(0xa4, "idle"), (0xa8, "walk"), (0xac, "trot"), (0xb0, "run"), (0xb4, "water_idle"), (0xb8, "swim")];
const ANIMAL_SLOTS: [(u32, &str); 2] = [(0xd4, "box_idle"), (0xd8, "egg_idle")];

const SLOT_SET_AVAILABLE: u32 = 0x3c;
const SLOT_GET_ANIM_ROOT: u32 = 0x28;
const SLOT_SET_IDLE_ANIMATION_WATER: u32 = 0xd0;

const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const UNIT_VTABLE_RVA: u32 = 0x0022_e404;

const AVAILABLE: u32 = 0xcc;
const WATER_IDLE_ANIM: u32 = 0x1b0;
const SWIMS: u32 = 0x17c;

fn read(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real: T, port: T) {
    if real != port && failures.len() < MAX_FAILURES {
        failures.push(format!("{label}: real={real:?} port={port:?}"));
    }
}

fn vanilla<R>(body: impl FnOnce() -> R) -> R {
    with_ports_off(&PORTS, body)
}

fn call_getter(this: u32, slot: u32) -> u32 {
    let getter: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, slot) };
    unsafe { getter(this) }
}

fn anim_root(this: u32) -> (bool, Vec<u8>, u32) {
    let mut out = Box::new([0u32; 3]);
    let address = out.as_mut_ptr() as u32;
    let get: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, SLOT_GET_ANIM_ROOT) };
    let returned = unsafe { get(this, address) };
    let result = (returned == address, object_bytes(address), read(address + 8).wrapping_sub(read(address)));
    crate::vanilla_string::free_buffer(address);
    result
}

fn water_step(this: u32) -> (bool, u32) {
    save_to_memory::<u32>(this + WATER_IDLE_ANIM, 0x1234_5678);
    let set: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, SLOT_SET_IDLE_ANIMATION_WATER) };
    let ok = low_byte_bool(unsafe { set(this) });
    (ok, read(this + WATER_IDLE_ANIM))
}

fn set_available(this: u32, available: bool) -> (u8, Vec<u32>) {
    save_to_memory::<u8>(this + AVAILABLE, 0x55);
    display_lists_recorder::begin_capture();
    let set: unsafe extern "thiscall" fn(u32, bool) = unsafe { virtual_method(this, SLOT_SET_AVAILABLE) };
    unsafe { set(this, available) };
    let calls = display_lists_recorder::end_capture();
    (get_from_memory::<u8>(this + AVAILABLE), calls)
}

fn live_types_with_slot(slot: u32, function: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut entry = world.entity_type_array_start;
    while entry != world.entity_type_array_end {
        let entity_type = read(entry);
        entry += 4;
        if entity_type != 0 && read(read(entity_type) + slot) == function {
            types.push(entity_type);
        }
    }
    types
}

extern "thiscall" fn user_name_id(_this: u32) -> u32 {
    19_500
}

pub(crate) fn run_unit_type_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UNIT_TYPE_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let live = live_unit_family_types();
    if live.is_empty() {
        failures.push("no live unit-family types".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let standalones =
        [build_standalone_unit_type(UnitTypeKind::Unit, 0, "", ""), build_standalone_unit_type(UnitTypeKind::Staff, 0, "", "")];
    let subjects: Vec<u32> = live.iter().copied().chain(standalones.iter().map(|fixture| fixture.address())).collect();

    let (mut getters, mut roots, mut water, mut water_found, mut available, mut forwards) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for &this in &subjects {
        let is_animal = read(this) == base + ANIMAL_VTABLE_RVA;
        let slots = UNIT_SLOTS.iter().chain(ANIMAL_SLOTS.iter().filter(|_| is_animal));
        for &(slot, text) in slots {
            let real = vanilla(|| call_getter(this, slot));
            let port = call_getter(this, slot);
            let label = format!("{this:#x} +{slot:#x}");
            compare(&mut failures, &label, real, port);
            compare(&mut failures, &format!("{label} text"), text.as_bytes().to_vec(), c_string_bytes(read(port)));
            getters += 1;
        }
        if is_animal {
            compare(&mut failures, &format!("{this:#x} getAnimRoot"), vanilla(|| anim_root(this)), anim_root(this));
            roots += 1;
        }
    }

    for &this in &live {
        let (saved_anim, saved_swims) = (read(this + WATER_IDLE_ANIM), get_from_memory::<u8>(this + SWIMS));
        for swims in [0u8, 1] {
            save_to_memory::<u8>(this + SWIMS, swims);
            let real = vanilla(|| water_step(this));
            let port = water_step(this);
            compare(&mut failures, &format!("{this:#x} setIdleAnimationWater swims={swims}"), real, port);
            water += 1;
            water_found += (port.1 != 0x1234_5678) as u32;
        }
        save_to_memory::<u8>(this + SWIMS, saved_swims);
        save_to_memory::<u32>(this + WATER_IDLE_ANIM, saved_anim);
    }

    for this in live_types_with_slot(SLOT_SET_AVAILABLE, SET_AVAILABLE.address) {
        let saved = get_from_memory::<u8>(this + AVAILABLE);
        for flag in [false, true] {
            let real = vanilla(|| set_available(this, flag));
            let port = set_available(this, flag);
            compare(&mut failures, &format!("{this:#x} setAvailable({flag})"), real.clone(), port);
            compare(&mut failures, &format!("{this:#x} setAvailable({flag}) lists"), real.1, vec![this]);
            available += 1;
        }
        save_to_memory::<u8>(this + AVAILABLE, saved);
    }

    // A user type is available whatever the caller asks for.
    let mut vtable: Vec<u32> = (0..0x40).map(|_| 0).collect();
    vtable[0x20 / 4] = user_name_id as extern "thiscall" fn(u32) -> u32 as usize as u32;
    vtable[SLOT_SET_AVAILABLE as usize / 4] = SET_AVAILABLE.address;
    let mut fake = vec![0u32; 0x1b4 / 4];
    fake[0] = vtable.as_ptr() as u32;
    let this = fake.as_mut_ptr() as u32;
    let real = vanilla(|| set_available(this, false));
    let port = set_available(this, false);
    compare(&mut failures, "user type setAvailable(false)", real, port.clone());
    compare(&mut failures, "user type stays available", port.0, 1);

    let bs_names = ["bIdle", "bWalk", "bNoSuchBehavior"].map(VanillaString::new);
    for &live_type in &live {
        for sub in [None, Some("NoSuchSub")] {
            let clones = [clone_unit_type(live_type, 0x1717_0000), clone_unit_type(live_type, 0x1717_0000)];
            if let Some(sub) = sub {
                for clone in clones {
                    set_string(clone + 0x10, sub.as_bytes());
                }
            }
            let [real_clone, port_clone] = clones;
            let label = format!("{live_type:#x} sub={sub:?}");

            let real = vanilla(|| unsafe { LOAD_ICONS_NOARGS.vanilla()(real_clone as *const u32) });
            let port = unsafe { LOAD_ICONS_NOARGS.hooked()(port_clone as *const u32) };
            compare(&mut failures, &format!("{label} loadIcons_noargs"), real, port);
            compare(&mut failures, &format!("{label} icons"), strings_at(real_clone + 0x1c), strings_at(port_clone + 0x1c));

            let real = vanilla(|| unsafe { LOAD_ANIMATIONS.vanilla()(real_clone as *const u32) });
            let port = unsafe { LOAD_ANIMATIONS.hooked()(port_clone as *const u32) };
            compare(&mut failures, &format!("{label} loadAnimations"), real, port);
            compare(&mut failures, &format!("{label} anim section"), object_bytes(real_clone + 0x38), object_bytes(port_clone + 0x38));

            for name in &bs_names {
                let mut real_out = PoolVec::four_byte_elements();
                let mut port_out = PoolVec::four_byte_elements();
                let real_vector = real_out.out_pointer() as u32;
                let port_vector = port_out.out_pointer() as u32;
                let real = vanilla(|| unsafe { LOAD_BSFUNCTIONS.vanilla()(real_clone as *const u32, real_vector as *const u32, name.as_ptr() as *const u32) });
                let port = unsafe { LOAD_BSFUNCTIONS.hooked()(port_clone as *const u32, port_vector as *const u32, name.as_ptr() as *const u32) };
                let label = format!("{label} loadBSFunctions {}", String::from_utf8_lossy(&name.bytes()));
                compare(&mut failures, &label, real, port);
                compare(&mut failures, &format!("{label} functions"), strings_at(real_vector), strings_at(port_vector));
            }
            forwards += 1;
        }
    }
    // The fixture vtable keeps the unit vtable's slots, so a clone dispatches the same virtuals as a `ZTUnitType`.
    let fixture = class_fixture_vtable(base + UNIT_VTABLE_RVA);
    compare(&mut failures, "fixture getter slot", read(base + UNIT_VTABLE_RVA + 0xa4), read(fixture + 0xa4));

    for fixture in standalones {
        compare(&mut failures, "standalone guard words", true, destroy_standalone_unit_type(fixture));
    }
    if water_found == 0 || available == 0 || roots == 0 {
        failures.push(format!("vacuous run: {water_found} water anims found, {available} setAvailable runs, {roots} anim roots"));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: {} types, {getters} getters, {roots} anim roots, {water} water steps ({water_found} stored), {available} setAvailable, {forwards} forward sets",
            subjects.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// The strings a `vector<char*>` at `vector` points at.
fn strings_at(vector: u32) -> Vec<Vec<u8>> {
    let (begin, end) = (read(vector), read(vector + 4));
    if begin == 0 || end < begin || end - begin > 0x1_0000 {
        return Vec::new();
    }
    (begin..end).step_by(4).map(|slot| c_string_bytes(read(slot))).collect()
}
