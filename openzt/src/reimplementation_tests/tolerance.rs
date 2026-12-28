//! Vanilla tolerance checks (`orchestrator/plans/dynamic-string-ids-plan.md`): the `tolerance` actions of the determinism
//! runner, launched by `openzt/scripts/vanilla_tolerance.py`.
//!
//! - `inject <case>` writes IDs vanilla does not know into the loaded zoo's ID fields, or (the `absent_*` cases) turns some
//!   of its entity types into types the next load does not have. Ports on.
//! - `panels` reads the zoo through vanilla's own panel functions. Run with ports off. Opening the show
//!   panel rewrites a script holding a trick it cannot list, so `panels no_show_panel` leaves it closed.
//! - `inject_missing <case>` is `inject` with the written IDs listed in the next save's trailer under keys no later load
//!   has, so that each of those loads gives them stand-ins.
//! - `inject_keyed` writes the IDs of a test mod's strings into the fields that keep any ID, and `refs` lists what every
//!   field refers to by key (`openzt/scripts/symbolic_name_ids.py`).
//! - `report` counts the injected IDs left in each field. Ports on, since some fields live in a port's store.
//! - `save <file>` and `load <file>` write and read a real `.zoo` file.
//! - `names <type>` reports a type's name and help IDs and their strings, and `favourite <species>` makes it every guest's
//!   favourite (`openzt/scripts/symbolic_name_ids.py`).

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    mem::offset_of,
    path::PathBuf,
    sync::OnceLock,
};

use openzt_detour::{
    generated::{
        bfapp::LOAD_STRING,
        bfentity::GET_TILE,
        standalone::{GET_ANIMAL_UNHAPPY_WITH_SCENERY_STRING, HIDE_SHOW_PANEL},
        uilistbox,
        ztmapview::SET_SELECTED_ENTITY_0,
        ztui_general::GET_MAPVIEW,
        ztui_showpanel,
    },
    FunctionDef,
};

use super::{
    sim_script,
    tests::string_ids::{create_rubble, first_word_of, live_entities},
};
use crate::{
    bfentitytype::{BFUnitType, ZTSceneryType},
    bfgoal::BFCogGoal,
    expansions,
    globals::globals,
    string_ids,
    util::{get_from_memory, get_string_from_memory, ref_from_memory, save_to_memory},
    vanilla_string::{object_bytes, VanillaString},
    ztbuilding::rubble::RUBBLE_SOURCE_TYPE_ID,
    ztscenerytype_config::user_type_names,
};

/// The fields `inject` can write, in the order that gives each its own ID.
const FIELDS: [&str; 22] = [
    "guest_favourite",
    "guest_return_building",
    "guest_item",
    "guest_seen",
    "unit_trick",
    "rubble_source",
    "thought",
    "show_schedule",
    "show_schedule_added",
    "show_map_key",
    "show_map_added",
    "show_current_species",
    "show_keeper_type",
    "script_species",
    "script_trick",
    "script_item_species",
    "script_item_building",
    "script_item_help",
    "research_branch",
    "research_category",
    "research_program",
    "expansion",
];
/// How many absent types can be given an ID of their own, after the fields'.
const ABSENT_IDS: usize = 30;
/// How many distinct tricks `script_trick` can rename, after the absent types'.
const TRICK_IDS: usize = 40;
/// The expansion `inject_missing expansion` selects, which no later launch has.
const MISSING_EXPANSION: (u32, &str) = (40, "Missing");
/// The fields `inject_keyed` writes: those that keep an ID nothing is loaded under.
const KEYED_FIELDS: [&str; 13] = [
    "guest_return_building",
    "guest_seen",
    "unit_trick",
    "rubble_source",
    "thought",
    "show_schedule_added",
    "show_map_added",
    "show_current_species",
    "show_keeper_type",
    "script_species",
    "script_trick_upcoming",
    "script_item_building",
    "script_item_help",
];
/// Guests sent to look at an absent entity.
const GAWKING_GUESTS: usize = 20;
/// Injected IDs start high, where a save's coordinates and counters don't reach, so a byte search for one is meaningful.
const FIRST_ID: u32 = 27000;

const RETURN_BUILDING_MASK: u32 = 0x7ffff;
/// The keeper ID a show map and `ZTShow+0xc` hold, which is not a species.
const SHOW_KEEPER_ID: u32 = 0x2550;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;
const TYPE_NAME: u32 = 0x98;
const TYPE_SUBTYPE: u32 = 0xa4;
const TYPE_SLOT_NAME_ID: u32 = 0x20;
const ENTITY_NAME: u32 = 0x108;
const FAVOURITE_SPECIES: u32 = 0x31c;
const ANIMAL_ESCAPED: u32 = 0x3a3;
/// `ZTGoalCaptureAnimal` and `ZTGoalGawk`, goals that look their target entity up by ID.
const GOAL_CAPTURE_ANIMAL: i32 = 111;
const GOAL_GAWK: i32 = 112;
const RUBBLE_VTABLE: u32 = crate::ztrubble::VTABLE_ZTRUBBLE;
const BUILDING_TYPE_TAG_RVA: u32 = 0x0023_8680;
const EXPANSION_ID: u32 = 0x0063_8d4c;
const UI_MGR: u32 = 0x0063_8de0;
/// Set by `guestinfo::forceUpdate` so that `updateInfo` also redraws the guest's picture.
const GUEST_PANEL_FORCE: u32 = 0x0063_90df;
/// The habitat whose thoughts the habitat panel lists.
const PANEL_HABITAT: u32 = 0x0063_915c;

