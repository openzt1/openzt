//! The trailer OpenZT appends to a saved zoo, after the data vanilla reads (`dynamic-string-ids-plan.md`, "Save
//! format"): the keys behind the allocated and user-content IDs the zoo holds, the mod content it uses, its custom
//! expansion, the enabled mods and their saved state (`scripting/saved.rs`). A zoo saved with no mod enabled and with
//! none of the rest gets no trailer. Loading such a save maps each ID to the one its key has now. Any load, trailer or
//! not, also maps the previous IDs mods declare for their keys. The list of mods is only a record: what differs from it
//! is logged.
//!
//! ```text
//! payload | u32 payload length | 8-byte magic
//!
//! format 3 (written and read):
//! payload: u32 format (3)
//!          u32 section count
//!          { [u8; 4] tag, u16 version, u16 flags, u32 length, u32 crc32, [u8; length] bytes }
//!   flags bit 0 (1): required — a build that does not understand the tag or its version refuses the save.
//!   sections (all v1, flags 0, omitted when empty):
//!     "SIDS": u32 count, { u32 id, u8 kind (0 allocated, 1 user type), string key }
//!     "CONT": u32 count, { string type key, u8 kind (0 mod, 1 ztd), string name, [mod only: string version] }
//!     "EXPN": string key
//!     "MODS": u32 count, { string mod id, string version }                       the enabled mods
//!     "SCRP": u32 count, { string mod id, string version, string data,
//!                          u8 has guest cap, [u32 most guests] }                 the mods' saved state
//!             u32 count, { u32 exhibit identity, u32 tile x, u32 tile y }
//!     "CHKS": u32 length, u32 crc32                                              header + world data before trailer
//!     "NAME": u32 entity count, { u32 entity id },
//!             u32 exhibit count, { i32 seed x, i32 seed y }                      non-default entity and exhibit names
//!
//! "CHKS" is written only when a trailer is written anyway and the save stream is readable (opened with `"w+b"`).
//! A save without a trailer, or one truncated so far that its footer is gone, has no checksum or section CRCs to
//! verify and is not detected as damaged before vanilla reads it.
//!
//! format 1 (read only, unsectioned):
//! payload: u32 format (1)
//!          SIDS body, CONT body, u8 has expansion [string key], MODS body, SCRP body
//!
//! string:  u32 length, bytes
//! ```

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    ops::RangeInclusive,
    sync::Mutex,
};

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    msvc_crt::FREAD as READ_BYTES_FROM_FILE,
    standalone::{FSEEK, FTELL},
};
use openzt_detour_macro::detour_mod;
use tracing::{error, info, warn};

use crate::{
    expansions,
    globals::get_module_base,
    missing_content,
    provenance::{self, Source},
    scripting::saved::{self, ModData, SavedState},
    string_ids,
    util::{get_from_memory, low_byte_bool, save_to_memory},
    vanilla_string::c_string_bytes,
    ztscenerytype_config::user_type_names,
};

const FORMAT_1: u32 = 1;
const FORMAT_3: u32 = 3;
const MAGIC: [u8; 8] = *b"OZTTRAIL";
/// The payload length and the magic.
const FOOTER_LENGTH: u32 = 12;
const SEEK_SET: i32 = 0;
const SEEK_END: i32 = 2;
/// The IDs vanilla's counter gives user-content (`.uca`, `.ucs`, `.ucb`) types, in load order.
const USER_TYPE_IDS: RangeInclusive<u32> = 19000..=21999;

/// Section flag bit 0: a build that does not understand the tag or its version must refuse the load.
pub(crate) const FLAG_REQUIRED: u16 = 1;
const SECTION_VERSION_1: u16 = 1;
const TAG_IDS: [u8; 4] = *b"SIDS";
const TAG_CONTENT: [u8; 4] = *b"CONT";
const TAG_EXPANSION: [u8; 4] = *b"EXPN";
const TAG_MODS: [u8; 4] = *b"MODS";
const TAG_SCRIPT_STATE: [u8; 4] = *b"SCRP";
const TAG_CHECKSUM: [u8; 4] = *b"CHKS";
const TAG_CUSTOM_NAMES: [u8; 4] = *b"NAME";
const HASH_CHUNK_SIZE: usize = 16 * 1024;

const APP_RVA: u32 = 0x0023_8148;
const APP_GUARD_RVA: u32 = 0x0023_8154;
const APP_GUARD_INIT_RVA: u32 = 0x0004_1880;
const NAME_SEPARATOR_RVA: u32 = 0x0023_9110;
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
const UNIT_TAG_RVA: u32 = 0x0023_86b0;
const GUEST_TAG_RVA: u32 = 0x0023_8700;
const TYPE_VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const TYPE_VTABLE_NAME_ID: u32 = 0x20;
const TYPE_NUMBERED_NAMES: u32 = 0x5b;
const GUEST_NAME_STRING_ID: u32 = 0x2523;
const HABITAT_NAME_STRING_IDS: [u32; 3] = [0x1840, 0x1841, 0x1842];
const NAME_BUFFER_SIZE: usize = 520;

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Incremental IEEE 802.3 CRC-32 (`0xEDB88320` reflected polynomial).
struct Crc32 {
    state: u32,
}

impl Crc32 {
    fn new() -> Self {
        Self { state: 0xffff_ffff }
    }

    fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.state;
        for &byte in bytes {
            crc = CRC32_TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8);
        }
        self.state = crc;
    }

    fn finish(self) -> u32 {
        !self.state
    }
}

/// Standard IEEE 802.3 CRC-32 (`0xEDB88320` reflected polynomial).
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut hasher = Crc32::new();
    hasher.update(bytes);
    hasher.finish()
}

/// Length and IEEE CRC-32 of everything in the save before the trailer (header included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorldChecksum {
    pub length: u32,
    pub crc32: u32,
}

/// Entity IDs and exhibits (by seed tile) whose saved name is not a default name in the saving language.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct CustomNames {
    pub entities: BTreeSet<u32>,
    pub exhibits: BTreeSet<(i32, i32)>,
}

impl CustomNames {
    pub(crate) fn is_empty(&self) -> bool {
        self.entities.is_empty() && self.exhibits.is_empty()
    }
}

/// Result of reading and verifying a save file's trailer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TrailerRead {
    /// No `OZTTRAIL` footer at the end of the file (vanilla save, or truncated past the footer).
    None,
    /// A valid trailer was decoded and its checksum (if present) matched the bytes before it.
    Valid(Trailer),
    /// A trailer footer was present, but the trailer was unreadable/corrupt or its checksum failed.
    Damaged,
}

/// A format-3 section this build does not understand: an unknown tag or a known tag with a newer version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnknownSection {
    pub tag: [u8; 4],
    pub version: u16,
    pub flags: u16,
    pub data: Vec<u8>,
}

impl UnknownSection {
    pub(crate) fn is_required(&self) -> bool {
        self.flags & FLAG_REQUIRED != 0
    }
}

