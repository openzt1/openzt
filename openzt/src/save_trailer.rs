//! The trailer OpenZT appends to a saved zoo, after the data vanilla reads (`dynamic-string-ids-plan.md`, "Save
//! format"): the keys behind the allocated and user-content IDs the zoo holds, the mod content it uses and its custom
//! expansion. A zoo with none of these gets no trailer.
//!
//! ```text
//! payload | u32 payload length | 8-byte magic
//! payload: u32 format
//!          u32 count, { u32 id, u8 kind (0 allocated, 1 user type), string key }
//!          u32 count, { string type key, u8 kind (0 mod, 1 ztd), string name, [mod only: string version] }
//!          u8 has expansion, [string key]
//! string:  u32 length, bytes
//! ```

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ops::RangeInclusive,
    sync::Mutex,
};

use tracing::warn;

use crate::{
    expansions,
    provenance::{self, Source},
    string_ids,
    ztscenerytype_config::user_type_names,
};

const FORMAT: u32 = 1;
const MAGIC: [u8; 8] = *b"OZTTRAIL";
/// The IDs vanilla's counter gives user-content (`.uca`, `.ucs`, `.ucb`) types, in load order.
const USER_TYPE_IDS: RangeInclusive<u32> = 19000..=21999;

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
}

#[derive(Default)]
struct Noted {
    ids: BTreeSet<u32>,
    types: BTreeSet<u32>,
}

/// What the running world save has written so far; `None` outside one.
static NOTED: Mutex<Option<Noted>> = Mutex::new(None);
/// The custom expansion [`with_vanilla_expansion`] has replaced in the header.
static REPLACED_EXPANSION: Mutex<Option<String>> = Mutex::new(None);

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

/// Runs `save`, which writes the world data, and returns its result with the bytes to append, if any.
pub(crate) fn collect(save: impl FnOnce() -> bool) -> (bool, Option<Vec<u8>>) {
    if !cfg!(feature = "experimental") {
        return (save(), None);
    }
    *NOTED.lock().unwrap() = Some(Noted::default());
    let saved = save();
    let noted = NOTED.lock().unwrap().take().unwrap_or_default();
    let trailer = saved.then(|| build(noted)).and_then(|trailer| trailer.encode());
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

fn build(noted: Noted) -> Trailer {
    let allocated: HashMap<u32, String> = string_ids::allocations().into_iter().map(|(key, id)| (id, key)).collect();
    let user_names = if noted.ids.iter().any(|id| USER_TYPE_IDS.contains(id)) { user_type_names() } else { HashMap::new() };
    let ids = noted
        .ids
        .into_iter()
        .filter_map(|id| {
            let user = || USER_TYPE_IDS.contains(&id).then(|| user_names.get(&id)).flatten().map(|name| IdKey::User(name.clone()));
            allocated.get(&id).map(|key| IdKey::Allocated(key.clone())).or_else(user).map(|key| (id, key))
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
    Trailer { ids, content, expansion }
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put_string(out: &mut Vec<u8>, value: &[u8]) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value);
}

impl Trailer {
    /// The bytes to append to the save, or `None` if there is nothing to record.
    pub(crate) fn encode(&self) -> Option<Vec<u8>> {
        if *self == Self::default() {
            return None;
        }
        let mut out = Vec::new();
        put_u32(&mut out, FORMAT);
        put_u32(&mut out, self.ids.len() as u32);
        for (&id, key) in &self.ids {
            put_u32(&mut out, id);
            let (kind, key) = match key {
                IdKey::Allocated(key) => (0, key.as_bytes()),
                IdKey::User(name) => (1, name.as_slice()),
            };
            out.push(kind);
            put_string(&mut out, key);
        }
        put_u32(&mut out, self.content.len() as u32);
        for (type_key, source) in &self.content {
            put_string(&mut out, type_key);
            match source {
                Source::Mod { mod_id, version } => {
                    out.push(0);
                    put_string(&mut out, mod_id.as_bytes());
                    put_string(&mut out, version.as_bytes());
                }
                Source::Ztd(name) => {
                    out.push(1);
                    put_string(&mut out, name.as_bytes());
                }
            }
        }
        out.push(u8::from(self.expansion.is_some()));
        if let Some(key) = &self.expansion {
            put_string(&mut out, key.as_bytes());
        }
        let length = out.len() as u32;
        put_u32(&mut out, length);
        out.extend_from_slice(&MAGIC);
        Some(out)
    }
}

#[cfg(any(test, feature = "reimplementation-tests"))]
struct Reader<'a>(&'a [u8]);

#[cfg(any(test, feature = "reimplementation-tests"))]
impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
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

    fn trailer(&mut self) -> Option<Trailer> {
        if self.u32()? != FORMAT {
            return None;
        }
        let mut trailer = Trailer::default();
        for _ in 0..self.u32()? {
            let id = self.u32()?;
            let key = match self.u8()? {
                0 => IdKey::Allocated(self.string()?),
                1 => IdKey::User(self.bytes()?),
                _ => return None,
            };
            trailer.ids.insert(id, key);
        }
        for _ in 0..self.u32()? {
            let type_key = self.bytes()?;
            let source = match self.u8()? {
                0 => Source::Mod { mod_id: self.string()?, version: self.string()? },
                1 => Source::Ztd(self.string()?),
                _ => return None,
            };
            trailer.content.insert(type_key, source);
        }
        if self.u8()? != 0 {
            trailer.expansion = Some(self.string()?);
        }
        self.0.is_empty().then_some(trailer)
    }
}

