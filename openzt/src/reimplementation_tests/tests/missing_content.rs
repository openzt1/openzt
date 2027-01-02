//! Live checks of `missing_content.rs`: a save that lists content nothing loaded has is refused on every way of loading
//! it, leaving the running zoo and scenario as they were.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Mutex,
};

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    standalone::{CLICK_GO, FCLOSE, FOPEN},
    ztscenariomgr::BEGIN_SCENARIO,
    ztui::CLICK_CONTINUE,
    ztui_gameopts::{LOAD_FILE, START_NEW_GAME},
    ztui_startup::TRIGGER_LOAD,
};

use super::{
    atomic_save::drive_save_game,
    string_ids::{capture_world_save, live_entities},
};
use crate::{
    bfconfigfile, bfinifile,
    globals::get_module_base,
    missing_content::{self, MAP_LIST_RVA, SELECTED_MAP_RVA},
    provenance::{self, Source},
    reimplementation_tests::{
        battery::detour_zoo_main::run_load_live_zoo, harness::finish_test, scenario_dialog_recorder, sim_script, synthetic_config::SyntheticConfig,
        vanilla_sizes::ZT_SCENARIO_MGR,
    },
    save_trailer::{self, CustomNames, IdKey, Trailer, UnknownSection, WorldChecksum, FLAG_REQUIRED},
    scripting::saved::{ModData, SavedState},
    string_registry::GLOBAL_BFAPP,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, save_to_protected_memory},
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    zthabitat::{habitat::ZTHabitat, support::RVA_APP_INIT_SUCCESS_BASE},
};

const GET_OPEN_FILE_NAME_IMPORT_RVA: u32 = 0x0022_d354;
/// `OPENFILENAMEA::lpstrFile`.
const OPEN_FILE_NAME_BUFFER: u32 = 0x1c;
const LOAD_ERROR_STRING_ID_RVA: u32 = 0x0023_e3e0;
const SCENARIO_MGR_RVA: u32 = 0x0023_8ff8;
const SCENARIO_CONFIG: u32 = 0x18;
const SCENARIO_STATE: u32 = 0x30;

/// The save the faked file dialog picks.
static PICKED: Mutex<Vec<u8>> = Mutex::new(Vec::new());

