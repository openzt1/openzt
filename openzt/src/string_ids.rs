//! Allocated string IDs: a key (see [`string_key`]) gets the ID its hash picks in the space content leaves free. The
//! rules and the `id + N` derivations behind them are in `docs/string-id-fields.md`.

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

use tracing::{error, info, warn};
use windows::Win32::{Foundation::HMODULE, System::LibraryLoader::GetModuleFileNameW};

use crate::{
    dll_dependencies::language_dll_paths,
    encoding_utils::decode_game_text,
    localisation::{self, Reference},
    lua_fn,
    resource_manager::lazyresourcemap::{get_file, get_file_names},
    string_registry::{load_strings_from_pe, override_string_ids, GLOBAL_BFAPP},
    util::get_from_memory,
    ztscenerytype_config::user_type_names,
};

/// Vanilla reads an ID of this or more as the long-help variant of the ID this much lower.
const ID_LIMIT: u32 = 30000;
/// Added for long help and for the feminine variant of a message.
const LONG_ID_OFFSET: u32 = 30000;
const USER_TYPE_IDS: RangeInclusive<u32> = 19000..=21999;
/// `getAnimalUnhappyWithSceneryString` (`0x00616c3e`) loads a scenery type's name ID plus this.
const ARTICLE_NAME_OFFSET: u32 = 55000;
/// Two IDs this far apart can't both be allocated: the long help of the higher is the article name of the lower.
const ARTICLE_LONG_GAP: u32 = ARTICLE_NAME_OFFSET - LONG_ID_OFFSET;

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

/// Config keys whose value is the content's own ID. A show trick's is `id`, in its `[.../tricks/...]` section.
const OWN_ID_KEYS: [&str; 4] = ["cNameID", "cHelpID", "nameID", "name"];

/// The config keys whose `@` reference may name a Fluent message rather than a declared string.
const MESSAGE_ID_KEYS: [&str; 2] = ["cNameID", "cHelpID"];

pub(crate) fn is_message_id_key(key: &str) -> bool {
    MESSAGE_ID_KEYS.iter().any(|id_key| key.eq_ignore_ascii_case(id_key))
}

/// The key and value of a config line, comments and section headers aside.
fn config_entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with([';', '#', ':', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.split([';', '#']).next().unwrap_or_default().trim()))
}

/// Each `@` reference `config` writes to a key that may name a message, with that key.
pub(crate) fn message_references(config: &str) -> impl Iterator<Item = (&str, &str)> {
    config
        .lines()
        .filter_map(config_entry)
        .filter(|(key, value)| is_message_id_key(key) && value.starts_with('@'))
        .map(|(key, value)| (key, value.split_whitespace().next().unwrap_or_default()))
}

/// Whether the config is a food type's, whose name `ZTFood::createName` uses as a format.
fn is_food_config(config: &str) -> bool {
    config.lines().filter_map(config_entry).any(|(key, value)| key.eq_ignore_ascii_case("cFood") && value == "1")
}

/// The key a reference written in `mod_id` names.
fn reference_key(mod_id: &str, reference: &Reference) -> String {
    string_key(reference.mod_id.unwrap_or(mod_id), reference.message, reference.attribute)
}

/// The key a `cNameID` or `cHelpID` reference in `mod_id` names, and the string serving the message it stands for if no
/// `[strings]` entry has that key. `None` if it can't name one: `the` and `long` have no ID of their own.
pub(crate) fn referenced_message(mod_id: &str, reference: &str) -> Option<(String, KeyedString)> {
    let parsed = Reference::parse(reference)?;
    if matches!(parsed.attribute, Some("the" | "long")) {
        return None;
    }
    Some((reference_key(mod_id, &parsed), KeyedString { referenced: true, ..KeyedString::of_mod(mod_id, reference) }))
}