/// What an ID in the world data stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IdKey {
    /// A key of `string_ids`.
    Allocated(String),
    /// The name vanilla's user-type map gives the ID to.
    User(Vec<u8>),
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Trailer {
    pub ids: BTreeMap<u32, IdKey>,
    /// `class/type/subtype` of each type with an entity in the world that no stock ztd defines.
    pub content: BTreeMap<Vec<u8>, Source>,
    pub expansion: Option<String>,
    /// The version of each enabled mod, by its ID.
    pub mods: BTreeMap<String, String>,
    pub state: SavedState,
    /// Format-3 sections this build doesn't understand, preserved across saves when optional.
    pub unknown_sections: Vec<UnknownSection>,
    /// Optional checksum of everything before the trailer (header included), written when the stream is readable.
    pub checksum: Option<WorldChecksum>,
    /// Non-default entity and exhibit names in the saving language (`NAME` section); `None` when absent.
    pub custom_names: Option<CustomNames>,
}

impl Trailer {
    pub(crate) fn has_records(&self) -> bool {
        !self.ids.is_empty()
            || !self.content.is_empty()
            || self.expansion.is_some()
            || !self.mods.is_empty()
            || self.state != SavedState::default()
            || !self.unknown_sections.is_empty()
            || self.custom_names.as_ref().is_some_and(|names| !names.is_empty())
    }

    pub(crate) fn has_unknown_required(&self) -> bool {
        self.unknown_sections.iter().any(UnknownSection::is_required)
    }
}

#[derive(Default)]
struct Noted {
    ids: BTreeSet<u32>,
    types: BTreeSet<u32>,
    custom_names: CustomNames,
}

#[derive(Default)]
enum LoadedCustomNames {
    /// Not inside `save_trailer::load` — follow vanilla's `0x00638618` flag.
    #[default]
    Inactive,
    /// Loading a save with no `NAME` section (vanilla or older save) — keep every saved name.
    KeepAll,
    /// Loading a save with a `NAME` section — keep only the listed entities and exhibits.
    KeepListed(CustomNames),
}

/// What the running world save has written so far; `None` outside one.
static NOTED: Mutex<Option<Noted>> = Mutex::new(None);
/// The custom expansion [`with_vanilla_expansion`] has replaced in the header.
static REPLACED_EXPANSION: Mutex<Option<String>> = Mutex::new(None);
/// What the running load maps saved IDs to; empty outside one.
static REMAP: Mutex<BTreeMap<u32, u32>> = Mutex::new(BTreeMap::new());
/// The IDs standing for keys a load could not resolve, so that the next save records those keys.
static STAND_INS: Mutex<BTreeMap<u32, IdKey>> = Mutex::new(BTreeMap::new());
/// Unknown optional format-3 sections kept from the loaded zoo, written back by later saves.
static UNKNOWN_SECTIONS: Mutex<Vec<UnknownSection>> = Mutex::new(Vec::new());
/// Custom-name filter active during `save_trailer::load`.
static LOADED_CUSTOM_NAMES: Mutex<LoadedCustomNames> = Mutex::new(LoadedCustomNames::Inactive);

/// Clears unknown sections kept from the previous zoo (called on new game and world teardown).
pub(crate) fn reset() {
    UNKNOWN_SECTIONS.lock().unwrap().clear();
}

/// Records an ID the world save is writing. Every write site of `docs/string-id-fields.md` calls this.
pub(crate) fn note(id: u32) {
    if let Some(noted) = NOTED.lock().unwrap().as_mut() {
        noted.ids.insert(id);
    }
}

/// Records the type of an entity the world save is writing.
pub(crate) fn note_type(entity_type: u32) {
    if let Some(noted) = NOTED.lock().unwrap().as_mut() {
        noted.types.insert(entity_type);
    }
}

/// Whether `name` matches a default name built from `base`, with `separator` and unsigned ASCII digits when
/// `numbered` is true (matching `bfinternat::getNumberText(n, false)` with grouping disabled).
pub(crate) fn is_default_name(name: &[u8], base: &[u8], separator: &[u8], numbered: bool) -> bool {
    if name.is_empty() {
        return true;
    }
    if base.is_empty() {
        return false;
    }
    if numbered {
        let Some(rest) = name.strip_prefix(base) else {
            return false;
        };
        let Some(digits) = rest.strip_prefix(separator) else {
            return false;
        };
        !digits.is_empty() && digits.iter().all(u8::is_ascii_digit)
    } else {
        name == base
    }
}

/// Whether an exhibit's saved `name` is a default name in the current language: empty, `"World"`, or
/// `<base><separator><digits>` for any of `0x1840` (Exhibit), `0x1841` (Tank), or `0x1842` (Show Tank).
pub(crate) fn is_default_exhibit_name(name: &[u8], bases: &[&[u8]], separator: &[u8]) -> bool {
    if name.is_empty() || name == b"World" {
        return true;
    }
    bases.iter().any(|base| is_default_name(name, base, separator, true))
}

fn is_collecting() -> bool {
    NOTED.lock().unwrap().is_some()
}

fn load_game_string(base: u32, id: u32) -> Vec<u8> {
    if get_from_memory::<u32>(base + APP_GUARD_RVA) == 0 {
        save_to_memory(base + APP_GUARD_RVA, base + APP_GUARD_INIT_RVA);
    }
    let mut buffer = [0u8; NAME_BUFFER_SIZE];
    unsafe { LOAD_STRING.hooked()((base + APP_RVA) as *const u32, id as *const u32, buffer.as_mut_ptr()) };
    let len = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
    buffer[..len].to_vec()
}

unsafe fn entity_type_is_cast_class(entity_type: u32, tag_addr: u32) -> bool {
    let vtable: u32 = get_from_memory(entity_type);
    let func_addr: u32 = get_from_memory(vtable + TYPE_VTABLE_IS_CAST_CLASS);
    let func: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { std::mem::transmute(func_addr) };
    low_byte_bool(unsafe { func(entity_type, tag_addr) })
}

unsafe fn entity_type_name_id(entity_type: u32) -> u32 {
    let vtable: u32 = get_from_memory(entity_type);
    let func_addr: u32 = get_from_memory(vtable + TYPE_VTABLE_NAME_ID);
    let func: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { std::mem::transmute(func_addr) };
    unsafe { func(entity_type) }
}

/// Checks an entity's saved name during a world save and records its ID if it is not a default name in the saving
/// language. Only `ZTUnit` (animals, staff, guests, helicopter) and `ZTBuilding` (buildings, tank filters) are
/// renameable in the UI; non-renameable classes (fences whose gate copies its exhibit name, food, poo, rubble) are
/// skipped so a vanilla zoo with no custom names stays trailer-free.
pub(crate) fn note_entity_name(id: u32, entity_type: u32, name: &[u8]) {
    if !cfg!(feature = "experimental") || name.is_empty() || entity_type == 0 || !is_collecting() {
        return;
    }
    let base = get_module_base("zoo.exe") as u32;
    let is_guest = unsafe { entity_type_is_cast_class(entity_type, base + GUEST_TAG_RVA) };
    let is_unit = is_guest || unsafe { entity_type_is_cast_class(entity_type, base + UNIT_TAG_RVA) };
    let is_building = !is_unit && unsafe { entity_type_is_cast_class(entity_type, base + BUILDING_TAG_RVA) };
    if !is_unit && !is_building {
        return;
    }
    let numbered = get_from_memory::<u8>(entity_type + TYPE_NUMBERED_NAMES) != 0;
    let separator = c_string_bytes(base + NAME_SEPARATOR_RVA);
    let default = if is_guest {
        let guest_base = load_game_string(base, GUEST_NAME_STRING_ID);
        if !guest_base.is_empty() {
            is_default_name(name, &guest_base, &separator, numbered)
        } else {
            let type_base = load_game_string(base, unsafe { entity_type_name_id(entity_type) });
            is_default_name(name, &type_base, &separator, false)
        }
    } else {
        let type_base = load_game_string(base, unsafe { entity_type_name_id(entity_type) });
        is_default_name(name, &type_base, &separator, numbered)
    };
    if !default
        && let Some(noted) = NOTED.lock().unwrap().as_mut()
    {
        noted.custom_names.entities.insert(id);
    }
}