unsafe extern "system" fn pick_save(dialog: u32) -> i32 {
    let buffer: u32 = get_from_memory(dialog + OPEN_FILE_NAME_BUFFER);
    for (offset, &byte) in PICKED.lock().unwrap().iter().chain(&[0]).enumerate() {
        save_to_memory(buffer + offset as u32, byte);
    }
    1
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn c_path(path: &Path) -> std::ffi::CString {
    std::ffi::CString::new(path.to_string_lossy().as_bytes()).expect("a temp path holds no NUL")
}

/// Takes the last load error, as vanilla's callers of `loadFile` do.
fn take_load_error() -> u32 {
    let id = get_from_memory(base() + LOAD_ERROR_STRING_ID_RVA);
    save_to_memory(base() + LOAD_ERROR_STRING_ID_RVA, 0u32);
    id
}

fn game_string(id: u32) -> String {
    let mut buffer = [0u8; 1024];
    unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    String::from_utf8_lossy(&c_string_bytes(buffer.as_ptr() as u32)).into_owned()
}

/// Writes the zoo saved at `saved` to `path` with a trailer listing only `content`.
fn write_with_content(saved: &[u8], content: &BTreeMap<Vec<u8>, Source>, path: &Path) -> Result<(), String> {
    let mut file = saved[..save_trailer::world_data_length(saved)].to_vec();
    file.extend(Trailer { content: content.clone(), ..Trailer::default() }.encode().ok_or("an empty trailer")?);
    std::fs::write(path, file).map_err(|e| e.to_string())
}

fn running_game() -> Result<(Vec<u8>, [u32; ZT_SCENARIO_MGR / 4]), String> {
    let scenario_mgr: u32 = get_from_memory(base() + SCENARIO_MGR_RVA);
    Ok((capture_world_save()?.0, get_from_memory(scenario_mgr)))
}

/// Runs `body` and returns the dialogs it asked for.
fn dialogs(body: impl FnOnce()) -> Vec<String> {
    scenario_dialog_recorder::begin_capture();
    body();
    scenario_dialog_recorder::end_capture()
}

fn check_load_file(path: &Path, message: u32, failures: &mut Vec<String>) -> Result<(), String> {
    let file = unsafe { FOPEN.hooked()(c_path(path).as_ptr() as u32, c"rb".as_ptr()) };
    if file.is_null() {
        return Err(format!("could not open {}", path.display()));
    }
    let loaded = unsafe { LOAD_FILE.hooked()(file as *const u8) };
    unsafe { FCLOSE.hooked()(file) };
    let error = take_load_error();
    if low_byte_bool(loaded) || error != message {
        failures.push(format!("loadFile returned {loaded:#x} with error {error}, expected a refusal with {message}"));
    }
    Ok(())
}

/// The startup screen's load button, with the file dialog answering `path`.
fn check_load_button(path: &Path, expected: &[String], failures: &mut Vec<String>) -> Result<(), String> {
    *PICKED.lock().unwrap() = c_path(path).into_bytes();
    let import = base() + GET_OPEN_FILE_NAME_IMPORT_RVA;
    let original: u32 = get_from_memory(import);
    let directory = std::env::current_dir().map_err(|e| e.to_string())?;
    save_to_protected_memory(import, pick_save as *const () as u32).map_err(|e| e.to_string())?;
    let shown = dialogs(|| unsafe { TRIGGER_LOAD.hooked()() });
    save_to_protected_memory(import, original).map_err(|e| e.to_string())?;
    std::env::set_current_dir(directory).map_err(|e| e.to_string())?;
    if shown != expected {
        failures.push(format!("the load button showed {shown:?}, expected {expected:?}"));
    }
    Ok(())
}

fn set_last_save(path: &[u8]) {
    let (section, key, value) = (VanillaString::new("user"), VanillaString::new("lastfile"), VanillaString::from_bytes(path));
    bfinifile::save_value_string(section.as_ptr() as u32, key.as_ptr() as u32, value.as_ptr() as u32);
}

fn check_continue_button(path: &Path, expected: &[String], failures: &mut Vec<String>) {
    let previous = missing_content::last_save();
    set_last_save(c_path(path).as_bytes());
    let shown = dialogs(|| unsafe { CLICK_CONTINUE.hooked()() });
    set_last_save(&previous);
    if shown != expected {
        failures.push(format!("the continue button showed {shown:?}, expected {expected:?}"));
    }
}

/// The freeform screen's "go" button with a map picked whose scenario starts from `path`, and `beginScenario` itself on
/// a stand-in manager.
fn check_new_game(path: &Path, message: u32, expected: &[String], failures: &mut Vec<String>) {
    let scenario = SyntheticConfig::at_path("scenario/openzt_missing/missing.scn", &format!("[start]\nsavegame={}\n", path.display()));
    let scenario_path = std::ffi::CString::new(scenario.path()).expect("the path holds no NUL");

    let mut maps = [0u32; 10];
    maps[0] = scenario_path.as_ptr() as u32;
    let (list, selected) = (base() + MAP_LIST_RVA, base() + SELECTED_MAP_RVA);
    let (old_list, old_selected): (u32, u32) = (get_from_memory(list), get_from_memory(selected));
    save_to_memory(list, maps.as_ptr() as u32);
    save_to_memory(selected, 0u32);
    let shown = dialogs(|| unsafe { CLICK_GO.hooked()() });
    save_to_memory(list, old_list);
    save_to_memory(selected, old_selected);
    if shown != expected {
        failures.push(format!("the new game button showed {shown:?}, expected {expected:?}"));
    }

    let mut manager = [0u32; 32];
    let at = manager.as_mut_ptr() as u32;
    bfconfigfile::construct_from_path(at + SCENARIO_CONFIG, scenario_path.as_ptr() as u32);
    save_to_memory(at + SCENARIO_STATE, 1u32);
    let begun = unsafe { BEGIN_SCENARIO.hooked()(at as *const u32, -1) };
    bfconfigfile::destroy(at + SCENARIO_CONFIG);
    let error = take_load_error();
    if low_byte_bool(begun) || error != message {
        failures.push(format!("beginScenario returned {begun:#x} with error {error}, expected a refusal with {message}"));
    }
}

fn check_missing_content(missing_path: &Path, changed_path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    sim_script::save_zoo_file(missing_path)?;
    let saved = std::fs::read(missing_path).map_err(|e| e.to_string())?;
    let missing = BTreeMap::from([
        (b"animals/openzt_gone/m".to_vec(), Source::Mod { mod_id: "openzt_gone_mod".into(), version: "1.0.0".into() }),
        (b"objects/other/openzt_gone_rock".to_vec(), Source::Ztd("openzt_gone.ztd".into())),
    ]);
    write_with_content(&saved, &missing, missing_path)?;

    let message = missing_content::refusal(&missing).ok_or("absent types are not counted as missing")?;
    let text = game_string(message);
    if !text.contains("openzt_gone_mod 1.0.0") || !text.contains("openzt_gone.ztd") {
        failures.push(format!("the message doesn't name the content: {text:?}"));
    }
    let expected = [format!("confirm {message} 1")];

    let scenario_mgr: u32 = get_from_memory(base() + SCENARIO_MGR_RVA);
    let state: u32 = get_from_memory(scenario_mgr + SCENARIO_STATE);
    // An aborted scenario is left in state 4, so one that looks to be running shows whether anything aborted it.
    save_to_memory(scenario_mgr + SCENARIO_STATE, 0u32);
    let before = running_game()?;

    take_load_error();
    let result = check_load_file(missing_path, message, failures).and_then(|()| check_load_button(missing_path, &expected, failures)).map(|()| {
        check_continue_button(missing_path, &expected, failures);
        check_new_game(missing_path, message, &expected, failures);
    });
    let after = running_game();
    save_to_memory(scenario_mgr + SCENARIO_STATE, state);
    result?;
    let after = after?;
    if after.0 != before.0 {
        failures.push(format!("the zoo changed: it saved {} bytes before and {} after", before.0.len(), after.0.len()));
    }
    if after.1 != before.1 {
        failures.push(format!("the scenario manager changed from {:x?} to {:x?}", before.1, after.1));
    }

    // A listed type another source supplies now still loads.
    let guest = *live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA).first().ok_or("the test zoo has no guest")?;
    let guest_type = provenance::type_key(get_from_memory(guest + crate::bfentity::ENTITY_TYPE));
    let changed = BTreeMap::from([(guest_type, Source::Mod { mod_id: "openzt_changed_mod".into(), version: "9.9.9".into() })]);
    write_with_content(&saved, &changed, changed_path)?;
    sim_script::load_zoo_file(changed_path).map_err(|e| format!("a changed mod that resolves did not load: {e}"))?;
    let error = take_load_error();
    if error != 0 {
        failures.push(format!("loading a changed mod left error {error}"));
    }
    Ok(())
}