/// Adds the IDs the content a config defines goes by, which no [`KeyedString::previous_id`] may take over.
fn add_held_ids(config: &str, held: &mut HashSet<u32>) {
    let mut in_trick = false;
    for line in config.lines().map(str::trim).filter(|line| !line.starts_with([';', '#', ':'])) {
        if line.starts_with('[') {
            in_trick = line.to_ascii_lowercase().replace('\\', "/").contains("/tricks/");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if OWN_ID_KEYS.iter().any(|own| key.eq_ignore_ascii_case(own)) || (in_trick && key.eq_ignore_ascii_case("id")) {
            held.extend(value.split([';', '#']).next().and_then(|value| value.trim().parse::<u32>().ok()));
        }
    }
}

/// Adds every whole number in a config, comment lines excluded: which keys hold string IDs isn't known for every
/// config, so every number counts as used.
pub(crate) fn add_config_numbers(text: &str, used: &mut HashSet<u32>) {
    for line in text.lines().filter(|line| !line.trim_start().starts_with([';', '#', ':'])) {
        used.extend(line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter_map(|word| word.parse::<u32>().ok()));
    }
}

pub(crate) fn is_config(file_name: &str) -> bool {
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
    pub unreadable_tables: usize,
    pub configs: usize,
    pub unreadable_configs: usize,
}

impl fmt::Display for FreeIdReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "free string ids: {} ({} also free at +{ARTICLE_NAME_OFFSET}); zoo.exe strings {}, language DLLs {} with {} strings, {} unreadable tables, configs {} ({} unreadable)",
            self.free.len(), self.allocatable.len(), self.exe_strings, self.dll_files, self.dll_strings, self.unreadable_tables, self.configs, self.unreadable_configs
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

/// Adds the IDs of each table in `paths` that `load` reads, and returns how many tables and strings that was. One that
/// can't be read is logged and skipped.
fn add_table_ids(paths: &[PathBuf], used: &mut HashSet<u32>, load: impl Fn(&Path) -> Result<Vec<(u32, String)>, String>) -> (usize, usize) {
    let (mut tables, mut strings) = (0, 0);
    for path in paths {
        match load(path) {
            Ok(table) => {
                tables += 1;
                strings += table.len();
                used.extend(table.into_iter().map(|(id, _)| id));
            }
            Err(e) => warn!("Failed to read the string table of {}: {e}", path.display()),
        }
    }
    (tables, strings)
}

/// Every ID in use by a string table (`zoo.exe`, the language DLLs and `BFApp`'s modules) or by an OpenZT override.
/// Reads game memory, so call it on the game thread once the language DLLs are loaded.
fn string_table_ids(report: &mut FreeIdReport) -> HashSet<u32> {
    let mut used: HashSet<u32> = override_string_ids().into_iter().collect();
    let load = |path: &Path| load_strings_from_pe(path).map(|table| table.strings);

    match std::env::current_exe() {
        Ok(exe) => {
            let (tables, strings) = add_table_ids(&[exe], &mut used, load);
            report.exe_strings = strings;
            report.unreadable_tables += 1 - tables;
        }
        Err(e) => {
            warn!("No executable path to read strings from: {e}");
            report.unreadable_tables += 1;
        }
    }

    let mut dlls: Vec<PathBuf> = language_dll_paths().iter().cloned().chain(app_string_modules()).collect();
    for path in &mut dlls {
        *path = PathBuf::from(path.to_string_lossy().to_lowercase());
    }
    dlls.sort();
    dlls.dedup();
    let (tables, strings) = add_table_ids(&dlls, &mut used, load);
    report.dll_files = tables;
    report.dll_strings = strings;
    report.unreadable_tables += dlls.len() - tables;
    used
}

/// [`string_table_ids`] without the counts, for the pre-pass.
pub(crate) fn used_string_table_ids() -> HashSet<u32> {
    string_table_ids(&mut FreeIdReport::default())
}

fn add_loaded_config_numbers(report: &mut FreeIdReport, used: &mut HashSet<u32>) {
    for file_name in get_file_names().into_iter().filter(|name| is_config(name)) {
        match get_file(&file_name) {
            Some((_, data)) => {
                report.configs += 1;
                add_config_numbers(&decode_game_text(&data), used);
            }
            None => {
                warn!("Free string id count: could not read {file_name}");
                report.unreadable_configs += 1;
            }
        }
    }
}

/// Numbers in the loaded configs, ascending, that are neither allocated IDs nor counted as used: the pre-pass missed
/// them.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn unscanned_config_numbers() -> Vec<u32> {
    let mut loaded = HashSet::new();
    add_loaded_config_numbers(&mut FreeIdReport::default(), &mut loaded);
    let allocations = ALLOCATIONS.lock().unwrap();
    let mut missed: Vec<u32> = loaded.into_iter().filter(|&id| !allocations.used.contains(&id) && allocations.lookup(id).is_none()).collect();
    missed.sort_unstable();
    missed
}

/// Counts the free IDs against the game's string tables and every loaded config. Reads game memory, so call it on the
/// game thread once the language DLLs and resources are loaded.
pub(crate) fn measure() -> FreeIdReport {
    let mut report = FreeIdReport::default();
    let mut used = string_table_ids(&mut report);
    add_loaded_config_numbers(&mut report, &mut used);

    report.free = (0..ID_LIMIT).filter(|&id| is_free(id, &used)).collect();
    report.allocatable = report.free.iter().copied().filter(|&id| is_article_name_free(id, &used)).collect();
    info!("{report}");
    report
}

