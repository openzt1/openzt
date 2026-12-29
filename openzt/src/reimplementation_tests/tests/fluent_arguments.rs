//! The two argument paths a mod's message can reach, run through the game's own code: a food name using `$fullness`
//! (`ZTFood::createName`) and a scenario money message using `$money` (`trigger03`).
//!
//! The mod is a real `.ztd`, loaded the way boot loads one, so the loader rewrites the `@name` references in its food
//! config and scenario to IDs. The configs are the test's own and are read back through `BFConfigFile::attempt`.

use std::{io::Write, mem::ManuallyDrop, path::Path, sync::OnceLock};

use openzt_detour::generated::{
    bfinternat::GET_MONEY_TEXT_1,
    ztfood::{CHANGED_FOOD_VALUE, CONSTRUCTOR as FOOD_CONSTRUCTOR, DESTRUCTOR_1, GET_FULLNESS},
    ztscenariosimplegoal::{CONSTRUCTOR as GOAL_CONSTRUCTOR, TRIGGER},
};

use super::ztfood::{allocate, food_types};
use crate::{
    bfunittype::ScratchConfig,
    reimplementation_tests::{
        display_message_recorder,
        fake_object::{class, FakeObject},
        harness::finish_test,
    },
    resource_manager::load_ztd_for_tests,
    string_ids,
    string_registry::load_game_bytes,
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::{object_bytes, VanillaString},
    ztscenario::goals::simple_offsets,
};

const MOD_ID: &str = "fluent_args_test";
const FOOD_CONFIG: &str = "openzt_test/fluent_args_food.ai";
const GOAL_CONFIG: &str = "openzt_test/fluent_args_goal.scn";

const FILES: [(&str, &str); 5] = [
    (
        "meta.toml",
        "name = \"Fluent Arguments Test Mod\"\ndescription = \"Arguments through the game's own paths\"\n\
         authors = [\"OpenZT Test Suite\"]\nmod_id = \"fluent_args_test\"\nversion = \"1.0.0\"\n",
    ),
    ("defs/strings.toml", "[strings]\ngift = \"@gift\"\n"),
    ("locales/en-US/a.ftl", "gift = A gift of { $money }.\nchow = Oztchow ({ $fullness })\n"),
    (FOOD_CONFIG, "[Characteristics/Integers]\ncFood = 1\ncNameID = @chow\n"),
    (GOAL_CONFIG, "[goal]\ntrulea = 3\ntruleb = 3\ntarga = 500\ntargb = @gift\n"),
];

/// `ZTSceneryType::name_id`, what `getNameID` answers for a food type.
const TYPE_NAME_ID: u32 = 0x104;
const FOOD_UNITS: u32 = 0x154;
const ENTITY_NAME: u32 = 0x108;
const STRING_FULLNESS_BASE: u32 = 0x1932;

fn write_mod(path: &Path) -> anyhow::Result<()> {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, text) in FILES {
        writer.start_file(name, options)?;
        writer.write_all(text.as_bytes())?;
    }
    writer.finish()?;
    Ok(())
}

/// Loads the mod, once per process.
fn load_mod() -> Result<(), String> {
    static LOADED: OnceLock<Result<(), String>> = OnceLock::new();
    LOADED
        .get_or_init(|| {
            let path = std::env::temp_dir().join(format!("openzt_fluent_args_{}.ztd", std::process::id()));
            let result = write_mod(&path).and_then(|()| load_ztd_for_tests(&path));
            let _ = std::fs::remove_file(&path);
            result.map_err(|e| format!("could not load the mod: {e:#}"))
        })
        .clone()
}

/// The game's parse of one of the mod's configs. Leaked, as a goal keeps the pointer.
fn parse(path: &str) -> Result<u32, String> {
    let config = ManuallyDrop::new(unsafe { ScratchConfig::new_empty() });
    unsafe { config.release() };
    if !unsafe { config.attempt(format!("{path}\0").as_bytes()) } {
        return Err(format!("the game could not read {path}"));
    }
    Ok(config.address())
}

fn id_of(name: &str) -> Result<u32, String> {
    string_ids::id_of(&string_ids::string_key(MOD_ID, name, None)).ok_or(format!("{name} has no ID"))
}