const GUEST_UPDATE_INFO: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef::new(0x0046_a144);
const REFILL_THOUGHTS_LIST: FunctionDef<unsafe extern "cdecl" fn(u8)> = FunctionDef::new(0x0046_7e76);
const FILL_OBJECT_THOUGHTS: FunctionDef<unsafe extern "cdecl" fn(u32)> = FunctionDef::new(0x0046_7a33);

const LIST_GUEST_THOUGHTS: i32 = 0xd8d;
const LIST_HABITAT_THOUGHTS: i32 = 0x10ea;
const LIST_OBJECT_THOUGHTS: i32 = 0xc35;
const LIST_AVAILABLE_TRICKS: i32 = 0x2b67;
const LIST_SHOW_TRICKS: i32 = 0x2b6b;

fn pool() -> Result<&'static [u32], String> {
    static POOL: OnceLock<Vec<u32>> = OnceLock::new();
    if let Some(pool) = POOL.get() {
        return Ok(pool);
    }
    let report = string_ids::measure();
    let ids: Vec<u32> = report.allocatable.into_iter().filter(|&id| id >= FIRST_ID).take(FIELDS.len() + ABSENT_IDS + TRICK_IDS).collect();
    if ids.len() != FIELDS.len() + ABSENT_IDS + TRICK_IDS {
        return Err(format!("only {} allocatable ids from {FIRST_ID}", ids.len()));
    }
    Ok(POOL.get_or_init(|| ids))
}

fn id_of(field: &str) -> Result<u32, String> {
    let index = FIELDS.iter().position(|&name| name == field).ok_or_else(|| format!("unknown field '{field}'"))?;
    Ok(pool()?[index])
}

fn mapview() -> Result<u32, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    Ok(mapview)
}

fn guests() -> Vec<u32> {
    live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA)
}

fn non_guest_units() -> Vec<u32> {
    let guests: HashSet<u32> = guests().into_iter().collect();
    live_entities(crate::ztunit::UNIT_TYPE_TAG_RVA).into_iter().filter(|unit| !guests.contains(unit)).collect()
}

fn world_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0).collect()
}

fn entity_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(get_from_memory::<u32>).filter(|&etype| etype != 0).collect()
}

fn rubble() -> Vec<u32> {
    world_entities().into_iter().filter(|&entity| get_from_memory::<u32>(entity) == RUBBLE_VTABLE).collect()
}

fn habitats() -> Vec<u32> {
    let manager = globals().zthabitatmgr();
    (0..manager.exhibit_array().len()).map(|index| manager.exhibit_array().get_ptr(index)).filter(|&habitat| habitat != 0).collect()
}

/// `(habitat, ZTShowInfo)` for each show tank.
fn shows() -> Vec<(u32, u32)> {
    habitats()
        .into_iter()
        .filter_map(|habitat| {
            let show_info: u32 = get_from_memory(habitat + 0x4);
            (show_info != 0).then_some((habitat, show_info))
        })
        .collect()
}

fn words(begin: u32, end: u32) -> impl Iterator<Item = u32> {
    (begin..end).step_by(4)
}

fn schedule_slots(show_info: u32) -> Vec<u32> {
    words(get_from_memory(show_info + 0x50), get_from_memory(show_info + 0x54)).collect()
}

/// The addresses of the keys of a show's species map.
fn map_keys(show_info: u32) -> Vec<u32> {
    let header: u32 = get_from_memory(show_info + 0x44);
    let mut nodes = Vec::new();
    crate::ztshow::collect_pending_script_nodes(get_from_memory(header + 4), &mut nodes);
    nodes.into_iter().map(|node| node + 0x10).collect()
}

/// The addresses of the research records' IDs: branches, categories, programs.
fn research_ids() -> [Vec<u32>; 3] {
    let mut ids: [Vec<u32>; 3] = Default::default();
    for branch in globals().ztresearchmgr().branches() {
        ids[0].push(std::ptr::from_ref(&branch.id) as u32);
        for category in branch.categories() {
            ids[1].push(std::ptr::from_ref(&category.id) as u32);
            for program in category.programs() {
                ids[2].push(std::ptr::from_ref(&program.id) as u32);
            }
        }
    }
    ids
}

fn scripts(mut edit: impl FnMut(&mut crate::ztshowscriptmgr::script::ShowScriptData)) {
    for id in crate::ztshowscriptmgr::live_support::all_script_ids() {
        crate::ztshowscriptmgr::live_support::edit_script(id, &mut edit);
    }
}

fn write_all(addresses: impl IntoIterator<Item = u32>, value: u32) -> usize {
    addresses.into_iter().inspect(|&address| save_to_memory(address, value)).count()
}