/// The text a key names. `article` is served at `id + 55000` (a scenery name with its article) and `long` at
/// `id + 30000` (long help); both fall back to `value`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KeyedString {
    pub value: String,
    pub article: Option<String>,
    pub long: Option<String>,
    /// The number saves know the string by from before it had a key: a DLL's or a hand-picked one.
    pub previous_id: Option<u32>,
    /// The mod whose Fluent messages the texts may refer to with `@`.
    pub owner: Option<String>,
    /// Declared by a `cNameID` or `cHelpID` reference to a message, not by `[strings]`.
    pub referenced: bool,
}

impl KeyedString {
    pub(crate) fn plain(value: impl Into<String>) -> Self {
        Self { value: value.into(), ..Self::default() }
    }

    pub(crate) fn of_mod(mod_id: &str, value: impl Into<String>) -> Self {
        Self { owner: Some(mod_id.to_string()), ..Self::plain(value) }
    }
}

/// The text an allocated or derived ID stands for, as declared.
#[derive(Debug, PartialEq, Eq)]
struct Served<'a> {
    text: &'a str,
    owner: Option<&'a str>,
    /// The message attribute a reference serves here in place of its value, if the message has it.
    variant: Option<&'static str>,
}

// Keys hold no locale or displayed text (expansion names excepted: the name is their identity), so neither do IDs.

/// The key of a string a mod declares, or of one of its attributes.
pub(crate) fn string_key(mod_id: &str, name: &str, attribute: Option<&str>) -> String {
    match attribute {
        Some(attribute) => format!("{mod_id}:{name}.{attribute}"),
        None => format!("{mod_id}:{name}"),
    }
}

// A `/` can't appear in a declared name, so the keys below never clash with a mod's strings.

pub(crate) fn habitat_key(mod_id: &str, name: &str) -> String {
    format!("{mod_id}:habitat/{name}")
}

pub(crate) fn location_key(mod_id: &str, name: &str) -> String {
    format!("{mod_id}:location/{name}")
}

pub(crate) fn expansion_key(name: &str) -> String {
    format!("openzt:expansion/{name}")
}

/// 64-bit FNV-1a. Zoos save the IDs, so this must never change.
fn key_hash(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Test builds launched with `OPENZT_SHUFFLE_IDS` set give keys and user-content types other IDs than a normal launch, as
/// another mod set would.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn shuffle_ids() -> bool {
    std::env::var_os("OPENZT_SHUFFLE_IDS").is_some()
}

/// What a key's probe starts from.
fn probe_seed(key: &str) -> Cow<'_, str> {
    #[cfg(feature = "reimplementation-tests")]
    if shuffle_ids() {
        return format!("{key}\u{1}shuffled").into();
    }
    key.into()
}

#[derive(Debug, Default)]
struct Allocations {
    /// Numbers content already uses.
    used: HashSet<u32>,
    ids: BTreeMap<String, u32>,
    strings: HashMap<u32, KeyedString>,
    /// IDs standing for content that is missing.
    reserved: HashSet<u32>,
    /// The IDs in the string tables.
    tables: HashSet<u32>,
    /// Declared previous IDs and the key each names now, `None` if two keys claim one. None of them is allocated.
    previous: BTreeMap<u32, Option<String>>,
}

impl Allocations {
    fn new(used: HashSet<u32>) -> Self {
        Self { used, ..Self::default() }
    }

    fn can_take(&self, id: u32) -> bool {
        let taken = |other: u32| self.strings.contains_key(&other) || self.reserved.contains(&other);
        is_free(id, &self.used)
            && is_article_name_free(id, &self.used)
            && !taken(id)
            && !self.previous.contains_key(&id)
            && !taken(id + ARTICLE_LONG_GAP)
            && !id.checked_sub(ARTICLE_LONG_GAP).is_some_and(taken)
    }

    /// The key's ID, probing forward from its hash for a new key. An existing key keeps its text. `None` if nothing is free.
    fn register(&mut self, key: &str, string: KeyedString) -> Option<u32> {
        if let Some(previous) = string.previous_id {
            self.claim(previous, key);
        }
        if let Some(&id) = self.ids.get(key) {
            if self.strings.get(&id) != Some(&string) {
                warn!("String key '{key}' is declared twice with different text; keeping the first");
            }
            return Some(id);
        }
        let id = self.probe(key, |_| true)?;
        info!("Allocated string ID {id} to '{key}'");
        self.ids.insert(key.to_string(), id);
        self.strings.insert(id, string);
        Some(id)
    }

    fn claim(&mut self, previous: u32, key: &str) {
        let claimed = self.previous.entry(previous).or_insert_with(|| Some(key.to_string()));
        if let Some(other) = claimed.as_deref().filter(|&other| other != key) {
            error!("'{other}' and '{key}' both declare previous_id {previous}, so saves can't be migrated from it");
            *claimed = None;
        }
    }

