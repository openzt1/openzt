//! Runs before the first archive loads: collects the numbers every enabled archive's configs and patches use and the
//! keys every enabled OpenZT mod declares, then has [`string_ids`] allocate. Loading resolves against that table, so
//! the IDs depend on neither the load order nor which file wins it. The mods' locales are loaded here too, so that one
//! mod can refer to the messages of another whichever loads first.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    time::Instant,
};

use tracing::{info, warn};

use super::{legacy_loading::get_ztd_resources, openzt_mods::loading, ztd::ZtdArchive};
use crate::{
    localisation, mods,
    string_ids::{self, add_config_numbers, is_config, KeyedString},
};

pub(crate) fn run(paths: &[String], discovered_mods: &HashMap<String, (String, mods::Meta)>, disabled_mods: &[String], disabled_ztds: &[String]) {
    let started = Instant::now();
    let tables = string_ids::used_string_table_ids();
    let mut used = tables.clone();
    let mut declared = BTreeMap::new();

    let mut mod_ids: Vec<&String> = discovered_mods
        .iter()
        .filter(|(mod_id, (_, meta))| !disabled_mods.contains(mod_id) && *meta.ztd_type() != mods::ZtdType::Legacy)
        .map(|(mod_id, _)| mod_id)
        .collect();
    mod_ids.sort();
    let mut referenced = Vec::new();

    let lowercase_archive = |mod_id: &String| discovered_mods.get(mod_id).map(|(archive_name, _)| archive_name.to_lowercase());
    let disabled_mod_archives: HashSet<String> = disabled_mods.iter().filter_map(lowercase_archive).collect();
    let enabled_mod_archives: HashSet<String> = mod_ids.iter().filter_map(|mod_id| lowercase_archive(mod_id)).collect();
    // The loader applies an OpenZT mod even when its archive is also listed as a disabled ztd.
    let disabled_ztds: HashSet<String> = disabled_ztds.iter().map(|name| name.to_lowercase()).filter(|name| !enabled_mod_archives.contains(name)).collect();

    // The first path an archive name is found in is the one the loader takes a mod from.
    let mut archive_paths: HashMap<String, PathBuf> = HashMap::new();
    let mut configs = 0;
    for resource in paths.iter().rev().flat_map(|path| get_ztd_resources(Path::new(path), false)) {
        let file_name = resource.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
        let lowercase_name = file_name.to_lowercase();
        if disabled_mod_archives.contains(&lowercase_name) || disabled_ztds.contains(&lowercase_name) {
            continue;
        }
        match add_archive_numbers(&resource, &mut used) {
            Ok(count) => configs += count,
            Err(e) => warn!("String ID pre-pass could not read {}: {e:#}", resource.display()),
        }
        archive_paths.entry(file_name).or_insert(resource);
    }

    for mod_id in mod_ids {
        let (archive_name, meta) = &discovered_mods[mod_id];
        let Some(path) = archive_paths.get(archive_name) else {
            continue;
        };
        if let Err(e) = add_locales(mod_id, path, meta) {
            warn!("Could not read the locales of mod {mod_id}: {e:#}");
        }
        if let Err(e) = add_mod(mod_id, path, &mut used, &mut declared, &mut referenced) {
            warn!("String ID pre-pass could not read the defs of mod {mod_id}: {e:#}");
        }
    }
    // Once every mod's strings are in: a reference to a declared name means that string, not a message.
    for (key, string) in referenced {
        declared.entry(key).or_insert(string);
    }

    let keys = declared.len();
    string_ids::prepare(tables, used, declared);
    info!("String ID pre-pass: {configs} configs, {keys} declared keys, {:.2?}", started.elapsed());
}

fn add_archive_numbers(path: &Path, used: &mut HashSet<u32>) -> anyhow::Result<usize> {
    let mut archive = ZtdArchive::new(path)?;
    let names: Vec<String> = archive.file_names().filter(|name| is_config(name)).collect();
    for name in &names {
        match archive.by_name(name).and_then(String::try_from) {
            Ok(text) => add_config_numbers(&text, used),
            Err(e) => warn!("String ID pre-pass could not read {name} in {}: {e:#}", path.display()),
        }
    }
    Ok(names.len())
}

fn add_locales(mod_id: &str, path: &Path, meta: &mods::Meta) -> anyhow::Result<()> {
    let mut archive = ZtdArchive::new(path)?;
    let names: Vec<String> = archive.file_names().filter(|name| localisation::is_locale_file(name)).collect();

    let mut files = Vec::with_capacity(names.len());
    for name in names {
        let mut file = archive.by_name(&name)?;
        let mut data = vec![0u8; file.size() as usize];
        file.read_exact(&mut data)?;
        files.push((name, data));
    }
    localisation::game::load_mod(mod_id, meta.default_locale().as_deref(), files.iter().map(|(name, data)| (name.as_str(), data.as_slice())));
    Ok(())
}

/// The keys a mod's defs declare, habitats and locations included, the numbers its patches write, and the messages its
/// configs and patches refer to by ID.
fn add_mod(
    mod_id: &str,
    path: &Path,
    used: &mut HashSet<u32>,
    declared: &mut BTreeMap<String, KeyedString>,
    referenced: &mut Vec<(String, KeyedString)>,
) -> anyhow::Result<()> {
    let mut archive = ZtdArchive::new(path)?;
    let mut names: Vec<String> = archive.file_names().filter(|name| name.starts_with("defs/") && !name.ends_with('/')).collect();
    names.sort();

    let mut file_map: HashMap<String, Box<[u8]>> = HashMap::new();
    for name in &names {
        let text = String::try_from(archive.by_name(name)?)?;
        file_map.insert(name.clone(), text.into_bytes().into_boxed_slice());
    }

    let mut definitions = Vec::with_capacity(names.len());
    for name in &names {
        match loading::parse_def(mod_id, name, &file_map) {
            Ok(definition) => definitions.push((name, definition)),
            Err(e) => warn!("String ID pre-pass skipped {name} of mod {mod_id}: {e:#}"),
        }
    }
    // The first declaration of a key wins, as it does when the mod loads.
    definitions.sort_by(|a, b| loading::load_order((a.0, &a.1), (b.0, &b.1)));

    for (name, definition) in &definitions {
        match loading::declared_strings(mod_id, definition) {
            Ok(strings) => {
                for (key, string) in strings {
                    declared.entry(key).or_insert(string);
                }
            }
            Err(e) => warn!("String ID pre-pass skipped the strings of {name} of mod {mod_id}: {e:#}"),
        }
        for (key, string) in loading::declared_places(mod_id, definition) {
            declared.entry(key).or_insert(string);
        }
        for (_, value) in definition.patches().iter().flat_map(|patches| patches.values()).flat_map(mods::Patch::written_entries) {
            add_config_numbers(value, used);
        }
    }

    let mut configs = Vec::new();
    for name in archive.file_names().filter(|name| is_config(name)).collect::<Vec<_>>() {
        let mut file = archive.by_name(&name)?;
        let mut data = vec![0u8; file.size() as usize];
        file.read_exact(&mut data)?;
        configs.push((name, data));
    }
    let references = loading::id_references(configs.iter().map(|(name, data)| (name.as_str(), data.as_slice())), definitions.iter().map(|(_, definition)| definition));
    referenced.extend(references.iter().filter_map(|(_, reference)| string_ids::referenced_message(mod_id, reference)));
    Ok(())
}