/// The entity a guest's injected thought is about.
fn thought_object() -> u32 {
    live_entities(BUILDING_TYPE_TAG_RVA).first().copied().unwrap_or(0)
}

/// The trick IDs any show script holds, ascending.
fn trick_ids() -> BTreeSet<u16> {
    let mut ids = BTreeSet::new();
    scripts(|script| ids.extend(script.items.iter().map(|item| item.id)));
    ids
}

/// Gives every trick an ID of its own that vanilla does not know, in the scripts and in the units performing them, as a
/// save made with mod tricks would hold. Returns how many places changed.
fn rename_tricks() -> Result<usize, String> {
    let ids = &pool()?[FIELDS.len() + ABSENT_IDS..];
    let tricks: Vec<u16> = trick_ids().into_iter().collect();
    if tricks.len() > ids.len() {
        return Err(format!("{} tricks and {} reserved ids", tricks.len(), ids.len()));
    }
    let renamed = |trick: u16| tricks.binary_search(&trick).ok().map(|index| ids[index] as u16);
    let mut count = 0;
    scripts(|script| {
        for item in &mut script.items {
            item.id = renamed(item.id).unwrap_or(item.id);
            count += 1;
        }
    });
    for unit in non_guest_units() {
        let address = unit + crate::ztunit::unit_offsets::TRICK_TYPE;
        if let Some(new) = renamed(get_from_memory(address)) {
            save_to_memory(address, new);
            count += 1;
        }
    }
    Ok(count)
}

/// Writes `field`'s ID into every place in the loaded zoo that holds that field, returning how many.
fn inject_field(field: &str) -> Result<usize, String> {
    let id = match field {
        "script_trick_upcoming" => id_of("script_trick")?,
        "show_schedule_known" | "unit_trick_known" => 0,
        _ => id_of(field)?,
    };
    write_field(field, id)
}

/// Writes `id` into every place in the loaded zoo that holds `field`, returning how many.
fn write_field(field: &str, id: u32) -> Result<usize, String> {
    let count = match field {
        "guest_favourite" => write_all(guests().into_iter().map(|guest| guest + 0x31c), id),
        "guest_return_building" => {
            let string = VanillaString::new("openzt_absent_building");
            let guests = guests();
            for &guest in &guests {
                crate::ztguest::virtuals::set_return_building_string(guest, string.as_ptr() as u32);
                let bits = guest + crate::ztguest::guest_offsets::RETURN_BUILDING_BITS;
                save_to_memory(bits, (get_from_memory::<u32>(bits) & !RETURN_BUILDING_MASK) | id);
            }
            guests.len()
        }
        "guest_item" => write_all(guests().into_iter().map(|guest| first_word_of(guest + crate::ztguest::guest_offsets::ITEMS)), id),
        "guest_seen" => write_all(guests().into_iter().map(|guest| first_word_of(guest + crate::ztguest::guest_offsets::SAVED_IDS)), id),
        "unit_trick" => non_guest_units().into_iter().inspect(|&unit| save_to_memory(unit + crate::ztunit::unit_offsets::TRICK_TYPE, id as u16)).count(),
        "rubble_source" => {
            if rubble().is_empty() {
                create_rubble().ok_or("could not create rubble")?;
            }
            write_all(rubble().into_iter().map(|rubble| rubble + RUBBLE_SOURCE_TYPE_ID), id)
        }
        "thought" => {
            let object = thought_object();
            let habitat = shows().first().map(|&(habitat, _)| habitat).ok_or("no show tank")?;
            let guests = guests();
            for &guest in &guests {
                globals().ztthoughtmgr().add_thought(id, guest, object, habitat);
            }
            guests.len()
        }
        "show_schedule" => write_all(shows().into_iter().flat_map(|(_, show_info)| schedule_slots(show_info).into_iter().take(1)), id),
        "show_schedule_added" => shows().into_iter().inspect(|&(_, show_info)| crate::ztshow::add_show(show_info, id)).count(),
        "show_map_key" => {
            let first_species = |(_, show_info)| map_keys(show_info).into_iter().find(|&key| get_from_memory::<u32>(key) != SHOW_KEEPER_ID);
            write_all(shows().into_iter().filter_map(first_species), id)
        }
        "script_trick_upcoming" => {
            let mut count = 0;
            scripts(|script| {
                // The performers are on the fourth item when the base zoo is saved.
                if let Some(item) = script.items.get_mut(4) {
                    item.id = id as u16;
                    count += 1;
                }
            });
            count
        }
        "script_trick" => rename_tricks()?,
        "unit_trick_known" => {
            let units = non_guest_units();
            let current = |unit: u32| get_from_memory::<u16>(unit + crate::ztunit::unit_offsets::TRICK_TYPE);
            let in_use: HashSet<u16> = units.iter().map(|&unit| current(unit)).collect();
            let other = trick_ids().into_iter().rev().find(|trick| !in_use.contains(trick)).ok_or("every trick is being performed")?;
            units.into_iter().inspect(|&unit| save_to_memory(unit + crate::ztunit::unit_offsets::TRICK_TYPE, other)).count()
        }
        "show_schedule_known" => {
            let orca = sim_script::find_entity_type("orca").ok_or("no orca type")?;
            shows().into_iter().inspect(|&(_, show_info)| crate::ztshow::add_show(show_info, name_id(orca))).count()
        }
        "show_map_added" => shows()
            .into_iter()
            .inspect(|&(_, show_info)| {
                let _ = crate::ztshow::find_or_insert_pending_script_node(show_info, id);
            })
            .count(),
        "show_current_species" => write_all(shows().into_iter().map(|(_, show_info)| show_info + 0x4 + 0x8), id),
        "show_keeper_type" => write_all(shows().into_iter().map(|(_, show_info)| show_info + 0x4 + 0xc), id),
        "script_species" | "script_item_species" | "script_item_building" | "script_item_help" => {
            let mut count = 0;
            scripts(|script| {
                if field == "script_species" {
                    script.script_type = id;
                    count += 1;
                    return;
                }
                for item in &mut script.items {
                    match field {
                        "script_item_species" => item.item_type = id,
                        "script_item_building" => item.building = id,
                        _ => (item.normal_help_id, item.grayed_help_id) = (id, id),
                    }
                    count += 1;
                }
            });
            count
        }
        "research_branch" | "research_category" | "research_program" => {
            let [branches, categories, programs] = research_ids();
            let addresses = match field {
                "research_branch" => branches,
                "research_category" => categories,
                _ => programs,
            };
            write_all(addresses, id)
        }
        "expansion" => write_all([EXPANSION_ID], id),
        other => return Err(format!("unknown field '{other}'")),
    };
    if count == 0 {
        return Err(format!("the zoo has nowhere to put {field}"));
    }
    Ok(count)
}

