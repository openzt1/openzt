//! With `OPENZT_COMMAND_LINE_REPORT=<file>`, the launch reports what `initInstance` made of the save on its command line
//! and exits at the first `updateSim` (`openzt/scripts/command_line_load.py`).

use std::{collections::BTreeMap, fmt::Write, path::PathBuf};

use openzt_detour::generated::bfapp::LOAD_STRING;

use super::scenario_dialog_recorder;
use crate::{
    bfentity::ENTITY_TYPE, expansions, globals::globals, provenance, string_registry::GLOBAL_BFAPP, util::get_from_memory,
    vanilla_string::c_string_bytes,
};

fn report_path() -> Option<PathBuf> {
    std::env::var_os("OPENZT_COMMAND_LINE_REPORT").map(PathBuf::from)
}

pub(crate) fn requested() -> bool {
    report_path().is_some()
}

/// Records the dialogs `initInstance` asks for, which would otherwise wait for a click. Call on the game thread.
pub(super) fn begin() {
    scenario_dialog_recorder::begin_capture();
}

fn game_string(id: u32) -> String {
    let mut buffer = [0u8; 1024];
    unsafe { LOAD_STRING.hooked()(GLOBAL_BFAPP as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    String::from_utf8_lossy(&c_string_bytes(buffer.as_ptr() as u32)).into_owned()
}

/// Lines of tab-separated values: `started`, `expansion` (a custom one's key, else `-`), one `dialog` per confirmation
/// dialog with its text, and one `type` per entity type in the world with its count.
fn report() -> String {
    let manager = globals().ztgamemgr_ptr() as u32;
    let mut out = format!("started\t{}\n", get_from_memory::<u8>(manager + 4));
    let expansion = expansions::selected_custom().map_or_else(|| "-".to_string(), |(_, key)| key);
    let _ = writeln!(out, "expansion\t{expansion}");

    for dialog in scenario_dialog_recorder::end_capture() {
        let id = dialog.split(' ').nth(1).and_then(|id| id.parse().ok()).unwrap_or(0);
        let _ = writeln!(out, "dialog\t{id}\t{}", game_string(id));
    }

    let world = globals().ztworldmgr();
    let mut types = BTreeMap::<Vec<u8>, u32>::new();
    for entity in (world.entity_array_start..world.entity_array_end).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0) {
        *types.entry(provenance::type_key(get_from_memory(entity + ENTITY_TYPE))).or_default() += 1;
    }
    for (key, count) in types {
        let _ = writeln!(out, "type\t{}\t{count}", String::from_utf8_lossy(&key));
    }
    out
}

pub(super) fn report_and_exit() -> ! {
    let path = report_path().expect("only called when requested");
    match std::fs::write(&path, report()) {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            tracing::error!("Could not write {}: {e}", path.display());
            std::process::exit(1)
        }
    }
}