    /// Each previous ID with the ID its key has now, leaving out those something loaded goes by.
    fn aliases(&self, held: &HashSet<u32>) -> BTreeMap<u32, u32> {
        self.previous
            .iter()
            .filter_map(|(&previous, key)| {
                let key = key.as_ref()?;
                let id = *self.ids.get(key)?;
                if held.contains(&previous) || self.tables.contains(&previous) || self.strings.contains_key(&previous) {
                    info!("previous_id {previous} of '{key}' is still in use, so saves keep it");
                    return None;
                }
                Some((previous, id))
            })
            .collect()
    }

    /// The first ID from the key's hash, wrapping, that can be taken and is `wanted`.
    fn probe(&self, key: &str, wanted: impl Fn(u32) -> bool) -> Option<u32> {
        let slots = ID_LIMIT - 1;
        let start = (key_hash(&probe_seed(key)) % u64::from(slots)) as u32;
        (0..slots).map(|step| 1 + (start + step) % slots).find(|&id| self.can_take(id) && wanted(id))
    }

    /// Takes an ID for a missing key, which serves no string and is never allocated: `saved`, the one its save used,
    /// if that meets the rules, else one outside `avoid`.
    fn reserve(&mut self, key: &str, saved: u32, avoid: &HashSet<u32>) -> Option<u32> {
        let id = if self.can_take(saved) { saved } else { self.probe(key, |id| !avoid.contains(&id))? };
        self.reserved.insert(id);
        Some(id)
    }

    /// The string served for `id`: an allocated ID's text, its long help, or its article name.
    fn lookup(&self, id: u32) -> Option<Served<'_>> {
        fn served<'a>(string: &'a KeyedString, text: &'a str, variant: Option<&'static str>) -> Served<'a> {
            Served { text, owner: string.owner.as_deref(), variant }
        }
        if let Some(string) = self.strings.get(&id) {
            return Some(served(string, &string.value, None));
        }
        if let Some(string) = id.checked_sub(LONG_ID_OFFSET).and_then(|base| self.strings.get(&base)) {
            return Some(match &string.long {
                Some(long) => served(string, long, None),
                None => served(string, &string.value, Some("long")),
            });
        }
        let string = self.strings.get(&id.checked_sub(ARTICLE_NAME_OFFSET)?)?;
        Some(match &string.article {
            Some(article) => served(string, article, None),
            None => served(string, &string.value, Some("the")),
        })
    }

    /// Allocates the declared keys in sorted order, so the result doesn't depend on the order they were found in.
    fn with_declared(used: HashSet<u32>, declared: BTreeMap<String, KeyedString>) -> Self {
        let mut allocations = Self::new(used);
        // Before any key is allocated, so that none lands on one.
        for (key, string) in &declared {
            if let Some(previous) = string.previous_id {
                allocations.claim(previous, key);
            }
        }
        for (key, string) in declared {
            if allocations.register(&key, string).is_none() {
                error!("No free string ID for '{key}'");
            }
        }
        allocations
    }
}

static ALLOCATIONS: LazyLock<Mutex<Allocations>> = LazyLock::new(Mutex::default);

/// Replaces the table: the IDs in the string tables and the numbers content uses, then an ID for every declared key.
pub(crate) fn prepare(tables: HashSet<u32>, used: HashSet<u32>, declared: BTreeMap<String, KeyedString>) {
    let mut allocations = Allocations::with_declared(used, declared);
    allocations.tables = tables;
    *ALLOCATIONS.lock().unwrap() = allocations;
}

/// The key's ID, allocating one from what is left for a key [`prepare`] didn't know.
pub(crate) fn register(key: &str, string: KeyedString) -> Option<u32> {
    let id = ALLOCATIONS.lock().unwrap().register(key, string);
    if id.is_none() {
        error!("No free string ID for '{key}'");
    }
    id
}

/// [`Allocations::reserve`] on the game's table.
pub(crate) fn reserve_stand_in(key: &str, saved: u32, avoid: &HashSet<u32>) -> Option<u32> {
    ALLOCATIONS.lock().unwrap().reserve(key, saved, avoid)
}