fn name_id(entity_type: u32) -> u32 {
    let vtable: u32 = get_from_memory(entity_type);
    let get_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { crate::util::function_at(get_from_memory(vtable + TYPE_SLOT_NAME_ID)) };
    unsafe { get_id(entity_type) }
}

/// Changes the last byte of a type's string in place, so the save names a type no load has. Returns the new string.
fn rename(string: u32) -> Vec<u8> {
    let bytes = object_bytes(string);
    if bytes.is_empty() {
        return bytes;
    }
    let end: u32 = get_from_memory(string + 4);
    let last = if bytes.ends_with(b"q") { b'z' } else { b'q' };
    save_to_memory(end - 1, last);
    object_bytes(string)
}

/// Replaces `old` with `new` in every field that holds a type ID, returning how many places changed.
fn replace_type_id(old: u32, new: u32) -> usize {
    let mut addresses: Vec<u32> = Vec::new();
    for guest in guests() {
        addresses.push(guest + 0x31c);
        let seen = guest + crate::ztguest::guest_offsets::SAVED_IDS;
        addresses.extend(words(get_from_memory(seen), get_from_memory(seen + 4)));
    }
    addresses.extend(rubble().into_iter().map(|rubble| rubble + RUBBLE_SOURCE_TYPE_ID));
    for (_, show_info) in shows() {
        addresses.extend(schedule_slots(show_info));
        addresses.extend(map_keys(show_info));
        addresses.push(show_info + 0x4 + 0x8);
    }
    let holding: Vec<u32> = addresses.into_iter().filter(|&address| get_from_memory::<u32>(address) == old).collect();
    let mut count = write_all(holding, new);
    scripts(|script| {
        let mut change = |value: &mut u32| {
            if *value == old {
                *value = new;
                count += 1;
            }
        };
        change(&mut script.script_type);
        for item in &mut script.items {
            change(&mut item.item_type);
            change(&mut item.building);
        }
    });
    count
}

