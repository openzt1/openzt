//! Live checks behind `docs/string-id-fields.md`: the free string ID count (`string_ids::measure`) against the game's own
//! `BFApp::loadString`, where each ID-bearing field lands in a `ZTWorldMgr::save` stream, the trailer the port appends to
//! it and what loading that trailer does to each field.

use std::{
    collections::{BTreeMap, HashMap},
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::Context;
use glam::IVec3;
use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    ztworldmgr::{CREATE_SCENERY, SAVE as ZTWORLDMGR_SAVE},
};
use openzt_configparser::ini::Ini;
use tracing::error;

use crate::{
    expansions,
    globals::{get_module_base, globals},
    encoding_utils::decode_game_text,
    provenance::{self, Source},
    reimplementation_tests::{
        battery::detour_zoo_main::run_load_live_zoo,
        harness::{finish_test, write_success_line},
        io_redirect::{self, WriteRecord},
        sim_script, tolerance,
    },
    resource_manager::lazyresourcemap::get_file,
    save_trailer::{self, IdKey},
    scripting::saved,
    string_ids::{self, KeyedString},
    string_registry::{self, GLOBAL_BFAPP},
    util::{get_from_memory, save_to_memory},
    vanilla_rbtree::{rb_string_map_erase_node, rb_string_map_find_or_insert, STRING_MAP_VALUE},
    vanilla_string::{self, VanillaString},
    ztmegatilemgr::entity_type_matches,
};

/// The plan's lower bound for allocating IDs at all.
const MINIMUM_FREE_IDS: usize = 2000;

fn vanilla_has_string(id: u32) -> bool {
    let mut buffer = [0u8; 2048];
    unsafe { LOAD_STRING.vanilla()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) != 0 }
}

pub(crate) fn run_free_string_ids_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STRING_IDS_FREE_COUNT_LIVE";
    let mut failures = Vec::new();
    let report = string_ids::measure();
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("{report}\n").as_bytes());
    }
    if report.free.len() < MINIMUM_FREE_IDS {
        failures.push(format!("only {} free ids", report.free.len()));
    }
    if report.dll_strings == 0 || report.unreadable_tables != 0 || report.configs == 0 || report.unreadable_configs != 0 {
        failures.push(format!("incomplete sources: {report}"));
    }
    // 6002 is "Zoo Entrance", so this fails if `vanilla_has_string` can't see the language DLLs at all.
    if !vanilla_has_string(6002) || report.free.contains(&6002) {
        failures.push("string 6002 is missing from vanilla or counted as free".to_string());
    }
    let taken: Vec<u32> = report.free.iter().copied().filter(|&id| vanilla_has_string(id) || vanilla_has_string(id + 30000)).take(10).collect();
    if !taken.is_empty() {
        failures.push(format!("vanilla has strings for free ids {taken:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        return false;
    }
    for message in &failures {
        error!("{}: {}", test_name, message);
    }
    if let Some(log_file) = failure_log {
        let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, failures.join("; ")).as_bytes());
    }
    true
}

/// The string the game gets for `id`, through the `BFApp::loadString` detour.
fn served_string(id: u32) -> Option<String> {
    let mut buffer = [0u8; 2048];
    let length = unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    let end = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    (length != 0).then(|| String::from_utf8_lossy(&buffer[..end]).into_owned())
}

/// Vanilla's own strings at an allocated ID and at the two IDs derived from it, the article name as `LoadStringA` sees it.
fn vanilla_strings_around(id: u32) -> Vec<u32> {
    [id, id + 30000, (id + 55000) & 0xffff].into_iter().filter(|&id| vanilla_has_string(id)).collect()
}

pub(crate) fn run_string_registry_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled: Vec<&'static str> = string_registry::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish_test("STRING_REGISTRY_DETOURS_ENABLED", failures, failure_log)
}

/// Sections a mod's patches fill with references to declared strings (`openzt/scripts/string_id_determinism.py`).
const PROBE_FILE: &str = "animals/lion.ai";
const PROBE_SECTION: &str = "openzt_string_id_probe";

/// Writes the allocation table and any probe values to the test log, for `string_id_determinism.py` to compare between
/// launches.
fn log_allocations(log_file: &mut std::fs::File) -> anyhow::Result<()> {
    for (key, id) in string_ids::allocations() {
        writeln!(log_file, "STRING_ID_ALLOCATION\t{key}\t{id}")?;
    }
    let (_, data) = get_file(PROBE_FILE).with_context(|| format!("no {PROBE_FILE}"))?;
    let mut ini = Ini::new_cs();
    ini.set_comment_symbols(&[';', '#', ':']);
    ini.read(decode_game_text(&data)).map_err(anyhow::Error::msg)?;
    for (section, keys) in ini.get_map_ref().iter().filter(|(section, _)| section.starts_with(PROBE_SECTION)) {
        for (key, values) in keys {
            let value = values.as_ref().and_then(|values| values.first()).map_or("", String::as_str);
            writeln!(log_file, "STRING_ID_PROBE\t{section}\t{key}\t{value}")?;
        }
    }
    Ok(())
}

