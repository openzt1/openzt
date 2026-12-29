//! A mod's `game-` messages, shown by the game's own call sites: the donation, the murky water warning, the blocked tank
//! fill (with `$species-gender`), a habitat message, a thought and an animal message.
//!
//! The mod is a real `.ztd`, loaded the way boot loads one. It stops replacing game strings when the test ends.

use std::{io::Write, mem::offset_of, path::Path};

use openzt_detour::generated::{
    zthabitatmgr::FORMAT_HABITAT_MESSAGE,
    zttankexhibit::{FILL, SET_WATER_PURITY},
    ztunit::FORMAT_NAME_MESSAGE,
    zoostatus::F_GRANT_DONATION,
};

use super::zttankexhibit::{live_tank_ptrs, TANK_IS_FILLED_OFFSET};
use crate::{
    bfentitytype::BFUnitType,
    localisation::game::unload_named_for_tests,
    reimplementation_tests::{display_message_recorder, harness::finish_test},
    resource_manager::load_ztd_for_tests,
    string_ids,
    string_registry::load_game_bytes,
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::VanillaString,
    zoostatus::ZooStatus,
    ztgamemgr::live_support as gamemgr_live_support,
    zthabitatmgr::{ZTHabitat, ZTTankExhibit},
    ztthought::ZTThought,
    ztworldmgr::BFEntity,
};

const MOD_ID: &str = "named_strings_test";

const FILES: [(&str, &str); 3] = [
    (
        "meta.toml",
        "name = \"Named Strings Test Mod\"\ndescription = \"Game strings replaced by name\"\n\
         authors = [\"OpenZT Test Suite\"]\nmod_id = \"named_strings_test\"\nversion = \"1.0.0\"\nztd_type = \"openzt\"\n",
    ),
    ("defs/strings.toml", "[strings]\nspecies = \"@species\"\n"),
    (
        "locales/en-US/a.ftl",
        "species = Oztfish\n    .gender = masculine\n\
         game-donation = Oztgift { $money }\n\
         game-water-too-murky = Oztmurk { $habitat }\n\
         game-tank-fill-blocked = Oztblock { $species-gender } { $species }\n\
         game-exhibit-entrance-blocked = Oztgate %s\n\
         game-thought-animal-happy = Oztglad { $name }\n\
         game-animal-no-food = Ozthungry %s\n",
    ),
];

const TANK_WATER_PURITY_OFFSET: u32 = 0x1a8;
/// An animal with this byte set may not stay in a filled tank.
const ANIMAL_NOT_IN_TANK_OFFSET: u32 = 0x395;
const ENTITY_TYPE_OFFSET: u32 = 0x128;
const ENTITY_NAME_OFFSET: u32 = 0x108;

fn load_mod(path: &Path) -> anyhow::Result<()> {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in FILES {
        writer.start_file(name, options)?;
        writer.write_all(text.as_bytes())?;
    }
    writer.finish()?;
    load_ztd_for_tests(path)
}

fn shown_by(run: impl FnOnce()) -> Vec<String> {
    display_message_recorder::begin_capture();
    run();
    display_message_recorder::end_capture().into_iter().map(|(text, ..)| text).collect()
}

fn expect(what: &str, found: Vec<String>, expected: &str) -> Result<(), String> {
    if found == [expected] {
        Ok(())
    } else {
        Err(format!("{what}: expected {expected:?}, got {found:?}"))
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// What a donation of nothing shows, so that the zoo's money and figures stay as they are.
fn donation() -> Result<Vec<String>, String> {
    let manager = gamemgr_live_support::build_standalone_mgr();
    if manager.is_null() {
        return Err("no standalone game manager".to_string());
    }
    let status = (manager as u32 + 0x10) as *mut ZooStatus;
    unsafe {
        std::ptr::write_bytes(status as *mut u8, 0, size_of::<ZooStatus>());
        (*status).donation_count_bound = 5;
    }
    let shown = shown_by(|| unsafe { F_GRANT_DONATION.hooked()(status as *const u32) });
    gamemgr_live_support::destroy_standalone_mgr(manager);
    Ok(shown)
}

fn murky_water(tank: u32) -> Result<(), String> {
    let name = text(&unsafe { ref_from_memory::<ZTHabitat>(tank) }.exhibit_name().bytes());
    let original: i32 = get_from_memory(tank + TANK_WATER_PURITY_OFFSET);
    let set = |purity| unsafe { SET_WATER_PURITY.hooked()(tank as *const u32, purity) };
    let _ = shown_by(|| set(i32::MAX));
    let shown = shown_by(|| set(0));
    let _ = shown_by(|| set(original));
    expect("the murky water warning", shown, &format!("Oztmurk {name}"))
}

/// Fills a tank in which an animal has been made unfit for it, under the mod's species name.
fn blocked_fill(tank: u32, animal: u32, species: u32) -> Result<(), String> {
    let exhibit = unsafe { ref_from_memory::<ZTTankExhibit>(tank) };
    let unfit: u8 = get_from_memory(animal + ANIMAL_NOT_IN_TANK_OFFSET);
    let filled: u8 = get_from_memory(tank + TANK_IS_FILLED_OFFSET);
    save_to_memory(animal + ANIMAL_NOT_IN_TANK_OFFSET, 1u8);
    save_to_memory(tank + TANK_IS_FILLED_OFFSET, 0u8);

    let blocker = exhibit.check_entities_for_fill();
    let result = if blocker == 0 {
        Err("nothing blocks the fill".to_string())
    } else {
        let entity_type: u32 = get_from_memory(blocker + ENTITY_TYPE_OFFSET);
        let name_id_address = entity_type + offset_of!(BFUnitType, name_id) as u32;
        let original: u32 = get_from_memory(name_id_address);
        save_to_memory(name_id_address, species);
        let served = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, 0x20)(entity_type) };
        let shown = shown_by(|| unsafe { FILL.hooked()(tank as *const u32) });
        save_to_memory(name_id_address, original);
        if served == species {
            expect("the blocked fill", shown, "Oztblock masculine Oztfish")
        } else {
            Err(format!("the blocker's type answers name ID {served} after setting {species}"))
        }
    };

    save_to_memory(tank + TANK_IS_FILLED_OFFSET, filled);
    save_to_memory(animal + ANIMAL_NOT_IN_TANK_OFFSET, unfit);
    result
}