/// Makes every type named in `names` one the next load does not have, and says what refers to its entities.
fn make_absent(names: &[&str]) -> Result<String, String> {
    let ids = &pool()?[FIELDS.len()..];
    let types: Vec<u32> = entity_types().into_iter().filter(|&etype| names.iter().any(|name| sim_script::entity_type_matches(etype, name))).collect();
    let absent_types: HashSet<u32> = types.iter().copied().collect();
    let (absent, present): (Vec<u32>, Vec<u32>) = world_entities().into_iter().partition(|&entity| absent_types.contains(&get_from_memory::<u32>(entity + ENTITY_TYPE)));
    if absent.is_empty() {
        return Err(format!("the zoo has no entity of {names:?}"));
    }
    let used: BTreeSet<u32> = absent.iter().map(|&entity| get_from_memory::<u32>(entity + ENTITY_TYPE)).collect();
    let units: HashSet<u32> = live_entities(crate::ztunit::UNIT_TYPE_TAG_RVA).into_iter().collect();
    let target = *absent.iter().min_by_key(|&&entity| get_from_memory::<u32>(entity + ENTITY_ID)).expect("checked above");
    let target_tile = unsafe { GET_TILE.hooked()(target as *const u32) } as u32;
    let set_goal = |unit: u32, goal: i32| {
        let cog_goal = unsafe { ref_from_memory::<BFCogGoal>((unit + crate::bfunit::bfunit_offsets::COG_GOAL) as *const u32) };
        let no_name = [0u8; 1];
        let empty = [no_name.as_ptr() as u32; 3];
        cog_goal.set(goal, 0, get_from_memory::<u32>(target + ENTITY_ID) as i32, empty.as_ptr() as u32, target_tile);
    };
    let mut goals = 0;
    if let Some(&keeper) = live_entities(crate::ztkeeper::KEEPER_TYPE_TAG_RVA).iter().find(|keeper| present.contains(keeper)) {
        set_goal(keeper, GOAL_CAPTURE_ANIMAL);
        goals += 1;
    }
    for guest in guests().into_iter().filter(|guest| present.contains(guest)).take(GAWKING_GUESTS) {
        set_goal(guest, GOAL_GAWK);
        goals += 1;
    }
    let assigned: Vec<u32> = live_entities(crate::ztstaff::STAFF_TYPE_TAG_RVA)
        .into_iter()
        .filter(|&staff| !crate::ztstaff::ZTStaff(staff).assigned_habitats().is_empty())
        .collect();
    let assigned_absent = assigned.iter().filter(|staff| !present.contains(staff)).count();
    if assigned.is_empty() {
        return Err("no staff member has a habitat assigned".to_string());
    }
    let in_show = absent
        .iter()
        .filter(|&&entity| units.contains(&entity) && get_from_memory::<u16>(entity + crate::ztunit::unit_offsets::SHOW_INFO_ID) != 0)
        .count();

    let mut replaced = 0;
    let mut used_ids = 0;
    for &etype in &types {
        if used.contains(&etype) {
            let new = *ids.get(used_ids).ok_or("more absent types than reserved ids")?;
            used_ids += 1;
            replaced += replace_type_id(name_id(etype), new);
        }
        let codename = rename(etype + TYPE_NAME);
        rename(etype + TYPE_SUBTYPE);
        crate::ztworld::mgr::stores::counter_map::set(&codename, 1);
    }
    Ok(format!(
        "types={},entities={},goals={goals},assigned_staff={},assigned_absent_staff={assigned_absent},show_units={in_show},ids_replaced={replaced}",
        used.len(),
        absent.len(),
        assigned.len()
    ))
}

fn inject(case: &str) -> Result<String, String> {
    const ANIMAL: &[&str] = &["dolphin"];
    const STAFF: &[&str] = &["trainer"];
    const SCENERY: &[&str] = &["dolball", "showhoop", "gstand", "filter1"];
    const FENCE: &[&str] = &["tankwal1", "tankwal3"];
    match case {
        "control" => Ok("nothing".to_string()),
        "all" => {
            let mut done = Vec::new();
            // Left out are the injections that make states no real save holds: `script_trick` sets a unit's current trick
            // together with its script's, and a scheduled species always has a script.
            for field in FIELDS.into_iter().filter(|&field| !matches!(field, "unit_trick" | "show_schedule" | "show_schedule_added")) {
                done.push(format!("{field}={}:{}", id_of(field)?, inject_field(field)?));
            }
            Ok(done.join(","))
        }
        "absent_animal" => make_absent(ANIMAL),
        "absent_show_species" => make_absent(&["sealion"]),
        "absent_staff" => make_absent(STAFF),
        "absent_scenery" => make_absent(SCENERY),
        "absent_fence" => make_absent(FENCE),
        "absent_all" => make_absent(&[ANIMAL, STAFF, SCENERY, FENCE].concat()),
        variant @ ("script_trick_upcoming" | "unit_trick_known" | "show_schedule_known") => Ok(format!("{variant}={}", inject_field(variant)?)),
        field => Ok(format!("{field}={}:{}", id_of(field)?, inject_field(field)?)),
    }
}

/// [`inject`], with the IDs listed in the next save's trailer under keys that no later load has.
fn inject_missing(case: &str) -> Result<String, String> {
    if case == "expansion" {
        let (id, name) = MISSING_EXPANSION;
        expansions::set_test_expansion(id, Some(name));
        save_to_memory(EXPANSION_ID, id);
        return Ok(format!("expansion=1:{id}"));
    }
    let done = inject(case)?;
    for &id in pool()? {
        string_ids::reassign(&[(&format!("openzt:missing/{id}"), Some(id))]);
    }
    Ok(done)
}

/// Writes into each of [`KEYED_FIELDS`] the ID of the string `openzt_names:field_<field>`.
fn inject_keyed() -> Result<String, String> {
    if crate::ztshowscriptmgr::live_support::all_script_ids().is_empty() {
        let script = crate::ztshowscriptmgr::register_script(1, 0).ok_or("could not register a show script")?;
        crate::ztshowscriptmgr::live_support::edit_script(script, |script| script.items = vec![Default::default(); 5]);
    }
    let mut done = Vec::new();
    for field in KEYED_FIELDS {
        let id = string_ids::id_of(&format!("openzt_names:field_{field}")).ok_or_else(|| format!("no string for {field}"))?;
        done.push(format!("{field}={}:{id}", write_field(field, id)?));
        // A script holds only items of its own species.
        if field == "script_species" {
            write_field("script_item_species", id)?;
        }
    }
    Ok(done.join(","))
}

