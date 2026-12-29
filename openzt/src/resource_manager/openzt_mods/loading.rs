use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    fmt,
    path::{Path, PathBuf},
    str,
    sync::Mutex,
};

use anyhow::{anyhow, Context};
use openzt_configparser::ini::{Ini, WriteOptions};
use std::sync::LazyLock;
use tracing::{debug, error, info};

use crate::{
    animation::Animation,
    localisation::{self, is_identifier},
    mods,
    provenance::Source,
    string_ids::{self, KeyedString},
    resource_manager::{
        lazyresourcemap::add_ztfile,
        openzt_mods::habitats_locations::{add_location_or_habitat, place_string},
        ztd::ZtdArchive,
        ztfile::{ZTFile, ZTFileType},
    },
};

/// Used to ensure mod_ids don't clash, a mod will not load if an id is already in this map
static MOD_ID_SET: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Tries to add a new mod id to the set, returns false if the mod_id already exists
pub fn add_new_mod_id(mod_id: &str) -> bool {
    let mut binding = MOD_ID_SET.lock().unwrap();
    binding.insert(mod_id.to_string())
}

pub fn get_num_mod_ids() -> usize {
    let binding = MOD_ID_SET.lock().unwrap();
    binding.len()
}

pub fn get_mod_ids() -> Vec<String> {
    let binding = MOD_ID_SET.lock().unwrap();
    binding.iter().cloned().collect()
}

/// Clear the MOD_ID_SET (for integration tests)
#[cfg(feature = "integration-tests")]
pub fn clear_mod_ids_for_tests() {
    MOD_ID_SET.lock().unwrap().clear();
}

/// Result of discovering mods and legacy archives
///
/// Contains both OpenZT mods (with meta.toml) and pure legacy archives (without meta.toml)
/// Only pure legacy archives found in /mods/ directory are included
#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    /// OpenZT mods: mod_id -> (archive_name, Meta)
    pub openzt_mods: HashMap<String, (String, mods::Meta)>,
    /// Pure legacy archives in /mods/: (archive_name, path)
    pub pure_legacy_in_mods: Vec<(String, PathBuf)>,
}

impl DiscoveryResult {
    pub fn new() -> Self {
        Self {
            openzt_mods: HashMap::new(),
            pure_legacy_in_mods: Vec::new(),
        }
    }
}

/// Discover all OpenZT mods and pure legacy archives from .ztd archives without loading them
///
/// Returns a DiscoveryResult containing:
/// - OpenZT mods (with meta.toml) from all resource paths
/// - Pure legacy archives (no meta.toml) ONLY from /mods/ directory
///
/// This is used for dependency resolution and load order generation before actual mod loading
pub fn discover_mods(paths: &[String]) -> DiscoveryResult {
    let mut result = DiscoveryResult::new();
    let mods_path = PathBuf::from("./mods");

    // Iterate through resource paths to find .ztd files
    for path_str in paths.iter().rev() {
        let path = PathBuf::from(path_str);

        if !path.exists() {
            continue;
        }

        // Check if this is the /mods/ directory
        let is_mods_dir = path == mods_path
            || path
                .canonicalize()
                .ok()
                .map(|p| p == mods_path.canonicalize().unwrap_or(mods_path.clone()))
                .unwrap_or(false);

        // Read directory entries
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };

        for entry in entries.flatten() {
            let file_path = entry.path();

            // Only process .ztd files (case-insensitive)
            if !file_path.extension().is_some_and(|s| s.eq_ignore_ascii_case("ztd")) {
                continue;
            }

            let archive_name = file_path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();

            // Try to read meta.toml from the archive
            match read_meta_from_archive(&file_path) {
                Ok(Some(meta)) => {
                    let mod_id = meta.mod_id().to_string();

                    // Skip if we already found this mod (earlier paths take precedence)
                    result.openzt_mods.entry(mod_id.clone()).or_insert_with(|| {
                        let span = tracing::error_span!(
                            "discover_mod",
                            archive_path = %file_path.display().to_string(),
                            mod_id = %mod_id,
                            mod_name = %meta.name()
                        );
                        let _guard = span.enter();

                        info!("Discovered mod: {} ({})", meta.name(), mod_id);
                        (archive_name, meta)
                    });
                }
                Ok(None) => {
                    // Legacy mod (no meta.toml)
                    // Only add to pure_legacy_in_mods if in /mods/ directory
                    if is_mods_dir {
                        // Check if already discovered (earlier paths take precedence)
                        let already_discovered = result.pure_legacy_in_mods.iter().any(|(name, _)| name.to_lowercase() == archive_name.to_lowercase());

                        if !already_discovered {
                            debug!("Discovered pure legacy archive in /mods/: {}", archive_name);
                            result.pure_legacy_in_mods.push((archive_name, file_path));
                        }
                    }
                }
                Err(e) => {
                    error!("Failed to read meta from  {:?}: Failed to parse meta.toml\n{:#}", file_path, e);
                }
            }
        }
    }

    result
}