/// Every allocated ID meets the rules against vanilla's own `loadString` and is served by ours, the pre-pass saw every
/// number in the loaded configs, and an ID's long help and article name are served at `+30000` and `+55000`.
pub(crate) fn run_allocated_string_ids_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STRING_IDS_ALLOCATED_LIVE";
    let mut failures = Vec::new();
    if let Some(log_file) = failure_log
        && let Err(e) = log_allocations(log_file)
    {
        failures.push(format!("{e:#}"));
    }

    for (key, id) in string_ids::allocations() {
        let in_range = (1..30000).contains(&id) && !(19000..=21999).contains(&id);
        let taken = vanilla_strings_around(id);
        if !in_range || !taken.is_empty() || served_string(id).is_none() {
            failures.push(format!("'{key}' -> {id}: in range {in_range}, vanilla strings at {taken:?}, served {:?}", served_string(id)));
        }
    }

    let missed = string_ids::unscanned_config_numbers();
    if !missed.is_empty() {
        failures.push(format!("{} config numbers the pre-pass missed, first {:?}", missed.len(), &missed[..missed.len().min(10)]));
    }

    let full = KeyedString { article: Some("the Probe".into()), long: Some("A probe.".into()), ..KeyedString::plain("Probe") };
    for (key, string, expected) in [
        ("openzt:test/full", full, ["Probe", "A probe.", "the Probe"]),
        ("openzt:test/plain", KeyedString::plain("Plain"), ["Plain", "Plain", "Plain"]),
    ] {
        let Some(id) = string_ids::register(key, string) else {
            failures.push(format!("no ID for '{key}'"));
            continue;
        };
        let served = [id, id + 30000, id + 55000].map(served_string);
        if served != expected.map(|text| Some(text.to_string())) {
            failures.push(format!("'{key}' -> {id} served {served:?}, expected {expected:?}"));
        }
        let taken = vanilla_strings_around(id);
        if !taken.is_empty() {
            failures.push(format!("'{key}' -> {id}: vanilla has strings at {taken:?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// One ID field: its value in each of the two saves, and the memory the save writes it from (`None` for a field the
/// save copies into a buffer of its own).
struct Probe {
    name: &'static str,
    width: usize,
    values: [u32; 2],
    source: Option<u32>,
    set: Box<dyn Fn(u32)>,
}

const FAVOURITE_SPECIES: u32 = 0x31c;

/// Bits of guest `+0x284` that hold the return building's name ID.
const RETURN_BUILDING_MASK: u32 = 0x7ffff;

/// Two values that differ from each other in every byte of the field, so the two saves differ on the whole field.
fn sentinels(index: usize, width: usize) -> [u32; 2] {
    let n = index as u32 + 1;
    let mask = if width == 2 { 0xffff } else { u32::MAX };
    [(0x7ac3_a100 | n) & mask, (0x153c_5e80 | n) & mask]
}

fn memory_probe(name: &'static str, index: usize, width: usize, address: u32) -> Probe {
    Probe {
        name,
        width,
        values: sentinels(index, width),
        source: Some(address),
        set: Box::new(move |value| match width {
            2 => save_to_memory(address, value as u16),
            _ => save_to_memory(address, value),
        }),
    }
}

pub(crate) fn live_entities(tag_rva: u32) -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start..world.entity_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity| entity != 0 && unsafe { entity_type_matches(entity, tag_rva) })
        .collect()
}

/// Appends one word to the pool vector at `vector` when it is empty, and returns the address of its first word.
pub(crate) fn first_word_of(vector: u32) -> u32 {
    if get_from_memory::<u32>(vector) == get_from_memory::<u32>(vector + 4) {
        crate::vanilla_vector::push_word(vector, 1, |begin, bytes| crate::vanilla_pool::free(begin, bytes));
    }
    get_from_memory(vector)
}

/// Puts rubble on the first tile that takes it.
pub(crate) fn create_rubble() -> Option<u32> {
    let world = globals().ztworldmgr_ptr() as u32;
    let rubble_type = *crate::ztbuilding::rubble::rubble_types(world, b"brubls1").first()?;
    let map = globals().ztworldmgr();
    let (tiles, count) = (map.tile_array, map.map_x_size * map.map_y_size);
    (0..count).find_map(|index| {
        let tile = tiles + index * 0x8c;
        let rubble = unsafe { CREATE_SCENERY.hooked()(world as *const u32, rubble_type as *const u32, 0, tile as *const u32, IVec3::new(32, 32, 0)) } as u32;
        (rubble != 0).then_some(rubble)
    })
}

pub(crate) fn capture_world_save() -> Result<(Vec<u8>, Vec<WriteRecord>), String> {
    let world = globals().ztworldmgr_ptr() as *const u32;
    io_redirect::begin_write_log();
    io_redirect::begin_capture();
    let saved = unsafe { ZTWORLDMGR_SAVE.hooked()(world, std::ptr::dangling()) };
    let bytes = io_redirect::end_capture();
    let records = io_redirect::take_write_log();
    if saved { Ok((bytes, records)) } else { Err("ZTWorldMgr::save failed".to_string()) }
}

/// Fills the loaded zoo with every kind of ID field and returns a probe for each.
fn build_probes() -> Result<(Vec<Probe>, Vec<Box<dyn Fn()>>), String> {
    let mut probes: Vec<Probe> = Vec::new();
    let mut restore: Vec<Box<dyn Fn()>> = Vec::new();

    let guest = *live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA).first().ok_or("the test zoo has no guest")?;
    probes.push(memory_probe("guest favourite species", probes.len(), 4, guest + FAVOURITE_SPECIES));
    let bits_address = guest + crate::ztguest::guest_offsets::RETURN_BUILDING_BITS;
    let other_bits = get_from_memory::<u32>(bits_address) & !RETURN_BUILDING_MASK;
    let mut bits = memory_probe("guest return building name", probes.len(), 4, bits_address);
    bits.values = bits.values.map(|value| other_bits | (value & RETURN_BUILDING_MASK));
    probes.push(bits);
    let item = first_word_of(guest + crate::ztguest::guest_offsets::ITEMS);
    probes.push(memory_probe("guest item", probes.len(), 4, item));
    let seen = first_word_of(guest + crate::ztguest::guest_offsets::SAVED_IDS);
    probes.push(memory_probe("guest seen species", probes.len(), 4, seen));

    let animal = *live_entities(crate::ztanimal::ANIMAL_TYPE_TAG_RVA).first().ok_or("the test zoo has no animal")?;
    // The show id is only written when non-zero, and the trick likewise.
    save_to_memory(animal + crate::ztunit::unit_offsets::SHOW_INFO_ID, 1u16);
    probes.push(memory_probe("unit current trick", probes.len(), 2, animal + crate::ztunit::unit_offsets::TRICK_TYPE));

    let rubble = create_rubble().ok_or("could not create rubble")?;
    probes.push(memory_probe("rubble source type", probes.len(), 4, rubble + crate::ztrubble::DEMOLISHED_TYPE));

    globals().ztthoughtmgr().add_thought(1, guest, 0, 0);
    let index = probes.len();
    probes.push(Probe {
        name: "thought string",
        width: 4,
        values: sentinels(index, 4),
        source: None,
        set: Box::new(move |value| {
            let manager = globals().ztthoughtmgr();
            manager.remove_thoughts_by_thinker(guest);
            manager.add_thought(value, guest, 0, 0);
        }),
    });

    let habitats = globals().zthabitatmgr();
    let show_info = (0..habitats.exhibit_array().len())
        .map(|i| get_from_memory::<u32>(habitats.exhibit_array().get_ptr(i) + 0x4))
        .find(|&show_info| show_info != 0)
        .ok_or("the test zoo has no show tank")?;
    let placeholder = 0x0100_0001;
    crate::ztshow::add_show(show_info, placeholder);
    let (begin, end): (u32, u32) = (get_from_memory(show_info + 0x50), get_from_memory(show_info + 0x54));
    let scheduled = (begin..end).step_by(4).find(|&slot| get_from_memory::<u32>(slot) == placeholder).ok_or("add_show added nothing")?;
    probes.push(memory_probe("show schedule species", probes.len(), 4, scheduled));
    let (node, _) = crate::ztshow::find_or_insert_species_node(show_info, placeholder);
    probes.push(memory_probe("show script map species", probes.len(), 4, node + 0x10));
    probes.push(memory_probe("show current species", probes.len(), 4, show_info + 0x4 + 0x8));
    probes.push(memory_probe("show keeper type", probes.len(), 4, show_info + 0x4 + 0xc));

    let script_id = crate::ztshowscriptmgr::register_script(1, 0).ok_or("could not register a show script")?;
    crate::ztshowscriptmgr::live_support::edit_script(script_id, |script| script.items.push(Default::default()));
    let script_field = |probes: &mut Vec<Probe>, name, width: usize, edit: fn(&mut crate::ztshowscriptmgr::ShowScriptItem, u32)| {
        let index = probes.len();
        probes.push(Probe {
            name,
            width,
            values: sentinels(index, width),
            source: None,
            set: Box::new(move |value| crate::ztshowscriptmgr::live_support::edit_script(script_id, |script| edit(&mut script.items[0], value))),
        });
    };
    let index = probes.len();
    probes.push(Probe {
        name: "show script species",
        width: 4,
        values: sentinels(index, 4),
        source: None,
        set: Box::new(move |value| crate::ztshowscriptmgr::live_support::edit_script(script_id, |script| script.script_type = value)),
    });
    script_field(&mut probes, "show script trick", 2, |item, value| item.id = value as u16);
    script_field(&mut probes, "show script item species", 4, |item, value| item.species_type_id = value);
    script_field(&mut probes, "show script item building", 4, |item, value| item.building = value);
    script_field(&mut probes, "show script item help", 4, |item, value| item.normal_help_id = value);
    script_field(&mut probes, "show script item grayed help", 4, |item, value| item.grayed_help_id = value);

    let branch = globals().ztresearchmgr().branches().next().ok_or("no research branch")?;
    let category = branch.categories().next().ok_or("no research category")?;
    let program = category.programs().next().ok_or("no research program")?;
    for (name, address) in [
        ("research branch", std::ptr::from_ref(&branch.id) as u32),
        ("research category", std::ptr::from_ref(&category.id) as u32),
        ("research program", std::ptr::from_ref(&program.id) as u32),
    ] {
        let original: u32 = get_from_memory(address);
        restore.push(Box::new(move || save_to_memory(address, original)));
        let mut probe = memory_probe(name, probes.len(), 4, address);
        probe.source = None;
        probes.push(probe);
    }

    Ok((probes, restore))
}

fn field_value(bytes: &[u8], offset: usize, width: usize) -> Option<u32> {
    let mut word = [0u8; 4];
    word[..width].copy_from_slice(bytes.get(offset..offset + width)?);
    Some(u32::from_le_bytes(word))
}

/// The two saves must differ exactly at the probes: each value once, written from its field, and nothing else changed.
fn compare_saves(probes: &[Probe], first: &[u8], second: &[u8], records: &[WriteRecord], failures: &mut Vec<String>) {
    if first.len() != second.len() {
        failures.push(format!("save lengths differ: {} and {}", first.len(), second.len()));
        return;
    }
    let mut explained = vec![false; first.len()];
    for probe in probes {
        let offsets: Vec<usize> = (0..first.len())
            .filter(|&offset| field_value(first, offset, probe.width) == Some(probe.values[0]) && field_value(second, offset, probe.width) == Some(probe.values[1]))
            .collect();
        let [offset] = offsets[..] else {
            failures.push(format!("{}: found {} times (at {offsets:?})", probe.name, offsets.len()));
            continue;
        };
        explained[offset..offset + probe.width].fill(true);
        let Some(record) = records.iter().find(|record| (record.offset..record.offset + record.length).contains(&offset)) else {
            failures.push(format!("{}: no write covers offset {offset}", probe.name));
            continue;
        };
        if let Some(source) = probe.source {
            let written_from = record.source + (offset - record.offset);
            if written_from != source as usize {
                failures.push(format!("{}: written from {written_from:#x}, not {source:#x}", probe.name));
            }
        }
    }
    let unexplained: Vec<usize> = (0..first.len()).filter(|&offset| first[offset] != second[offset] && !explained[offset]).take(10).collect();
    for offset in unexplained {
        let record = records.iter().find(|record| (record.offset..record.offset + record.length).contains(&offset));
        let callers = record.map_or([0; 3], |record| record.callers);
        failures.push(format!("unexplained difference at offset {offset}, written by {callers:x?}"));
    }
}

/// Vanilla `ExpansionID` (`0x00638d4c`).
const EXPANSION_ID_RVA: u32 = 0x0023_8d4c;
/// Vanilla's map from a user-content type's name to its ID.
const USER_TYPE_MAP_RVA: u32 = 0x0024_35a0;
const USER_PROBE_NAME: &[u8] = b"openzt_trailer_probe";
/// An ID near the end of the user range, which no install reaches.
const USER_PROBE_ID: u32 = 21998;
const EXPANSION_PROBE_ID: u32 = 40;
const EXPANSION_PROBE_NAME: &str = "Trailer probe";
/// Where `saveGame` writes the expansion ID: after the magic, the version and the language.
const HEADER_EXPANSION_OFFSET: usize = 12;

fn vanilla_world_save() -> Result<Vec<u8>, String> {
    let world = globals().ztworldmgr_ptr() as *const u32;
    let file = [0u32; 16];
    io_redirect::begin_capture_for(file.as_ptr() as usize);
    let saved = unsafe { ZTWORLDMGR_SAVE.vanilla()(world, file.as_ptr()) };
    let bytes = io_redirect::end_capture();
    if saved { Ok(bytes) } else { Err("vanilla ZTWorldMgr::save failed".to_string()) }
}

/// The stock lion's ID.
const LION_ID: u32 = 5006;

/// Points every guest at the lion: the test zoo's guests also know user-content species of installed mods, which a
/// trailer lists.
fn forget_user_species() {
    for guest in live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA) {
        save_to_memory(guest + FAVOURITE_SPECIES, LION_ID);
        let seen = guest + crate::ztguest::guest_offsets::SAVED_IDS;
        for slot in (get_from_memory::<u32>(seen)..get_from_memory::<u32>(seen + 4)).step_by(4) {
            save_to_memory(slot, LION_ID);
        }
    }
}

