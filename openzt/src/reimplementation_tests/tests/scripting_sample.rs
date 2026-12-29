//! The sample mod of the scripting guide, `resources/test/scripting-inspector`, loaded as a mod and run through a month.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use super::scripting_changes::{check, set_running, simulate, tick_accumulators, DAY_MS};
use crate::reimplementation_tests::{
    battery::detour_zoo_main::run_load_live_zoo, display_message_recorder, harness::finish_test, scenario_dialog_recorder, sim_script::save_zoo_file,
};
use crate::resource_manager::load_ztd_for_tests;
use crate::save_trailer;
use crate::scripting::{events, execute_within, mod_scripts, reset_console};
use crate::util::{get_from_memory, save_to_memory};

const MOD: &str = "openzt.inspector";
const FILES: [(&str, &str); 4] = [
    ("meta.toml", include_str!("../../../resources/test/scripting-inspector/meta.toml")),
    ("scripts/main.luau", include_str!("../../../resources/test/scripting-inspector/scripts/main.luau")),
    ("scripts/scoring.luau", include_str!("../../../resources/test/scripting-inspector/scripts/scoring.luau")),
    ("locales/en-US/inspector.ftl", include_str!("../../../resources/test/scripting-inspector/locales/en-US/inspector.ftl")),
];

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

fn run(failures: &mut Vec<String>, failure_log: &mut Option<std::fs::File>) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("openzt_inspector_{}.ztd", std::process::id()));
    let loaded = load_mod(&path);
    let _ = std::fs::remove_file(&path);
    loaded.map_err(|e| format!("could not load the mod: {e:#}"))?;
    mod_scripts::run_queued_within(Duration::from_secs(60));
    if mod_scripts::status(MOD) != Some(Ok(())) {
        return Err(format!("the mod's script: {:?}", mod_scripts::status(MOD)));
    }

    check(
        failures,
        "watching the zoo",
        "months, grants = 0, {}
        zoo.on('month_started', function() months += 1 end)
        zoo.on('money_changed', function(e)
            if e.mod == 'openzt.inspector' then table.insert(grants, e.amount) end
        end)
        best = 0
        for _, x in zoo.exhibits() do
            if #x:animals() > 0 then best += 1 end
        end
        assert(best > 0, 'no exhibit holds an animal')",
    );

    let started = Instant::now();
    display_message_recorder::begin_capture();
    scenario_dialog_recorder::begin_capture();
    let mut days = 0;
    while days < 40 && execute_within("return months", Duration::from_secs(60)).as_deref() == Ok("0") {
        simulate(DAY_MS);
        events::deliver_all();
        days += 1;
    }
    // What the handler changed is reported at the next tick.
    events::deliver_all();
    scenario_dialog_recorder::end_capture();
    let messages = display_message_recorder::end_capture();
    if let Some(log) = failure_log {
        let _ = writeln!(log, "SCRIPTING_SAMPLE_LIVE: a month began after {days} days of {:.1?}", started.elapsed());
    }

    check(failures, "the inspector's grant", "assert(months == 1, `{months} months`) assert(#grants == 1 and grants[1] == 1000, `{#grants} grants`)");
    if !messages.iter().any(|(text, ..)| text.contains("The inspector scores your zoo")) {
        failures.push(format!("the inspector said nothing: {messages:?}"));
    }

    let save = std::env::temp_dir().join(format!("openzt_inspector_{}.zoo", std::process::id()));
    save_zoo_file(&save)?;
    let file = std::fs::read(&save).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&save);
    let (_, trailer) = save_trailer::decode(&file).ok_or("the save has no trailer")?;
    if trailer.state.mods.get(MOD).is_none_or(|data| data.data.is_empty()) || trailer.mods.get(MOD).map(String::as_str) != Some("1.0.0") {
        failures.push(format!("the save lists {:?} and holds the data of {:?}", trailer.mods, trailer.state.mods.keys()));
    }
    Ok(())
}

/// `SCRIPTING_SAMPLE_LIVE`: the monthly zoo inspector scores the test zoo when a month passes, pays its grant and says so.
pub(crate) fn run_scripting_sample_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "SCRIPTING_SAMPLE_LIVE";
    let mut failures = Vec::new();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not load the test zoo".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let was_running = set_running(1);
    let accumulated = tick_accumulators().map(|address| (address, get_from_memory::<u32>(address)));
    events::clear();
    reset_console();
    if let Err(e) = run(&mut failures, failure_log) {
        failures.push(e);
    }
    mod_scripts::unload(MOD);
    reset_console();
    if !run_load_live_zoo(&mut None) {
        failures.push("could not reload the test zoo".to_string());
    }
    for (address, milliseconds) in accumulated {
        save_to_memory(address, milliseconds);
    }
    set_running(was_running);
    events::clear();
    finish_test(test_name, failures, failure_log)
}