/// Checks an exhibit's saved name during a world save and records its seed tile if it is not a default name in the
/// saving language.
pub(crate) fn note_exhibit_name(seed_x: i32, seed_y: i32, name: &[u8]) {
    if !cfg!(feature = "experimental") || name.is_empty() || !is_collecting() {
        return;
    }
    let base = get_module_base("zoo.exe") as u32;
    let bases = HABITAT_NAME_STRING_IDS.map(|id| load_game_string(base, id));
    let slices: [&[u8]; 3] = [bases[0].as_slice(), bases[1].as_slice(), bases[2].as_slice()];
    let separator = c_string_bytes(base + NAME_SEPARATOR_RVA);
    if !is_default_exhibit_name(name, &slices, &separator)
        && let Some(noted) = NOTED.lock().unwrap().as_mut()
    {
        noted.custom_names.exhibits.insert((seed_x, seed_y));
    }
}

/// Whether `BFEntity::load` should keep the saved name for `entity_id` when the header language differs from the
/// running game (`0x00638618 == 0`). Returns `false` outside `save_trailer::load` so standalone callers match vanilla.
pub(crate) fn keep_entity_name(entity_id: u32) -> bool {
    match &*LOADED_CUSTOM_NAMES.lock().unwrap() {
        LoadedCustomNames::Inactive => false,
        LoadedCustomNames::KeepAll => true,
        LoadedCustomNames::KeepListed(names) => names.entities.contains(&entity_id),
    }
}

/// Whether `ZTHabitatMgr::nameLoadedHabitats` should keep the saved name for the exhibit at `(seed_x, seed_y)` when
/// the header language differs from the running game (`0x00638618 == 0`). Returns `false` outside `save_trailer::load`.
pub(crate) fn keep_exhibit_name(seed_x: i32, seed_y: i32) -> bool {
    match &*LOADED_CUSTOM_NAMES.lock().unwrap() {
        LoadedCustomNames::Inactive => false,
        LoadedCustomNames::KeepAll => true,
        LoadedCustomNames::KeepListed(names) => names.exhibits.contains(&(seed_x, seed_y)),
    }
}

/// Runs `save`, which writes the world data to `file`, and returns its result with the bytes to append, if any.
pub(crate) fn collect(file: *const u8, save: impl FnOnce() -> bool) -> (bool, Option<Vec<u8>>) {
    if !cfg!(feature = "experimental") {
        return (save(), None);
    }
    *NOTED.lock().unwrap() = Some(Noted::default());
    let saved = save();
    let noted = NOTED.lock().unwrap().take().unwrap_or_default();
    let trailer = saved
        .then(|| {
            let mut trailer = build(noted);
            if trailer.has_records() {
                trailer.checksum = compute_world_checksum(file);
            }
            trailer
        })
        .and_then(|trailer| trailer.encode());
    (saved, trailer)
}

/// Runs `save_game`, which writes the header's expansion ID, with a custom expansion replaced by "all" (`0`): vanilla
/// doesn't have OpenZT's expansions. The trailer names it by key.
pub(crate) fn with_vanilla_expansion<R>(save_game: impl FnOnce() -> R) -> R {
    let selected = if cfg!(feature = "experimental") { expansions::selected_custom() } else { None };
    let Some((id, key)) = selected else {
        return save_game();
    };
    *REPLACED_EXPANSION.lock().unwrap() = Some(key);
    expansions::set_current(0);
    let result = save_game();
    expansions::set_current(id);
    *REPLACED_EXPANSION.lock().unwrap() = None;
    result
}

/// The ID that a value read from a save stands for now. Every load site of `docs/string-id-fields.md` calls this, once
/// per value and before anything checks it.
pub(crate) fn remap(id: u32) -> u32 {
    REMAP.lock().unwrap().get(&id).copied().unwrap_or(id)
}

/// Runs `load_file`, vanilla's read of the open save `file`, with [`remap`] answering from the mods' previous IDs and the
/// file's trailer, then selects the trailer's expansion and takes its saved state. A save that needs missing content
/// fails before vanilla reads any of it.
fn load(file: *const u8, load_file: impl FnOnce() -> u32) -> u32 {
    if !cfg!(feature = "experimental") || file.is_null() {
        return load_file();
    }
    let read = read_trailer(file);
    if let Some(message) = missing_content::refusal_for_read(&read) {
        missing_content::report(message);
        return 0;
    }
    let (had_trailer, mut trailer) = match read {
        TrailerRead::Valid(trailer) => (true, trailer),
        TrailerRead::None => (false, Trailer::default()),
        TrailerRead::Damaged => unreachable!("refusal_for_read refuses Damaged"),
    };
    missing_content::log_changed(&trailer.content);
    if had_trailer {
        for difference in mod_differences(&trailer.mods, &saved::enabled_mods()) {
            info!("Since the zoo was saved, {difference}");
        }
    }
    let mut remapping = string_ids::alias_remapping();
    // An ID the trailer lists is the key it names, not a previous ID.
    remapping.retain(|id, _| !trailer.ids.contains_key(id));
    remapping.extend(resolve(&trailer.ids));
    *REMAP.lock().unwrap() = remapping;
    *LOADED_CUSTOM_NAMES.lock().unwrap() = match trailer.custom_names.take() {
        Some(names) => LoadedCustomNames::KeepListed(names),
        None => LoadedCustomNames::KeepAll,
    };
    let result = load_file();
    *LOADED_CUSTOM_NAMES.lock().unwrap() = LoadedCustomNames::Inactive;
    REMAP.lock().unwrap().clear();
    if low_byte_bool(result) {
        *UNKNOWN_SECTIONS.lock().unwrap() = std::mem::take(&mut trailer.unknown_sections);
        if let Some(key) = &trailer.expansion {
            match expansions::custom_id(key) {
                Some(id) => expansions::select(id),
                None => warn!("The save's expansion '{key}' doesn't exist; all expansions stay selected"),
            }
        }
        saved::loaded(std::mem::take(&mut trailer.state));
    }
    result
}