/// The source the archive's content has if it is an OpenZT mod.
pub(crate) fn mod_source(archive_path: &Path) -> Option<Source> {
    let meta = read_meta_from_archive(archive_path).ok()??;
    (*meta.ztd_type() != mods::ZtdType::Legacy).then(|| source_of(&meta))
}

fn source_of(meta: &mods::Meta) -> Source {
    Source::Mod { mod_id: meta.mod_id().to_string(), version: meta.version().to_string() }
}

/// Read and parse meta.toml from a .ztd archive
///
/// Returns None if no meta.toml exists (legacy mod)
fn read_meta_from_archive(archive_path: &Path) -> anyhow::Result<Option<mods::Meta>> {
    use crate::resource_manager::ztd::ZtdArchive;

    let archive_path_str = archive_path.display().to_string();
    let span = tracing::error_span!("read_meta_from_archive", archive_path = %archive_path_str);
    let _guard = span.enter();

    let mut archive = ZtdArchive::new(archive_path).with_context(|| format!("Failed to open archive: {:?}", archive_path))?;

    // Check if meta.toml exists
    let Ok(meta_file) = archive.by_name("meta.toml") else {
        // No meta.toml = legacy mod
        return Ok(None);
    };

    // Parse meta.toml
    let meta_str = String::try_from(meta_file).with_context(|| format!("Failed to read meta.toml from {:?}", archive_path))?;

    let meta = toml::from_str::<mods::Meta>(&meta_str).with_context(|| format!("Failed to parse meta.toml from {:?}", archive_path))?;

    // Record mod_id in the span for downstream error context
    let mod_id = meta.mod_id().to_string();
    span.record("mod_id", &mod_id);

    Ok(Some(meta))
}

// === Load Order Tracking (for integration tests) ===
#[cfg(feature = "integration-tests")]
#[derive(Debug, Clone)]
pub struct LoadEvent {
    pub mod_id: String,
    pub filename: String,
    pub category: DefFileCategory,
    pub timestamp: std::time::Instant,
}

#[cfg(feature = "integration-tests")]
pub static LOAD_ORDER_TRACKER: LazyLock<Mutex<Vec<LoadEvent>>> = LazyLock::new(|| Mutex::new(Vec::new()));

#[cfg(feature = "integration-tests")]
pub fn clear_load_tracker() {
    LOAD_ORDER_TRACKER.lock().unwrap().clear();
}

#[cfg(feature = "integration-tests")]
pub fn get_load_events() -> Vec<LoadEvent> {
    LOAD_ORDER_TRACKER.lock().unwrap().clone()
}

/// Category of definition file based on its contents
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefFileCategory {
    NoPatch,   // Habitats/locations only, no patches
    Mixed,     // Both habitats/locations AND patches
    PatchOnly, // Patches only, no habitats/locations
}

/// Classify a definition file based on its contents
fn classify_def_file(mod_def: &mods::ModDefinition) -> DefFileCategory {
    let has_patches = mod_def.patches().as_ref().map(|p| !p.is_empty()).unwrap_or(false);
    let has_other = mod_def.habitats().is_some() || mod_def.locations().is_some();

    match (has_patches, has_other) {
        (false, _) => DefFileCategory::NoPatch,
        (true, true) => DefFileCategory::Mixed,
        (true, false) => DefFileCategory::PatchOnly,
    }
}

// TODO: We should use '/' as separator instead of '.' to match other resource ids
pub fn openzt_base_resource_id(mod_id: &str, resource_type: ResourceType, resource_name: &str) -> String {
    let resource_type_name = resource_type.to_string();
    format!("openzt.mods.{}.{}.{}", mod_id, resource_type_name, resource_name)
}

// TODO: We should use '/' as separator instead of '.' to match other resource ids
pub fn openzt_full_resource_id_path(base_resource_id: &str, file_type: ZTFileType) -> String {
    format!("{}.{}", base_resource_id, file_type)
}