/// Every ID field's values in the loaded zoo, except the header's expansion ID.
pub(super) fn id_fields() -> Vec<(&'static str, Vec<u32>)> {
    let read = |addresses: Vec<u32>| addresses.into_iter().map(get_from_memory::<u32>).collect::<Vec<u32>>();
    let vector = |guest: u32, offset: u32| words(get_from_memory(guest + offset), get_from_memory(guest + offset + 4)).collect::<Vec<u32>>();
    let guests = guests();
    let shows = shows();
    let [branches, categories, programs] = research_ids();
    let thoughts: Vec<u32> = globals().ztthoughtmgr().iter().map(|thought| thought.string_id()).collect();
    let (mut species, mut tricks, mut item_species, mut buildings, mut help) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    scripts(|script| {
        species.push(script.script_type);
        for item in &script.items {
            tricks.push(u32::from(item.id));
            item_species.push(item.item_type);
            buildings.push(item.building);
            help.extend([item.normal_help_id, item.grayed_help_id]);
        }
    });
    vec![
        ("guest_favourite", read(guests.iter().map(|guest| guest + 0x31c).collect())),
        ("guest_return_building", guests.iter().map(|guest| get_from_memory::<u32>(guest + crate::ztguest::guest_offsets::RETURN_BUILDING_BITS) & RETURN_BUILDING_MASK).collect()),
        ("guest_item", read(guests.iter().flat_map(|&guest| vector(guest, crate::ztguest::guest_offsets::ITEMS)).collect())),
        ("guest_seen", read(guests.iter().flat_map(|&guest| vector(guest, crate::ztguest::guest_offsets::SAVED_IDS)).collect())),
        ("unit_trick", non_guest_units().into_iter().map(|unit| u32::from(get_from_memory::<u16>(unit + crate::ztunit::unit_offsets::TRICK_TYPE))).collect()),
        ("rubble_source", read(rubble().into_iter().map(|rubble| rubble + RUBBLE_SOURCE_TYPE_ID).collect())),
        ("thought", thoughts),
        ("show_schedule", read(shows.iter().flat_map(|&(_, show_info)| schedule_slots(show_info)).collect())),
        ("show_map_key", read(shows.iter().flat_map(|&(_, show_info)| map_keys(show_info)).collect())),
        ("show_current_species", read(shows.iter().map(|&(_, show_info)| show_info + 0x4 + 0x8).collect())),
        ("show_keeper_type", read(shows.iter().map(|&(_, show_info)| show_info + 0x4 + 0xc).collect())),
        ("script_species", species),
        ("script_trick", tricks),
        ("script_item_species", item_species),
        ("script_item_building", buildings),
        ("script_item_help", help),
        ("research_branch", read(branches)),
        ("research_category", read(categories)),
        ("research_program", read(programs)),
    ]
}

/// For each field, how many of its values are injected IDs, out of how many values there are.
fn report() -> Result<String, String> {
    let injected: HashSet<u32> = pool()?.iter().copied().collect();
    let fields = id_fields();
    let mut out: Vec<String> = fields
        .iter()
        .map(|(name, values)| format!("{name}={}/{}", values.iter().filter(|value| injected.contains(value)).count(), values.len()))
        .collect();
    let distinct: HashSet<u32> = fields.iter().flat_map(|(_, values)| values).copied().filter(|value| injected.contains(value)).collect();
    out.push(format!("distinct_injected={}", distinct.len()));
    out.push(format!("expansion={}", get_from_memory::<u32>(EXPANSION_ID)));
    out.push(format!("entities={}", world_entities().len()));
    Ok(out.join(","))
}

/// For each field, the keys its values name and how often: an allocated ID's key, a user type's name, or else the number.
fn refs() -> Result<String, String> {
    let mut names: HashMap<u32, String> = user_type_names().into_iter().map(|(id, name)| (id, format!("user:{}", String::from_utf8_lossy(&name)))).collect();
    names.extend(string_ids::allocations().into_iter().map(|(key, id)| (id, key)));
    let fields = id_fields().into_iter().map(|(field, values)| {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for value in values {
            let key = names.get(&value).map_or_else(|| value.to_string(), |key| key.replace([',', '=', '|'], "_"));
            *counts.entry(key).or_default() += 1;
        }
        format!("{field}={}", counts.into_iter().map(|(key, count)| format!("{key}*{count}")).collect::<Vec<_>>().join("|"))
    });
    Ok(fields.collect::<Vec<_>>().join(","))
}

fn list_box_len(id: i32) -> u32 {
    let element = unsafe { openzt_detour::generated::bfuimgr::GET_ELEMENT_0.hooked()(UI_MGR as *const u32, id) } as u32;
    if element == 0 {
        return 0;
    }
    (0..10_000).take_while(|&index| unsafe { uilistbox::GET_ITEM.hooked()(element as *const u32, index) } != 0).count() as u32
}

