//! Refusing a save whose content isn't installed (`dynamic-string-ids-plan.md`). A trailer's content list names the type
//! of every entity in the zoo that the stock game doesn't define; a listed type nothing loaded has means its mod or ztd
//! is missing.
//!
//! Vanilla's load-game and continue buttons abort the running scenario before `loadFile`, and a new game aborts it before
//! it reads the scenario's save, so each of those is checked first. `loadFile` checks too, which covers `initInstance` and
//! `beginScenario`. A refused load leaves the message's string ID where vanilla keeps a load's error (`0x0063e3e0`, read
//! and cleared by `0x004a0a1c`), and its callers show it.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::CString,
};

use openzt_detour::generated::{
    bfuimgr::CONFIRM_DIALOG_1,
    standalone::{FCLOSE, FOPEN},
};
use openzt_detour_macro::detour_mod;
use tracing::{error, info};

use crate::{
    bfconfigfile, bfinifile,
    encoding_utils::{encode_bounded, game_encoding},
    globals::{get_module_base, globals},
    provenance::{self, Source},
    save_trailer,
    string_ids::{self, KeyedString},
    util::{get_from_memory, save_to_memory, save_to_protected_memory},
    vanilla_string::{c_string_bytes, VanillaString},
    ztgameopts::{resolve_scenario_path, FREEFORM_SCENARIO_PATH_RVA},
};

/// The string ID of the last load's error, `0` for none.
const LOAD_ERROR_STRING_ID_RVA: u32 = 0x0023_e3e0;
/// Set when the world failed to load, for the in-game load button to drop to the startup screen.
const WORLD_LOAD_FAILED_RVA: u32 = 0x0023_bbe8;
/// `"ui/sharedui/exclaim/exclaim"`, the icon of vanilla's load errors.
const ERROR_ICON_RVA: u32 = 0x0023_cc18;
const BFUIMGR_RVA: u32 = 0x0023_8de0;
/// The index of the map picked on the freeform screen (`-1` for none), and that screen's list of maps.
pub(crate) const SELECTED_MAP_RVA: u32 = 0x0024_33c4;
pub(crate) const MAP_LIST_RVA: u32 = 0x0024_33b8;
const MAP_ENTRY_SIZE: u32 = 0x28;
/// `loadGame`'s `CALL fopen` for the save picked in its dialog.
const LOAD_GAME_FOPEN_CALL: u32 = 0x004c_c444;
/// The dialog's text control loads a string into 512 bytes.
const MESSAGE_LIMIT: usize = 511;
/// Vanilla's "the file is damaged" message.
const DAMAGED_FILE_STRING_ID: u32 = 0x133;

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn loaded_type_keys() -> BTreeSet<Vec<u8>> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end)
        .step_by(4)
        .map(get_from_memory::<u32>)
        .filter(|&entity_type| entity_type != 0)
        .map(provenance::type_key)
        .collect()
}

/// The names of the sources whose listed content no loaded type provides.
fn missing_sources(content: &BTreeMap<Vec<u8>, Source>, loaded: &BTreeSet<Vec<u8>>) -> BTreeSet<String> {
    content.iter().filter(|(key, _)| !loaded.contains(*key)).map(|(_, source)| source.to_string()).collect()
}

/// The listed types that another source supplies now, with the saved source and the current one.
fn changed_sources<'a>(content: &'a BTreeMap<Vec<u8>, Source>, sources: &'a BTreeMap<Vec<u8>, Source>) -> Vec<(&'a [u8], &'a Source, &'a Source)> {
    content
        .iter()
        .filter_map(|(key, saved)| sources.get(key).filter(|&now| now != saved).map(|now| (key.as_slice(), saved, now)))
        .collect()
}

/// `intro`, the names and `outro`, with names left off and counted where the dialog cannot hold them all.
fn listing<'a>(intro: &str, names: impl ExactSizeIterator<Item = &'a String>, outro: &str) -> String {
    let length = |text: &str| encode_bounded(text, game_encoding(), usize::MAX).len();
    let (count, mut text) = (names.len(), intro.to_string());
    for (index, name) in names.enumerate() {
        let separator = if index == 0 { "" } else { ", " };
        let after = count - index - 1;
        let room_for_the_rest = if after == 0 { 0 } else { format!(", and {after} more").len() };
        let longer = format!("{text}{separator}{name}");
        if length(&longer) + room_for_the_rest + length(outro) > MESSAGE_LIMIT {
            text.push_str(&format!("{separator}and {} more", after + 1));
            break;
        }
        text = longer;
    }
    text + outro
}

fn message(missing: &BTreeSet<String>) -> String {
    listing("This zoo needs content that isn't installed: ", missing.iter(), "")
}

/// The string ID of a dialog showing `text`. The dialog keeps the text of an ID it already shows, so each message has an
/// ID of its own. No save holds one.
fn message_id(text: String) -> u32 {
    string_ids::register(&format!("openzt:message/{text}"), KeyedString::plain(text)).unwrap_or(DAMAGED_FILE_STRING_ID)
}