/// The order a mod's definition files load in: those without patches, then those with patches too, then patches only,
/// each by name, ignoring case first.
pub(crate) fn load_order(a: (&str, &mods::ModDefinition), b: (&str, &mods::ModDefinition)) -> std::cmp::Ordering {
    let rank = |mod_def| match classify_def_file(mod_def) {
        DefFileCategory::NoPatch => 0,
        DefFileCategory::Mixed => 1,
        DefFileCategory::PatchOnly => 2,
    };
    rank(a.1).cmp(&rank(b.1)).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())).then_with(|| a.0.cmp(b.0))
}

/// What an archive turned out to be, and the mod it is if it is an OpenZT mod.
pub(crate) type LoadedMod = (mods::ZtdType, Option<Source>);

/// Load an OpenZT mod from a file map (shared implementation)
fn load_open_zt_mod_internal(file_map: HashMap<String, Box<[u8]>>, archive_name: &str, resource: &Path) -> anyhow::Result<LoadedMod> {
    let meta_file = file_map.get("meta.toml").ok_or_else(|| anyhow!("meta.toml not found in {}", archive_name))?;

    let meta_str = String::from_utf8_lossy(meta_file.as_ref());
    let meta = toml::from_str::<mods::Meta>(&meta_str).with_context(|| format!("Failed to parse meta.toml in {}", archive_name))?;

    if meta.ztd_type() == &mods::ZtdType::Legacy {
        return Ok((mods::ZtdType::Legacy, None));
    }

    let mod_id = meta.mod_id().to_string();

    if !add_new_mod_id(&mod_id) {
        return Err(anyhow!("Mod already loaded: {}", mod_id));
    }
    let source = source_of(&meta);

    // Register the mod_id to ZTD mapping for ztd_loaded condition
    crate::resource_manager::openzt_mods::ztd_registry::register_mod_ztd(&mod_id, archive_name);

    // Create span for the entire loading process
    let mod_name = meta.name().to_string();
    let span = tracing::error_span!(
        "load_openzt_mod",
        mod_id = %mod_id,
        mod_name = %mod_name,
        archive_name = %archive_name
    );
    let _guard = span.enter();

    info!("Loading OpenZT mod: {} {}", meta.name(), meta.mod_id());

    if cfg!(feature = "experimental") {
        let files = file_map.iter().map(|(path, data)| (path.as_str(), data.as_ref()));
        localisation::game::load_mod(&mod_id, meta.default_locale().as_deref(), files, resource);
        localisation::game::mod_loaded(&mod_id);
    }

    let mut def_files: Vec<String> = file_map.keys().filter(|name| name.starts_with("defs/")).cloned().collect();
    // So that the same file is reported when more than one fails to parse.
    def_files.sort();

    // Helper struct to store parsed file info
    struct DefFileInfo {
        filename: String,
        mod_def: mods::ModDefinition,
        category: DefFileCategory,
    }

    // Pre-parse all files to classify them
    let mut file_infos: Vec<DefFileInfo> = Vec::new();
    for file_name in def_files {
        let mod_def = parse_def(&mod_id, &file_name, &file_map)?;
        let category = classify_def_file(&mod_def);
        file_infos.push(DefFileInfo {
            filename: file_name,
            mod_def,
            category,
        });
    }

    file_infos.sort_by(|a, b| load_order((&a.filename, &a.mod_def), (&b.filename, &b.mod_def)));

    if cfg!(feature = "experimental") {
        for file_info in &file_infos {
            load_strings(&mod_id, &file_info.mod_def)?;
        }
        // After every declared string, which a reference of the same name means instead of a message.
        let configs = file_map.iter().map(|(path, data)| (path.as_str(), data.as_ref()));
        load_referenced_messages(&mod_id, id_references(configs, file_infos.iter().map(|file_info| &file_info.mod_def)))?;
    }

    // Process files in sorted order
    for file_info in file_infos {
        info!("Loading {} (category: {:?})", file_info.filename, file_info.category);

        // Track loading order for integration tests
        #[cfg(feature = "integration-tests")]
        {
            let event = LoadEvent {
                mod_id: mod_id.clone(),
                filename: file_info.filename.clone(),
                category: file_info.category,
                timestamp: std::time::Instant::now(),
            };
            LOAD_ORDER_TRACKER.lock().unwrap().push(event);
        }

        if cfg!(feature = "experimental") {
            for (field, text) in display_texts(&file_info.mod_def) {
                localisation::game::check_text(&mod_id, &field, text);
            }
        }

        // Load habitats/locations first (before patches)
        load_habitats_locations(&mod_id, &file_info.mod_def, &file_map)?;

        // Load extensions
        load_extensions(&mod_id, &file_info.mod_def)?;

        // Then apply patches if present
        if let Some(patches) = file_info.mod_def.patches() {
            let patch_meta = file_info.mod_def.patch_meta().as_ref().cloned().unwrap_or_default();
            info!("Found {} patches in {}", patches.len(), file_info.filename);
            if let Err(e) = super::patches::apply_patches(&patch_meta, patches, &file_map, &mod_id) {
                error!("Failed to apply patches from {}: {}", file_info.filename, e);
                return Err(e);
            }
            if cfg!(feature = "experimental") {
                super::patches::declare_patched_types(patches, &source);
            }
        }
    }

    if cfg!(feature = "experimental") {
        crate::scripting::saved::add_installed(&mod_id, &meta.version().to_string());
        if crate::resource_manager::openzt_mods::ztd_registry::is_mod_archive_disabled(&mod_id) {
            info!("Mod `{mod_id}`: its archive is disabled, so its scripts do not run");
        } else {
            crate::scripting::mod_scripts::queue(&mod_id, file_map.iter().map(|(path, data)| (path.as_str(), data.as_ref())));
        }
    }

    Ok((meta.ztd_type().clone(), Some(source)))
}