/// Fills the guest, habitat, object and show panels the way opening each would, and counts what they list.
fn read_panels(show_panel: bool) -> Result<String, String> {
    let mapview = mapview()?;
    let select = |entity: u32| unsafe { SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true) };

    let guests = guests();
    let mut guest_thoughts = 0;
    for &guest in &guests {
        select(guest);
        save_to_memory(GUEST_PANEL_FORCE, 1u8);
        unsafe { GUEST_UPDATE_INFO.hooked()(guest) };
        guest_thoughts += list_box_len(LIST_GUEST_THOUGHTS);
    }
    select(0);
    save_to_memory(GUEST_PANEL_FORCE, 0u8);

    let selected_habitat: u32 = get_from_memory(PANEL_HABITAT);
    let mut habitat_thoughts = 0;
    for habitat in habitats() {
        save_to_memory(PANEL_HABITAT, habitat);
        unsafe { REFILL_THOUGHTS_LIST.hooked()(0) };
        habitat_thoughts += list_box_len(LIST_HABITAT_THOUGHTS);
    }
    save_to_memory(PANEL_HABITAT, selected_habitat);

    let mut object_thoughts = 0;
    for object in live_entities(BUILDING_TYPE_TAG_RVA) {
        unsafe { FILL_OBJECT_THOUGHTS.hooked()(object) };
        object_thoughts += list_box_len(LIST_OBJECT_THOUGHTS);
    }

    let shows = shows();
    let mut running = 0;
    let (mut available, mut assigned) = (0, 0);
    let species = sim_script::find_entity_type("dolphin").ok_or("no dolphin type")?;
    for &(habitat, show_info) in &shows {
        running += u32::from(get_from_memory::<u8>(show_info + 0x4 + 0x1f) != 0);
        if !show_panel {
            continue;
        }
        unsafe {
            ztui_showpanel::SET_EXHIBIT.hooked()(habitat as i32);
            ztui_showpanel::SET_SPECIES.hooked()(species as i32);
            ztui_showpanel::FILL_TRICK_LISTS.hooked()();
        }
        available += list_box_len(LIST_AVAILABLE_TRICKS);
        assigned += list_box_len(LIST_SHOW_TRICKS);
        unsafe {
            HIDE_SHOW_PANEL.hooked()(0);
            ztui_showpanel::SET_EXHIBIT.hooked()(0);
        }
    }
    Ok(format!(
        "guests={},guest_thoughts={guest_thoughts},habitat_thoughts={habitat_thoughts},object_thoughts={object_thoughts},\
         show_tanks={},shows_running={running},available_tricks={available},show_tricks={assigned},escaped={},entities={}",
        guests.len(),
        shows.len(),
        live_entities(crate::ztanimal::ANIMAL_TYPE_TAG_RVA).into_iter().filter(|&animal| get_from_memory::<u8>(animal + ANIMAL_ESCAPED) != 0).count(),
        world_entities().len()
    ))
}

/// Each show's schedule slot and, per performer, the trick it is on and its progress flags.
fn show_states() -> Result<String, String> {
    let mut out = Vec::new();
    for (_, show_info) in shows() {
        let show = show_info + 0x4;
        let schedule: Vec<u32> = schedule_slots(show_info).into_iter().map(get_from_memory).collect();
        let header: u32 = get_from_memory(show + 0x34);
        let mut nodes = Vec::new();
        crate::ztshow::collect_pending_script_nodes(get_from_memory(header + 4), &mut nodes);
        let performers: Vec<String> = nodes
            .into_iter()
            .map(|node| {
                let (unit_id, state): (u32, u32) = (get_from_memory(node + 0x10), get_from_memory(node + 0x14));
                let flag = |offset: u32| get_from_memory::<u8>(state + offset);
                format!("{unit_id}:i{}o{}a{}r{}d{}", get_from_memory::<u16>(state + 0xc), flag(0xe), flag(0xf), flag(0x11), flag(0x13))
            })
            .collect();
        // Each scheduled species' current script, which the schedule needs to skip it, and its performers.
        let mut script_of = Vec::new();
        for key in map_keys(show_info) {
            let species: u32 = get_from_memory(key);
            if !schedule.contains(&species) {
                continue;
            }
            let script_id: u16 = get_from_memory(key - 0x10 + 0x1c);
            let units = unsafe { openzt_detour::generated::ztshowinfo::GET_NUM_UNITS.hooked()(show_info as *const u32, species) };
            script_of.push(format!("{species}:{script_id}:units{units}"));
        }
        out.push(format!(
            "announced={},now={},frequency={},scripts={},slot={},schedule={schedule:?},running={},next_start={},performers={}",
            get_from_memory::<u8>(show + 0x1e),
            get_from_memory::<u32>(globals().ztaimgr_ptr() as u32 + 0xec),
            get_from_memory::<i32>(show_info + 0x68),
            script_of.join(" "),
            get_from_memory::<u32>(show_info + 0xa4),
            get_from_memory::<u8>(show + 0x1f),
            get_from_memory::<u32>(show_info + 0x6c),
            performers.join(" ")
        ));
    }
    Ok(out.join(";").replace(", ", " "))
}

