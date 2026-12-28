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

/// The Complete Collection's own archives. A save records no content for the types they define.
const STOCK_ZTDS: &[&str] = &[
    // The game folder
    "ai.ztd", "ambient.ztd", "animals.ztd", "animals2.ztd", "awards.ztd", "config.ztd", "fences.ztd", "freeform.ztd",
    "fringe.ztd", "global.ztd", "guests.ztd", "items.ztd", "objects.ztd", "paths.ztd", "paths2.ztd", "research.ztd",
    "scenario.ztd", "scenery.ztd", "select.ztd", "sounds.ztd", "staff.ztd", "terrain.ztd", "tiles.ztd", "ui.ztd",
    "ztatb00.ztd", "ztatb01.ztd", "ztatb02.ztd", "ztatb03.ztd", "ztatb04.ztd", "ztatb05.ztd", "ztatb06.ztd",
    "ztatb07.ztd", "ztatb08.ztd", "ztatb09.ztd", "ztatb0a.ztd", "ztatb0b.ztd", "ztatb0d.ztd", "ztatb10.ztd", "zts.ztd",
    // updates, including the other names some downloads had
    "antelope.ztd", "aqtheme1.ztd", "asian black bear.ztd", "asian elephant.ztd", "asian_black_bear.ztd",
    "asian_elephant.ztd", "asian_elephant01.ztd", "asian_elephant02.ztd", "baracuda.ztd", "blackbuck.ztd", "bongo.ztd",
    "fancybld.ztd", "gallim.ztd", "gallim01.ztd", "global06.ztd", "guests7.ztd", "items7.ztd", "kidsdino.ztd",
    "komodo.ztd", "llama.ztd", "magnet.ztd", "magnet01.ztd", "magnet02.ztd", "megathrm.ztd", "mexipack.ztd",
    "mountainlion.ztd", "mountainlion01.ztd", "mt_lion.ztd", "na_theme.ztd", "object06.ztd", "plateo.ztd",
    "plateo01.ztd", "reindeer.ztd", "researm.ztd", "scenari7.ztd", "scenery7.ztd", "scn16.ztd", "scn17.ztd",
    "scn18.ztd", "scn40.ztd", "scn41.ztd", "scn42.ztd", "swordfsh.ztd", "swordfsh01.ztd", "ui7.ztd", "wilddog.ztd",
    "yeti.ztd",
    // dupdate
    "animals7.ztd", "animals8.ztd", "awards5.ztd", "config5.ztd", "global03.ztd", "items5.ztd", "scenari5.ztd",
    "scenery5.ztd", "staff5.ztd", "ui5.ztd",
    // xpack1
    "altsnd2.ztd", "animals5.ztd", "animals6.ztd", "awards3.ztd", "config2.ztd", "fences3.ztd", "freefrm3.ztd",
    "global02.ztd", "guests3.ztd", "items3.ztd", "object01.ztd", "objects3.ztd", "paths4.ztd", "researcj.ztd",
    "scenari3.ztd", "scenery3.ztd", "sounds3.ztd", "staff3.ztd", "terrain3.ztd", "ui3.ztd",
    // xpack2
    "altsnd5.ztd", "animals9.ztd", "animalsa.ztd", "awards6.ztd", "config3.ztd", "fences6.ztd", "freefrm6.ztd",
    "global05.ztd", "guests6.ztd", "items6.ztd", "object05.ztd", "objects6.ztd", "paths6.ztd", "researcl.ztd",
    "scenari6.ztd", "scenery6.ztd", "sounds6.ztd", "staff6.ztd", "terrain6.ztd", "ui6.ztd", "water.ztd",
    // zupdate
    "ai2.ztd", "altsnd1.ztd", "ambient2.ztd", "animals3.ztd", "animals4.ztd", "awards2.ztd", "config1.ztd",
    "fences2.ztd", "freefrm2.ztd", "global01.ztd", "guests2.ztd", "items2.ztd", "paths3.ztd", "scenari2.ztd",
    "scenery2.ztd", "sounds2.ztd", "staff2.ztd", "ui2.ztd",
    // zupdate1
    "ai4.ztd", "altsnd3.ztd", "awards4.ztd", "config4.ztd", "fences4.ztd", "freefrm4.ztd", "guests4.ztd",
    "objects4.ztd", "paths5.ztd", "scenari4.ztd", "scenery4.ztd", "staff4.ztd", "ui4.ztd",
    // The loc folders
    "loc.ztd", "loc2.ztd", "loc3.ztd",
];

impl Source {
    /// Whether the Complete Collection itself supplies this.
    pub(crate) fn is_stock(&self) -> bool {
        matches!(self, Source::Ztd(name) if STOCK_ZTDS.contains(&name.as_str()))
    }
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

/// Replaces a type's recorded source, returning the one it had.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn replace_source(type_key: &[u8], source: Option<Source>) -> Option<Source> {
    let mut ledger = LEDGER.lock().unwrap();
    let previous = match source {
        Some(source) => ledger.types.insert(type_key.to_vec(), Declared { order: 0, source }),
        None => ledger.types.remove(type_key),
    };
    previous.map(|declared| declared.source)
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
    fn test_only_the_games_own_ztds_are_stock() {
        assert!(stock().is_stock());
        assert!(!Source::Ztd("zz_mine.ztd".into()).is_stock());
        assert!(!modded().is_stock());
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