/// A zoo of stock content saves as vanilla saves it, with a trailer only for enabled mods and any custom names the zoo
/// carries.
fn check_stock_save(failures: &mut Vec<String>) -> Result<(), String> {
    forget_user_species();
    let port = capture_world_save()?.0;
    let vanilla = vanilla_world_save()?;
    let mods = saved::enabled_mods();
    let custom_names = save_trailer::decode(&port).and_then(|(_, trailer)| trailer.custom_names);
    let expected = save_trailer::Trailer { mods, custom_names, ..Default::default() };
    let mut expected_bytes = vanilla.clone();
    expected_bytes.extend(expected.encode().unwrap_or_default());
    if port != expected_bytes {
        let trailer = save_trailer::decode(&port).map(|(_, trailer)| trailer);
        failures.push(format!("a stock zoo saved {} bytes, vanilla {}, trailer {trailer:?}", port.len(), vanilla.len()));
    }
    Ok(())
}

/// A custom expansion is named in the trailer and replaced in the header, and the file still loads.
fn check_expansion_save(guest_type: &[u8], source: &Source, failures: &mut Vec<String>) -> Result<(), String> {
    forget_user_species();
    let address = get_module_base("zoo.exe") as u32 + EXPANSION_ID_RVA;
    let original: u32 = get_from_memory(address);
    let path = std::env::temp_dir().join(format!("openzt_save_trailer_{}.zoo", std::process::id()));
    expansions::set_test_expansion(EXPANSION_PROBE_ID, Some(EXPANSION_PROBE_NAME));
    save_to_memory(address, EXPANSION_PROBE_ID);
    let saved = sim_script::save_zoo_file(&path);
    let selected: u32 = get_from_memory(address);
    let file = std::fs::read(&path);
    save_to_memory(address, 0u32);
    let loaded = sim_script::load_zoo_file(&path);
    let restored: u32 = get_from_memory(address);
    expansions::set_test_expansion(EXPANSION_PROBE_ID, None);
    let loaded_without = sim_script::load_zoo_file(&path);
    let without: u32 = get_from_memory(address);
    save_to_memory(address, original);
    let _ = std::fs::remove_file(&path);
    saved?;
    loaded?;
    loaded_without?;
    if restored != EXPANSION_PROBE_ID || without != 0 {
        failures.push(format!("loading selected expansion {restored}, and {without} once it was gone"));
    }
    let file = file.map_err(|e| e.to_string())?;

    if selected != EXPANSION_PROBE_ID {
        failures.push(format!("saving left expansion {selected} selected"));
    }
    let header = file.get(HEADER_EXPANSION_OFFSET..HEADER_EXPANSION_OFFSET + 4);
    if header != Some(&[0; 4]) {
        failures.push(format!("the header holds expansion {header:?}"));
    }
    let (_, trailer) = save_trailer::decode(&file).ok_or("the save file has no trailer")?;
    let expected = string_ids::expansion_key(EXPANSION_PROBE_NAME);
    if trailer.expansion.as_deref() != Some(expected.as_str()) {
        failures.push(format!("trailer expansion {:?}, expected {expected}", trailer.expansion));
    }
    if trailer.content != BTreeMap::from([(guest_type.to_vec(), source.clone())]) || !trailer.ids.is_empty() {
        failures.push(format!("expansion save lists ids {:?} and content {:?}", trailer.ids, trailer.content));
    }
    Ok(())
}