/// The string ID no argument reaches: the game's loader has the mod's text, and the caller fills its `%s`.
fn habitat_message(tank: u32) -> Result<(), String> {
    let name = text(&unsafe { ref_from_memory::<ZTHabitat>(tank) }.exhibit_name().bytes());
    let out = VanillaString::rvo_target();
    unsafe { FORMAT_HABITAT_MESSAGE.hooked()(out.as_ptr(), 0x2af9, tank as i32) };
    expect("the habitat message", vec![text(&out.bytes())], &format!("Oztgate {name}"))
}

fn thought(animal: u32) -> Result<(), String> {
    let name = text(&unsafe { ref_from_memory::<BFEntity>(animal) }.name().bytes());
    let thought = ZTThought::new(0x2829, 0, animal, 0);
    expect("the thought", vec![text(&thought.get_string())], &format!("Oztglad {name}"))
}

fn animal_message(animal: u32) -> Result<(), String> {
    let name = text(&crate::vanilla_string::c_string_bytes(get_from_memory(animal + ENTITY_NAME_OFFSET)));
    let out = VanillaString::rvo_target();
    unsafe { FORMAT_NAME_MESSAGE.hooked()(animal as *const u32, out.as_ptr(), 0x272e) };
    expect("the animal message", vec![text(&out.bytes())], &format!("Ozthungry {name}"))
}

fn check_call_sites(failures: &mut Vec<String>) -> Result<(), String> {
    let species = string_ids::id_of(&string_ids::string_key(MOD_ID, "species", None)).ok_or("species has no ID")?;
    let (tank, animal) = live_tank_ptrs()
        .into_iter()
        .filter_map(|tank| {
            let exhibit = unsafe { ref_from_memory::<ZTTankExhibit>(tank) };
            let animal = exhibit.check_entities_for_drain();
            let has_gate = unsafe { ref_from_memory::<ZTHabitat>(tank) }.gate_tile_in_ptr() != 0;
            (animal != 0 && has_gate).then_some((tank, animal))
        })
        .next()
        .ok_or("no live tank with a gate holds an animal")?;

    let money = text(&crate::bfinternat::money_text(0, false).bytes());
    failures.extend(donation().and_then(|shown| expect("the donation", shown, &format!("Oztgift {money}"))).err());
    failures.extend(murky_water(tank).err());
    failures.extend(blocked_fill(tank, animal, species).err());
    failures.extend(habitat_message(tank).err());
    failures.extend(thought(animal).err());
    failures.extend(animal_message(animal).err());
    Ok(())
}

fn named_strings(failures: &mut Vec<String>) -> Result<(), String> {
    let original = text(&load_game_bytes(0x3a9a));
    let path = std::env::temp_dir().join(format!("openzt_named_strings_{}.ztd", std::process::id()));
    let loaded = load_mod(&path);
    let _ = std::fs::remove_file(&path);
    loaded.map_err(|e| format!("could not load the mod: {e:#}"))?;

    let result = check_call_sites(failures);
    unload_named_for_tests(MOD_ID);
    result?;

    let money = text(&crate::bfinternat::money_text(0, false).bytes());
    expect("the donation once the mod is gone", donation()?, &original.replacen("%s", &money, 1))
}

/// NAMED_GAME_STRINGS_LIVE.
pub(crate) fn run_named_game_strings_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    if let Err(e) = named_strings(&mut failures) {
        failures.push(e);
    }
    finish_test("NAMED_GAME_STRINGS_LIVE", failures, failure_log)
}