fn scenario_money() -> Result<(), String> {
    load_mod()?;
    let gift = id_of("gift")?;
    let config = parse(GOAL_CONFIG)?;
    let goal = FakeObject::<class::ZtScenarioSimpleGoal>::new().leak();
    unsafe { GOAL_CONSTRUCTOR.hooked()(goal as *const u32, config as *const u32, c"goal".as_ptr(), true) };
    let message = get_from_memory::<u32>(goal + simple_offsets::TARGB);
    if message != gift {
        return Err(format!("the goal's targb is {message}, `gift` has ID {gift}"));
    }

    let money = VanillaString::rvo_target();
    unsafe { GET_MONEY_TEXT_1.hooked()(money.as_ptr(), 500.0f32.to_bits(), 1) };
    let money = String::from_utf8_lossy(&money.bytes()).into_owned();
    if !money.contains("500") {
        return Err(format!("the money text of 500 is {money:?}"));
    }

    display_message_recorder::begin_capture();
    unsafe { TRIGGER.hooked()(goal as *const u32, false) };
    let shown = display_message_recorder::end_capture();
    let expected = [(format!("A gift of {money}."), 4, 0, 0)];
    if shown != expected {
        return Err(format!("expected {expected:?}, the game showed {shown:?}"));
    }
    Ok(())
}

/// Builds a pile of `entity_type` and checks its name as it is built and after it is emptied.
fn check_pile_names(entity_type: u32) -> Result<(), String> {
    let entity = allocate();
    let check = |when: &str| {
        let level = unsafe { GET_FULLNESS.hooked()(entity as *const u32) };
        let expected = [b"Oztchow (", load_game_bytes(STRING_FULLNESS_BASE + level).as_slice(), b")"].concat();
        let name = object_bytes(entity + ENTITY_NAME);
        if name != expected {
            return Err(format!("{when}: the pile is named '{}', expected '{}'", String::from_utf8_lossy(&name), String::from_utf8_lossy(&expected)));
        }
        Ok(level)
    };
    unsafe { FOOD_CONSTRUCTOR.hooked()(entity as *const u32, entity_type as i32) };
    let built = check("as built");
    save_to_memory(entity + FOOD_UNITS, 0u32);
    unsafe { CHANGED_FOOD_VALUE.hooked()(entity as *const u32) };
    let emptied = check("emptied");
    unsafe { DESTRUCTOR_1.hooked()(entity as *const u32) };
    let (built, emptied) = (built?, emptied?);
    if built == emptied {
        return Err(format!("the pile stayed at fullness {built}, so only one name was checked"));
    }
    Ok(())
}

fn food_name() -> Result<(), String> {
    load_mod()?;
    let config = parse(FOOD_CONFIG)?;
    let mut name_id = 0u32;
    if !crate::bfconfigfile::get_int(config, c"Characteristics/Integers".as_ptr() as u32, c"cNameID".as_ptr() as u32, &raw mut name_id as u32) {
        return Err("the food config has no cNameID".to_string());
    }
    let chow = id_of("chow")?;
    if name_id != chow {
        return Err(format!("the food config's cNameID is {name_id}, `chow` has ID {chow}"));
    }

    let entity_type = *food_types().first().ok_or("no live food type")?;
    let original = get_from_memory::<u32>(entity_type + TYPE_NAME_ID);
    // What loading the mod's config for this type would have left there.
    save_to_memory(entity_type + TYPE_NAME_ID, name_id);
    let served = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, 0x20)(entity_type) };
    let result = if served == name_id { check_pile_names(entity_type) } else { Err(format!("the type's name ID is {served} after setting {name_id}")) };
    save_to_memory(entity_type + TYPE_NAME_ID, original);
    result
}

/// FLUENT_FOOD_NAME_LIVE.
pub(crate) fn run_fluent_food_name_test(failure_log: &mut Option<std::fs::File>) -> bool {
    finish_test("FLUENT_FOOD_NAME_LIVE", food_name().err().into_iter().collect(), failure_log)
}

/// FLUENT_SCENARIO_MONEY_LIVE.
pub(crate) fn run_fluent_scenario_money_test(failure_log: &mut Option<std::fs::File>) -> bool {
    finish_test("FLUENT_SCENARIO_MONEY_LIVE", scenario_money().err().into_iter().collect(), failure_log)
}