/// Every ID field's write site records its ID, and the world data is what vanilla would write.
fn check_noted_ids(guest_type: &[u8], source: &Source, failures: &mut Vec<String>) -> Result<(), String> {
    forget_user_species();
    let (probes, restore) = build_probes()?;
    let mut expected = BTreeMap::new();
    let mut names = Vec::new();
    for (index, probe) in probes.iter().enumerate() {
        let key = format!("openzt:test/trailer{index}");
        let id = string_ids::register(&key, KeyedString::plain("x")).ok_or("no free string ID")?;
        // The return building's probe values carry the field's other bits.
        let value = if probe.name == "guest return building name" { (probe.values[0] & !RETURN_BUILDING_MASK) | id } else { id };
        (probe.set)(value);
        expected.insert(id, IdKey::Allocated(key));
        names.push((probe.name, id));
    }

    let map = get_module_base("zoo.exe") as u32 + USER_TYPE_MAP_RVA;
    let (node, inserted) = rb_string_map_find_or_insert(map, USER_PROBE_NAME, &|name| VanillaString::from_bytes(name).release());
    save_to_memory(node + STRING_MAP_VALUE, USER_PROBE_ID);
    let guest = *live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA).first().ok_or("the test zoo has no guest")?;
    globals().ztthoughtmgr().add_thought(USER_PROBE_ID, guest, 0, 0);
    expected.insert(USER_PROBE_ID, IdKey::User(USER_PROBE_NAME.to_vec()));

    let port = capture_world_save();
    let vanilla = vanilla_world_save();
    if inserted {
        rb_string_map_erase_node(map, node, &vanilla_string::free_buffer);
    }
    restore.iter().for_each(|restore| restore());
    let (port, vanilla) = (port?.0, vanilla?);

    let (world_length, trailer) = save_trailer::decode(&port).ok_or("the save has no trailer")?;
    if port[..world_length] != vanilla[..] {
        failures.push(format!("world data differs from vanilla's: {world_length} bytes against {}", vanilla.len()));
    }
    for (name, id) in names {
        if trailer.ids.get(&id) != expected.get(&id) {
            failures.push(format!("{name}: ID {id} is not in the trailer"));
        }
    }
    if trailer.ids != expected {
        failures.push(format!("trailer ids {:?}, expected {expected:?}", trailer.ids));
    }
    if trailer.content != BTreeMap::from([(guest_type.to_vec(), source.clone())]) {
        failures.push(format!("trailer content {:?}", trailer.content));
    }
    if trailer.expansion.is_some() {
        failures.push(format!("trailer expansion {:?} with none selected", trailer.expansion));
    }
    Ok(())
}

