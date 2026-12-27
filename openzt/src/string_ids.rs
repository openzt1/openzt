//! The ID space free for allocated string and type IDs. The rules and the `id + N` derivations behind them are in
//! `docs/string-id-fields.md`.

use std::{collections::HashSet, fmt, ops::RangeInclusive, path::PathBuf};

use anyhow::Context;
use tracing::{info, warn};
use windows::Win32::{Foundation::HMODULE, System::LibraryLoader::GetModuleFileNameW};

use crate::{
    dll_dependencies::language_dll_paths,
    encoding_utils::decode_game_text,
    lua_fn,
    resource_manager::lazyresourcemap::{get_file, get_file_names},
    string_registry::{load_strings_from_pe, override_string_ids, GLOBAL_BFAPP},
    util::get_from_memory,
};

/// Vanilla reads an ID of this or more as the long-help variant of the ID this much lower.
const ID_LIMIT: u32 = 30000;
/// Added for long help and for the feminine variant of a message.
const LONG_ID_OFFSET: u32 = 30000;
const USER_TYPE_IDS: RangeInclusive<u32> = 19000..=21999;
/// `getAnimalUnhappyWithSceneryString` (`0x00616c3e`) loads a scenery type's name ID plus this.
const ARTICLE_NAME_OFFSET: u32 = 55000;

/// Extensions of the resources that are configs which can name a string ID.
const CONFIG_EXTENSIONS: [&str; 8] = ["ai", "cfg", "ini", "lyt", "scn", "uca", "ucb", "ucs"];

/// `BFApp`'s vector of string-table modules, which `BFApp::loadString` searches.
const APP_MODULES_BEGIN: u32 = 0x458;
const APP_MODULES_END: u32 = 0x45c;

/// Whether `id` meets the allocation rules given the IDs in use. ID 0 means "no string".
fn is_free(id: u32, used: &HashSet<u32>) -> bool {
    (1..ID_LIMIT).contains(&id) && !USER_TYPE_IDS.contains(&id) && !used.contains(&id) && !used.contains(&(id + LONG_ID_OFFSET))
}

/// Whether the article-name string of `id` is also unused. `LoadStringA` keeps only the low 16 bits of an ID.
fn is_article_name_free(id: u32, used: &HashSet<u32>) -> bool {
    !used.contains(&((id + ARTICLE_NAME_OFFSET) & 0xffff))
}

/// Adds every whole number in a config, comment lines excluded: which keys hold string IDs isn't known for every
/// config, so every number counts as used.
fn add_config_numbers(text: &str, used: &mut HashSet<u32>) {
    for line in text.lines().filter(|line| !line.trim_start().starts_with([';', '#', ':'])) {
        used.extend(line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter_map(|word| word.parse::<u32>().ok()));
    }
}

fn is_config(file_name: &str) -> bool {
    file_name.rsplit_once('.').is_some_and(|(_, extension)| CONFIG_EXTENSIONS.iter().any(|config| extension.eq_ignore_ascii_case(config)))
}

#[derive(Debug, Default)]
pub(crate) struct FreeIdReport {
    /// IDs meeting every allocation rule, ascending.
    pub free: Vec<u32>,
    /// The `free` IDs whose article-name string is unused too: the ones meeting "ID allocation" in full.
    pub allocatable: Vec<u32>,
    pub exe_strings: usize,
    pub dll_files: usize,
    pub dll_strings: usize,
    pub configs: usize,
    pub unreadable_configs: usize,
}

impl fmt::Display for FreeIdReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "free string ids: {} ({} also free at +{ARTICLE_NAME_OFFSET}); zoo.exe strings {}, language DLLs {} with {} strings, configs {} ({} unreadable)",
            self.free.len(), self.allocatable.len(), self.exe_strings, self.dll_files, self.dll_strings, self.configs, self.unreadable_configs
        )
    }
}

