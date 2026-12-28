//! Which mod or ztd defined each entity type: the source a save's content list names
//! (`dynamic-string-ids-plan.md`).
//!
//! Loading records, in load order, the first source of every `(section, key)` of every type manifest and user-content
//! file, whether or not a later archive replaces the file. The type loader then names the declarations each type needs,
//! and the type's source is the one that first completed them in any one file. A later archive that overrides a type's
//! manifest or `.ai` file therefore does not take the type over, while one that adds a subtype owns that subtype.

use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    sync::{LazyLock, Mutex},
};

use crate::{bfconfigfile, lua_fn, util::virtual_method, vanilla_string::object_bytes};

const GET_CLASS_SLOT: u32 = 0x14;
const TYPE_NAME_OFFSET: u32 = 0x98;
const SUBTYPE_NAME_OFFSET: u32 = 0xa4;

/// Where content comes from. OpenZT mods are named by mod ID, plain `.ztd` content by its lowercase file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    Mod { mod_id: String, version: String },
    Ztd(String),
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Source::Mod { mod_id, version } => write!(f, "{mod_id} {version}"),
            Source::Ztd(name) => f.write_str(name),
        }
    }
}

/// A source, and when in the load it supplied what it is recorded against.
#[derive(Debug, Clone)]
struct Declared {
    order: u32,
    source: Source,
}

struct FileDeclarations {
    first: Declared,
    last: Declared,
    entries: HashMap<(Vec<u8>, Vec<u8>), Declared>,
}

#[derive(Default)]
struct Ledger {
    order: u32,
    files: HashMap<String, FileDeclarations>,
    types: BTreeMap<Vec<u8>, Declared>,
    unmatched: Vec<String>,
}

impl Ledger {
    fn declare(&mut self, file_name: &str, data: &[u8], source: &Source) {
        self.order += 1;
        let declared = Declared { order: self.order, source: source.clone() };
        let file = self
            .files
            .entry(file_name.to_ascii_lowercase())
            .or_insert_with(|| FileDeclarations { first: declared.clone(), last: declared.clone(), entries: HashMap::new() });
        file.last = declared.clone();
        for (section, key) in bfconfigfile::entries(data) {
            file.entries.entry((section.to_vec(), key.to_vec())).or_insert_with(|| declared.clone());
        }
    }

    fn record_type(&mut self, type_key: Vec<u8>, file_name: &str, needs: &[(Vec<u8>, Vec<u8>)]) {
        // A file no archive supplied, such as one a test registers.
        let Some(file) = self.files.get(&file_name.to_ascii_lowercase()) else {
            return;
        };
        let mut completed = &file.first;
        for need in needs {
            let declared = file.entries.get(need).unwrap_or_else(|| {
                let (section, key) = (String::from_utf8_lossy(&need.0), String::from_utf8_lossy(&need.1));
                self.unmatched.push(format!("{file_name}: [{section}] {key}"));
                &file.last
            });
            if declared.order > completed.order {
                completed = declared;
            }
        }
        match self.types.get(&type_key) {
            Some(known) if known.order <= completed.order => {}
            _ => {
                self.types.insert(type_key, completed.clone());
            }
        }
    }
}

static LEDGER: LazyLock<Mutex<Ledger>> = LazyLock::new(Default::default);

/// Whether the type loaders read `file_name` for the types it declares.
pub(crate) fn is_manifest(file_name: &str) -> bool {
    file_name.rsplit_once('.').is_some_and(|(_, extension)| ["cfg", "uca", "ucb", "ucs"].iter().any(|manifest| extension.eq_ignore_ascii_case(manifest)))
}

/// Records what `source` supplies as `file_name`. Call in load order.
pub(crate) fn declare(file_name: &str, data: &[u8], source: &Source) {
    LEDGER.lock().unwrap().declare(file_name, data, source);
}

/// Records that the loader made or updated `entity_type` from the manifest `file_name`, which takes the `needs`
/// `(section, key)` entries to do so. A user-content file needs none.
pub(crate) fn record_type(entity_type: u32, file_name: &[u8], needs: &[(Vec<u8>, Vec<u8>)]) {
    let key = type_key(entity_type);
    LEDGER.lock().unwrap().record_type(key, &String::from_utf8_lossy(file_name), needs);
}

