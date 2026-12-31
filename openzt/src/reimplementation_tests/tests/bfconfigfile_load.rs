//! Compares the ports that construct and load a `BFConfigFile` against vanilla: the four constructors, both forms of
//! `attempt` and `acquire(path)`. Each case runs three poles: vanilla with every `bfconfigfile` detour switched off, the
//! Rust function, and the address through `.hooked()`. All poles use the same object, path and text, as the constructors
//! keep a byte of one of them.

use openzt_detour::generated::bfconfigfile::{ACQUIRE_0, ATTEMPT_0, ATTEMPT_1, CONSTRUCTOR_0, CONSTRUCTOR_1, CONSTRUCTOR_2, CONSTRUCTOR_3};

use crate::{
    bfconfigfile,
    globals::get_module_base,
    reimplementation_tests::{
        harness::finish_test,
        synthetic_config::SyntheticConfig,
        tests::bfconfigfile_build::{dump_config, table_size, with_vanilla},
    },
    resource_manager::lazyresourcemap::get_ref_count,
    util::{get_from_memory, save_to_memory},
};

const MAX_FAILURES: usize = 20;
const LOADING_PATH_RVA: u32 = 0x0063_80e8 - 0x40_0000;
const OLD_TEXT: &[u8] = b"[old]\nkept = 1\n";

#[derive(Clone, Copy)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

#[derive(Clone, Copy, Debug)]
enum Load {
    ConstructEmpty,
    ConstructFromPath,
    ConstructFromString,
    ConstructFromData,
    AttemptPath,
    AttemptData,
    Acquire,
}

const CONSTRUCTORS: [Load; 4] = [Load::ConstructEmpty, Load::ConstructFromPath, Load::ConstructFromString, Load::ConstructFromData];
const LOADS: [Load; 3] = [Load::AttemptPath, Load::AttemptData, Load::Acquire];

/// What a case loads: the file's path, and its text for the forms that take the text itself.
struct Source<'a> {
    path: u32,
    text: &'a [u8],
}

impl Source<'_> {
    fn data(&self) -> u32 {
        if self.text.is_empty() {
            0
        } else {
            self.text.as_ptr() as u32
        }
    }
}

/// Runs one pole, returning the function's answer: whether `this` came back for a constructor, the result of `attempt`,
/// and nothing for `acquire`.
fn run(pole: Pole, load: Load, config: u32, source: &Source) -> Option<bool> {
    let this = config as *const u32;
    let (path, data, size) = (source.path, source.data(), source.text.len() as u32);
    let string = [path, 0, 0];
    let string_address = string.as_ptr() as u32;
    let returned_this = |result: u32| Some(result == config);
    let vanilla = || unsafe {
        match load {
            Load::ConstructEmpty => returned_this(CONSTRUCTOR_2.vanilla()(this) as u32),
            Load::ConstructFromPath => returned_this(CONSTRUCTOR_0.vanilla()(this, path as *const u8) as u32),
            Load::ConstructFromString => returned_this(CONSTRUCTOR_1.vanilla()(this, string_address as *const u8) as u32),
            Load::ConstructFromData => returned_this(CONSTRUCTOR_3.vanilla()(this, data as i32, size) as u32),
            Load::AttemptPath => Some(ATTEMPT_0.vanilla()(this, path as *const i8)),
            Load::AttemptData => Some(ATTEMPT_1.vanilla()(this, data as *const i8, size)),
            Load::Acquire => {
                ACQUIRE_0.vanilla()(this, path as *const u8);
                None
            }
        }
    };
    match pole {
        Pole::Vanilla => with_vanilla(vanilla),
        Pole::Port => match load {
            Load::ConstructEmpty => {
                bfconfigfile::construct(config);
                Some(true)
            }
            Load::ConstructFromPath => {
                bfconfigfile::construct_from_path(config, path);
                Some(true)
            }
            Load::ConstructFromString => {
                bfconfigfile::construct_from_string(config, string_address);
                Some(true)
            }
            Load::ConstructFromData => {
                bfconfigfile::construct_from_data(config, data, size);
                Some(true)
            }
            Load::AttemptPath => Some(bfconfigfile::attempt(config, path)),
            Load::AttemptData => Some(bfconfigfile::attempt_data(config, data, size)),
            Load::Acquire => {
                bfconfigfile::attempt(config, path);
                None
            }
        },
        Pole::Hooked => unsafe {
            match load {
                Load::ConstructEmpty => returned_this(CONSTRUCTOR_2.hooked()(this) as u32),
                Load::ConstructFromPath => returned_this(CONSTRUCTOR_0.hooked()(this, path as *const u8) as u32),
                Load::ConstructFromString => returned_this(CONSTRUCTOR_1.hooked()(this, string_address as *const u8) as u32),
                Load::ConstructFromData => returned_this(CONSTRUCTOR_3.hooked()(this, data as i32, size) as u32),
                Load::AttemptPath => Some(ATTEMPT_0.hooked()(this, path as *const i8)),
                Load::AttemptData => Some(ATTEMPT_1.hooked()(this, data as *const i8, size)),
                Load::Acquire => {
                    ACQUIRE_0.hooked()(this, path as *const u8);
                    None
                }
            }
        },
    }
}