/// The new ID of each previous ID that saves may hold and nothing loaded goes by. Reads the loaded configs, so call it
/// once loading has finished.
pub(crate) fn alias_remapping() -> BTreeMap<u32, u32> {
    if ALLOCATIONS.lock().unwrap().previous.is_empty() {
        return BTreeMap::new();
    }
    let mut held: HashSet<u32> = override_string_ids().into_iter().chain(user_type_names().into_keys()).collect();
    for file_name in get_file_names().into_iter().filter(|name| is_config(name)) {
        if let Some((_, data)) = get_file(&file_name) {
            add_held_ids(&decode_game_text(&data), &mut held);
        }
    }
    ALLOCATIONS.lock().unwrap().aliases(&held)
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn forget_previous_ids(previous: &[u32]) {
    let mut allocations = ALLOCATIONS.lock().unwrap();
    for id in previous {
        allocations.previous.remove(id);
    }
}

/// Moves keys to other IDs (`None` removes one) without touching the strings served, as a different mod set would, for
/// the trailer tests.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn reassign(keys: &[(&str, Option<u32>)]) {
    let mut allocations = ALLOCATIONS.lock().unwrap();
    for &(key, id) in keys {
        match id {
            Some(id) => allocations.ids.insert(key.to_string(), id),
            None => allocations.ids.remove(key),
        };
    }
}

pub(crate) fn id_of(key: &str) -> Option<u32> {
    ALLOCATIONS.lock().unwrap().ids.get(key).copied()
}

/// What the key was declared as.
pub(crate) fn declared(key: &str) -> Option<KeyedString> {
    let allocations = ALLOCATIONS.lock().unwrap();
    allocations.strings.get(allocations.ids.get(key)?).cloned()
}

/// `line` with its `@name` value replaced by the ID `id_of` gives that name. `Err` holds a name without one.
fn resolve_name_reference(line: &[u8], id_of: &impl Fn(&str) -> Option<u32>) -> Option<Result<Vec<u8>, String>> {
    if line.trim_ascii_start().first().is_some_and(|byte| b";#:[".contains(byte)) {
        return None;
    }
    let equals = line.iter().position(|&byte| byte == b'=')?;
    let at = equals + 1 + line[equals + 1..].iter().position(|byte| !byte.is_ascii_whitespace())?;
    if line[at] != b'@' {
        return None;
    }
    let end = line[at..].iter().position(|&byte| byte.is_ascii_whitespace() || byte == b';' || byte == b'#').map_or(line.len(), |length| at + length);
    let name = String::from_utf8_lossy(&line[at + 1..end]);
    Some(match id_of(&name) {
        Some(id) => Ok([&line[..at], id.to_string().as_bytes(), &line[end..]].concat()),
        None => Err(name.into_owned()),
    })
}

/// `config` with every resolvable reference replaced (`None` if there was none) and the names that had no ID. Works on
/// bytes so the file keeps its encoding.
fn resolve_config(config: &[u8], id_of: impl Fn(&str) -> Option<u32>) -> (Option<Vec<u8>>, Vec<String>) {
    let (mut resolved, mut unresolved, mut changed) = (Vec::with_capacity(config.len()), Vec::new(), false);
    for line in config.split_inclusive(|&byte| byte == b'\n') {
        match resolve_name_reference(line, &id_of) {
            Some(Ok(replaced)) => {
                changed = true;
                resolved.extend(replaced);
                continue;
            }
            Some(Err(name)) => unresolved.push(name),
            None => {}
        }
        resolved.extend_from_slice(line);
    }
    (changed.then_some(resolved), unresolved)
}

/// The config of a mod with each `key = @name` value replaced by the ID allocated to that name, or `None` if nothing
/// changed. A name without an ID is logged and left as written. A food type's name is checked as the format it is.
pub(crate) fn resolve_name_references(mod_id: &str, file_name: &str, config: &[u8]) -> Option<Vec<u8>> {
    let id_of_name = |name: &str| id_of(&reference_key(mod_id, &Reference::parse(&format!("@{name}"))?));
    let (resolved, unresolved) = resolve_config(config, id_of_name);
    for name in unresolved {
        error!("{file_name} of mod {mod_id}: '@{name}' is not a string the mod declares, or a message in cNameID or cHelpID");
    }
    if resolved.is_some() {
        require_food_name_format(mod_id, &decode_game_text(config));
    }
    resolved
}

fn require_food_name_format(mod_id: &str, config: &str) {
    if !is_food_config(config) {
        return;
    }
    for (_, reference) in message_references(config).filter(|(key, _)| key.eq_ignore_ascii_case("cNameID")) {
        let Some(declared) = Reference::parse(reference).and_then(|parsed| declared(&reference_key(mod_id, &parsed))) else {
            continue;
        };
        if let Some(owner) = declared.owner.filter(|_| declared.value.starts_with('@')) {
            localisation::game::require_food_name(&owner, &declared.value);
        }
    }
}