fn file_in_trace(name: &str) -> PathBuf {
    match std::env::var_os("OPENZT_SIM_TRACE") {
        Some(directory) => PathBuf::from(directory).join(name),
        None => PathBuf::from(name),
    }
}

/// The string the game's `loadString` gives for `id`, empty if none.
fn game_string(id: u32) -> String {
    let mut buffer = [0u8; 2048];
    let app = crate::string_registry::GLOBAL_BFAPP as *const u32;
    unsafe { LOAD_STRING.hooked()(app, id as *const u32, buffer.as_mut_ptr()) };
    let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    crate::encoding_utils::decode_game_text(&buffer[..end])
}

/// Vanilla's "<animal> is unhappy with <the name>", as the animal panel builds it for a scenery type.
fn unhappy_message(animal: u32, scenery_type: u32) -> String {
    let mut string = [0u32; 3];
    let mut rubble_listed = 0u8;
    unsafe {
        GET_ANIMAL_UNHAPPY_WITH_SCENERY_STRING.hooked()(
            string.as_mut_ptr() as *const u32,
            animal as i32,
            scenery_type as *const i32,
            std::ptr::from_mut(&mut rubble_listed) as *const i8,
        )
    };
    let message = String::from_utf8_lossy(&object_bytes(string.as_ptr() as u32)).into_owned();
    if string[0] != 0 {
        crate::vanilla_pool::free(string[0], string[2] - string[0]);
    }
    message
}

/// The IDs a type holds, the strings the game serves for them, and what in the world refers to the type.
fn names(spec: &str) -> Result<String, String> {
    let entity_type = sim_script::find_entity_type(spec).ok_or_else(|| format!("no type '{spec}'"))?;
    let is_animal = live_entities(crate::ztanimal::ANIMAL_TYPE_TAG_RVA).into_iter().any(|animal| get_from_memory::<u32>(animal + ENTITY_TYPE) == entity_type);
    let help_offset = if is_animal { offset_of!(BFUnitType, help_id) } else { offset_of!(ZTSceneryType, help_id) };
    let (name, help) = (name_id(entity_type), get_from_memory::<u32>(entity_type + help_offset as u32));
    let animal = *live_entities(crate::ztanimal::ANIMAL_TYPE_TAG_RVA).first().ok_or("the zoo has no animal")?;
    let animal_name = get_string_from_memory(get_from_memory::<u32>(animal + ENTITY_NAME));
    let of_type: Vec<u32> = world_entities().into_iter().filter(|&entity| get_from_memory::<u32>(entity + ENTITY_TYPE) == entity_type).collect();
    let entity_names: Vec<String> = of_type.iter().map(|&entity| get_string_from_memory(get_from_memory::<u32>(entity + ENTITY_NAME))).collect();
    Ok(format!(
        "name_id={name},help_id={help},count={},favourites={},name={},article={},help={},long={},entity_names={},animal={animal_name},unhappy={}",
        of_type.len(),
        guests().into_iter().filter(|&guest| get_from_memory::<u32>(guest + FAVOURITE_SPECIES) == name).count(),
        game_string(name),
        game_string(name + 55000),
        game_string(help),
        game_string(help + 30000),
        entity_names.join("|"),
        unhappy_message(animal, entity_type),
    ))
}

/// The keys starting with `prefix` and their IDs.
fn allocations(prefix: &str) -> String {
    let allocated = string_ids::allocations().into_iter().filter(|(key, _)| key.starts_with(prefix));
    allocated.map(|(key, id)| format!("{key}={id}")).collect::<Vec<_>>().join(",")
}

/// Makes `spec` every guest's favourite species.
fn set_favourite(spec: &str) -> Result<String, String> {
    let entity_type = sim_script::find_entity_type(spec).ok_or_else(|| format!("no type '{spec}'"))?;
    let count = write_all(guests().into_iter().map(|guest| guest + FAVOURITE_SPECIES), name_id(entity_type));
    Ok(format!("guests={count}"))
}

/// Selects the custom expansion `name` of `openzt.toml`.
fn select_expansion(name: &str) -> Result<String, String> {
    let id = expansions::custom_id(&string_ids::expansion_key(name)).ok_or_else(|| format!("no expansion '{name}'"))?;
    expansions::select(id);
    Ok(format!("expansion={id}"))
}

/// Runs one `tolerance` action, returning what to log for it.
pub(super) fn execute(command: &str, argument: &str) -> Result<String, String> {
    match command {
        "names" => names(argument),
        "allocations" => Ok(allocations(argument)),
        "favourite" => set_favourite(argument),
        "expansion" => select_expansion(argument),
        "inject" => inject(argument),
        "inject_missing" => inject_missing(argument),
        "inject_keyed" => inject_keyed(),
        "refs" => refs(),
        "panels" => read_panels(argument != "no_show_panel"),
        "shows" => show_states(),
        "report" => report(),
        "save" => sim_script::save_zoo_file(&file_in_trace(argument)).map(|bytes| format!("bytes={bytes}")),
        "load" => sim_script::load_zoo_file(&file_in_trace(argument)).map(|()| "loaded".to_string()),
        other => Err(format!("unknown tolerance command '{other}'")),
    }
}