/// Shows the player `intro`, `names` and `outro` in an error dialog, without waiting for it to be closed.
pub(crate) fn show_listing(intro: &str, names: &[String], outro: &str) {
    show(message_id(listing(intro, names.iter(), outro)));
}

/// The string ID of the message refusing a save that requires a newer OpenZT.
pub(crate) fn newer_openzt_refusal() -> u32 {
    let text = "This zoo was saved by a newer version of OpenZT and cannot be loaded.".to_string();
    error!("Refusing to load: {text}");
    message_id(text)
}

/// The string ID of the message refusing a trailer read result, or `None` if this build can load it.
pub(crate) fn refusal_for_read(read: &save_trailer::TrailerRead) -> Option<u32> {
    match read {
        save_trailer::TrailerRead::None => None,
        save_trailer::TrailerRead::Damaged => {
            error!("Refusing to load: save file is damaged");
            Some(DAMAGED_FILE_STRING_ID)
        }
        save_trailer::TrailerRead::Valid(trailer) => refusal_for_trailer(trailer),
    }
}

/// The string ID of the message refusing `trailer`, or `None` if this build can load it.
pub(crate) fn refusal_for_trailer(trailer: &save_trailer::Trailer) -> Option<u32> {
    if trailer.has_unknown_required() {
        return Some(newer_openzt_refusal());
    }
    refusal(&trailer.content)
}

/// The string ID of the message refusing a save that lists `content`, or `None` if all of it is installed.
pub(crate) fn refusal(content: &BTreeMap<Vec<u8>, Source>) -> Option<u32> {
    if content.is_empty() {
        return None;
    }
    let missing = missing_sources(content, &loaded_type_keys());
    if missing.is_empty() {
        return None;
    }
    let text = message(&missing);
    error!("Refusing to load: {text}");
    Some(message_id(text))
}

pub(crate) fn log_changed(content: &BTreeMap<Vec<u8>, Source>) {
    if content.is_empty() {
        return;
    }
    let sources = provenance::type_sources().into_iter().collect();
    for (key, saved, now) in changed_sources(content, &sources) {
        info!("The save's {} came from {saved}; it now comes from {now}", String::from_utf8_lossy(key));
    }
}

/// Fails a load with the message `id`, the way `loadFile` reports its own errors.
pub(crate) fn report(id: u32) {
    save_to_memory(address(LOAD_ERROR_STRING_ID_RVA), id);
    // Still set from an earlier failed load, it would take a running zoo to the startup screen.
    save_to_memory(address(WORLD_LOAD_FAILED_RVA), 0u8);
}

fn show(id: u32) {
    let ui = address(BFUIMGR_RVA) as *const u32;
    let icon = address(ERROR_ICON_RVA) as *const i8;
    unsafe { CONFIRM_DIALOG_1.hooked()(ui, id as i32, std::ptr::null(), 0, icon, 1, 0, 0, 0) };
}

/// The refusal of the save at the NUL-terminated `path`, if it opens and is damaged, needs a newer OpenZT, or needs
/// missing content.
fn refusal_for_file(path: u32) -> Option<u32> {
    if !save_trailer::is_reading() {
        return None;
    }
    let file = unsafe { FOPEN.hooked()(path, c"rb".as_ptr()) };
    if file.is_null() {
        return None;
    }
    let read = save_trailer::read_trailer(file as *const u8);
    unsafe { FCLOSE.hooked()(file) };
    refusal_for_read(&read)
}

/// Stands in for `loadGame`'s `fopen`: a refused save doesn't open, so the running zoo is never aborted.
unsafe extern "cdecl" fn open_save(path: u32, mode: *const i8) -> *const u32 {
    match refusal_for_file(path) {
        Some(id) => {
            report(id);
            std::ptr::null()
        }
        None => unsafe { FOPEN.hooked()(path, mode) },
    }
}

/// `zoo.ini`'s `[user] lastfile`, the save the continue button loads.
pub(crate) fn last_save() -> Vec<u8> {
    let (section, key, default) = (VanillaString::new("user"), VanillaString::new("lastfile"), VanillaString::new(""));
    let mut value = VanillaString::rvo_target();
    bfinifile::load_value_string(&raw mut value as u32, section.as_ptr() as u32, key.as_ptr() as u32, default.as_ptr() as u32);
    value.bytes()
}

/// The save the scenario file at the NUL-terminated `scenario` starts from (`[start] savegame`).
fn scenario_save(scenario: u32) -> Option<CString> {
    let mut words = [0u32; 6];
    let config = words.as_mut_ptr() as u32;
    bfconfigfile::construct_from_path(config, scenario);
    let mut value = 0u32;
    let found = bfconfigfile::get_string(config, c"start".as_ptr() as u32, c"savegame".as_ptr() as u32, &raw mut value as u32);
    let save = (found && value != 0).then(|| CString::new(c_string_bytes(value)).ok()).flatten();
    bfconfigfile::destroy(config);
    save
}