/// `MISSING_CONTENT_LIVE`: a save listing absent content is refused, naming it, by `loadFile`, the load, continue and new
/// game buttons and `beginScenario`, without touching the zoo or scenario; a listed type that only changed source loads.
pub(crate) fn run_missing_content_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "MISSING_CONTENT_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let paths: [PathBuf; 2] =
        ["missing", "changed"].map(|name| std::env::temp_dir().join(format!("openzt_{name}_content_{}.zoo", std::process::id())));
    if let Err(e) = check_missing_content(&paths[0], &paths[1], &mut failures) {
        failures.push(e);
    }
    paths.iter().for_each(|path| {
        let _ = std::fs::remove_file(path);
    });
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_missing_content_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled: Vec<&'static str> = missing_content::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let failures = if disabled.is_empty() { Vec::new() } else { vec![format!("detours not enabled: {disabled:?}")] };
    finish_test("MISSING_CONTENT_DETOURS_ENABLED", failures, failure_log)
}

fn write_with_trailer(saved: &[u8], trailer: &Trailer, path: &Path) -> Result<(), String> {
    let mut file = saved[..save_trailer::world_data_length(saved)].to_vec();
    if let Some(encoded) = trailer.encode() {
        file.extend(encoded);
    }
    std::fs::write(path, file).map_err(|e| e.to_string())
}