#[derive(Debug, PartialEq)]
struct Outcome {
    returned: Option<bool>,
    comparator: u8,
    /// The head node's colour and whether its children point back at it.
    head: (u8, bool, bool),
    dump: String,
    interned: u32,
    loading_path: u32,
    holders: Option<u32>,
}

fn check(failures: &mut Vec<String>, label: &str, load: Load, object: &mut [u32; 3], source: &Source, synthetic: Option<&SyntheticConfig>) -> (Option<bool>, u32) {
    let constructs = CONSTRUCTORS.iter().any(|&constructor| constructor as u8 == load as u8);
    let config = object.as_mut_ptr() as u32;
    let loading_path = get_module_base("zoo.exe") as u32 + LOADING_PATH_RVA;
    let mut sections = 0;
    let outcomes = [Pole::Vanilla, Pole::Port, Pole::Hooked].map(|pole| {
        let size_before = table_size();
        *object = [0xcccc_cccc; 3];
        if !constructs {
            bfconfigfile::construct(config);
            bfconfigfile::parse(config, OLD_TEXT);
        }
        save_to_memory(loading_path, 0xdead_beefu32);
        let returned = run(pole, load, config, source);
        let head: u32 = get_from_memory(config);
        sections = get_from_memory(config + 4);
        let outcome = Outcome {
            returned,
            comparator: get_from_memory(config + 8),
            head: (get_from_memory(head), get_from_memory::<u32>(head + 8) == head, get_from_memory::<u32>(head + 0xc) == head),
            dump: dump_config(config),
            interned: table_size().wrapping_sub(size_before),
            loading_path: get_from_memory(loading_path),
            holders: synthetic.and_then(|synthetic| get_ref_count(synthetic.path())),
        };
        bfconfigfile::destroy(config);
        outcome
    });
    save_to_memory(loading_path, 0u32);
    let [vanilla, port, hooked] = outcomes;
    if failures.len() < MAX_FAILURES {
        if vanilla != port {
            failures.push(format!("{label} {load:?}: vanilla={vanilla:?} port={port:?}"));
        } else if vanilla != hooked {
            failures.push(format!("{label} {load:?}: vanilla={vanilla:?} hooked={hooked:?}"));
        }
    }
    (vanilla.returned, sections)
}

pub(crate) fn run_bfconfigfile_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCONFIGFILE_LOAD";
    let mut failures = Vec::new();
    let mut object = [0u32; 3];
    let large: String = std::iter::once("[long]\r\n".to_string()).chain((0..40).map(|index| format!("k{index} = v{index}\r\n"))).collect();
    let texts = ["[a]\r\nk = v\r\n[b]\r\nx = 1\r\nx = 2\r\n", "", "; only a comment\r\n", "k = v before any section\r\n", large.as_str()];

    let mut loaded = 0;
    for (number, text) in texts.iter().enumerate() {
        let synthetic = SyntheticConfig::new(text);
        let source = Source { path: synthetic.path_cstr().as_ptr() as u32, text: text.as_bytes() };
        for load in CONSTRUCTORS.into_iter().chain(LOADS) {
            let (returned, sections) = check(&mut failures, &format!("text {number}"), load, &mut object, &source, Some(&synthetic));
            if matches!(load, Load::AttemptPath) && returned == Some(true) && sections > 0 {
                loaded += 1;
            }
        }
    }
    if loaded != 2 {
        failures.push(format!("{loaded} of the texts loaded through attempt, expected 2"));
    }

    // A missing file leaves a config holding what it held.
    let missing = Source { path: c"openzt_synth/no_such_file.cfg".as_ptr() as u32, text: b"" };
    for load in [Load::ConstructFromPath, Load::ConstructFromString, Load::AttemptPath, Load::Acquire] {
        let (returned, sections) = check(&mut failures, "missing file", load, &mut object, &missing, None);
        if matches!(load, Load::AttemptPath) && (returned != Some(false) || sections != 1) {
            failures.push(format!("attempt of a missing file answered {returned:?} and left {sections} sections"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