/// What an ID is served from: its declared text, the mod whose messages it may refer to and the variant read.
fn served(id: u32) -> Option<(String, Option<String>, Option<&'static str>)> {
    let allocations = ALLOCATIONS.lock().unwrap();
    let served = allocations.lookup(id)?;
    Some((served.text.to_string(), served.owner.map(str::to_string), served.variant))
}

/// The string for `id`, with a reference to a mod's message resolved in the game's language.
pub(crate) fn lookup(id: u32) -> Option<String> {
    let (text, owner, variant) = served(id)?;
    Some(match owner {
        Some(mod_id) if text.starts_with('@') => localisation::game::resolve(&mod_id, &text, variant),
        _ => text,
    })
}

/// The key whose text, long help or article name `id` serves, `None` if it is not a string allocated to a key.
pub(crate) fn key_of(id: u32) -> Option<String> {
    let allocations = ALLOCATIONS.lock().unwrap();
    allocations.lookup(id)?;
    let serves = |base: u32| [0, LONG_ID_OFFSET, ARTICLE_NAME_OFFSET].iter().any(|offset| base + offset == id);
    allocations.ids.iter().find(|&(_, &base)| serves(base)).map(|(key, _)| key.clone())
}

/// The mod, reference and variant of an ID that stands for a Fluent message.
pub(crate) fn message_of(id: u32) -> Option<(String, String, Option<&'static str>)> {
    let (text, owner, variant) = served(id)?;
    owner.filter(|_| text.starts_with('@')).map(|mod_id| (mod_id, text, variant))
}

/// Every allocated key and its ID, in key order.
pub(crate) fn allocations() -> Vec<(String, u32)> {
    ALLOCATIONS.lock().unwrap().ids.iter().map(|(key, &id)| (key.clone(), id)).collect()
}