/// How the enabled mods, `now`, differ from those `saved` with a zoo.
fn mod_differences(saved: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> Vec<String> {
    let gone = saved.iter().filter_map(|(mod_id, version)| match now.get(mod_id) {
        None => Some(format!("mod `{mod_id}` {version} is no longer enabled")),
        Some(current) => (current != version).then(|| format!("mod `{mod_id}` has changed from version {version} to {current}")),
    });
    let added = now.iter().filter(|(mod_id, _)| !saved.contains_key(*mod_id)).map(|(mod_id, version)| format!("mod `{mod_id}` {version} has been enabled"));
    gone.chain(added).collect()
}

/// Computes the CRC-32 of the first `length` bytes of `file`, leaving the file position at `restore_pos`.
/// Returns `None` if `file` cannot be sought or read (e.g. opened write-only).
fn hash_prefix(file: *const u8, length: u32, restore_pos: i32) -> Option<u32> {
    let stream = file as *const c_void;
    let result = (|| {
        if unsafe { FSEEK.hooked()(stream, 0, SEEK_SET) } != 0 {
            return None;
        }
        let mut hasher = Crc32::new();
        let mut buf = [0u8; HASH_CHUNK_SIZE];
        let mut remaining = length as usize;
        while remaining > 0 {
            let chunk = remaining.min(buf.len());
            let read = unsafe { READ_BYTES_FROM_FILE.hooked()(buf.as_mut_ptr() as *const u32, chunk as u32, 1, file) };
            if read != 1 {
                return None;
            }
            hasher.update(&buf[..chunk]);
            remaining -= chunk;
        }
        Some(hasher.finish())
    })();
    unsafe { FSEEK.hooked()(stream, restore_pos, SEEK_SET) };
    result
}

/// Computes the length and CRC-32 of everything written to `file` so far, returning `None` if `file` is write-only.
fn compute_world_checksum(file: *const u8) -> Option<WorldChecksum> {
    if file.is_null() {
        return None;
    }
    let stream = file as *const c_void;
    let end_pos = unsafe { FTELL.hooked()(stream) };
    let length = u32::try_from(end_pos).ok().filter(|&len| len > 0)?;
    let crc = hash_prefix(file, length, end_pos)?;
    Some(WorldChecksum { length, crc32: crc })
}

/// Reads and verifies the trailer of the open save `file`, which is left where it was.
pub(crate) fn read_trailer(file: *const u8) -> TrailerRead {
    let stream = file as *const c_void;
    let position = unsafe { FTELL.hooked()(stream) };
    let read_end = |length: u32| -> Option<Vec<u8>> {
        if unsafe { FSEEK.hooked()(stream, -(length as i32), SEEK_END) } != 0 {
            return None;
        }
        let mut bytes = vec![0u8; length as usize];
        let read = unsafe { READ_BYTES_FROM_FILE.hooked()(bytes.as_mut_ptr() as *const u32, length, 1, file) };
        (read == 1).then_some(bytes)
    };
    let result = (|| {
        let Some(footer) = read_end(FOOTER_LENGTH) else {
            return TrailerRead::None;
        };
        let Some((length, magic)) = footer.split_first_chunk::<4>() else {
            return TrailerRead::None;
        };
        if magic != MAGIC {
            return TrailerRead::None;
        }
        // The read above ended at the end of the file.
        let Ok(file_length) = u32::try_from(unsafe { FTELL.hooked()(stream) }) else {
            return TrailerRead::Damaged;
        };
        let Some(total_trailer_len) = u32::from_le_bytes(*length).checked_add(FOOTER_LENGTH).filter(|&len| len <= file_length) else {
            warn!("Save trailer length exceeds file size ({file_length} bytes)");
            return TrailerRead::Damaged;
        };
        let Some(trailer_bytes) = read_end(total_trailer_len) else {
            return TrailerRead::Damaged;
        };
        let Some((_, trailer)) = decode(&trailer_bytes) else {
            warn!("Save trailer is damaged and cannot be decoded");
            return TrailerRead::Damaged;
        };
        let world_length = file_length - total_trailer_len;
        if let Some(checksum) = trailer.checksum {
            if checksum.length != world_length {
                warn!("Save file length mismatch ({world_length} bytes before trailer, expected {})", checksum.length);
                return TrailerRead::Damaged;
            }
            match hash_prefix(file, world_length, position) {
                Some(actual_crc) if actual_crc == checksum.crc32 => {}
                Some(actual_crc) => {
                    warn!("Save file checksum mismatch ({actual_crc:#010x}, expected {:#010x})", checksum.crc32);
                    return TrailerRead::Damaged;
                }
                None => {
                    warn!("Could not read save file to verify checksum");
                    return TrailerRead::Damaged;
                }
            }
        }
        TrailerRead::Valid(trailer)
    })();
    unsafe { FSEEK.hooked()(stream, position, SEEK_SET) };
    result
}

/// The new ID of each saved ID that no longer names its key.
fn resolve(ids: &BTreeMap<u32, IdKey>) -> BTreeMap<u32, u32> {
    let user_ids: HashMap<Vec<u8>, u32> = if ids.values().any(|key| matches!(key, IdKey::User(_))) {
        user_type_names().into_iter().map(|(id, name)| (name, id)).collect()
    } else {
        HashMap::new()
    };
    let saved: HashSet<u32> = ids.keys().copied().collect();
    let mut stand_ins = STAND_INS.lock().unwrap();
    ids.iter()
        .filter_map(|(&saved_id, key)| {
            let current = match key {
                // A script's text is given its ID when first used, which may not have happened yet this session.
                IdKey::Allocated(key) => string_ids::id_of(key).or_else(|| crate::scripting::text::register_saved_key(key)),
                IdKey::User(name) => user_ids.get(name).copied(),
            };
            let id = current.or_else(|| stand_in(&mut stand_ins, saved_id, key, &saved))?;
            (id != saved_id).then_some((saved_id, id))
        })
        .collect()
}

/// The ID that stands for a missing key: the same one for the whole session.
fn stand_in(stand_ins: &mut BTreeMap<u32, IdKey>, saved_id: u32, key: &IdKey, saved: &HashSet<u32>) -> Option<u32> {
    if let Some((&id, _)) = stand_ins.iter().find(|(_, of)| *of == key) {
        return Some(id);
    }
    let text = match key {
        IdKey::Allocated(key) => key.clone(),
        IdKey::User(name) => format!("user:{}", String::from_utf8_lossy(name)),
    };
    let Some(id) = string_ids::reserve_stand_in(&text, saved_id, saved) else {
        error!("No free string ID to stand in for '{text}'; the save's ID {saved_id} stays");
        return None;
    };
    warn!("Nothing loaded is named '{text}'; the save's ID {saved_id} stands as {id}");
    stand_ins.insert(id, key.clone());
    Some(id)
}

fn build(noted: Noted) -> Trailer {
    let allocated: HashMap<u32, String> = string_ids::allocations().into_iter().map(|(key, id)| (id, key)).collect();
    let user_names = if noted.ids.iter().any(|id| USER_TYPE_IDS.contains(id)) { user_type_names() } else { HashMap::new() };
    let stand_ins = STAND_INS.lock().unwrap().clone();
    let ids = noted
        .ids
        .into_iter()
        .filter_map(|id| {
            let user = || USER_TYPE_IDS.contains(&id).then(|| user_names.get(&id)).flatten().map(|name| IdKey::User(name.clone()));
            let allocated = allocated.get(&id).map(|key| IdKey::Allocated(key.clone()));
            allocated.or_else(user).or_else(|| stand_ins.get(&id).cloned()).map(|key| (id, key))
        })
        .collect();

    let sources: BTreeMap<Vec<u8>, Source> = if noted.types.is_empty() { BTreeMap::new() } else { provenance::type_sources().into_iter().collect() };
    let mut content = BTreeMap::new();
    for entity_type in noted.types {
        let key = provenance::type_key(entity_type);
        match sources.get(&key) {
            Some(source) if !source.is_stock() => {
                content.insert(key, source.clone());
            }
            Some(_) => {}
            None => warn!("No recorded source for type {}; the save doesn't list it", String::from_utf8_lossy(&key)),
        }
    }

    let replaced = REPLACED_EXPANSION.lock().unwrap().clone();
    let expansion = replaced.or_else(|| expansions::selected_custom().map(|(_, key)| key));
    let unknown_sections = UNKNOWN_SECTIONS.lock().unwrap().clone();
    let custom_names = (!noted.custom_names.is_empty()).then_some(noted.custom_names);
    Trailer { ids, content, expansion, mods: saved::enabled_mods(), state: saved::to_save(), unknown_sections, checksum: None, custom_names }
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_string(out: &mut Vec<u8>, value: &[u8]) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value);
}