/// The modules in `BFApp`'s string-table vector.
fn app_string_modules() -> Vec<PathBuf> {
    let begin: u32 = get_from_memory(GLOBAL_BFAPP + APP_MODULES_BEGIN);
    let end: u32 = get_from_memory(GLOBAL_BFAPP + APP_MODULES_END);
    if begin == 0 {
        return Vec::new();
    }
    (begin..end)
        .step_by(4)
        .filter_map(|entry| {
            let module = HMODULE(get_from_memory::<u32>(entry) as usize as *mut _);
            let mut buffer = [0u16; 1024];
            let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
            (length > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
        })
        .collect()
}

/// Counts the free IDs against the game's string tables and every loaded config. Reads game memory, so call it on the
/// game thread once the language DLLs and resources are loaded.
pub(crate) fn measure() -> anyhow::Result<FreeIdReport> {
    let mut report = FreeIdReport::default();
    let mut used: HashSet<u32> = override_string_ids().into_iter().collect();

    let exe = std::env::current_exe().context("no executable path")?;
    let exe_strings = load_strings_from_pe(&exe).map_err(anyhow::Error::msg).context("reading zoo.exe strings")?;
    report.exe_strings = exe_strings.len();
    used.extend(exe_strings.into_iter().map(|(id, _)| id));

    let mut dlls: Vec<PathBuf> = language_dll_paths().iter().cloned().chain(app_string_modules()).collect();
    for path in &mut dlls {
        *path = PathBuf::from(path.to_string_lossy().to_lowercase());
    }
    dlls.sort();
    dlls.dedup();
    for path in &dlls {
        let strings = load_strings_from_pe(path).map_err(anyhow::Error::msg).with_context(|| format!("reading strings of {}", path.display()))?;
        report.dll_files += 1;
        report.dll_strings += strings.len();
        used.extend(strings.into_iter().map(|(id, _)| id));
    }

    for file_name in get_file_names().into_iter().filter(|name| is_config(name)) {
        match get_file(&file_name) {
            Some((_, data)) => {
                report.configs += 1;
                add_config_numbers(&decode_game_text(&data), &mut used);
            }
            None => {
                warn!("Free string id count: could not read {file_name}");
                report.unreadable_configs += 1;
            }
        }
    }

    report.free = (0..ID_LIMIT).filter(|&id| is_free(id, &used)).collect();
    report.allocatable = report.free.iter().copied().filter(|&id| is_article_name_free(id, &used)).collect();
    info!("{report}");
    Ok(report)
}

pub fn init() {
    lua_fn!("count_free_string_ids", "Count the string IDs free for allocation", "count_free_string_ids()", || {
        match measure() {
            Ok(report) => Ok((Some(report.to_string()), None::<String>)),
            Err(e) => Ok((None::<String>, Some(format!("{e:#}")))),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_outside_the_rules_are_not_free() {
        let used = HashSet::from([100, 30200]);
        for id in [0, 100, 200, 19000, 21999, 30000, 65535] {
            assert!(!is_free(id, &used), "{id}");
        }
        for id in [1, 101, 18999, 22000, 29999] {
            assert!(is_free(id, &used), "{id}");
        }
    }

    #[test]
    fn article_name_wraps_at_16_bits() {
        let used = HashSet::from([55006, 6002]);
        assert!(!is_article_name_free(6, &used));
        assert!(is_article_name_free(7, &used));
        // 16538 + 55000 = 65536 + 6002
        assert!(!is_article_name_free(16538, &used));
    }

    #[test]
    fn config_numbers_skip_comments_and_words() {
        let mut used = HashSet::new();
        add_config_numbers("[animals8]\r\ncNameID = 6002\n ; 7000\n# 7001\n: 7002\nids=1,2 3\ndir0 = x0\ncost = -5.25", &mut used);
        assert_eq!(used, HashSet::from([6002, 1, 2, 3, 5, 25]));
    }

    #[test]
    fn configs_are_picked_by_extension() {
        assert!(is_config("animals/lion.ai"));
        assert!(is_config("ui/XPAC.LYT"));
        assert!(!is_config("animals/lion/m/idle/idle.ani"));
        assert!(!is_config("animals/lion/m/idle/n"));
    }
}