type IdFields = Vec<(&'static str, Vec<u32>)>;

/// `fields` with each ID `moved` names replaced, sorted so that the order a load rebuilds a list in doesn't matter. The
/// research fields are left out: they hold the loaded configs' own IDs, which a load doesn't write.
fn moved_fields(fields: IdFields, moved: &HashMap<u32, u32>) -> IdFields {
    fields
        .into_iter()
        .filter(|(name, _)| !name.starts_with("research"))
        .map(|(name, values)| {
            let mut values: Vec<u32> = values.into_iter().map(|id| moved.get(&id).copied().unwrap_or(id)).collect();
            values.sort_unstable();
            (name, values)
        })
        .collect()
}

fn compare_fields(label: &str, expected: &IdFields, actual: &IdFields, failures: &mut Vec<String>) {
    for ((name, expected), (_, actual)) in expected.iter().zip(actual) {
        if expected != actual {
            let only = |these: &[u32], those: &[u32]| these.iter().copied().filter(|id| !those.contains(id)).take(5).collect::<Vec<u32>>();
            failures.push(format!(
                "{label} {name}: {} values, expected {}; unexpected {:?}, missing {:?}",
                actual.len(),
                expected.len(),
                only(actual, expected),
                only(expected, actual)
            ));
        }
    }
}

/// Maps the user-content type `name` to `id`, returning the map node.
fn set_user_type(name: &[u8], id: u32) -> u32 {
    let map = get_module_base("zoo.exe") as u32 + USER_TYPE_MAP_RVA;
    let (node, _) = rb_string_map_find_or_insert(map, name, &|name| VanillaString::from_bytes(name).release());
    save_to_memory(node + STRING_MAP_VALUE, id);
    node
}

fn erase_user_type(node: u32) {
    let map = get_module_base("zoo.exe") as u32 + USER_TYPE_MAP_RVA;
    rb_string_map_erase_node(map, node, &vanilla_string::free_buffer);
}

const GONE_USER_NAME: &[u8] = b"openzt_trailer_gone";
const REMAP_KEYS: &str = "openzt:test/remap/";

fn research_progress(program_id: u32) -> Option<f32> {
    let mut programs = globals().ztresearchmgr().branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs());
    programs.find(|program| program.id as u32 == program_id).map(|program| program.current_progress)
}

/// Loads `path` and returns what the fields hold, to compare with another load of it: a load has effects of its own, such
/// as adding a show script.
fn loaded_fields(path: &Path) -> Result<IdFields, String> {
    sim_script::load_zoo_file(path)?;
    Ok(tolerance::id_fields())
}