fn encode_ids(out: &mut Vec<u8>, ids: &BTreeMap<u32, IdKey>) {
    put_u32(out, ids.len() as u32);
    for (&id, key) in ids {
        put_u32(out, id);
        let (kind, key) = match key {
            IdKey::Allocated(key) => (0, key.as_bytes()),
            IdKey::User(name) => (1, name.as_slice()),
        };
        out.push(kind);
        put_string(out, key);
    }
}

fn encode_content(out: &mut Vec<u8>, content: &BTreeMap<Vec<u8>, Source>) {
    put_u32(out, content.len() as u32);
    for (type_key, source) in content {
        put_string(out, type_key);
        match source {
            Source::Mod { mod_id, version } => {
                out.push(0);
                put_string(out, mod_id.as_bytes());
                put_string(out, version.as_bytes());
            }
            Source::Ztd(name) => {
                out.push(1);
                put_string(out, name.as_bytes());
            }
        }
    }
}

fn encode_mods(out: &mut Vec<u8>, mods: &BTreeMap<String, String>) {
    put_u32(out, mods.len() as u32);
    for (mod_id, version) in mods {
        put_string(out, mod_id.as_bytes());
        put_string(out, version.as_bytes());
    }
}

fn encode_state(out: &mut Vec<u8>, state: &SavedState) {
    put_u32(out, state.mods.len() as u32);
    for (mod_id, data) in &state.mods {
        put_string(out, mod_id.as_bytes());
        put_string(out, data.version.as_bytes());
        put_string(out, &data.data);
        out.push(u8::from(data.max_guests.is_some()));
        if let Some(max_guests) = data.max_guests {
            put_u32(out, max_guests as u32);
        }
    }
    put_u32(out, state.exhibits.len() as u32);
    for (&identity, &[x, y]) in &state.exhibits {
        put_u32(out, identity);
        put_u32(out, x as u32);
        put_u32(out, y as u32);
    }
}

fn encode_custom_names(out: &mut Vec<u8>, names: &CustomNames) {
    put_u32(out, names.entities.len() as u32);
    for &id in &names.entities {
        put_u32(out, id);
    }
    put_u32(out, names.exhibits.len() as u32);
    for &(x, y) in &names.exhibits {
        put_u32(out, x as u32);
        put_u32(out, y as u32);
    }
}

impl Trailer {
    /// The bytes to append to the save, or `None` if there is nothing to record.
    pub(crate) fn encode(&self) -> Option<Vec<u8>> {
        if !self.has_records() {
            return None;
        }
        let mut sections: Vec<([u8; 4], u16, u16, Vec<u8>)> = Vec::new();
        if !self.ids.is_empty() {
            let mut body = Vec::new();
            encode_ids(&mut body, &self.ids);
            sections.push((TAG_IDS, SECTION_VERSION_1, 0, body));
        }
        if !self.content.is_empty() {
            let mut body = Vec::new();
            encode_content(&mut body, &self.content);
            sections.push((TAG_CONTENT, SECTION_VERSION_1, 0, body));
        }
        if let Some(key) = &self.expansion {
            let mut body = Vec::new();
            put_string(&mut body, key.as_bytes());
            sections.push((TAG_EXPANSION, SECTION_VERSION_1, 0, body));
        }
        if !self.mods.is_empty() {
            let mut body = Vec::new();
            encode_mods(&mut body, &self.mods);
            sections.push((TAG_MODS, SECTION_VERSION_1, 0, body));
        }
        if self.state != SavedState::default() {
            let mut body = Vec::new();
            encode_state(&mut body, &self.state);
            sections.push((TAG_SCRIPT_STATE, SECTION_VERSION_1, 0, body));
        }
        if let Some(checksum) = self.checksum {
            let mut body = Vec::with_capacity(8);
            put_u32(&mut body, checksum.length);
            put_u32(&mut body, checksum.crc32);
            sections.push((TAG_CHECKSUM, SECTION_VERSION_1, 0, body));
        }
        if let Some(names) = &self.custom_names
            && !names.is_empty()
        {
            let mut body = Vec::new();
            encode_custom_names(&mut body, names);
            sections.push((TAG_CUSTOM_NAMES, SECTION_VERSION_1, 0, body));
        }
        for section in &self.unknown_sections {
            sections.push((section.tag, section.version, section.flags, section.data.clone()));
        }
        let mut out = Vec::new();
        put_u32(&mut out, FORMAT_3);
        put_u32(&mut out, sections.len() as u32);
        for (tag, version, flags, body) in sections {
            out.extend_from_slice(&tag);
            put_u16(&mut out, version);
            put_u16(&mut out, flags);
            put_u32(&mut out, body.len() as u32);
            put_u32(&mut out, crc32(&body));
            out.extend_from_slice(&body);
        }
        let length = out.len() as u32;
        put_u32(&mut out, length);
        out.extend_from_slice(&MAGIC);
        Some(out)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn bytes(&mut self) -> Option<Vec<u8>> {
        let length = self.u32()?;
        Some(self.take(length as usize)?.to_vec())
    }

    fn string(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?).ok()
    }

    fn ids(&mut self, ids: &mut BTreeMap<u32, IdKey>) -> Option<()> {
        for _ in 0..self.u32()? {
            let id = self.u32()?;
            let key = match self.u8()? {
                0 => IdKey::Allocated(self.string()?),
                1 => IdKey::User(self.bytes()?),
                _ => return None,
            };
            ids.insert(id, key);
        }
        Some(())
    }

    fn content(&mut self, content: &mut BTreeMap<Vec<u8>, Source>) -> Option<()> {
        for _ in 0..self.u32()? {
            let type_key = self.bytes()?;
            let source = match self.u8()? {
                0 => Source::Mod { mod_id: self.string()?, version: self.string()? },
                1 => Source::Ztd(self.string()?),
                _ => return None,
            };
            content.insert(type_key, source);
        }
        Some(())
    }

    fn mods(&mut self, mods: &mut BTreeMap<String, String>) -> Option<()> {
        for _ in 0..self.u32()? {
            mods.insert(self.string()?, self.string()?);
        }
        Some(())
    }

    fn state(&mut self) -> Option<SavedState> {
        let mut state = SavedState::default();
        for _ in 0..self.u32()? {
            let mod_id = self.string()?;
            let (version, data) = (self.string()?, self.bytes()?);
            let max_guests = if self.u8()? != 0 { Some(self.u32()? as i32) } else { None };
            state.mods.insert(mod_id, ModData { version, data, max_guests });
        }
        for _ in 0..self.u32()? {
            let identity = self.u32()?;
            state.exhibits.insert(identity, [self.u32()? as i32, self.u32()? as i32]);
        }
        Some(state)
    }