pub(crate) fn load_open_zt_mod(archive: &mut ZtdArchive, resource: &Path) -> anyhow::Result<LoadedMod> {
    let archive_name = archive.name().to_string();

    // Early exit: check if meta.toml exists in the archive
    let Ok(meta_file) = archive.by_name("meta.toml") else {
        return Ok((mods::ZtdType::Legacy, None));
    };

    // Build file map from archive
    let mut file_map: HashMap<String, Box<[u8]>> = HashMap::new();

    // Add meta.toml to file map (we already read it for the early check)
    let meta_bytes = String::try_from(meta_file)
        .with_context(|| format!("error reading meta.toml from {}", archive_name))?
        .into_bytes()
        .into_boxed_slice();
    file_map.insert("meta.toml".to_string(), meta_bytes);

    // Read remaining files from archive
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .with_context(|| format!("Error reading zip file at index {} from file {}", i, archive_name))?;

        if file.is_dir() {
            continue;
        }

        let file_name = file.name().to_string();

        // Skip meta.toml since we already added it
        if file_name == "meta.toml" {
            continue;
        }

        let mut file_buffer = vec![0; file.size() as usize].into_boxed_slice();
        file.read_exact(&mut file_buffer).with_context(|| format!("Error reading file: {}", file_name))?;

        file_map.insert(file_name, file_buffer);
    }

    // Call shared implementation
    load_open_zt_mod_internal(file_map, &archive_name, resource)
}

/// Load an OpenZT mod from an in-memory file map (for testing)
#[cfg(feature = "integration-tests")]
pub fn load_open_zt_mod_from_memory(file_map: HashMap<String, Box<[u8]>>, mod_name: &str, resource: &Path) -> anyhow::Result<mods::ZtdType> {
    load_open_zt_mod_internal(file_map, mod_name, resource).map(|(ztd_type, _)| ztd_type)
}

pub enum ResourceType {
    Location,
    Habitat,
}

impl fmt::Display for ResourceType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ResourceType::Location => write!(f, "location"),
            ResourceType::Habitat => write!(f, "habitat"),
        }
    }
}

/// Parse a definition file from TOML without side effects
pub fn parse_def(mod_id: &str, file_name: &str, file_map: &HashMap<String, Box<[u8]>>) -> anyhow::Result<mods::ModDefinition> {
    let span = tracing::error_span!("parse_def", mod_id = %mod_id, file_name = %file_name);
    let _guard = span.enter();

    info!("Parsing defs {} from {}", file_name, mod_id);

    let file = file_map
        .get(file_name)
        .with_context(|| format!("Error finding file {} in resource map for mod {}", file_name, mod_id))?;

    let intermediate_string = crate::encoding_utils::decode_game_text(file);

    let defs = toml::from_str::<mods::ModDefinition>(&intermediate_string).with_context(|| format!("Error parsing defs from OpenZT mod: {}", file_name))?;

    info!("Parsed defs: {}", defs.len());

    Ok(defs)
}