/// The refusal of the save the freeform screen's "go" button would start from.
fn new_game_refusal() -> Option<u32> {
    if !save_trailer::is_reading() || bfinifile::read_int(b"developer", b"startnewgame", 1) == 0 {
        return None;
    }
    let selected: i32 = get_from_memory(address(SELECTED_MAP_RVA));
    let scenario = if selected == -1 {
        0
    } else {
        get_from_memory::<u32>(get_from_memory::<u32>(address(MAP_LIST_RVA)) + selected as u32 * MAP_ENTRY_SIZE)
    };
    let scenario = resolve_scenario_path(scenario as *const i8, address(FREEFORM_SCENARIO_PATH_RVA) as *const i8);
    refusal_for_file(scenario_save(scenario as u32)?.as_ptr() as u32)
}

fn call_target(call: u32) -> u32 {
    (call + 5).wrapping_add(u32::from_le_bytes(get_from_memory(call + 1)))
}

fn patch_load_game() -> anyhow::Result<()> {
    let replacement = open_save as *const () as u32;
    let opcode: u8 = get_from_memory(LOAD_GAME_FOPEN_CALL);
    let target = call_target(LOAD_GAME_FOPEN_CALL);
    anyhow::ensure!(
        opcode == 0xe8 && (target == FOPEN.address || target == replacement),
        "no call to fopen at {LOAD_GAME_FOPEN_CALL:#x}: opcode {opcode:#x}, target {target:#x}"
    );
    let relative = replacement.wrapping_sub(LOAD_GAME_FOPEN_CALL + 5);
    save_to_protected_memory(LOAD_GAME_FOPEN_CALL + 1, relative.to_le_bytes())
}

#[detour_mod]
mod detours {
    use openzt_detour::generated::{standalone::CLICK_GO, ztui::CLICK_CONTINUE};

    use super::*;

    #[detour(CLICK_CONTINUE)]
    unsafe extern "stdcall" fn click_continue_detour() {
        let refused = CString::new(last_save()).ok().filter(|path| !path.is_empty()).and_then(|path| refusal_for_file(path.as_ptr() as u32));
        match refused {
            Some(id) => show(id),
            None => unsafe { CLICK_CONTINUE_DETOUR.call() },
        }
    }

    #[detour(CLICK_GO)]
    unsafe extern "stdcall" fn click_go_detour() {
        // Refusing later is too late: vanilla leaves the menu and starts the game even if the new game fails.
        match new_game_refusal() {
            Some(id) => show(id),
            None => unsafe { CLICK_GO_DETOUR.call() },
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise missing content detours: {e:?}");
    }
    if let Err(e) = patch_load_game() {
        error!("The load-game button won't check for missing content before it aborts the running zoo: {e:#}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    let mut status = detours::status();
    status.push(("loadGame fopen call", call_target(LOAD_GAME_FOPEN_CALL) == open_save as *const () as u32));
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modded(mod_id: &str) -> Source {
        Source::Mod { mod_id: mod_id.into(), version: "1.0.0".into() }
    }

    fn content(entries: &[(&str, Source)]) -> BTreeMap<Vec<u8>, Source> {
        entries.iter().map(|(key, source)| (key.as_bytes().to_vec(), source.clone())).collect()
    }

    #[test]
    fn only_types_nothing_loaded_are_missing_and_each_source_is_named_once() {
        let listed = content(&[("a", modded("rocks")), ("b", modded("rocks")), ("c", Source::Ztd("tree.ztd".into())), ("d", modded("here"))]);
        let loaded = BTreeSet::from([b"d".to_vec()]);
        assert_eq!(missing_sources(&listed, &loaded), BTreeSet::from(["rocks 1.0.0".to_string(), "tree.ztd".to_string()]));
    }

    #[test]
    fn a_type_from_another_source_is_changed_not_missing() {
        let listed = content(&[("a", modded("old")), ("b", modded("same"))]);
        let sources = content(&[("a", modded("new")), ("b", modded("same"))]);
        assert_eq!(changed_sources(&listed, &sources), [(b"a".as_slice(), &modded("old"), &modded("new"))]);
        assert!(missing_sources(&listed, &sources.keys().cloned().collect()).is_empty());
    }

    #[test]
    fn a_long_list_is_cut_to_what_the_dialog_holds() {
        let few = BTreeSet::from(["a.ztd".to_string(), "b.ztd".to_string()]);
        assert_eq!(message(&few), "This zoo needs content that isn't installed: a.ztd, b.ztd");

        let many: BTreeSet<String> = (0..100).map(|index| format!("mod_number_{index:03} 1.0.0")).collect();
        let text = message(&many);
        assert!(text.len() <= MESSAGE_LIMIT, "{} bytes", text.len());
        let named = text.matches("mod_number_").count();
        assert!(named > 10 && text.ends_with(&format!(", and {} more", 100 - named)), "{text}");

        let text = listing("Mods: ", many.iter(), ". Gone.");
        assert!(text.len() <= MESSAGE_LIMIT && text.ends_with(" more. Gone."), "{text}");
    }
}