fn check_sectioned_trailer(
    required_path: &Path,
    optional_path: &Path,
    resaved_path: &Path,
    plain_path: &Path,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    sim_script::save_zoo_file(plain_path)?;
    let saved = std::fs::read(plain_path).map_err(|e| e.to_string())?;

    // 1. An unknown required section refuses every load path without touching the running zoo or scenario.
    let required_trailer = Trailer {
        unknown_sections: vec![UnknownSection { tag: *b"FUTR", version: 1, flags: FLAG_REQUIRED, data: b"future-required".to_vec() }],
        ..Trailer::default()
    };
    write_with_trailer(&saved, &required_trailer, required_path)?;

    let message = missing_content::refusal_for_trailer(&required_trailer).ok_or("unknown required section was not refused")?;
    let text = game_string(message);
    if !text.contains("newer version of OpenZT") {
        failures.push(format!("the newer-OpenZT refusal message didn't mention newer OpenZT: {text:?}"));
    }
    let expected = [format!("confirm {message} 1")];

    let scenario_mgr: u32 = get_from_memory(base() + SCENARIO_MGR_RVA);
    let state: u32 = get_from_memory(scenario_mgr + SCENARIO_STATE);
    save_to_memory(scenario_mgr + SCENARIO_STATE, 0u32);
    let before = running_game()?;

    take_load_error();
    let result = check_load_file(required_path, message, failures).and_then(|()| check_load_button(required_path, &expected, failures)).map(|()| {
        check_continue_button(required_path, &expected, failures);
        check_new_game(required_path, message, &expected, failures);
    });
    let after = running_game();
    save_to_memory(scenario_mgr + SCENARIO_STATE, state);
    result?;
    let after = after?;
    if after.0 != before.0 {
        failures.push(format!("refusing a required section changed the zoo: {} bytes before, {} after", before.0.len(), after.0.len()));
    }
    if after.1 != before.1 {
        failures.push(format!("refusing a required section changed the scenario manager from {:x?} to {:x?}", before.1, after.1));
    }

    // 2. Unknown optional sections (and newer versions of known tags) are kept across saves.
    let optional_sections = vec![
        UnknownSection { tag: *b"FUTR", version: 1, flags: 0, data: b"keep-me".to_vec() },
        UnknownSection { tag: *b"EXPN", version: 2, flags: 0, data: b"newer-expn".to_vec() },
    ];
    let optional_trailer = Trailer { unknown_sections: optional_sections.clone(), ..Trailer::default() };
    write_with_trailer(&saved, &optional_trailer, optional_path)?;
    sim_script::load_zoo_file(optional_path).map_err(|e| format!("failed to load save with unknown optional sections: {e}"))?;
    sim_script::save_zoo_file(resaved_path)?;
    let resaved = std::fs::read(resaved_path).map_err(|e| e.to_string())?;
    let (_, decoded) = save_trailer::decode(&resaved).ok_or("resaved zoo lost its trailer")?;
    if decoded.unknown_sections != optional_sections {
        failures.push(format!("resaved unknown sections {:?}, expected {optional_sections:?}", decoded.unknown_sections));
    }

    // 3. Loading another save without unknown sections clears them.
    write_with_trailer(&saved, &Trailer::default(), plain_path)?;
    sim_script::load_zoo_file(plain_path).map_err(|e| format!("failed to load plain save: {e}"))?;
    sim_script::save_zoo_file(resaved_path)?;
    let resaved_plain = std::fs::read(resaved_path).map_err(|e| e.to_string())?;
    let unknown_after_load = save_trailer::decode(&resaved_plain).map(|(_, t)| t.unknown_sections).unwrap_or_default();
    if !unknown_after_load.is_empty() {
        failures.push(format!("loading a plain save left unknown sections {unknown_after_load:?}"));
    }

    // 4. Starting a new game clears kept unknown sections.
    sim_script::load_zoo_file(optional_path).map_err(|e| format!("failed to reload optional save: {e}"))?;
    unsafe { START_NEW_GAME.hooked()(c"freeform/beach.scn".as_ptr(), 75_000) };
    sim_script::save_zoo_file(resaved_path)?;
    let resaved_new = std::fs::read(resaved_path).map_err(|e| e.to_string())?;
    let unknown_after_new = save_trailer::decode(&resaved_new).map(|(_, t)| t.unknown_sections).unwrap_or_default();
    if !unknown_after_new.is_empty() {
        failures.push(format!("starting a new game left unknown sections {unknown_after_new:?}"));
    }

    Ok(())
}