/// The keys a definition file declares under `[strings]`, with their text.
pub(crate) fn declared_strings(mod_id: &str, mod_def: &mods::ModDefinition) -> anyhow::Result<Vec<(String, KeyedString)>> {
    let mut declared = Vec::new();
    for (name, definition) in mod_def.strings().iter().flatten() {
        anyhow::ensure!(is_identifier(name), "String name '{name}' is not an identifier ([a-zA-Z][a-zA-Z0-9_-]*)");
        let mut string = KeyedString::of_mod(mod_id, "");
        match definition {
            mods::StringDef::Text(value) => string.value = value.clone(),
            mods::StringDef::Attributes(attributes) => {
                for (attribute, value) in attributes {
                    if attribute == "previous_id" {
                        let id = value.as_integer().and_then(|id| u32::try_from(id).ok()).filter(|&id| id != 0);
                        string.previous_id = Some(id.with_context(|| format!("previous_id of string '{name}' is not a positive number: {value}"))?);
                        continue;
                    }
                    let text = value.as_str().with_context(|| format!("Attribute '{attribute}' of string '{name}' is not text"))?.to_string();
                    match attribute.as_str() {
                        "value" => string.value = text,
                        "the" => string.article = Some(text),
                        "long" => string.long = Some(text),
                        _ => {
                            anyhow::ensure!(is_identifier(attribute), "Attribute '{attribute}' of string '{name}' is not an identifier");
                            declared.push((string_ids::string_key(mod_id, name, Some(attribute)), KeyedString::of_mod(mod_id, text)));
                        }
                    }
                }
                anyhow::ensure!(attributes.contains_key("value"), "String '{name}' has no value");
            }
        }
        declared.push((string_ids::string_key(mod_id, name, None), string));
    }
    Ok(declared)
}

/// The keys of a definition file's habitats and locations, with the text loading registers for them.
pub(crate) fn declared_places(mod_id: &str, mod_def: &mods::ModDefinition) -> Vec<(String, KeyedString)> {
    [(true, mod_def.habitats()), (false, mod_def.locations())]
        .into_iter()
        .flat_map(|(is_habitat, places)| places.iter().flatten().map(move |(key, definition)| place_string(mod_id, key, definition.name(), is_habitat)))
        .collect()
}

/// Each text a definition file has the game show, with the field it is in.
fn display_texts(mod_def: &mods::ModDefinition) -> Vec<(String, &str)> {
    let mut texts = Vec::new();
    for (table, definitions) in [("habitats", mod_def.habitats()), ("locations", mod_def.locations())] {
        let mut definitions: Vec<_> = definitions.iter().flatten().collect();
        definitions.sort_by_key(|(key, _)| key.as_str());
        texts.extend(definitions.into_iter().map(|(key, definition)| (format!("{table}.{key}.name"), definition.name().as_str())));
    }
    for (name, definition) in mod_def.strings().iter().flatten() {
        match definition {
            mods::StringDef::Text(value) => texts.push((format!("strings.{name}"), value.as_str())),
            mods::StringDef::Attributes(attributes) => {
                texts.extend(attributes.iter().filter_map(|(attribute, value)| Some((format!("strings.{name}.{attribute}"), value.as_str()?))));
            }
        }
    }
    texts
}

/// Registers the declared strings. The pre-pass has normally allocated their IDs already.
fn load_strings(mod_id: &str, mod_def: &mods::ModDefinition) -> anyhow::Result<()> {
    for (key, string) in declared_strings(mod_id, mod_def)? {
        string_ids::register(&key, string).with_context(|| format!("No free string ID for '{key}'"))?;
    }
    Ok(())
}

/// The `@` references a mod's configs and patches make in `cNameID` and `cHelpID`, each with where it is.
pub(crate) fn id_references<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    definitions: impl IntoIterator<Item = &'a mods::ModDefinition>,
) -> Vec<(String, String)> {
    let mut configs: Vec<(&str, &[u8])> = files.into_iter().filter(|(path, _)| string_ids::is_config(path)).collect();
    configs.sort_unstable_by_key(|&(path, _)| path);

    let mut references = Vec::new();
    for (path, data) in configs {
        let config = crate::encoding_utils::decode_game_text(data);
        references.extend(string_ids::message_references(&config).map(|(key, reference)| (format!("{path} {key}"), reference.to_string())));
    }
    for (name, patch) in definitions.into_iter().flat_map(|definition| definition.patches().iter().flatten()) {
        let mut written = patch.written_entries();
        written.sort_unstable();
        references.extend(
            written
                .into_iter()
                .filter(|(key, value)| string_ids::is_message_id_key(key) && value.starts_with('@'))
                .map(|(key, value)| (format!("patches.{name} {key}"), value.trim_end().to_string())),
        );
    }
    references
}