pub fn init() {
    lua_fn!("count_free_string_ids", "Count the string IDs free for allocation", "count_free_string_ids()", || {
        Ok(measure().to_string())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(allocations: &Allocations, id: u32) -> Option<&str> {
        allocations.lookup(id).map(|served| served.text)
    }

    fn home(key: &str) -> u32 {
        1 + (key_hash(key) % u64::from(ID_LIMIT - 1)) as u32
    }

    /// The first two keys `k0`, `k1`, ... whose hashes pick the same ID, in sorted order.
    fn colliding_keys() -> (String, String) {
        let mut homes = HashMap::new();
        for index in 0.. {
            let key = format!("k{index}");
            if !Allocations::default().can_take(home(&key)) {
                continue;
            }
            if let Some(other) = homes.insert(home(&key), key.clone()) {
                return if other < key { (other, key) } else { (key, other) };
            }
        }
        unreachable!()
    }

    #[test]
    fn an_unreadable_string_table_is_skipped_and_the_rest_kept() {
        let paths = ["a.dll", "bad.dll", "c.dll"].map(PathBuf::from);
        let load = |path: &Path| match path.to_str() {
            Some("a.dll") => Ok(vec![(1, "one".to_string()), (2, "two".to_string())]),
            Some("c.dll") => Ok(vec![(3, "three".to_string())]),
            _ => Err("not a PE file".to_string()),
        };
        let mut used = HashSet::from([9]);
        assert_eq!(add_table_ids(&paths, &mut used, load), (2, 3));
        assert_eq!(used, HashSet::from([1, 2, 3, 9]));
    }

    #[test]
    fn key_hash_is_fnv1a() {
        assert_eq!(key_hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(key_hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn colliding_keys_probe_in_sorted_order_whatever_the_input_order() {
        let (first, second) = colliding_keys();
        let declared = |keys: [&str; 2]| keys.iter().map(|&key| (key.to_string(), KeyedString::plain(key))).collect::<BTreeMap<_, _>>();
        let one = Allocations::with_declared(HashSet::new(), declared([&first, &second]));
        let other = Allocations::with_declared(HashSet::new(), declared([&second, &first]));
        assert_eq!(one.ids, other.ids);
        assert_eq!(one.ids[&first], home(&first));
        assert!(one.ids[&second] != home(&second));
    }

    #[test]
    fn a_used_home_probes_forward_and_wraps() {
        let start = home("mod:name");
        let id = Allocations::new(HashSet::from([start])).register("mod:name", KeyedString::plain("x")).unwrap();
        assert!(id != start);
        let everything_from_home: HashSet<u32> = (start..ID_LIMIT).collect();
        let wrapped = Allocations::new(everything_from_home).register("mod:name", KeyedString::plain("x")).unwrap();
        assert!(wrapped < start, "{wrapped} should have wrapped below {start}");
    }

    #[test]
    fn installing_content_only_moves_colliding_keys() {
        let declared: BTreeMap<String, KeyedString> = (0..200).map(|index| (format!("mod:s{index}"), KeyedString::default())).collect();
        let before = Allocations::with_declared(HashSet::new(), declared.clone());
        let taken = before.ids["mod:s7"];
        let after = Allocations::with_declared(HashSet::from([taken]), declared);
        let moved: Vec<&String> = before.ids.iter().filter(|(key, id)| after.ids[*key] != **id).map(|(key, _)| key).collect();
        assert!(moved.contains(&&"mod:s7".to_string()));
        assert!(moved.len() < 3, "{moved:?}");
    }

    #[test]
    fn an_exhausted_space_allocates_nothing() {
        let used: HashSet<u32> = (0..ID_LIMIT).collect();
        assert_eq!(Allocations::new(used).register("mod:name", KeyedString::default()), None);
    }

    #[test]
    fn no_id_is_another_ids_article_name() {
        let mut allocations = Allocations::default();
        allocations.strings.insert(100, KeyedString::default());
        assert!(!allocations.can_take(100 + ARTICLE_LONG_GAP));
        allocations.strings.insert(29000, KeyedString::default());
        assert!(!allocations.can_take(29000 - ARTICLE_LONG_GAP));
        assert!(allocations.can_take(101));
    }

    #[test]
    fn a_stand_in_is_the_saved_id_if_free_and_is_never_allocated() {
        let saved = home("mod:gone");
        let mut allocations = Allocations::default();
        assert_eq!(allocations.reserve("mod:gone", saved, &HashSet::from([saved])), Some(saved));
        assert!(!allocations.can_take(saved));

        // Taken or outside the rules: probed, outside the save's other IDs.
        let mut allocations = Allocations::new(HashSet::from([saved]));
        let other = allocations.probe("mod:gone", |_| true).unwrap();
        for unusable in [saved, 19000] {
            let id = allocations.reserve("mod:gone", unusable, &HashSet::from([unusable, other])).unwrap();
            assert!(id != unusable && id != other && !allocations.can_take(id), "{id}");
            allocations.reserved.clear();
        }
    }

    #[test]
    fn derived_ids_serve_the_attribute_or_the_text() {
        let mut allocations = Allocations::default();
        let full = KeyedString { article: Some("the Rock".into()), long: Some("A rock.".into()), ..KeyedString::plain("Rock") };
        let id = allocations.register("mod:rock", full).unwrap();
        let plain = allocations.register("mod:tree", KeyedString::plain("Tree")).unwrap();
        assert_eq!(text(&allocations, id), Some("Rock"));
        assert_eq!(text(&allocations, id + 30000), Some("A rock."));
        assert_eq!(text(&allocations, id + 55000), Some("the Rock"));
        assert_eq!(text(&allocations, plain + 30000), Some("Tree"));
        assert_eq!(text(&allocations, plain + 55000), Some("Tree"));
        assert_eq!(text(&allocations, id + 1), None);
    }

    #[test]
    fn a_missing_long_text_asks_a_reference_for_its_long_attribute() {
        let mut allocations = Allocations::default();
        let plain = allocations.register("mod:a", KeyedString::of_mod("mod", "@a")).unwrap();
        let declared = KeyedString { long: Some("@b.help".into()), ..KeyedString::of_mod("mod", "@b") };
        let long = allocations.register("mod:b", declared).unwrap();
        let served = |text, variant| Some(Served { text, owner: Some("mod"), variant });
        assert_eq!(allocations.lookup(plain), served("@a", None));
        assert_eq!(allocations.lookup(plain + 30000), served("@a", Some("long")));
        assert_eq!(allocations.lookup(plain + 55000), served("@a", Some("the")));
        assert_eq!(allocations.lookup(long + 30000), served("@b.help", None));
    }

    #[test]
    fn a_key_keeps_its_id_and_text() {
        let mut allocations = Allocations::default();
        let id = allocations.register("mod:name", KeyedString::plain("first")).unwrap();
        assert_eq!(allocations.register("mod:name", KeyedString::plain("second")), Some(id));
        assert_eq!(text(&allocations, id), Some("first"));
    }

    #[test]
    fn keys_of_different_kinds_differ() {
        let keys = [string_key("m", "x", None), string_key("m", "x", Some("y")), habitat_key("m", "x"), location_key("m", "x"), expansion_key("x")];
        assert_eq!(keys, ["m:x", "m:x.y", "m:habitat/x", "m:location/x", "openzt:expansion/x"]);
    }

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
    fn previous_ids_are_never_allocated_and_name_their_key() {
        let previous = home("mod:other");
        let renamed = KeyedString { previous_id: Some(previous), ..KeyedString::plain("x") };
        let declared = BTreeMap::from([("mod:other".to_string(), KeyedString::plain("y")), ("mod:renamed".to_string(), renamed)]);
        let allocations = Allocations::with_declared(HashSet::new(), declared);
        assert!(allocations.ids["mod:other"] != previous);
        assert_eq!(allocations.aliases(&HashSet::new()), BTreeMap::from([(previous, allocations.ids["mod:renamed"])]));
    }

    #[test]
    fn a_previous_id_still_in_use_or_claimed_twice_is_not_migrated() {
        let with_previous = |previous| KeyedString { previous_id: Some(previous), ..KeyedString::default() };
        let declared = [("m:held", 100), ("m:table", 200), ("m:one", 300), ("m:two", 300), ("m:free", 400)];
        let mut allocations = Allocations::with_declared(HashSet::new(), declared.iter().map(|&(key, id)| (key.to_string(), with_previous(id))).collect());
        allocations.tables = HashSet::from([200]);
        assert_eq!(allocations.aliases(&HashSet::from([100])), BTreeMap::from([(400, allocations.ids["m:free"])]));
        // Declared again after allocation, as loading does.
        allocations.register("m:one", with_previous(300));
        assert!(!allocations.aliases(&HashSet::new()).contains_key(&300));
    }

    #[test]
    fn held_ids_are_those_content_goes_by() {
        let mut held = HashSet::new();
        add_held_ids(
            "[animals]\r\ncNameID = 1 ; c\r\ncPrey = 2\r\n;cNameID = 3\r\nnameID=4\r\nid = 5\r\n[m/tricks/ring]\r\nid=6\r\nname=ring\r\nbuilding=7\r\n[m/other]\r\nid=8",
            &mut held,
        );
        assert_eq!(held, HashSet::from([1, 4, 6]));
    }

    #[test]
    fn name_references_are_replaced_in_any_key() {
        let ids = |name: &str| (name == "rock").then_some(123).or((name == "rock.tip").then_some(45));
        let config = b"[Characteristics/Integers]\r\ncNameID = @rock\r\n cHelpID=@rock.tip ; @rock\r\nv = @rock\r\n;cNameID = @rock\r\n[@rock]\r\nname = caf\xe9";
        let (resolved, unresolved) = resolve_config(config, ids);
        assert_eq!(
            resolved.unwrap(),
            b"[Characteristics/Integers]\r\ncNameID = 123\r\n cHelpID=45 ; @rock\r\nv = 123\r\n;cNameID = @rock\r\n[@rock]\r\nname = caf\xe9"
        );
        assert!(unresolved.is_empty());
    }

    #[test]
    fn unknown_names_and_plain_ids_stay() {
        let (resolved, unresolved) = resolve_config(b"cNameID = @bush\ncHelpID = 9200\ncnameid=@", |_| None);
        assert_eq!(resolved, None);
        assert_eq!(unresolved, ["bush", ""]);
    }

    #[test]
    fn message_references_are_those_of_name_and_help_ids() {
        let config = "[Characteristics/Integers]\r\ncNameID = @rock ; @no\r\n CHELPID=@other.mod:rock.tip\r\ncNameID = 5\r\n;cNameID = @no\r\nnameID = @no\r\n[@no]\r\n";
        assert_eq!(message_references(config).collect::<Vec<_>>(), [("cNameID", "@rock"), ("CHELPID", "@other.mod:rock.tip")]);
    }

    #[test]
    fn a_referenced_message_is_keyed_by_the_mod_and_name_it_points_to() {
        let key = |reference| referenced_message("a.mod", reference).map(|(key, _)| key);
        assert_eq!(key("@rock").as_deref(), Some("a.mod:rock"));
        assert_eq!(key("@rock.tip").as_deref(), Some("a.mod:rock.tip"));
        assert_eq!(key("@b.mod:rock").as_deref(), Some("b.mod:rock"));
        for reference in ["@rock.the", "@rock.long", "@", "@9", "rock"] {
            assert_eq!(key(reference), None, "{reference}");
        }
        let string = referenced_message("a.mod", "@b.mod:rock").unwrap().1;
        assert_eq!(string, KeyedString { referenced: true, ..KeyedString::of_mod("a.mod", "@b.mod:rock") });
    }

    #[test]
    fn food_configs_are_marked_by_c_food() {
        assert!(is_food_config("[Characteristics/Integers]\r\ncFood = 1 ; yes"));
        assert!(!is_food_config("cFood = 0\ncFoodUnits = 1\n;cFood = 1"));
    }

    #[test]
    fn configs_are_picked_by_extension() {
        assert!(is_config("animals/lion.ai"));
        assert!(is_config("ui/XPAC.LYT"));
        assert!(!is_config("animals/lion/m/idle/idle.ani"));
        assert!(!is_config("animals/lion/m/idle/n"));
    }
}