/// `SECTIONED_TRAILER_LIVE`: an unknown required format-3 section refuses every load path leaving the running zoo
/// intact; unknown optional sections (and newer versions of known tags) are preserved across saves and cleared on the
/// next load or new game.
pub(crate) fn run_sectioned_trailer_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SECTIONED_TRAILER_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let paths: [PathBuf; 4] = ["req", "opt", "resaved", "plain"]
        .map(|name| std::env::temp_dir().join(format!("openzt_sectioned_{name}_{}.zoo", std::process::id())));
    if let Err(e) = check_sectioned_trailer(&paths[0], &paths[1], &paths[2], &paths[3], &mut failures) {
        failures.push(e);
    }
    paths.iter().for_each(|path| {
        let _ = std::fs::remove_file(path);
    });
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

fn find_entity_by_id(id: u32) -> Option<u32> {
    live_entities(crate::ztunit::UNIT_TYPE_TAG_RVA).into_iter().find(|&entity| get_from_memory::<u32>(entity + crate::bfentity::ID) == id)
}

fn habitat_seed_tile(habitat: &ZTHabitat) -> (i32, i32) {
    let head_node: u32 = get_from_memory(habitat.owned_tiles_ptr);
    let seed_tile_ptr: u32 = get_from_memory(head_node + 8);
    (get_from_memory(seed_tile_ptr + 0x34), get_from_memory(seed_tile_ptr + 0x38))
}

fn find_habitat_by_seed(seed: (i32, i32)) -> Option<u32> {
    let mgr = crate::globals::globals().zthabitatmgr();
    (0..mgr.exhibit_array.len())
        .map(|i| mgr.exhibit_array.get_ptr(i))
        .find(|&ptr| habitat_seed_tile(unsafe { ref_from_memory::<ZTHabitat>(ptr) }) == seed)
}

/// Patches the saved header language ID (bytes `8..12`) to a different non-zero ID so `loadFile` sets
/// `DAT_00638618 = 0`.
fn with_other_language(mut bytes: Vec<u8>) -> Vec<u8> {
    let current = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let other: u32 = if current == 0x0407 { 0x040c } else { 0x0407 };
    bytes[8..12].copy_from_slice(&other.to_le_bytes());
    bytes
}

