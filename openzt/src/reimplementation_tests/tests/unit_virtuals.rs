//! `UNIT_VIRTUALS_LIVE`: the unit, animal and guest virtuals that do not draw (`ztunit/virtuals.rs`,
//! `ztanimal/virtuals.rs`, `ztguest/virtuals.rs`) against vanilla. The vanilla pole runs `.vanilla()` with the ports it
//! reaches switched off; the port pole runs `.hooked()`. Queries run on live units, mutators on twins or fakes. The
//! drawing virtuals are compared in `bfentity_draw.rs`.

use std::sync::Mutex;

use openzt_detour::generated::{
    uielement::LOAD_STATE,
    ztassignhabitatmode::NULLSUB as RETURN_ZERO_ONE_ARGUMENT,
    ztmapview::VF_RETURN0 as RETURN_ZERO_TWO_ARGUMENTS,
    ztanimal::{FORCE_UIUPDATE as ANIMAL_FORCE_UIUPDATE, GET_HABITAT_FROM_VA, PICK_DEST as ANIMAL_PICK_DEST, VF_RETURN0_0, VF_RETURN0_1},
    ztguest::{DESTRUCTOR_1, FORCE_UIUPDATE as GUEST_FORCE_UIUPDATE, GET_HABITAT, GET_PATH_AWAY_FROM_TARGET, SET_RETURN_BUILDING_STRING, VF_RETURN0},
    ztunit::{GET_RETURN_BUILDING_STRING, GET_TERRAIN_COST, INVALIDATE_TARGET, IS_NEED_SATISFIER, PICK_DEST},
};

use super::bfunit_destinations::cog_goal;
use super::real_unit::{build_kind, build_unit, destroy_unit, flush_path_failure_cache, live_animal_types, live_type_of_kind, place_at, sample_tiles, with_rand_seed, Kind};
use crate::bfunit::{bfunit_offsets, live_support::real_tick};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off};
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::vanilla_string::{self, VanillaString};
use crate::ztaimgr::live_support::{TargetList, VanillaPool};
use crate::ztunit::{unit_offsets, virtuals::FENCES_OK};

const PORTS: &[&str] = &["ztunit", "ztanimal", "ztguest", "bfunit", "bfentity"];
const MAX_FAILURES: usize = 30;

const ENTITY_TYPE: u32 = 0x128;
const POSITION: u32 = 0x114;
const RETURN_BUILDING_STRING: u32 = 0x288;
const ANIMAL_PANEL_DIRTY_RVA: u32 = 0x0023_9531;
const GUEST_PANEL_DIRTY_RVA: u32 = 0x0023_90df;
const RETURN_STRING_RVA: u32 = 0x0025_5a10;

const UNIT_TYPE_TAG_RVA: u32 = 0x0023_86b0;
const ANIMAL_TYPE_TAG_RVA: u32 = 0x0023_8690;
const GUEST_TYPE_TAG_RVA: u32 = 0x0023_8700;

/// `ZTUnit`, `ZTMaint`, `ZTStaff`, `ZTHelicopter`, `ZTKeeper`, `ZTGuide`, `ZTAnimal`, `ZTGuest` vtables.
const ALL_UNITS: [u32; 8] = [0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x62ff54, 0x630f88];
const ANIMAL_VTABLE: [u32; 1] = [0x62ff54];
const GUEST_VTABLE: [u32; 1] = [0x630f88];
const UNIT_VTABLE: [u32; 1] = [0x62fa44];
/// `ZTStaff`, `ZTMaint`, `ZTKeeper`, `ZTGuide` and `ZTHelicopter`.
const STAFF_VTABLES: [u32; 5] = [0x62ed84, 0x62ea54, 0x62f3e4, 0x62f714, 0x62f0b4];
/// `UIElement` and `ZTMiniMap`, two of the UI classes folded onto `loadState`.
const UI_VTABLES: [u32; 2] = [0x63203c, 0x631be8];
/// The one non-unit class folded onto the constant virtuals.
const OTHER_VTABLE: [u32; 1] = [0x6309c4];
const JMP: u8 = 0xe9;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn casts_to(entity: u32, tag_rva: u32) -> bool {
    let entity_type = word(entity + ENTITY_TYPE);
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u8 = unsafe { function_at(word(word(entity_type) + 0x1c)) };
    unsafe { is_cast_class(entity_type, module_address(tag_rva)) != 0 }
}