/// Registers the messages referred to by ID, and reports those that can't be shown. The pre-pass has normally
/// allocated their IDs already.
fn load_referenced_messages(mod_id: &str, references: Vec<(String, String)>) -> anyhow::Result<()> {
    for (field, reference) in references {
        // Resolving the config reports a reference that can't name a message.
        let Some((key, string)) = string_ids::referenced_message(mod_id, &reference) else {
            continue;
        };
        let declared = string_ids::declared(&key);
        if declared.as_ref().is_some_and(|declared| !declared.referenced) {
            continue;
        }
        localisation::game::check_text(mod_id, &field, &reference);
        if declared.is_none() {
            string_ids::register(&key, string).with_context(|| format!("No free string ID for '{key}'"))?;
        }
    }
    Ok(())
}

/// Load habitats and locations from a ModDefinition into the resource system
pub fn load_habitats_locations(mod_id: &str, mod_def: &mods::ModDefinition, file_map: &HashMap<String, Box<[u8]>>) -> anyhow::Result<()> {
    // Habitats
    if let Some(habitats) = mod_def.habitats() {
        for (habitat_name, habitat_def) in habitats.iter() {
            let base_resource_id = openzt_base_resource_id(mod_id, ResourceType::Habitat, habitat_name);
            load_icon_definition(
                &base_resource_id,
                habitat_def,
                file_map,
                mod_id,
                include_str!("../../../resources/include/infoimg-habitat.ani").to_string(),
            )?;
            add_location_or_habitat(mod_id, habitat_name, habitat_def.name(), &base_resource_id, true)?;
        }
    }

    // Locations
    if let Some(locations) = mod_def.locations() {
        for (location_name, location_def) in locations.iter() {
            let base_resource_id = openzt_base_resource_id(mod_id, ResourceType::Location, location_name);
            load_icon_definition(
                &base_resource_id,
                location_def,
                file_map,
                mod_id,
                include_str!("../../../resources/include/infoimg-location.ani").to_string(),
            )?;
            add_location_or_habitat(mod_id, location_name, location_def.name(), &base_resource_id, false)?;
        }
    }

    Ok(())
}

/// Load extensions from a ModDefinition into the extension storage system
pub fn load_extensions(mod_id: &str, mod_def: &mods::ModDefinition) -> anyhow::Result<()> {
    use crate::resource_manager::openzt_mods::extensions;

    let extensions = mod_def.extensions();
    if extensions.is_empty() {
        return Ok(());
    }

    info!("Loading extensions for mod {}", mod_id);

    for (extension_key, entity_extension) in extensions.iter() {
        extensions::add_extension(mod_id.to_string(), extension_key.clone(), entity_extension.clone())?;
    }

    Ok(())
}

/// Legacy function that combines parsing and loading - kept for backwards compatibility
pub fn load_def(mod_id: &str, file_name: &str, file_map: &HashMap<String, Box<[u8]>>) -> anyhow::Result<mods::ModDefinition> {
    let defs = parse_def(mod_id, file_name, file_map)?;
    load_habitats_locations(mod_id, &defs, file_map)?;
    Ok(defs)
}