/// `class/type/subtype` of a live entity type, the strings a save names it by.
pub(crate) fn type_key(entity_type: u32) -> Vec<u8> {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, GET_CLASS_SLOT) };
    let class = unsafe { get_class(entity_type) };
    [object_bytes(class), object_bytes(entity_type + TYPE_NAME_OFFSET), object_bytes(entity_type + SUBTYPE_NAME_OFFSET)].join(&b'/')
}

/// Every recorded type key with its source, in key order.
pub(crate) fn type_sources() -> Vec<(Vec<u8>, Source)> {
    LEDGER.lock().unwrap().types.iter().map(|(key, declared)| (key.clone(), declared.source.clone())).collect()
}

/// Declarations the type loader used that [`declare`] did not find in the file.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn unmatched() -> Vec<String> {
    LEDGER.lock().unwrap().unmatched.clone()
}

pub fn init() {
    lua_fn!("list_type_sources", "Lists the mod or ztd that defined each entity type", "list_type_sources()", || {
        let lines: Vec<String> = type_sources().into_iter().map(|(key, source)| format!("{} = {source}", String::from_utf8_lossy(&key))).collect();
        Ok((Some(lines.join("\n")), None::<String>))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock() -> Source {
        Source::Ztd("config.ztd".into())
    }

    fn modded() -> Source {
        Source::Mod { mod_id: "m".into(), version: "1.2.3".into() }
    }

    fn need(section: &str, key: &str) -> (Vec<u8>, Vec<u8>) {
        (section.into(), key.into())
    }

    fn source_of(ledger: &Ledger, key: &str) -> Source {
        ledger.types[key.as_bytes()].source.clone()
    }

    #[test]
    fn test_an_override_does_not_take_a_type_over() {
        let mut ledger = Ledger::default();
        ledger.declare("animals.cfg", b"[animals]\nlion = a.ai\n[subtypes]\nm\n", &stock());
        ledger.declare("Animals.cfg", b"[animals]\nlion = b.ai\nozt = c.ai\n[subtypes]\nm\n", &modded());
        // Read before the stock file, as `animal_x.cfg` is.
        ledger.declare("animal_x.cfg", b"[animals]\nlion = c.ai\n[subtypes]\nm\n", &modded());
        for file in ["animal_x.cfg", "animals.cfg"] {
            ledger.record_type(b"animals/lion/m".into(), file, &[need("animals", "lion"), need("subtypes", "m")]);
        }
        ledger.record_type(b"animals/ozt/m".into(), "animals.cfg", &[need("animals", "ozt"), need("subtypes", "m")]);
        assert_eq!(source_of(&ledger, "animals/lion/m"), stock());
        assert_eq!(source_of(&ledger, "animals/ozt/m"), modded());
        assert!(ledger.unmatched.is_empty());
    }

    #[test]
    fn test_an_added_subtype_belongs_to_its_adder() {
        let mut ledger = Ledger::default();
        ledger.declare("animals.cfg", b"[animals]\nlion = a.ai\n[lion/subtypes]\nm\n", &stock());
        ledger.declare("animals.cfg", b"[animals]\nlion = a.ai\n[lion/subtypes]\nm\ny\n", &modded());
        for subtype in ["m", "y"] {
            let key = format!("animals/lion/{subtype}").into_bytes();
            ledger.record_type(key, "animals.cfg", &[need("animals", "lion"), need("lion/subtypes", subtype)]);
        }
        assert_eq!(source_of(&ledger, "animals/lion/m"), stock());
        assert_eq!(source_of(&ledger, "animals/lion/y"), modded());
    }

    #[test]
    fn test_user_content_and_unknown_declarations() {
        let mut ledger = Ledger::default();
        ledger.declare("animals/x.uca", b"[x]\n", &modded());
        ledger.declare("animals/x.uca", b"[x]\n", &stock());
        ledger.record_type(b"animals/x/m".into(), "animals/X.uca", &[]);
        ledger.record_type(b"animals/y/m".into(), "unsupplied.cfg", &[need("animals", "y")]);
        ledger.record_type(b"animals/z/m".into(), "animals/x.uca", &[need("animals", "z")]);
        assert_eq!(source_of(&ledger, "animals/x/m"), modded());
        assert!(!ledger.types.contains_key(b"animals/y/m".as_slice()));
        assert_eq!(source_of(&ledger, "animals/z/m"), stock());
        assert_eq!(ledger.unmatched, ["animals/x.uca: [animals] z"]);
    }
}