/// Saves a zoo whose every ID field names a key, loads it after the keys have moved, and again after some have gone and
/// come back.
fn check_remap(path: &Path, user_nodes: &mut Vec<u32>, keys: &mut Vec<String>, failures: &mut Vec<String>) -> Result<(), String> {
    forget_user_species();
    let (probes, _restore) = build_probes()?;
    let key = |name: &str, keys: &mut Vec<String>| {
        let key = format!("{REMAP_KEYS}{name}");
        keys.push(key.clone());
        key
    };
    let guests = live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA);
    let free: Vec<u32> = string_ids::measure().allocatable.into_iter().rev().take(4).collect();
    let [gone_free, returned_free, returned_taken, _] = free[..] else { return Err("no free IDs".to_string()) };

    // Missing from the second load on: one whose ID stays free, one whose ID stays taken and a user-content type.
    let gone_free_key = key("gone_free", keys);
    string_ids::reassign(&[(&gone_free_key, Some(gone_free))]);
    let gone_taken_key = key("gone_taken", keys);
    let gone_taken = string_ids::register(&gone_taken_key, KeyedString::plain("x")).ok_or("no free string ID")?;
    const GONE_USER_ID: u32 = USER_PROBE_ID - 3;
    let gone_user_node = set_user_type(GONE_USER_NAME, GONE_USER_ID);

    // Everything else moves along a ring, so a field mapped twice ends up one key too far.
    let shared = ["show script species", "show script item species"];
    let checked = ["guest favourite species", "guest item", "show keeper type"];
    let mut ring: Vec<(String, u32)> = Vec::new();
    for probe in &probes {
        if checked.contains(&probe.name) || probe.name.starts_with("research") || probe.name == shared[1] {
            continue;
        }
        let ring_key = key(probe.name, keys);
        let id = string_ids::register(&ring_key, KeyedString::plain("x")).ok_or("no free string ID")?;
        ring.push((ring_key, id));
        match probe.name {
            "guest return building name" => (probe.set)((probe.values[0] & !RETURN_BUILDING_MASK) | id),
            name => {
                (probe.set)(id);
                if name == shared[0] {
                    probes.iter().filter(|probe| probe.name == shared[1]).for_each(|probe| (probe.set)(id));
                }
            }
        }
    }
    let set_probe = |name: &str, value: u32| probes.iter().filter(|probe| probe.name == name).for_each(|probe| (probe.set)(value));

    let species = crate::ztanimaltype::eligible_type_ids().into_iter().find(|&id| id != LION_ID).ok_or("no second species")?;
    let items = crate::ztitem::loaded_item_ids();
    let first_item = *items.first().ok_or("no items")?;
    let second_item = *items.iter().find(|&&id| id != first_item).ok_or("no second item")?;
    for &guest in &guests {
        save_to_memory(guest + FAVOURITE_SPECIES, LION_ID);
    }
    set_probe("guest item", first_item);
    set_probe("show keeper type", gone_taken);

    let programs: Vec<_> = globals().ztresearchmgr().branches().flat_map(|branch| branch.categories()).flat_map(|category| category.programs()).take(2).collect();
    let [first_program, second_program] = programs[..] else { return Err("fewer than two research programs".to_string()) };
    let (first_id, second_id) = (first_program.id as u32, second_program.id as u32);
    save_to_memory(std::ptr::from_ref(&first_program.current_progress) as u32, 1.0f32);
    save_to_memory(std::ptr::from_ref(&second_program.current_progress) as u32, 2.0f32);

    user_nodes.push(set_user_type(USER_PROBE_NAME, USER_PROBE_ID));
    for (guest, id) in guests.iter().skip(1).zip([USER_PROBE_ID, gone_free, gone_taken, GONE_USER_ID]) {
        globals().ztthoughtmgr().add_thought(id, *guest, 0, 0);
    }

    let named = [(key("favourite", keys), LION_ID), (key("item", keys), first_item), (key("program0", keys), first_id), (key("program1", keys), second_id)];
    for (key, id) in &named {
        string_ids::reassign(&[(key, Some(*id))]);
    }
    sim_script::save_zoo_file(path)?;
    let unmoved = loaded_fields(path)?;
    if (research_progress(first_id), research_progress(second_id)) != (Some(1.0), Some(2.0)) {
        failures.push("the research progress didn't survive a load".to_string());
    }

    let mut moved = HashMap::from([(LION_ID, species), (first_item, second_item), (USER_PROBE_ID, USER_PROBE_ID - 1)]);
    for (index, (ring_key, id)) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()].1;
        string_ids::reassign(&[(ring_key, Some(next))]);
        moved.insert(*id, next);
    }
    for (key, id) in [(&named[0].0, species), (&named[1].0, second_item), (&named[2].0, second_id), (&named[3].0, first_id)] {
        string_ids::reassign(&[(key, Some(id))]);
    }
    string_ids::reassign(&[(&gone_free_key, None), (&gone_taken_key, None)]);
    set_user_type(USER_PROBE_NAME, USER_PROBE_ID - 1);
    erase_user_type(gone_user_node);
    let after_move = loaded_fields(path)?;
    let progress = (research_progress(first_id), research_progress(second_id));
    if progress != (Some(2.0), Some(1.0)) {
        failures.push(format!("research progress {progress:?}, expected it to follow the keys"));
    }

    // The stand-ins are named in the next save.
    sim_script::save_zoo_file(path)?;
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    let (_, trailer) = save_trailer::decode(&file).ok_or("the second save has no trailer")?;
    let stand_in_for = |key: &IdKey| trailer.ids.iter().find(|(_, of)| *of == key).map(|(&id, _)| id);
    let stand_free = stand_in_for(&IdKey::Allocated(gone_free_key.clone())).ok_or("the save doesn't name the first missing key")?;
    let stand_taken = stand_in_for(&IdKey::Allocated(gone_taken_key.clone())).ok_or("the save doesn't name the second missing key")?;
    let stand_user = stand_in_for(&IdKey::User(GONE_USER_NAME.to_vec())).ok_or("the save doesn't name the missing user type")?;
    if stand_free != gone_free {
        failures.push(format!("the free ID {gone_free} stands as {stand_free}"));
    }
    for (old, stand_in) in [(gone_taken, stand_taken), (GONE_USER_ID, stand_user)] {
        let unusable = !(1..30000).contains(&stand_in) || (19000..=21999).contains(&stand_in) || string_ids::allocations().iter().any(|(_, id)| *id == stand_in);
        if old == stand_in || unusable {
            failures.push(format!("ID {old} of a missing key stands as {stand_in}"));
        }
    }
    moved.extend([(gone_taken, stand_taken), (GONE_USER_ID, stand_user)]);
    for ((name, held), (_, expected)) in moved_fields(unmoved.clone(), &HashMap::new()).iter().zip(&moved_fields(unmoved.clone(), &moved)) {
        if held == expected {
            failures.push(format!("{name}: no ID in the field moves, so it isn't checked"));
        }
    }
    compare_fields("moved",&moved_fields(unmoved, &moved), &moved_fields(after_move, &HashMap::new()), failures);

    // The content is back, under other IDs.
    let still_gone = loaded_fields(path)?;
    string_ids::reassign(&[(&gone_free_key, Some(returned_free)), (&gone_taken_key, Some(returned_taken))]);
    user_nodes.push(set_user_type(GONE_USER_NAME, USER_PROBE_ID - 2));
    let back = loaded_fields(path)?;
    let returned = HashMap::from([(stand_free, returned_free), (stand_taken, returned_taken), (stand_user, USER_PROBE_ID - 2)]);
    compare_fields("returned", &moved_fields(still_gone, &returned), &moved_fields(back, &HashMap::new()), failures);
    Ok(())
}