fn check_keep_names_across_languages(
    saved_path: &Path,
    other_lang_path: &Path,
    exhibit_only_path: &Path,
    vanilla_other_lang_path: &Path,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    const CUSTOM_ENTITY_NAME: &[u8] = b"Custom Tiger Name";
    const CUSTOM_EXHIBIT_NAME: &[u8] = b"Custom Exhibit Name";

    let units = live_entities(crate::ztunit::UNIT_TYPE_TAG_RVA);
    let entity = *units.first().ok_or("the test zoo has no units")?;
    let entity_id: u32 = get_from_memory(entity + crate::bfentity::ID);
    let default_entity = units.iter().copied().find(|&u| u != entity);
    let default_entity_id = default_entity.map(|u| get_from_memory::<u32>(u + crate::bfentity::ID));

    let mgr = crate::globals::globals().zthabitatmgr();
    if mgr.exhibit_array.len() == 0 {
        return Err("the test zoo has no exhibits".to_string());
    }
    let exhibit_ptr = mgr.exhibit_array.get_ptr(0);
    let exhibit = unsafe { ref_from_memory::<ZTHabitat>(exhibit_ptr) };
    let exhibit_seed = habitat_seed_tile(exhibit);
    let default_exhibit_seed = (mgr.exhibit_array.len() > 1).then(|| {
        let ptr = mgr.exhibit_array.get_ptr(1);
        let default_exhibit = unsafe { ref_from_memory::<ZTHabitat>(ptr) };
        // Give the second exhibit a generated default name (the test zoo's own exhibits are custom-named).
        default_exhibit.create_name();
        habitat_seed_tile(default_exhibit)
    });

    // Rename one unit and one exhibit, leaving the rest with their default names.
    let entity_name = VanillaString::from_bytes(CUSTOM_ENTITY_NAME);
    let vtable: u32 = get_from_memory(entity);
    let set_name_fn: unsafe extern "thiscall" fn(u32, *const u32) = unsafe { std::mem::transmute(get_from_memory::<u32>(vtable + 0x1c)) };
    unsafe { set_name_fn(entity, entity_name.as_ptr()) };

    let exhibit_name = VanillaString::from_bytes(CUSTOM_EXHIBIT_NAME);
    exhibit.set_name(exhibit_name.as_ptr() as u32);

    // 1. Save and verify the trailer's `NAME` section lists only the custom-named entity and exhibit.
    sim_script::save_zoo_file(saved_path)?;
    let saved = std::fs::read(saved_path).map_err(|e| e.to_string())?;
    let (world_len, trailer) = save_trailer::decode(&saved).ok_or("save with custom names had no trailer")?;
    let names = trailer.custom_names.as_ref().ok_or("save with custom names had no NAME section")?;
    if !names.entities.contains(&entity_id) {
        failures.push(format!("NAME section missed renamed entity {entity_id}: {names:?}"));
    }
    if let Some(id) = default_entity_id {
        if names.entities.contains(&id) {
            failures.push(format!("NAME section wrongly listed default-named entity {id}: {names:?}"));
        }
    }
    if !names.exhibits.contains(&exhibit_seed) {
        failures.push(format!("NAME section missed renamed exhibit {exhibit_seed:?}: {names:?}"));
    }
    if let Some(seed) = default_exhibit_seed {
        if names.exhibits.contains(&seed) {
            failures.push(format!("NAME section wrongly listed default-named exhibit {seed:?}: {names:?}"));
        }
    }

    // 2. Change the saved header language ID and load: both custom names survive even with 0x00638618 == 0.
    let other_lang = with_other_language(saved.clone());
    std::fs::write(other_lang_path, &other_lang).map_err(|e| e.to_string())?;
    sim_script::load_zoo_file(other_lang_path)?;
    let keep_flag = get_from_memory::<u8>(base() + RVA_APP_INIT_SUCCESS_BASE + 0x4d0);
    if keep_flag != 0 {
        failures.push(format!("expected 0x00638618 == 0 after language change, got {keep_flag}"));
    }
    let loaded_entity = find_entity_by_id(entity_id).ok_or("renamed entity missing after reload")?;
    let loaded_entity_name = object_bytes(loaded_entity + crate::bfentity::NAME);
    if loaded_entity_name != CUSTOM_ENTITY_NAME {
        failures.push(format!("entity custom name lost across language change: got {:?}", String::from_utf8_lossy(&loaded_entity_name)));
    }
    let loaded_exhibit_ptr = find_habitat_by_seed(exhibit_seed).ok_or("renamed exhibit missing after reload")?;
    let loaded_exhibit_name = object_bytes(loaded_exhibit_ptr + 0x154);
    if loaded_exhibit_name != CUSTOM_EXHIBIT_NAME {
        failures.push(format!("exhibit custom name lost across language change: got {:?}", String::from_utf8_lossy(&loaded_exhibit_name)));
    }

    // 3. With a `NAME` section that lists ONLY the exhibit (omitting the entity), loading in another language keeps
    //    the exhibit's custom name and lets vanilla discard the unlisted entity's name.
    let mut exhibit_only_trailer = trailer;
    exhibit_only_trailer.custom_names = Some(CustomNames { entities: BTreeSet::new(), exhibits: BTreeSet::from([exhibit_seed]) });
    let mut exhibit_only_bytes = with_other_language(saved[..world_len].to_vec());
    exhibit_only_bytes.extend(exhibit_only_trailer.encode().ok_or("exhibit-only trailer encoded to None")?);
    std::fs::write(exhibit_only_path, &exhibit_only_bytes).map_err(|e| e.to_string())?;
    sim_script::load_zoo_file(exhibit_only_path)?;
    let unlisted_entity = find_entity_by_id(entity_id).ok_or("entity missing after exhibit-only reload")?;
    let unlisted_entity_name = object_bytes(unlisted_entity + crate::bfentity::NAME);
    if unlisted_entity_name == CUSTOM_ENTITY_NAME {
        failures.push("unlisted entity name was not discarded when NAME section was present".to_string());
    }
    let listed_exhibit = find_habitat_by_seed(exhibit_seed).ok_or("exhibit missing after exhibit-only reload")?;
    let listed_exhibit_name = object_bytes(listed_exhibit + 0x154);
    if listed_exhibit_name != CUSTOM_EXHIBIT_NAME {
        failures.push(format!("listed exhibit name lost on exhibit-only reload: got {:?}", String::from_utf8_lossy(&listed_exhibit_name)));
    }

    // 4. With no trailer (vanilla/older save) and a different language ID, every saved name is kept.
    let vanilla_other_lang = with_other_language(saved[..world_len].to_vec());
    std::fs::write(vanilla_other_lang_path, &vanilla_other_lang).map_err(|e| e.to_string())?;
    sim_script::load_zoo_file(vanilla_other_lang_path)?;
    let vanilla_entity = find_entity_by_id(entity_id).ok_or("entity missing after vanilla reload")?;
    let vanilla_entity_name = object_bytes(vanilla_entity + crate::bfentity::NAME);
    if vanilla_entity_name != CUSTOM_ENTITY_NAME {
        failures.push(format!("vanilla save entity name lost across language change: got {:?}", String::from_utf8_lossy(&vanilla_entity_name)));
    }
    let vanilla_exhibit = find_habitat_by_seed(exhibit_seed).ok_or("exhibit missing after vanilla reload")?;
    let vanilla_exhibit_name = object_bytes(vanilla_exhibit + 0x154);
    if vanilla_exhibit_name != CUSTOM_EXHIBIT_NAME {
        failures.push(format!("vanilla save exhibit name lost across language change: got {:?}", String::from_utf8_lossy(&vanilla_exhibit_name)));
    }
    Ok(())
}