/// The trailer at the end of `file`, with the length of what comes before it.
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) fn decode(file: &[u8]) -> Option<(usize, Trailer)> {
    let (rest, magic) = file.split_last_chunk::<8>()?;
    let (rest, length) = rest.split_last_chunk::<4>()?;
    let start = rest.len().checked_sub(u32::from_le_bytes(*length) as usize)?;
    if *magic != MAGIC {
        return None;
    }
    Some((start, Reader(&rest[start..]).trailer()?))
}

/// The length of a save stream without its trailer, for comparing with vanilla's.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn world_data_length(file: &[u8]) -> usize {
    decode(file).map_or(file.len(), |(length, _)| length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Trailer {
        Trailer {
            ids: BTreeMap::from([(12, IdKey::Allocated("mod:rock".into())), (19000, IdKey::User(b"caf\xe9".to_vec()))]),
            content: BTreeMap::from([
                (b"objects/other/rock".to_vec(), Source::Mod { mod_id: "mod".into(), version: "1.0.0".into() }),
                (b"objects/other/tree".to_vec(), Source::Ztd("tree.ztd".into())),
            ]),
            expansion: Some("openzt:expansion/Mine".into()),
        }
    }

    #[test]
    fn a_trailer_decodes_to_what_was_encoded() {
        for trailer in [sample(), Trailer { expansion: Some("openzt:expansion/x".into()), ..Trailer::default() }] {
            let mut file = b"world data".to_vec();
            file.extend(trailer.encode().unwrap());
            assert_eq!(decode(&file), Some((10, trailer)));
        }
    }

    #[test]
    fn nothing_to_record_encodes_nothing() {
        assert_eq!(Trailer::default().encode(), None);
    }

    #[test]
    fn a_file_without_a_whole_trailer_has_none() {
        let bytes = sample().encode().unwrap();
        for file in [&b""[..], b"world data", &bytes[1..], &bytes[..bytes.len() - 1]] {
            assert_eq!(decode(file), None);
        }
        let mut longer_than_the_file = bytes.clone();
        let length_at = longer_than_the_file.len() - 12;
        longer_than_the_file[length_at..length_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode(&longer_than_the_file), None);
    }
}