    fn custom_names(&mut self) -> Option<CustomNames> {
        let mut names = CustomNames::default();
        for _ in 0..self.u32()? {
            names.entities.insert(self.u32()?);
        }
        for _ in 0..self.u32()? {
            let x = self.u32()? as i32;
            let y = self.u32()? as i32;
            names.exhibits.insert((x, y));
        }
        Some(names)
    }

    fn trailer_v1(&mut self) -> Option<Trailer> {
        let mut trailer = Trailer::default();
        self.ids(&mut trailer.ids)?;
        self.content(&mut trailer.content)?;
        if self.u8()? != 0 {
            trailer.expansion = Some(self.string()?);
        }
        self.mods(&mut trailer.mods)?;
        trailer.state = self.state()?;
        self.0.is_empty().then_some(trailer)
    }

    fn trailer_v3(&mut self) -> Option<Trailer> {
        let section_count = self.u32()?;
        let mut trailer = Trailer::default();
        for _ in 0..section_count {
            let tag: [u8; 4] = self.take(4)?.try_into().ok()?;
            let version = self.u16()?;
            let flags = self.u16()?;
            let length = self.u32()? as usize;
            let expected_crc = self.u32()?;
            let bytes = self.take(length)?;
            let actual_crc = crc32(bytes);
            if actual_crc != expected_crc {
                warn!(
                    "Save trailer section '{}' (v{version}) has a bad CRC ({actual_crc:#010x}, expected {expected_crc:#010x})",
                    String::from_utf8_lossy(&tag)
                );
                return None;
            }
            let mut section = Reader(bytes);
            match (tag, version) {
                (TAG_IDS, SECTION_VERSION_1) => {
                    section.ids(&mut trailer.ids)?;
                    if !section.0.is_empty() {
                        return None;
                    }
                }
                (TAG_CONTENT, SECTION_VERSION_1) => {
                    section.content(&mut trailer.content)?;
                    if !section.0.is_empty() {
                        return None;
                    }
                }
                (TAG_EXPANSION, SECTION_VERSION_1) => {
                    trailer.expansion = Some(section.string()?);
                    if !section.0.is_empty() {
                        return None;
                    }
                }
                (TAG_MODS, SECTION_VERSION_1) => {
                    section.mods(&mut trailer.mods)?;
                    if !section.0.is_empty() {
                        return None;
                    }
                }
                (TAG_SCRIPT_STATE, SECTION_VERSION_1) => {
                    trailer.state = section.state()?;
                    if !section.0.is_empty() {
                        return None;
                    }
                }
                (TAG_CHECKSUM, SECTION_VERSION_1) => {
                    let length = section.u32()?;
                    let crc32 = section.u32()?;
                    if !section.0.is_empty() {
                        return None;
                    }
                    trailer.checksum = Some(WorldChecksum { length, crc32 });
                }
                (TAG_CUSTOM_NAMES, SECTION_VERSION_1) => {
                    let names = section.custom_names()?;
                    if !section.0.is_empty() {
                        return None;
                    }
                    trailer.custom_names = Some(names);
                }
                (TAG_IDS | TAG_CONTENT | TAG_EXPANSION | TAG_MODS | TAG_SCRIPT_STATE | TAG_CHECKSUM | TAG_CUSTOM_NAMES, 0) => {
                    return None;
                }
                _ => {
                    trailer.unknown_sections.push(UnknownSection { tag, version, flags, data: bytes.to_vec() });
                }
            }
        }
        self.0.is_empty().then_some(trailer)
    }

    fn trailer(&mut self) -> Option<Trailer> {
        match self.u32()? {
            FORMAT_1 => self.trailer_v1(),
            FORMAT_3 => self.trailer_v3(),
            _ => None,
        }
    }
}

/// The trailer at the end of `file`, with the length of what comes before it.
pub(crate) fn decode(file: &[u8]) -> Option<(usize, Trailer)> {
    let (rest, magic) = file.split_last_chunk::<8>()?;
    let (rest, length) = rest.split_last_chunk::<4>()?;
    let start = rest.len().checked_sub(u32::from_le_bytes(*length) as usize)?;
    if *magic != MAGIC {
        return None;
    }
    Some((start, Reader(&rest[start..]).trailer()?))
}

/// Decodes and verifies the trailer (including any `CHKS` world checksum) at the end of `file`.
#[cfg(test)]
fn verify_bytes(file: &[u8]) -> TrailerRead {
    let Some((rest, magic)) = file.split_last_chunk::<8>() else {
        return TrailerRead::None;
    };
    if *magic != MAGIC {
        return TrailerRead::None;
    }
    let Some((rest, length_bytes)) = rest.split_last_chunk::<4>() else {
        return TrailerRead::Damaged;
    };
    let Some(start) = rest.len().checked_sub(u32::from_le_bytes(*length_bytes) as usize) else {
        return TrailerRead::Damaged;
    };
    let Some(trailer) = Reader(&rest[start..]).trailer() else {
        return TrailerRead::Damaged;
    };
    if let Some(checksum) = trailer.checksum {
        if checksum.length as usize != start || crc32(&file[..start]) != checksum.crc32 {
            return TrailerRead::Damaged;
        }
    }
    TrailerRead::Valid(trailer)
}

#[detour_mod]
mod detours {
    use openzt_detour::generated::ztui_gameopts::LOAD_FILE;

    use super::*;

    #[detour(LOAD_FILE)]
    unsafe extern "cdecl" fn load_file_detour(file: *const u8) -> u32 {
        // Muted only once the save is accepted: a refused one leaves the zoo, and the handles to it, as they were.
        let result = load(file, || {
            let _mute = crate::scripting::events::mute();
            unsafe { LOAD_FILE_DETOUR.call(file) }
        });
        if low_byte_bool(result) {
            crate::scripting::events::zoo_loaded();
        }
        result
    }

    pub(super) fn reads_trailers() -> bool {
        LOAD_FILE_DETOUR.is_enabled()
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise save trailer detours: {e:?}");
    }
}