/// `KEEP_NAMES_ACROSS_LANGUAGES_LIVE`: saving with custom entity and exhibit names records them in the `NAME` section;
/// loading with a different header language ID preserves listed names, discards unlisted ones, and preserves all saved
/// names when no `NAME` section is present.
pub(crate) fn run_keep_names_across_languages_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "KEEP_NAMES_ACROSS_LANGUAGES_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let paths: [PathBuf; 4] = ["saved", "other_lang", "exhibit_only", "vanilla_other_lang"]
        .map(|name| std::env::temp_dir().join(format!("openzt_keep_names_{name}_{}.zoo", std::process::id())));
    if let Err(e) = check_keep_names_across_languages(&paths[0], &paths[1], &paths[2], &paths[3], &mut failures) {
        failures.push(e);
    }
    paths.iter().for_each(|path| {
        let _ = std::fs::remove_file(path);
    });
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

const DAMAGED_FILE_STRING_ID: u32 = 0x133;

fn check_damaged_save(write_only_path: &Path, saved_path: &Path, damaged_path: &Path, failures: &mut Vec<String>) -> Result<(), String> {
    // 1. A write-only caller (`"wb"`) writes a trailer without a `CHKS` section.
    sim_script::save_zoo_file(write_only_path)?;
    let write_only_bytes = std::fs::read(write_only_path).map_err(|e| e.to_string())?;
    let (_, write_only_trailer) = save_trailer::decode(&write_only_bytes).ok_or("write-only save had no trailer")?;
    if write_only_trailer.checksum.is_some() {
        failures.push(format!("write-only save unexpectedly wrote a checksum section: {:?}", write_only_trailer.checksum));
    }

    // 2. `saveGame` (through `atomic_save`'s `"w+b"` temp file) writes a valid `CHKS` section.
    let (saved_ok, shown) = drive_save_game(saved_path)?;
    if !saved_ok || !shown.is_empty() {
        return Err(format!("saveGame failed: saved={saved_ok}, dialogs={shown:?}"));
    }
    let saved = std::fs::read(saved_path).map_err(|e| e.to_string())?;
    let (world_len, decoded) = save_trailer::decode(&saved).ok_or("saveGame save had no trailer")?;
    let expected_checksum = WorldChecksum { length: world_len as u32, crc32: save_trailer::crc32(&saved[..world_len]) };
    if decoded.checksum != Some(expected_checksum) {
        failures.push(format!("saveGame checksum {:?}, expected {expected_checksum:?}", decoded.checksum));
    }

    let expected_dialog = [format!("confirm {DAMAGED_FILE_STRING_ID} 1")];
    let scenario_mgr: u32 = get_from_memory(base() + SCENARIO_MGR_RVA);
    let state: u32 = get_from_memory(scenario_mgr + SCENARIO_STATE);
    save_to_memory(scenario_mgr + SCENARIO_STATE, 0u32);
    let before = running_game()?;

    // 3. Flipping a byte in the world data (past the 16-byte header) is refused with 0x133 on every load path.
    let mut world_flipped = saved.clone();
    world_flipped[16.min(world_len.saturating_sub(1))] ^= 1;
    std::fs::write(damaged_path, &world_flipped).map_err(|e| e.to_string())?;

    take_load_error();
    let result = (|| -> Result<(), String> {
        check_load_file(damaged_path, DAMAGED_FILE_STRING_ID, failures)?;
        check_load_button(damaged_path, &expected_dialog, failures)?;
        check_continue_button(damaged_path, &expected_dialog, failures);
        check_new_game(damaged_path, DAMAGED_FILE_STRING_ID, &expected_dialog, failures);

        // 4. Flipping a byte in every section of a full format-3 trailer is refused with 0x133.
        let guest = *live_entities(crate::ztguest::GUEST_TYPE_TAG_RVA).first().ok_or("the test zoo has no guest")?;
        let guest_type = provenance::type_key(get_from_memory(guest + crate::bfentity::ENTITY_TYPE));
        let full_trailer = Trailer {
            ids: BTreeMap::from([(12, IdKey::Allocated("openzt:test/id".into()))]),
            content: BTreeMap::from([(guest_type, Source::Mod { mod_id: "openzt_damaged_test".into(), version: "1.0.0".into() })]),
            expansion: Some("openzt:expansion/Test".into()),
            mods: BTreeMap::from([("openzt_damaged_test".into(), "1.0.0".into())]),
            state: SavedState {
                mods: BTreeMap::from([("openzt_damaged_test".into(), ModData { version: "1.0.0".into(), data: vec![1, 2, 3], max_guests: Some(50) })]),
                exhibits: BTreeMap::from([(1, [10, 20])]),
            },
            unknown_sections: vec![UnknownSection { tag: *b"FUTR", version: 1, flags: 0, data: b"future".to_vec() }],
            checksum: Some(expected_checksum),
            custom_names: Some(CustomNames { entities: BTreeSet::from([1]), exhibits: BTreeSet::from([(10, 20)]) }),
        };
        let encoded = full_trailer.encode().ok_or("full trailer encoded to None")?;
        let mut full_file = saved[..world_len].to_vec();
        full_file.extend_from_slice(&encoded);

        let mut cursor = world_len + 4;
        let section_count = u32::from_le_bytes(full_file[cursor..cursor + 4].try_into().unwrap());
        if section_count != 8 {
            failures.push(format!("expected 8 sections in full trailer, got {section_count}"));
        }
        cursor += 4;
        for index in 0..section_count {
            let tag = String::from_utf8_lossy(&full_file[cursor..cursor + 4]).into_owned();
            let body_len = u32::from_le_bytes(full_file[cursor + 8..cursor + 12].try_into().unwrap()) as usize;
            let body_at = cursor + 16;

            let mut flipped = full_file.clone();
            flipped[body_at] ^= 1;
            std::fs::write(damaged_path, &flipped).map_err(|e| e.to_string())?;

            let before_failures = failures.len();
            check_load_file(damaged_path, DAMAGED_FILE_STRING_ID, failures)?;
            check_load_button(damaged_path, &expected_dialog, failures)?;
            if failures.len() != before_failures {
                failures.push(format!("(above failure was for section #{index} '{tag}')"));
            }
            cursor = body_at + body_len;
        }
        Ok(())
    })();

    let after = running_game();
    save_to_memory(scenario_mgr + SCENARIO_STATE, state);
    result?;
    let after = after?;
    if after.0 != before.0 {
        failures.push(format!("refusing damaged saves changed the zoo: {} bytes before, {} after", before.0.len(), after.0.len()));
    }
    if after.1 != before.1 {
        failures.push(format!("refusing damaged saves changed the scenario manager from {:x?} to {:x?}", before.1, after.1));
    }
    Ok(())
}

/// `DAMAGED_SAVE_LIVE`: `saveGame` writes a `CHKS` section while write-only callers omit it; a flipped byte in the
/// world data or in any trailer section is refused with vanilla's damaged-file string (`0x133`) before the running zoo
/// or scenario is touched.
pub(crate) fn run_damaged_save_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "DAMAGED_SAVE_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let paths: [PathBuf; 3] = ["writeonly", "saved", "damaged"]
        .map(|name| std::env::temp_dir().join(format!("openzt_damaged_{name}_{}.zoo", std::process::id())));
    if let Err(e) = check_damaged_save(&paths[0], &paths[1], &paths[2], &mut failures) {
        failures.push(e);
    }
    paths.iter().for_each(|path| {
        let _ = std::fs::remove_file(path);
    });
    let _ = std::fs::remove_file(format!("{}.tmp", paths[1].display()));
    let _ = std::fs::remove_file(format!("{}.bak", paths[1].display()));
    finish_test(test_name, failures, failure_log)
}