fn load_icon_definition(
    base_resource_id: &str,
    icon_definition: &mods::IconDefinition,
    file_map: &HashMap<String, Box<[u8]>>,
    mod_id: &str,
    base_config: String,
) -> anyhow::Result<()> {
    let icon_file = file_map.get(icon_definition.icon_path()).with_context(|| {
        format!(
            "Error loading openzt mod {}, cannot find file {} for icon_def {}",
            mod_id,
            icon_definition.icon_path(),
            icon_definition.name()
        )
    })?;

    let icon_file_palette = file_map.get(icon_definition.icon_palette_path()).with_context(|| {
        format!(
            "Error loading openzt mod {}, cannot find file {} for icon_def {}",
            mod_id,
            icon_definition.icon_palette_path(),
            icon_definition.name()
        )
    })?;

    let palette_file_name = openzt_full_resource_id_path(base_resource_id, ZTFileType::Palette);
    let palette_ztfile = ZTFile::builder()
        .file_name(palette_file_name.clone())
        .file_size(icon_file_palette.len() as u32)
        .type_(ZTFileType::Palette)
        .raw_data(icon_file_palette.clone())
        .build();
    add_ztfile(Path::new("zip::./openzt.ztd"), palette_file_name.clone(), palette_ztfile)?;

    let mut animation = Animation::parse(icon_file)?;
    animation.set_palette_filename(palette_file_name.clone());
    let (new_animation_bytes, icon_size) = animation.write()?;

    let new_icon_file = new_animation_bytes.into_boxed_slice();

    let mut ani_cfg = Ini::new_cs();
    ani_cfg.set_comment_symbols(&[';', '#', ':']);
    ani_cfg.read(base_config).map_err(|s| anyhow!("Error reading ini: {}", s))?;

    if ani_cfg
        .set("animation", "dir1", Some(openzt_full_resource_id_path(base_resource_id, ZTFileType::Animation)))
        .is_none()
    {
        return Err(anyhow!("Error setting dir1 for ani"));
    }

    let mut write_options = WriteOptions::default();
    write_options.space_around_delimiters = true;
    write_options.blank_lines_between_sections = 1;
    let new_string = ani_cfg.pretty_writes(&write_options);
    info!("New ani: \n{}", new_string);
    let file_size = new_string.len() as u32;
    let file_name = openzt_full_resource_id_path(base_resource_id, ZTFileType::Ani);

    let Ok(new_c_string) = CString::new(new_string) else {
        return Err(anyhow!(
            "Error loading openzt mod {} when converting .ani to CString after modifying {}",
            mod_id,
            file_name
        ));
    };

    let ztfile = ZTFile::builder()
        .file_name(file_name.clone())
        .file_size(file_size)
        .type_(ZTFileType::Ani)
        .cstring_data(new_c_string)
        .build();

    add_ztfile(Path::new("zip::./openzt.ztd"), file_name, ztfile)?;

    let animation_file_name = openzt_full_resource_id_path(base_resource_id, ZTFileType::Animation);
    let animation_ztfile = ZTFile::builder()
        .file_name(animation_file_name.clone())
        .file_size(icon_size as u32)
        .type_(ZTFileType::Animation)
        .raw_data(new_icon_file)
        .build();

    add_ztfile(Path::new("zip::./openzt.ztd"), animation_file_name.clone(), animation_ztfile)?;

    let palette_file_name = openzt_full_resource_id_path(base_resource_id, ZTFileType::Palette);
    let palette_ztfile = ZTFile::builder()
        .file_name(palette_file_name.clone())
        .file_size(icon_file_palette.len() as u32)
        .type_(ZTFileType::Palette)
        .raw_data(icon_file_palette.clone())
        .build();
    add_ztfile(Path::new("zip::./openzt.ztd"), palette_file_name, palette_ztfile)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use indexmap::IndexMap;

    /// Helper function to create a minimal IconDefinition for testing
    fn create_test_icon_def() -> mods::IconDefinition {
        mods::IconDefinition::new_test("test".to_string(), "test/icon".to_string(), "test/icon.pal".to_string())
    }

    /// Helper function to create a minimal Patch for testing
    fn create_test_patch() -> mods::Patch {
        mods::Patch::Delete(mods::DeletePatch {
            target: "test.ai".to_string(),
            condition: None,
        })
    }

    #[test]
    fn test_classify_nopatch_file() {
        let mut habitats = HashMap::new();
        habitats.insert("savanna".to_string(), create_test_icon_def());

        let mod_def = mods::ModDefinition::new_test(Some(habitats), None, None, None, None, None);

        assert_eq!(classify_def_file(&mod_def), DefFileCategory::NoPatch);
    }

    #[test]
    fn test_classify_mixed_file() {
        let mut habitats = HashMap::new();
        habitats.insert("savanna".to_string(), create_test_icon_def());

        let mut patches = IndexMap::new();
        patches.insert("patch1".to_string(), create_test_patch());

        let mod_def = mods::ModDefinition::new_test(Some(habitats), None, None, None, None, Some(patches));

        assert_eq!(classify_def_file(&mod_def), DefFileCategory::Mixed);
    }

    #[test]
    fn test_classify_patchonly_file() {
        let mut patches = IndexMap::new();
        patches.insert("patch1".to_string(), create_test_patch());

        let mod_def = mods::ModDefinition::new_test(None, None, None, None, None, Some(patches));

        assert_eq!(classify_def_file(&mod_def), DefFileCategory::PatchOnly);
    }

    #[test]
    fn test_classify_empty_file() {
        let mod_def = mods::ModDefinition::new_test(None, None, None, None, None, None);

        // Empty file is treated as NoPatch
        assert_eq!(classify_def_file(&mod_def), DefFileCategory::NoPatch);
    }

    fn declared(toml_text: &str) -> anyhow::Result<Vec<(String, KeyedString)>> {
        declared_strings("m", &toml::from_str::<mods::ModDefinition>(toml_text).unwrap())
    }

    #[test]
    fn test_declared_strings() {
        let declared = declared("[strings]\ngreeting = \"Hello\"\n[strings.red-panda]\nvalue = \"Red Panda\"\nthe = \"the Red Panda\"\nlong = \"Shy.\"\ntip = \"Tip\"").unwrap();
        let panda = KeyedString { article: Some("the Red Panda".into()), long: Some("Shy.".into()), ..KeyedString::of_mod("m", "Red Panda") };
        assert_eq!(
            declared,
            [
                ("m:greeting".to_string(), KeyedString::of_mod("m", "Hello")),
                ("m:red-panda.tip".to_string(), KeyedString::of_mod("m", "Tip")),
                ("m:red-panda".to_string(), panda),
            ]
        );
    }

    #[test]
    fn test_declared_previous_id_belongs_to_the_string_itself() {
        let declared = declared("[strings.rock]\nvalue = \"Rock\"\nprevious_id = 5500\ntip = \"Tip\"").unwrap();
        let rock = KeyedString { previous_id: Some(5500), ..KeyedString::of_mod("m", "Rock") };
        assert_eq!(declared, [("m:rock.tip".to_string(), KeyedString::of_mod("m", "Tip")), ("m:rock".to_string(), rock)]);
    }

    #[test]
    fn test_display_texts() {
        let icon = "icon_path = \"i\"\nicon_palette_path = \"p\"";
        let mod_def: mods::ModDefinition = toml::from_str(&format!(
            "[habitats.b]\nname = \"B\"\n{icon}\n[habitats.a]\nname = \"@a\"\n{icon}\n[locations.c]\nname = \"C\"\n{icon}\n[strings]\nplain = \"D\"\n[strings.full]\nvalue = \"@e\"\nlong = \"F\"\nprevious_id = 5"
        ))
        .unwrap();
        let texts = [("habitats.a.name", "@a"), ("habitats.b.name", "B"), ("locations.c.name", "C"), ("strings.plain", "D"), ("strings.full.value", "@e"), ("strings.full.long", "F")];
        assert_eq!(display_texts(&mod_def), texts.map(|(field, text)| (field.to_string(), text)));
    }

    #[test]
    fn test_declared_strings_rejects_bad_declarations() {
        for bad in [
            "[strings]\n9lives = \"x\"",
            "[strings]\n\"a.b\" = \"x\"",
            "[strings.name]\nthe = \"x\"",
            "[strings.name]\nvalue = \"x\"\n\"a b\" = \"y\"",
            "[strings.name]\nvalue = \"x\"\ntip = 5",
            "[strings.name]\nvalue = \"x\"\nprevious_id = \"5500\"",
            "[strings.name]\nvalue = \"x\"\nprevious_id = 0",
            "[strings.name]\nvalue = \"x\"\nprevious_id = -1",
        ] {
            assert!(declared(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn test_classify_empty_patches_collection() {
        let patches = IndexMap::new(); // Empty but present

        let mod_def = mods::ModDefinition::new_test(None, None, None, None, None, Some(patches));

        // Empty patches collection should not count as "has patches"
        assert_eq!(classify_def_file(&mod_def), DefFileCategory::NoPatch);
    }

    #[test]
    fn test_case_insensitive_sorting() {
        let mut files = vec![
            "defs/ZEBRA.toml".to_string(),
            "defs/animal.toml".to_string(),
            "defs/Elephant.toml".to_string(),
            "defs/bear.toml".to_string(),
        ];

        files.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));

        assert_eq!(files, vec!["defs/animal.toml", "defs/bear.toml", "defs/Elephant.toml", "defs/ZEBRA.toml",]);
    }
}