/// Whether loads read trailers.
pub(crate) fn is_reading() -> bool {
    cfg!(feature = "experimental") && detours::reads_trailers()
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

/// The length of a save stream without its trailer, for comparing with vanilla's.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn world_data_length(file: &[u8]) -> usize {
    decode(file).map_or(file.len(), |(length, _)| length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed format-1 bytes produced by the pre-format-3 encoder for [`with_state`].
    const FORMAT_1_WITH_STATE: &[u8] = &[
        0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00,
        0x00, 0x6d, 0x6f, 0x64, 0x3a, 0x72, 0x6f, 0x63, 0x6b, 0x38, 0x4a, 0x00, 0x00, 0x01, 0x04, 0x00,
        0x00, 0x00, 0x63, 0x61, 0x66, 0xe9, 0x02, 0x00, 0x00, 0x00, 0x12, 0x00, 0x00, 0x00, 0x6f, 0x62,
        0x6a, 0x65, 0x63, 0x74, 0x73, 0x2f, 0x6f, 0x74, 0x68, 0x65, 0x72, 0x2f, 0x72, 0x6f, 0x63, 0x6b,
        0x00, 0x03, 0x00, 0x00, 0x00, 0x6d, 0x6f, 0x64, 0x05, 0x00, 0x00, 0x00, 0x31, 0x2e, 0x30, 0x2e,
        0x30, 0x12, 0x00, 0x00, 0x00, 0x6f, 0x62, 0x6a, 0x65, 0x63, 0x74, 0x73, 0x2f, 0x6f, 0x74, 0x68,
        0x65, 0x72, 0x2f, 0x74, 0x72, 0x65, 0x65, 0x01, 0x08, 0x00, 0x00, 0x00, 0x74, 0x72, 0x65, 0x65,
        0x2e, 0x7a, 0x74, 0x64, 0x01, 0x15, 0x00, 0x00, 0x00, 0x6f, 0x70, 0x65, 0x6e, 0x7a, 0x74, 0x3a,
        0x65, 0x78, 0x70, 0x61, 0x6e, 0x73, 0x69, 0x6f, 0x6e, 0x2f, 0x4d, 0x69, 0x6e, 0x65, 0x02, 0x00,
        0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x6d, 0x6f, 0x64, 0x05, 0x00, 0x00, 0x00, 0x31, 0x2e, 0x32,
        0x2e, 0x30, 0x05, 0x00, 0x00, 0x00, 0x6f, 0x74, 0x68, 0x65, 0x72, 0x00, 0x00, 0x00, 0x00, 0x02,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x31, 0x2e, 0x32, 0x2e, 0x30,
        0x00, 0x00, 0x00, 0x00, 0x01, 0xfa, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x6d, 0x6f, 0x64,
        0x05, 0x00, 0x00, 0x00, 0x31, 0x2e, 0x32, 0x2e, 0x30, 0x05, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x28,
        0x00, 0x00, 0x00, 0xf3, 0x00, 0x00, 0x00, 0x4f, 0x5a, 0x54, 0x54, 0x52, 0x41, 0x49, 0x4c,
    ];

    fn sample() -> Trailer {
        Trailer {
            ids: BTreeMap::from([(12, IdKey::Allocated("mod:rock".into())), (19000, IdKey::User(b"caf\xe9".to_vec()))]),
            content: BTreeMap::from([
                (b"objects/other/rock".to_vec(), Source::Mod { mod_id: "mod".into(), version: "1.0.0".into() }),
                (b"objects/other/tree".to_vec(), Source::Ztd("tree.ztd".into())),
            ]),
            expansion: Some("openzt:expansion/Mine".into()),
            mods: BTreeMap::new(),
            state: SavedState::default(),
            unknown_sections: Vec::new(),
            checksum: None,
            custom_names: None,
        }
    }

    fn with_state() -> Trailer {
        let data = ModData { version: "1.2.0".into(), data: vec![5, 0, 0, 0, 0], max_guests: None };
        let capped = ModData { data: Vec::new(), max_guests: Some(250), ..data.clone() };
        let state = SavedState { mods: BTreeMap::from([(String::new(), capped), ("mod".into(), data)]), exhibits: BTreeMap::from([(3, [-1, 40])]) };
        Trailer { mods: BTreeMap::from([("mod".into(), "1.2.0".into()), ("other".into(), String::new())]), state, ..sample() }
    }

    #[test]
    fn crc32_matches_standard_check_value() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn a_trailer_decodes_to_what_was_encoded() {
        for (trailer, expected_sections) in [
            (sample(), 3u32),
            (with_state(), 5u32),
            (Trailer { expansion: Some("openzt:expansion/x".into()), ..Trailer::default() }, 1u32),
        ] {
            let encoded = trailer.encode().unwrap();
            assert_eq!(encoded[..4], FORMAT_3.to_le_bytes());
            assert_eq!(encoded[4..8], expected_sections.to_le_bytes());
            let mut file = b"world data".to_vec();
            file.extend(encoded);
            assert_eq!(decode(&file), Some((10, trailer)));
        }
    }

    #[test]
    fn fixed_format_1_bytes_decode_to_the_same_trailer() {
        let expected = with_state();
        let mut file = b"world".to_vec();
        file.extend_from_slice(FORMAT_1_WITH_STATE);
        assert_eq!(decode(&file), Some((5, expected.clone())));
        assert_eq!(decode(&expected.encode().unwrap()), Some((0, expected)));
    }

    #[test]
    fn format_3_is_written_and_unknown_formats_are_rejected() {
        for trailer in [sample(), with_state()] {
            assert_eq!(trailer.encode().unwrap()[..4], FORMAT_3.to_le_bytes());
        }
        for bad_format in [0u32, 2, 4, 99] {
            let mut bytes = sample().encode().unwrap();
            bytes[..4].copy_from_slice(&bad_format.to_le_bytes());
            assert_eq!(decode(&bytes), None, "format {bad_format} should not decode");
        }
    }

    #[test]
    fn unknown_optional_sections_are_kept_and_reencoded() {
        let unknown_tag = UnknownSection { tag: *b"FUTR", version: 1, flags: 0, data: b"future payload".to_vec() };
        let newer_version = UnknownSection { tag: TAG_IDS, version: 2, flags: 0, data: vec![0xde, 0xad, 0xbe, 0xef] };
        let trailer = Trailer { unknown_sections: vec![unknown_tag.clone(), newer_version.clone()], ..sample() };
        let encoded = trailer.encode().unwrap();
        let (_, decoded) = decode(&encoded).unwrap();
        assert_eq!(decoded, trailer);
        assert!(!decoded.has_unknown_required());
        assert_eq!(decoded.encode().unwrap(), encoded);

        // An unknown optional section alone is still worth writing a trailer.
        let alone = Trailer { unknown_sections: vec![unknown_tag], ..Trailer::default() };
        assert_eq!(decode(&alone.encode().unwrap()), Some((0, alone)));
    }

    #[test]
    fn unknown_required_sections_are_flagged_for_refusal() {
        for section in [
            UnknownSection { tag: *b"REQD", version: 1, flags: FLAG_REQUIRED, data: b"must know".to_vec() },
            UnknownSection { tag: TAG_EXPANSION, version: 2, flags: FLAG_REQUIRED, data: b"v2".to_vec() },
        ] {
            let trailer = Trailer { unknown_sections: vec![section], ..Trailer::default() };
            let (_, decoded) = decode(&trailer.encode().unwrap()).unwrap();
            assert_eq!(decoded, trailer);
            assert!(decoded.has_unknown_required());
        }
    }

    #[test]
    fn bad_section_crc_is_unreadable() {
        let bytes = sample().encode().unwrap();
        // Flip a byte in the first section's CRC (offset 4 fmt + 4 count + 4 tag + 2 ver + 2 flags + 4 len = 20).
        let mut bad_crc = bytes.clone();
        bad_crc[20] ^= 1;
        assert_eq!(decode(&bad_crc), None);

        // Flip a byte in the first section's payload (offset 24).
        let mut bad_body = bytes;
        bad_body[24] ^= 1;
        assert_eq!(decode(&bad_body), None);
    }

    #[test]
    fn an_enabled_mod_is_worth_a_trailer() {
        let trailer = Trailer { mods: BTreeMap::from([("mod".into(), "1.0.0".into())]), ..Trailer::default() };
        assert_eq!(decode(&trailer.encode().unwrap()), Some((0, trailer)));
    }

    #[test]
    fn differences_of_the_enabled_mods_are_each_named() {
        let mods = |list: &[(&str, &str)]| list.iter().map(|&(mod_id, version)| (mod_id.to_string(), version.to_string())).collect::<BTreeMap<_, _>>();
        let saved = mods(&[("gone", "1"), ("same", "1"), ("updated", "1")]);
        let now = mods(&[("new", "3"), ("same", "1"), ("updated", "2")]);
        assert_eq!(
            mod_differences(&saved, &now),
            ["mod `gone` 1 is no longer enabled", "mod `updated` has changed from version 1 to 2", "mod `new` 3 has been enabled"]
        );
        assert!(mod_differences(&now, &now).is_empty());
    }

    #[test]
    fn nothing_to_record_encodes_nothing() {
        assert_eq!(Trailer::default().encode(), None);
        let checksum_only = Trailer { checksum: Some(WorldChecksum { length: 16, crc32: 0x1234_5678 }), ..Trailer::default() };
        assert_eq!(checksum_only.encode(), None);
    }

    #[test]
    fn checksum_section_verifies_world_and_every_section() {
        let world = b"TZFB\x6a\x00\x00\x00header and world payload";
        let trailer = Trailer {
            checksum: Some(WorldChecksum { length: world.len() as u32, crc32: crc32(world) }),
            ..with_state()
        };
        let encoded = trailer.encode().unwrap();
        let mut file = world.to_vec();
        file.extend_from_slice(&encoded);
        assert_eq!(verify_bytes(&file), TrailerRead::Valid(trailer));

        // Flip a byte in the header and in the world body.
        for pos in [0usize, world.len() - 1] {
            let mut damaged = file.clone();
            damaged[pos] ^= 1;
            assert_eq!(verify_bytes(&damaged), TrailerRead::Damaged, "world flip at {pos}");
        }

        // Insert a byte before the trailer (length mismatch).
        let mut shifted = Vec::with_capacity(file.len() + 1);
        shifted.push(0);
        shifted.extend_from_slice(&file);
        assert_eq!(verify_bytes(&shifted), TrailerRead::Damaged);

        // Walk every section in the trailer and flip a byte in its CRC and in its body.
        let mut cursor = world.len() + 4;
        let section_count = u32::from_le_bytes(file[cursor..cursor + 4].try_into().unwrap());
        assert_eq!(section_count, 6);
        cursor += 4;
        for index in 0..section_count {
            let body_len = u32::from_le_bytes(file[cursor + 8..cursor + 12].try_into().unwrap()) as usize;
            let crc_at = cursor + 12;
            let body_at = cursor + 16;

            let mut bad_crc = file.clone();
            bad_crc[crc_at] ^= 1;
            assert_eq!(verify_bytes(&bad_crc), TrailerRead::Damaged, "section {index} CRC flip");

            let mut bad_body = file.clone();
            bad_body[body_at] ^= 1;
            assert_eq!(verify_bytes(&bad_body), TrailerRead::Damaged, "section {index} body flip");

            cursor = body_at + body_len;
        }
    }

    #[test]
    fn missing_or_truncated_footer_is_none_and_corrupt_trailer_is_damaged() {
        let world = b"TZFB\x6a\x00\x00\x00vanilla save";
        assert_eq!(verify_bytes(world), TrailerRead::None);

        let trailer = Trailer {
            checksum: Some(WorldChecksum { length: world.len() as u32, crc32: crc32(world) }),
            ..sample()
        };
        let mut file = world.to_vec();
        file.extend(trailer.encode().unwrap());

        // Truncating into or before the footer magic loses detection (`None`).
        assert_eq!(verify_bytes(&file[..file.len() - 1]), TrailerRead::None);
        assert_eq!(verify_bytes(&file[..world.len() + 4]), TrailerRead::None);

        // Corrupting the footer length or payload format while keeping `OZTTRAIL` is `Damaged`.
        let mut bad_len = file.clone();
        let len_at = bad_len.len() - 12;
        bad_len[len_at..len_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(verify_bytes(&bad_len), TrailerRead::Damaged);

        let mut bad_fmt = file;
        bad_fmt[world.len()] ^= 1;
        assert_eq!(verify_bytes(&bad_fmt), TrailerRead::Damaged);
    }

    #[test]
    fn truncations_at_every_length_are_unreadable() {
        for bytes in [with_state().encode().unwrap(), FORMAT_1_WITH_STATE.to_vec()] {
            for len in 0..bytes.len() {
                assert_eq!(decode(&bytes[..len]), None, "prefix of length {len}");
            }
            for start in 1..bytes.len() {
                assert_eq!(decode(&bytes[start..]), None, "suffix from {start}");
            }
            let mut longer_than_the_file = bytes.clone();
            let length_at = longer_than_the_file.len() - 12;
            longer_than_the_file[length_at..length_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert_eq!(decode(&longer_than_the_file), None);
        }
        assert_eq!(decode(b"world data"), None);
    }

    #[test]
    fn custom_names_section_round_trips_and_omits_when_empty() {
        let names = CustomNames {
            entities: BTreeSet::from([7, 42, 1001]),
            exhibits: BTreeSet::from([(-1, 5), (12, 34)]),
        };
        let trailer = Trailer { custom_names: Some(names.clone()), ..Trailer::default() };
        let encoded = trailer.encode().expect("custom names alone should produce a trailer");
        assert_eq!(encoded[..4], FORMAT_3.to_le_bytes());
        assert_eq!(encoded[4..8], 1u32.to_le_bytes());
        assert_eq!(decode(&encoded), Some((0, trailer)));

        // An empty `Some(CustomNames::default())` encodes nothing.
        let empty = Trailer { custom_names: Some(CustomNames::default()), ..Trailer::default() };
        assert_eq!(empty.encode(), None);
    }

    #[test]
    fn default_name_classification_matches_vanilla_patterns() {
        assert!(is_default_name(b"", b"Bengal Tiger", b" ", true));
        assert!(is_default_name(b"Bengal Tiger 1", b"Bengal Tiger", b" ", true));
        assert!(is_default_name(b"Bengal Tiger 420", b"Bengal Tiger", b" ", true));
        assert!(!is_default_name(b"Bengal Tiger", b"Bengal Tiger", b" ", true));
        assert!(!is_default_name(b"Bengal Tiger ", b"Bengal Tiger", b" ", true));
        assert!(!is_default_name(b"Bengal Tiger 1a", b"Bengal Tiger", b" ", true));
        assert!(!is_default_name(b"Bengal Tiger -1", b"Bengal Tiger", b" ", true));
        assert!(!is_default_name(b"Fluffy", b"Bengal Tiger", b" ", true));

        assert!(is_default_name(b"Rock", b"Rock", b" ", false));
        assert!(!is_default_name(b"Rock 1", b"Rock", b" ", false));
        assert!(!is_default_name(b"My Rock", b"Rock", b" ", false));
        assert!(!is_default_name(b"Something", b"", b" ", false));

        let bases: [&[u8]; 3] = [b"Exhibit", b"Tank", b"Show Tank"];
        assert!(is_default_exhibit_name(b"", &bases, b" "));
        assert!(is_default_exhibit_name(b"World", &bases, b" "));
        assert!(is_default_exhibit_name(b"Exhibit 1", &bases, b" "));
        assert!(is_default_exhibit_name(b"Tank 12", &bases, b" "));
        assert!(is_default_exhibit_name(b"Show Tank 3", &bases, b" "));
        assert!(!is_default_exhibit_name(b"Exhibit", &bases, b" "));
        assert!(!is_default_exhibit_name(b"Exhibit 1a", &bases, b" "));
        assert!(!is_default_exhibit_name(b"Tiger Den", &bases, b" "));
    }
}