const ALIAS_KEYS: &str = "openzt:test/alias/";
/// "Zoo Entrance", an ID the language DLLs hold.
const DLL_STRING_ID: u32 = 6002;

/// Sets an ID field, in a save made since the keys (`new`) or one from before them (`old`).
struct Aliased<'a> {
    set: Box<dyn Fn(u32) + 'a>,
    old: u32,
    new: u32,
}

/// Declares `openzt:test/alias/<name>` with a previous ID nothing holds, and returns that and the key's ID, which is
/// `target` if given.
fn declare_alias(name: &str, target: Option<u32>, free: &[u32], previous: &mut Vec<u32>, keys: &mut Vec<String>) -> Result<(u32, u32), String> {
    let taken: Vec<u32> = string_ids::allocations().into_iter().map(|(_, id)| id).chain(previous.iter().copied()).collect();
    let old = free.iter().copied().find(|id| !taken.contains(id)).ok_or("no free IDs")?;
    let key = format!("{ALIAS_KEYS}{name}");
    let string = KeyedString { previous_id: Some(old), ..KeyedString::plain("x") };
    let id = string_ids::register(&key, string).ok_or("no free string ID")?;
    if let Some(target) = target {
        string_ids::reassign(&[(&key, Some(target))]);
    }
    previous.push(old);
    keys.push(key);
    Ok((old, target.unwrap_or(id)))
}

/// Declares `id`, which content holds, as the previous ID of a key.
fn declare_held_alias(name: &str, id: u32, previous: &mut Vec<u32>, keys: &mut Vec<String>) -> Result<(), String> {
    let key = format!("{ALIAS_KEYS}{name}");
    string_ids::register(&key, KeyedString { previous_id: Some(id), ..KeyedString::plain("x") }).ok_or("no free string ID")?;
    previous.push(id);
    keys.push(key);
    Ok(())
}

fn set_thought(guest: u32, id: u32) {
    let manager = globals().ztthoughtmgr();
    manager.remove_thoughts_by_thinker(guest);
    manager.add_thought(id, guest, 0, 0);
}

fn check_aliases(paths: &[PathBuf; 2], previous: &mut Vec<u32>, keys: &mut Vec<String>, failures: &mut Vec<String>) -> Result<(), String> {
    let [new_path, old_path] = paths;
    forget_user_species();
    let (probes, restore) = build_probes()?;
    let free: Vec<u32> = string_ids::measure().allocatable.into_iter().rev().take(200).collect();
    let species = crate::ztanimaltype::eligible_type_ids().into_iter().find(|&id| id != LION_ID).ok_or("no second species")?;
    let item = *crate::ztitem::loaded_item_ids().first().ok_or("no items")?;
    let branch = globals().ztresearchmgr().branches().next().ok_or("no research branch")?;
    let category = branch.categories().next().ok_or("no research category")?;
    let program = category.programs().next().ok_or("no research program")?;
    let program_id = program.id as u32;
    save_to_memory(std::ptr::from_ref(&program.current_progress) as u32, 1.0f32);

    let shared = ["show script species", "show script item species"];
    let mut fields = Vec::new();
    for probe in &probes {
        if probe.name == shared[1] {
            continue;
        }
        let target = match probe.name {
            "guest favourite species" => Some(species),
            "guest item" => Some(item),
            "research branch" => Some(branch.id as u32),
            "research category" => Some(category.id as u32),
            "research program" => Some(program_id),
            _ => None,
        };
        let (old, new) = declare_alias(probe.name, target, &free, previous, keys)?;
        let set: Box<dyn Fn(u32)> = match probe.name {
            "guest return building name" => Box::new(|id| (probe.set)((probe.values[0] & !RETURN_BUILDING_MASK) | id)),
            name if name == shared[0] => Box::new(|id| probes.iter().filter(|probe| shared.contains(&probe.name)).for_each(|probe| (probe.set)(id))),
            _ => Box::new(|id| (probe.set)(id)),
        };
        fields.push(Aliased { set, old, new });
    }

    let guests = live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA);
    let [_, listed_guest, held_guest, ..] = guests[..] else { return Err("the test zoo has too few guests".to_string()) };
    let (listed_old, listed_new) = declare_alias("listed thought", None, &free, previous, keys)?;
    fields.push(Aliased { set: Box::new(move |id| set_thought(listed_guest, id)), old: listed_old, new: listed_new });
    // Held by a string table, and by the lion's config: saves keep them.
    set_thought(held_guest, DLL_STRING_ID);
    declare_held_alias("held string", DLL_STRING_ID, previous, keys)?;
    declare_held_alias("held type", LION_ID, previous, keys)?;

    let mut save_with = |path: &Path, id: fn(&Aliased) -> u32| {
        fields.iter_mut().for_each(|field| (field.set)(id(field)));
        sim_script::save_zoo_file(path).map(drop)
    };
    let saved = save_with(new_path, |field| field.new).and_then(|()| save_with(old_path, |field| field.old));
    drop(fields);
    restore.iter().for_each(|restore| restore());
    saved?;

    let load = |path: &Path| -> Result<(IdFields, Option<f32>), String> { Ok((loaded_fields(path)?, research_progress(program_id))) };
    let (expected, progress) = load(new_path)?;
    let expected = moved_fields(expected, &HashMap::new());
    if progress != Some(1.0) {
        failures.push(format!("research progress {progress:?} after loading the new IDs"));
    }

    // A save from before this plan has no trailer.
    let mut old = std::fs::read(old_path).map_err(|e| e.to_string())?;
    old.truncate(save_trailer::world_data_length(&old));
    std::fs::write(old_path, &old).map_err(|e| e.to_string())?;
    let (migrated, progress) = load(old_path)?;
    compare_fields("without a trailer", &expected, &moved_fields(migrated, &HashMap::new()), failures);
    if progress != Some(1.0) {
        failures.push(format!("research progress {progress:?} after migrating"));
    }

    // With one, an ID it lists is its key's, and the others still migrate.
    let listed_key = format!("{ALIAS_KEYS}listed");
    let listed = string_ids::register(&listed_key, KeyedString::plain("x")).ok_or("no free string ID")?;
    keys.push(listed_key.clone());
    let trailer = save_trailer::Trailer { ids: BTreeMap::from([(listed_old, IdKey::Allocated(listed_key))]), ..Default::default() };
    let mut with_trailer = old.clone();
    with_trailer.extend(trailer.encode().ok_or("the trailer is empty")?);
    std::fs::write(old_path, &with_trailer).map_err(|e| e.to_string())?;
    let (migrated, _) = load(old_path)?;
    let expected_listed = moved_fields(expected.clone(), &HashMap::from([(listed_new, listed)]));
    compare_fields("with a trailer", &expected_listed, &moved_fields(migrated, &HashMap::new()), failures);

    // The declarations are what moved every field.
    string_ids::forget_previous_ids(previous);
    std::fs::write(old_path, &old).map_err(|e| e.to_string())?;
    let (unmigrated, progress) = load(old_path)?;
    for ((name, expected), (_, actual)) in expected.iter().zip(&moved_fields(unmigrated, &HashMap::new())) {
        if expected == actual {
            failures.push(format!("{name}: the same without previous IDs, so migration isn't checked"));
        }
    }
    if progress == Some(1.0) {
        failures.push("research progress survives without previous IDs".to_string());
    }
    Ok(())
}