/// Up to three live units of each class.
fn live_units() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let mut seen: std::collections::HashMap<u32, usize> = Default::default();
    (world.entity_array_start()..world.entity_array_end())
        .step_by(4)
        .map(word)
        .filter(|&entity| entity != 0 && word(entity + ENTITY_TYPE) != 0 && casts_to(entity, UNIT_TYPE_TAG_RVA))
        .filter(|&entity| {
            let count = seen.entry(word(entity)).or_default();
            *count += 1;
            *count <= 3
        })
        .collect()
}

/// The unit's tile and its neighbours that are on the map.
fn tiles_around(unit: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    let (x, y) = (get_from_memory::<i32>(unit + POSITION) / 64, get_from_memory::<i32>(unit + POSITION + 4) / 64);
    (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
        .filter(|&(x, y)| x >= 0 && y >= 0 && (x as u32) < world.map_x_size && (y as u32) < world.map_y_size)
        .map(|(x, y)| world.get_tile_ptr(x as u32, y as u32))
        .collect()
}

/// Everything the query virtuals answer about one unit.
fn answers(unit: u32, port: bool) -> Vec<(String, u32)> {
    let this = unit as *const u32;
    let mut out = Vec::new();
    let mut push = |label: String, value: u32| out.push((label, value));
    let position = glam::IVec3::new(1, 2, 3);
    macro_rules! pole {
        ($def:expr) => {
            if port { $def.hooked() } else { $def.vanilla() }
        };
    }
    unsafe {
        push("isNeedSatisfier".into(), u32::from(pole!(IS_NEED_SATISFIER)(this, this, &position)));
        push("VF_RETURN0 (guest)".into(), u32::from(pole!(VF_RETURN0)(this, 7, true)));
        push("VF_RETURN0_0".into(), pole!(VF_RETURN0_0)(this, 1, 2, 3));
        push("VF_RETURN0_1".into(), u32::from(pole!(VF_RETURN0_1)(this, 1, 2, 3)));
        push("getReturnBuildingString".into(), pole!(GET_RETURN_BUILDING_STRING)(this) as u32);
        push("loadState".into(), u32::from(pole!(LOAD_STATE)(this, this, 0x70)));
        push("+0x220".into(), pole!(RETURN_ZERO_TWO_ARGUMENTS)(this, 1, 2));
        push("+0x2f8".into(), pole!(RETURN_ZERO_ONE_ARGUMENT)(this, 1));
        for (index, tile) in tiles_around(unit).into_iter().enumerate() {
            push(format!("getTerrainCost tile {index}"), pole!(GET_TERRAIN_COST)(this, tile as *const u32) as u32);
            for direction in 0..8 {
                let (mut penalty, mut slowed) = (0xaau8, 0xaau8);
                let answer = pole!(FENCES_OK)(this, tile as *const u32, direction, &mut penalty as *mut u8 as *const bool, &mut slowed as *mut u8 as *const bool);
                push(format!("fencesOK tile {index} direction {direction}"), u32::from_le_bytes([answer as u8, penalty, slowed, 0]));
            }
        }
        if casts_to(unit, ANIMAL_TYPE_TAG_RVA) {
            push("getHabitatFromVA".into(), pole!(GET_HABITAT_FROM_VA)(this));
        }
        if casts_to(unit, GUEST_TYPE_TAG_RVA) {
            push("getHabitat".into(), pole!(GET_HABITAT)(this) as u32);
        }
    }
    out
}

/// The panel's dirty byte after `forceUIUpdate` from clear.
fn forced_update(definition: unsafe extern "thiscall" fn(*const u32), flag_rva: u32, unit: u32) -> u8 {
    let flag = module_address(flag_rva);
    let saved: u8 = get_from_memory(flag);
    save_to_memory(flag, 0u8);
    unsafe { definition(unit as *const u32) };
    let after = get_from_memory(flag);
    save_to_memory(flag, saved);
    after
}

static PICKED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

extern "thiscall" fn record_pick_random_dest(this: u32, position: u32) {
    PICKED.lock().unwrap().push((this, position));
}

fn state(unit: u32) -> ((Vec<u8>, u32, Vec<u32>), Vec<[i32; 3]>, [i32; 3], u32) {
    (cog_goal(unit), TargetList::of_unit(unit).positions(), get_from_memory(unit + bfunit_offsets::DESTINATION), get_from_memory(unit + bfunit_offsets::MOVE_MODE))
}

/// `(bytes, length, capacity, terminator)` of the return building string of a fake guest that held `before` when
/// `setReturnBuildingString` was given `after`, or its own string for `None`.
fn assigned(target: unsafe extern "thiscall" fn(*const u32, *const u32), before: &str, after: Option<&str>) -> (Vec<u8>, u32, u32, u8) {
    let guest = FakeObject::<class::ZtGuest>::new();
    let string = guest.addr() + RETURN_BUILDING_STRING;
    vanilla_string::construct_range(string, before.as_ptr() as u32, before.as_ptr() as u32 + before.len() as u32);
    let source = after.map(VanillaString::new);
    unsafe { target(guest.addr() as *const u32, source.as_ref().map_or(string as *const u32, |source| source.as_ptr())) };
    let [begin, end, capacity]: [u32; 3] = get_from_memory(string);
    let result = (vanilla_string::object_bytes(string), end - begin, capacity - begin, get_from_memory(end));
    vanilla_string::free_buffer(string);
    result
}

pub(crate) fn run_unit_virtuals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "UNIT_VIRTUALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let units = live_units();
    let animals: Vec<u32> = units.iter().copied().filter(|&unit| casts_to(unit, ANIMAL_TYPE_TAG_RVA)).collect();
    let guests: Vec<u32> = units.iter().copied().filter(|&unit| casts_to(unit, GUEST_TYPE_TAG_RVA)).collect();
    if animals.is_empty() || guests.is_empty() {
        return finish_test(test_name, vec!["the live world needs an animal and a guest".to_string()], failure_log);
    }

    let slots: [(u32, u32, &[u32]); 27] = [
        (LOAD_STATE.address, 0x15c, &STAFF_VTABLES),
        (LOAD_STATE.address, 0x40, &UI_VTABLES),
        (RETURN_ZERO_TWO_ARGUMENTS.address, 0x220, &ALL_UNITS),
        (RETURN_ZERO_TWO_ARGUMENTS.address, 0x224, &ALL_UNITS),
        (RETURN_ZERO_TWO_ARGUMENTS.address, 0x38, &OTHER_VTABLE),
        (RETURN_ZERO_TWO_ARGUMENTS.address, 0x3c, &OTHER_VTABLE),
        (RETURN_ZERO_ONE_ARGUMENT.address, 0x2f8, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x630f88]),
        (RETURN_ZERO_ONE_ARGUMENT.address, 0x34, &OTHER_VTABLE),
        (ANIMAL_FORCE_UIUPDATE.address, 0x2d0, &ANIMAL_VTABLE),
        (GUEST_FORCE_UIUPDATE.address, 0x2d0, &GUEST_VTABLE),
        (ANIMAL_PICK_DEST.address, 0x1f0, &ANIMAL_VTABLE),
        (PICK_DEST.address, 0x1f0, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x630f88]),
        (GET_HABITAT_FROM_VA.address, 0x240, &ANIMAL_VTABLE),
        (GET_HABITAT.address, 0x24c, &GUEST_VTABLE),
        (GET_PATH_AWAY_FROM_TARGET.address, 0x30c, &GUEST_VTABLE),
        (SET_RETURN_BUILDING_STRING.address, 0x29c, &GUEST_VTABLE),
        (INVALIDATE_TARGET.address, 0x17c, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x630f88]),
        (IS_NEED_SATISFIER.address, 0x278, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714]),
        (GET_RETURN_BUILDING_STRING.address, 0x2a0, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x62ff54]),
        (FENCES_OK.address, 0x158, &UNIT_VTABLE),
        (GET_TERRAIN_COST.address, 0x164, &UNIT_VTABLE),
        (VF_RETURN0.address, 0x300, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x630f88]),
        (VF_RETURN0_0.address, 0x214, &ALL_UNITS),
        (VF_RETURN0_1.address, 0x27c, &[0x62fa44, 0x62ea54, 0x62ed84, 0x62f0b4, 0x62f3e4, 0x62f714, 0x62ff54]),
        (openzt_detour::generated::ztunit::SHOW_GOAL_INFO.address, 0x1dc, &ALL_UNITS),
        (openzt_detour::generated::ztanimal::DRAW.address, 0x58, &ANIMAL_VTABLE),
        (openzt_detour::generated::ztguest::DRAW.address, 0x58, &GUEST_VTABLE),
    ];
    for (address, slot, vtables) in slots {
        for &vtable in vtables {
            let held = word(vtable + slot);
            if held != address {
                failures.push(format!("vtable {vtable:#x} slot {slot:#x} holds {held:#x}, not {address:#x}"));
            }
        }
    }

    // A detour that was never installed leaves both poles running vanilla.
    for address in [LOAD_STATE.address, RETURN_ZERO_TWO_ARGUMENTS.address, RETURN_ZERO_ONE_ARGUMENT.address] {
        if get_from_memory::<u8>(address) != JMP {
            failures.push(format!("{address:#x} is not detoured"));
        }
    }

    // Whichever pole asks first builds the string, so the port asks first.
    let text = unsafe { GET_RETURN_BUILDING_STRING.hooked()(units[0] as *const u32) } as u32;
    let [begin, end, capacity]: [u32; 3] = get_from_memory(text);
    if text != module_address(RETURN_STRING_RVA) || begin != end || capacity != end + 1 || get_from_memory::<u8>(end) != 0 {
        failures.push(format!("getReturnBuildingString {text:#x} holds {:?}", [begin, end, capacity]));
    }

    let real: Vec<_> = with_ports_off(PORTS, || units.iter().map(|&unit| answers(unit, false)).collect());
    let mut compared = 0;
    for (&unit, real) in units.iter().zip(real) {
        for ((label, real), (_, port)) in real.into_iter().zip(answers(unit, true)) {
            compared += 1;
            if real != port && failures.len() < MAX_FAILURES {
                failures.push(format!("{label} unit {unit:#x} class {:#x}: real={real:#x} port={port:#x}", word(unit)));
            }
        }
    }

    for (name, definition, flag, unit) in [
        ("animal", ANIMAL_FORCE_UIUPDATE, ANIMAL_PANEL_DIRTY_RVA, animals[0]),
        ("guest", GUEST_FORCE_UIUPDATE, GUEST_PANEL_DIRTY_RVA, guests[0]),
    ] {
        let real = with_ports_off(PORTS, || forced_update(unsafe { definition.vanilla() }, flag, unit));
        let port = forced_update(unsafe { definition.hooked() }, flag, unit);
        if real != port {
            failures.push(format!("{name} forceUIUpdate: real={real} port={port}"));
        }
    }

    let strings = ["", "abc", "a rather longer building name than any other"];
    for before in strings {
        for after in strings.map(Some).into_iter().chain([Some("abcd"), None]) {
            let real = with_ports_off(PORTS, || assigned(unsafe { SET_RETURN_BUILDING_STRING.vanilla() }, before, after));
            let port = assigned(unsafe { SET_RETURN_BUILDING_STRING.hooked() }, before, after);
            if real != port {
                failures.push(format!("setReturnBuildingString {before:?} to {after:?}: real={real:?} port={port:?}"));
            }
        }
    }

    for (name, definition) in [("ZTUnit", PICK_DEST), ("ZTAnimal", ANIMAL_PICK_DEST)] {
        let mut unit = FakeObject::<class::AnyUnit>::new();
        let mut vtable = vec![0u32; 0x400 / 4];
        vtable[0x1f4 / 4] = record_pick_random_dest as *const () as u32;
        unit.write(0, vtable.as_ptr() as u32);
        let position = glam::IVec3::new(9, 8, 7);
        PICKED.lock().unwrap().clear();
        with_ports_off(PORTS, || unsafe { definition.vanilla()(unit.addr() as *const u32, &position) });
        let real = std::mem::take(&mut *PICKED.lock().unwrap());
        unsafe { definition.hooked()(unit.addr() as *const u32, &position) };
        let port = std::mem::take(&mut *PICKED.lock().unwrap());
        if real != port || real.len() != 1 {
            failures.push(format!("{name}::pickDest: real={real:x?} port={port:x?}"));
        }
    }

    let tile = sample_tiles(1)[0];
    for ty in live_animal_types(2) {
        for nodes in [0, 3] {
            let twins = [build_unit(ty), build_unit(ty)];
            for unit in twins {
                place_at(unit, tile);
                real_tick::goal_set(unit, 0x1c, 1);
                for index in 0..nodes {
                    unsafe { TargetList::of_unit(unit).push_back(&mut VanillaPool, [index, index + 1, 0]) };
                }
            }
            with_ports_off(PORTS, || unsafe { INVALIDATE_TARGET.vanilla()(twins[0] as *const u32) });
            unsafe { INVALIDATE_TARGET.hooked()(twins[1] as *const u32) };
            let (real, port) = (state(twins[0]), state(twins[1]));
            if real != port {
                failures.push(format!("invalidateTarget type {ty:#x} with {nodes} nodes: real={real:?} port={port:?}"));
            }
            twins.into_iter().for_each(destroy_unit);
        }
    }

    let (mut fled, mut flights) = (0, 0);
    if let Some(ty) = live_type_of_kind(Kind::Guest) {
        for (index, &from) in sample_tiles(4).iter().enumerate() {
            let target = animals[index % animals.len()];
            for target_id in [0, get_from_memory::<u32>(target + unit_offsets::ENTITY_ID)] {
                let twins = [build_kind(Kind::Guest, ty), build_kind(Kind::Guest, ty)];
                for unit in twins {
                    place_at(unit, from);
                    save_to_memory(unit + unit_offsets::TARGET_UNIT_ID, target_id);
                }
                let run = |unit: u32, target: unsafe extern "thiscall" fn(*const u32) -> bool| {
                    flush_path_failure_cache();
                    with_rand_seed(11, || unsafe { target(unit as *const u32) })
                };
                let real = with_ports_off(PORTS, || run(twins[0], unsafe { GET_PATH_AWAY_FROM_TARGET.vanilla() }));
                let port = run(twins[1], unsafe { GET_PATH_AWAY_FROM_TARGET.hooked() });
                flights += 1;
                fled += u32::from(real);
                let (real, port) = ((real, state(twins[0])), (port, state(twins[1])));
                if real != port && failures.len() < MAX_FAILURES {
                    failures.push(format!("getPathAwayFromTarget from {from:?} target {target_id}: real={real:?} port={port:?}"));
                }
                for unit in twins {
                    unsafe { DESTRUCTOR_1.vanilla()(unit as *const u32, 1) };
                }
            }
        }
        flush_path_failure_cache();
    }
    if fled == 0 {
        failures.push(format!("getPathAwayFromTarget: none of {flights} flights found a path"));
    }

    tracing::info!("{test_name}: {} units, {compared} query comparisons, {fled} of {flights} flights found a path", units.len());
    failures.truncate(MAX_FAILURES);
    finish_test(test_name, failures, failure_log)
}