/// `SAVE_ALIASES_LIVE`: loading a save, with a trailer or without, gives every ID field of `docs/string-id-fields.md` that
/// holds a key's previous ID the ID the key has now, and leaves an ID that content still holds.
pub(crate) fn run_save_aliases_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SAVE_ALIASES_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let paths = ["new", "old"].map(|age| std::env::temp_dir().join(format!("openzt_save_aliases_{}_{age}.zoo", std::process::id())));
    let (mut previous, mut keys) = (Vec::new(), Vec::new());
    if let Err(e) = check_aliases(&paths, &mut previous, &mut keys, &mut failures) {
        failures.push(e);
    }
    string_ids::forget_previous_ids(&previous);
    for key in &keys {
        string_ids::reassign(&[(key, None)]);
    }
    for path in &paths {
        let _ = std::fs::remove_file(path);
    }
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_save_trailer_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled: Vec<&'static str> = save_trailer::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish_test("SAVE_TRAILER_DETOURS_ENABLED", failures, failure_log)
}

/// `SAVE_TRAILER_REMAP_LIVE`: loading a save gives every ID field of `docs/string-id-fields.md` the ID its key has now, a
/// stand-in while nothing has the key, and the key's ID again once something does.
pub(crate) fn run_save_trailer_remap_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SAVE_TRAILER_REMAP_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let path = std::env::temp_dir().join(format!("openzt_save_trailer_remap_{}.zoo", std::process::id()));
    let (mut user_nodes, mut keys) = (Vec::new(), Vec::new());
    if let Err(e) = check_remap(&path, &mut user_nodes, &mut keys, &mut failures) {
        failures.push(e);
    }
    for key in &keys {
        string_ids::reassign(&[(key, None)]);
    }
    user_nodes.sort_unstable();
    user_nodes.dedup();
    user_nodes.into_iter().for_each(erase_user_type);
    let _ = std::fs::remove_file(&path);
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// Runs the trailer checks, with the guests' type made mod content after the stock one.
fn check_save_trailer(failures: &mut Vec<String>) -> Result<(), String> {
    check_stock_save(failures)?;
    let guest = *live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA).first().ok_or("the test zoo has no guest")?;
    let guest_type = provenance::type_key(get_from_memory(guest + crate::bfentity::ENTITY_TYPE));
    let source = Source::Mod { mod_id: "openzt_test".into(), version: "1.0.0".into() };
    let previous = provenance::replace_source(&guest_type, Some(source.clone()));
    let result = check_expansion_save(&guest_type, &source, failures).and_then(|()| {
        if !run_load_live_zoo(&mut None) {
            return Err("could not reload the test zoo".to_string());
        }
        check_noted_ids(&guest_type, &source, failures)
    });
    provenance::replace_source(&guest_type, previous);
    result
}

/// `SAVE_TRAILER_LIVE`: a stock zoo's save is vanilla's but for the list of enabled mods; a custom expansion, mod content, an allocated ID in every field
/// of `docs/string-id-fields.md` and a user-type ID are all listed in the trailer after it.
pub(crate) fn run_save_trailer_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SAVE_TRAILER_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    if let Err(e) = check_save_trailer(&mut failures) {
        failures.push(e);
    }
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `STRING_ID_FIELDS_SAVE_LIVE`: saves the test zoo twice with a different distinctive value in every ID field of
/// `docs/string-id-fields.md`. The expansion ID is left out: `saveGame` writes it in the header, not the world data.
pub(crate) fn run_string_id_fields_save_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STRING_ID_FIELDS_SAVE_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let mut checked = 0;
    match build_probes() {
        Ok((probes, restore)) => {
            checked = probes.len();
            let save_with = |which: usize| {
                for probe in &probes {
                    (probe.set)(probe.values[which]);
                }
                capture_world_save()
            };
            match (save_with(0), save_with(1)) {
                (Ok((first, records)), Ok((second, _))) => compare_saves(&probes, &first, &second, &records, &mut failures),
                (first, second) => failures.extend([first.err(), second.err()].into_iter().flatten()),
            }
            restore.iter().for_each(|restore| restore());
        }
        Err(e) => failures.push(e),
    }
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(&format!("{test_name} ({checked} fields)"), failures, failure_log)
}
