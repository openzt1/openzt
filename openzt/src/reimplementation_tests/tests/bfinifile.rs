//! Compares the `BFIniFile` ports against vanilla. The game's path string is pointed at temporary files for the length
//! of the test, so the real `zoo.ini` is left alone. Each case runs three poles: vanilla with every `bfinifile` detour
//! switched off, the Rust function, and the address through `.hooked()`.
//!
//! - `BFINIFILE_DETOURS_ENABLED`: every detour is installed.
//! - `BFINIFILE_SETTINGS`: `read`, `write` and the string load and save, with and without the write-back flag.
//! - `BFINIFILE_FILE_NAME`: building the path from the executable's.

use std::{ffi::CString, path::PathBuf};

use openzt_detour::generated::{
    bfinifile::{READ, WRITE},
    bfpathfinderinfo::{GET as BFPATHFINDERINFO_GET, INIT as BFPATHFINDERINFO_INIT},
    standalone::{LOAD_INI_DEBUG_SETTINGS, LOAD_INI_VALUE_FLOAT, LOAD_INI_VALUE_STRING, SAVE_INI_VALUE_STRING},
};
use tracing::error;

use crate::{
    bfinifile::{
        self, live_support, BUFFER_RVA, DELTA_LOG0_RVA, DELTA_LOG1_RVA, GET_FILE_NAME, LOG_CUTOFF_RVA, PATH_STRING_RVA, SEND_DEBUGGER_RVA,
        SEND_LOGFILE_RVA, SEND_MESSAGE_BOX_RVA, WRITE_BACK_RVA,
    },
    bfpathfinder::{self, PATHFINDER_INFO_INIT_FLAG_RVA, PATHFINDER_INFO_RVA},
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_success_line},
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, c_string_bytes, VanillaString},
};

const MAX_FAILURES: usize = 20;

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

const POLES: [Pole; 3] = [Pole::Vanilla, Pole::Port, Pole::Hooked];

fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    let switched = crate::detour_toggles::set_enabled(false, |module, _| module.contains("bfinifile"));
    let result = body();
    crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
    result
}

fn with_vanilla_pathfinder_info<R>(body: impl FnOnce() -> R) -> R {
    let switched = crate::detour_toggles::set_enabled(false, |module, _| {
        module.contains("bfinifile") || module.contains("bfpathfinder") || module.contains("std_containers") || module.contains("std_vectors")
    });
    let result = body();
    crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
    result
}

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn each_pole<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, mut run: impl FnMut(Pole) -> T) -> T {
    let [vanilla, port, hooked] = POLES.map(&mut run);
    if failures.len() < MAX_FAILURES {
        if vanilla != port {
            failures.push(format!("{label}: vanilla={vanilla:?} port={port:?}"));
        } else if vanilla != hooked {
            failures.push(format!("{label}: vanilla={vanilla:?} hooked={hooked:?}"));
        }
    }
    vanilla
}

/// The game's path string holding a temporary file's path, restored and the files removed on drop.
pub(crate) struct RedirectedPath {
    saved: [u32; 3],
    path: CString,
    files: Vec<PathBuf>,
}

impl RedirectedPath {
    pub(crate) fn new() -> Self {
        // Builds the string if nothing has yet, so the game does not rebuild over ours.
        bfinifile::file_name();
        Self { saved: get_from_memory(address(PATH_STRING_RVA)), path: CString::default(), files: Vec::new() }
    }

    /// Points the game at a new file holding `contents`.
    pub(crate) fn point_at(&mut self, name: &str, contents: &str) -> PathBuf {
        let file = std::env::temp_dir().join(format!("openzt_bfinifile_{}_{name}.ini", std::process::id()));
        if let Err(e) = std::fs::write(&file, contents) {
            error!("BFINIFILE: cannot write {file:?}: {e}");
        }
        self.path = CString::new(file.to_string_lossy().into_owned()).unwrap_or_default();
        let begin = self.path.as_ptr() as u32;
        let end = begin + self.path.as_bytes().len() as u32;
        save_to_memory(address(PATH_STRING_RVA), [begin, end, end + 1]);
        self.files.push(file.clone());
        file
    }
}

impl Drop for RedirectedPath {
    fn drop(&mut self) {
        save_to_memory(address(PATH_STRING_RVA), self.saved);
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
    }
}

fn buffer_text() -> String {
    c_string_bytes(address(BUFFER_RVA)).escape_ascii().to_string()
}

fn file_text(file: &PathBuf) -> String {
    std::fs::read(file).map_or_else(|e| format!("unreadable: {e}"), |bytes| bytes.escape_ascii().to_string())
}

/// The bytes and capacity of the string at `string`, whose buffer is then released.
fn take_string(string: u32) -> (Vec<u8>, u32) {
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(string);
    let bytes = vanilla_string::range_bytes(begin, end);
    vanilla_string::free_buffer(string);
    (bytes, capacity_end - begin)
}

fn read(pole: Pole, section: &VanillaString, key: &VanillaString, default: i32) -> i32 {
    let (section_at, key_at) = (section.as_ptr(), key.as_ptr());
    match pole {
        Pole::Vanilla => with_vanilla(|| unsafe { READ.vanilla()(section_at, key_at, default as u32) as i32 }),
        Pole::Port => bfinifile::read(section_at as u32, key_at as u32, default),
        Pole::Hooked => unsafe { READ.hooked()(section_at, key_at, default as u32) as i32 },
    }
}

fn read_float(pole: Pole, section: &VanillaString, key: &VanillaString, default: f32) -> u32 {
    let (section_at, key_at) = (section.as_ptr(), key.as_ptr());
    let value = match pole {
        Pole::Vanilla => with_vanilla(|| unsafe { LOAD_INI_VALUE_FLOAT.vanilla()(section_at, key_at, default) }),
        Pole::Port => bfinifile::load_value_float(section_at as u32, key_at as u32, default),
        Pole::Hooked => unsafe { LOAD_INI_VALUE_FLOAT.hooked()(section_at, key_at, default) },
    };
    value.to_bits()
}

fn settings_text() -> String {
    format!(
        "[t]\r\nnum=123\r\nneg=-45\r\nplus=  +7  \r\nword=abc\r\nempty=\r\nbig=99999999999\r\nsuffix=12abc\r\nhex=0x10\r\nquoted=\"55\"\r\nsign=-\r\nlong={}\r\n",
        "7".repeat(1200)
    )
}

const KEYS: [&str; 13] = ["num", "neg", "plus", "word", "empty", "big", "suffix", "hex", "quoted", "sign", "long", "NUM", "missing"];

fn check_reads(failures: &mut Vec<String>, path: &mut RedirectedPath) {
    path.point_at("read", &settings_text());
    for section in ["t", "nosection"] {
        let section_string = VanillaString::new(section);
        for key in KEYS {
            let key_string = VanillaString::new(key);
            for default in [-1000, 0, i32::MAX, i32::MIN] {
                each_pole(failures, &format!("read([{section}] {key}, {default})"), |pole| (read(pole, &section_string, &key_string, default), buffer_text()));
            }
            let default = VanillaString::new("fall back ");
            each_pole(failures, &format!("LoadIniValueString([{section}] {key})"), |pole| {
                let mut out = [0u32; 3];
                let out_at = out.as_mut_ptr() as u32;
                let (section_at, key_at, default_at) = (section_string.as_ptr(), key_string.as_ptr(), default.as_ptr());
                let returned = match pole {
                    Pole::Vanilla => with_vanilla(|| unsafe { LOAD_INI_VALUE_STRING.vanilla()(out_at as *const u32, section_at, key_at, default_at) as u32 }),
                    Pole::Port => bfinifile::load_value_string(out_at, section_at as u32, key_at as u32, default_at as u32),
                    Pole::Hooked => unsafe { LOAD_INI_VALUE_STRING.hooked()(out_at as *const u32, section_at, key_at, default_at) as u32 },
                };
                (returned == out_at, take_string(out_at), buffer_text())
            });
        }
    }
}

fn check_writes(failures: &mut Vec<String>, path: &mut RedirectedPath) {
    let section = VanillaString::new("w");
    let key = VanillaString::new("k");
    for value in [0, 5, -1, i32::MIN, i32::MAX] {
        let written = each_pole(failures, &format!("write({value})"), |pole| {
            let file = path.point_at("write", "[other]\r\nx=1\r\n");
            let (section_at, key_at) = (section.as_ptr(), key.as_ptr());
            match pole {
                Pole::Vanilla => with_vanilla(|| unsafe { WRITE.vanilla()(section_at, key_at, value) }),
                Pole::Port => bfinifile::write(section_at as u32, key_at as u32, value),
                Pole::Hooked => unsafe { WRITE.hooked()(section_at, key_at, value) },
            }
            file_text(&file)
        });
        if !written.contains(&format!("k={value}")) {
            failures.push(format!("write({value}) left {written:?}"));
        }
    }
    for text in ["", "a value", "spaced  ", "7"] {
        let value = VanillaString::new(text);
        each_pole(failures, &format!("SaveIniValueString({text:?})"), |pole| {
            let file = path.point_at("save", "[w]\r\nk=old\r\n");
            let (section_at, key_at, value_at) = (section.as_ptr(), key.as_ptr(), value.as_ptr());
            match pole {
                Pole::Vanilla => with_vanilla(|| unsafe { SAVE_INI_VALUE_STRING.vanilla()(section_at, key_at, value_at) }),
                Pole::Port => bfinifile::save_value_string(section_at as u32, key_at as u32, value_at as u32),
                Pole::Hooked => unsafe { SAVE_INI_VALUE_STRING.hooked()(section_at, key_at, value_at) },
            }
            file_text(&file)
        });
    }
}

/// With the flag set, a read writes what it read back, the default included.
fn check_write_back(failures: &mut Vec<String>, path: &mut RedirectedPath) {
    let flag = address(WRITE_BACK_RVA);
    let saved: u8 = get_from_memory(flag);
    save_to_memory(flag, 1u8);
    let section = VanillaString::new("b");
    for key in ["present", "absent"] {
        let key_string = VanillaString::new(key);
        let (_, written) = each_pole(failures, &format!("read of {key:?} with write-back"), |pole| {
            let file = path.point_at("back", "[b]\r\npresent= 12abc\r\n");
            (read(pole, &section, &key_string, 77), file_text(&file))
        });
        if !written.contains(key) {
            failures.push(format!("write-back did not leave {key:?} in the file: {written:?}"));
        }
    }
    save_to_memory(flag, saved);
}

pub(crate) fn run_bfinifile_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFINIFILE_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

fn check_float_reads(failures: &mut Vec<String>, path: &mut RedirectedPath) {
    path.point_at(
        "float",
        "[f]\r\nint=42\r\nfrac=1.75\r\nneg=-0.25\r\nplus=  +3.5  \r\nsci=1.5e2\r\nsci_neg=2.5E-1\r\nword=abc\r\nempty=\r\nsuffix=12.5abc\r\ndot=.5\r\ntrail=5.\r\nsign=-\r\n",
    );
    let keys = ["int", "frac", "neg", "plus", "sci", "sci_neg", "word", "empty", "suffix", "dot", "trail", "sign", "missing"];
    for section in ["f", "nosection"] {
        let section_string = VanillaString::new(section);
        for key in keys {
            let key_string = VanillaString::new(key);
            for default in [0.0f32, 1.0, 15.0, -2.5, 0.0078125, -0.0078125] {
                each_pole(failures, &format!("LoadIniValueFloat([{section}] {key}, {default})"), |pole| {
                    (read_float(pole, &section_string, &key_string, default), buffer_text())
                });
            }
        }
    }
}

fn check_debug_settings(failures: &mut Vec<String>, path: &mut RedirectedPath) {
    let saved_log_cutoff: i32 = get_from_memory(address(LOG_CUTOFF_RVA));
    let saved_send_logfile: u8 = get_from_memory(address(SEND_LOGFILE_RVA));
    let saved_send_debugger: u8 = get_from_memory(address(SEND_DEBUGGER_RVA));
    let saved_send_message_box: u8 = get_from_memory(address(SEND_MESSAGE_BOX_RVA));
    let saved_delta_log0: i32 = get_from_memory(address(DELTA_LOG0_RVA));
    let saved_delta_log1: i32 = get_from_memory(address(DELTA_LOG1_RVA));

    let configs = [
        ("defaults", ""),
        (
            "custom",
            "[debug]\r\nlogCutoff=3\r\nsendLogfile=1\r\nsendDebugger=2\r\nsendMessageBox=0\r\ndeltaLog0=17\r\ndeltaLog1=-5\r\n",
        ),
        (
            "edge",
            "[debug]\r\nlogCutoff=notanumber\r\nsendLogfile=0\r\nsendDebugger=1\r\nsendMessageBox=99\r\ndeltaLog0=\r\ndeltaLog1=42abc\r\n",
        ),
    ];

    for (name, ini) in configs {
        path.point_at(&format!("debug_{name}"), ini);
        each_pole(failures, &format!("LoadIniDebugSettings({name})"), |pole| {
            save_to_memory(address(LOG_CUTOFF_RVA), 11i32);
            save_to_memory(address(SEND_LOGFILE_RVA), 1u8);
            save_to_memory(address(SEND_DEBUGGER_RVA), 0u8);
            save_to_memory(address(SEND_MESSAGE_BOX_RVA), 1u8);
            save_to_memory(address(DELTA_LOG0_RVA), 22i32);
            save_to_memory(address(DELTA_LOG1_RVA), -33i32);
            let ret = match pole {
                Pole::Vanilla => with_vanilla(|| unsafe { LOAD_INI_DEBUG_SETTINGS.vanilla()() }) & 0xff,
                Pole::Port => bfinifile::load_ini_debug_settings() & 0xff,
                Pole::Hooked => unsafe { LOAD_INI_DEBUG_SETTINGS.hooked()() & 0xff },
            };
            (
                ret,
                get_from_memory::<i32>(address(LOG_CUTOFF_RVA)),
                get_from_memory::<u8>(address(SEND_LOGFILE_RVA)),
                get_from_memory::<u8>(address(SEND_DEBUGGER_RVA)),
                get_from_memory::<u8>(address(SEND_MESSAGE_BOX_RVA)),
                get_from_memory::<i32>(address(DELTA_LOG0_RVA)),
                get_from_memory::<i32>(address(DELTA_LOG1_RVA)),
                buffer_text(),
            )
        });
    }

    save_to_memory(address(LOG_CUTOFF_RVA), saved_log_cutoff);
    save_to_memory(address(SEND_LOGFILE_RVA), saved_send_logfile);
    save_to_memory(address(SEND_DEBUGGER_RVA), saved_send_debugger);
    save_to_memory(address(SEND_MESSAGE_BOX_RVA), saved_send_message_box);
    save_to_memory(address(DELTA_LOG0_RVA), saved_delta_log0);
    save_to_memory(address(DELTA_LOG1_RVA), saved_delta_log1);
}

pub(crate) fn run_bfinifile_settings_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    {
        let mut path = RedirectedPath::new();
        check_reads(&mut failures, &mut path);
        check_float_reads(&mut failures, &mut path);
        check_debug_settings(&mut failures, &mut path);
        check_writes(&mut failures, &mut path);
        check_write_back(&mut failures, &mut path);
    }
    finish_test("BFINIFILE_SETTINGS", failures, failure_log)
}

pub(crate) fn run_bfpathfinderinfo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    {
        let mut path = RedirectedPath::new();
        let configs = [
            ("defaults", ""),
            (
                "custom",
                "[AI]\r\nMapSize=64\r\nMinCost=5\r\nNodeMax=1200\r\nCostMax=450\r\nVectorIncrement=32\r\nHeuristic=1.75\r\nEstimateFunc=2\r\nAllowDiagonalMoves=0\r\n",
            ),
            (
                "edge",
                "[AI]\r\nMapSize=-1\r\nHeuristic=notanumber\r\nAllowDiagonalMoves=2\r\n",
            ),
        ];
        for (name, ini) in configs {
            path.point_at(&format!("pfinfo_{name}"), ini);
            each_pole(&mut failures, &format!("BFPathFinderInfo::init({name})"), |pole| {
                let mut buf = [0xAAu8; 0x20];
                let ptr = buf.as_mut_ptr() as u32;
                let ret = match pole {
                    Pole::Vanilla => with_vanilla_pathfinder_info(|| unsafe { BFPATHFINDERINFO_INIT.vanilla()(ptr as *const u32) }) & 0xff,
                    Pole::Port => u32::from(bfpathfinder::pathfinder_info_init(ptr)),
                    Pole::Hooked => unsafe { BFPATHFINDERINFO_INIT.hooked()(ptr as *const u32) & 0xff },
                };
                (ret, buf)
            });
        }

        // Test BFPathFinderInfo::get (both uninitialized and already-initialized paths), restoring the global singleton.
        let flag_addr = address(PATHFINDER_INFO_INIT_FLAG_RVA);
        let info_addr = address(PATHFINDER_INFO_RVA);
        let saved_flag: u8 = get_from_memory(flag_addr);
        let saved_info: [u8; 0x20] = get_from_memory(info_addr);

        path.point_at("pfinfo_get", "[AI]\r\nMapSize=40\r\nMinCost=3\r\nNodeMax=600\r\nCostMax=350\r\nVectorIncrement=16\r\nHeuristic=1.25\r\nEstimateFunc=0\r\nAllowDiagonalMoves=1\r\n");
        for initial_flag in [0u8, 1u8] {
            each_pole(&mut failures, &format!("BFPathFinderInfo::get(flag={initial_flag})"), |pole| {
                save_to_memory(flag_addr, initial_flag);
                save_to_memory(info_addr, [0x55u8; 0x20]);
                let ret = match pole {
                    Pole::Vanilla => with_vanilla_pathfinder_info(|| unsafe { BFPATHFINDERINFO_GET.vanilla()() }),
                    Pole::Port => bfpathfinder::pathfinder_info_get(),
                    Pole::Hooked => unsafe { BFPATHFINDERINFO_GET.hooked()() },
                };
                let after_flag: u8 = get_from_memory(flag_addr);
                let after_info: [u8; 0x20] = get_from_memory(info_addr);
                (ret, after_flag, after_info)
            });
        }

        save_to_memory(flag_addr, saved_flag);
        save_to_memory(info_addr, saved_info);
    }
    finish_test("BFPATHFINDERINFO_LIVE", failures, failure_log)
}

pub(crate) fn run_bfinifile_file_name_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    bfinifile::file_name();
    let string = address(PATH_STRING_RVA);
    let saved: [u32; 3] = get_from_memory(string);
    let [vanilla, port] = [Pole::Vanilla, Pole::Port].map(|pole| {
        vanilla_string::construct_buffer(string, 8);
        save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
        let returned = match pole {
            Pole::Vanilla => unsafe { GET_FILE_NAME.vanilla()() },
            _ => bfinifile::file_name() as *const u32,
        };
        let returned_begin = returned == get_from_memory::<u32>(string) as *const u32;
        (returned_begin, take_string(string))
    });
    save_to_memory(string, saved);
    if vanilla != port {
        failures.push(format!("getFileName: vanilla={vanilla:?} port={port:?}"));
    }
    if !vanilla.1 .0.ends_with(b".ini") {
        failures.push(format!("getFileName gave {:?}", vanilla.1 .0.escape_ascii().to_string()));
    }
    finish_test("BFINIFILE_FILE_NAME", failures, failure_log)
}

/// Live real-vs-port test for `sGetKey` (`0x004cab6a`).
pub(crate) fn run_ztscenario_s_get_key_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use openzt_detour::generated::standalone::S_GET_KEY;

    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::vanilla_string::VanillaString;

    let mut failures = Vec::new();
    {
        let mut path = RedirectedPath::new();
        path.point_at(
            "scenario_keys",
            "[scenario]\r\nkey_zero=0\r\nkey_one=1\r\nkey_two=2\r\nkey_neg=-5\r\nkey_bad=notanumber\r\n",
        );

        let keys: [&[u8]; 7] = [b"", b"key_zero", b"key_one", b"key_two", b"key_neg", b"key_bad", b"key_missing"];
        for key_bytes in keys {
            let key_label = String::from_utf8_lossy(key_bytes);
            each_pole(&mut failures, &format!("sGetKey({key_label:?})"), |pole| {
                let key = VanillaString::from_bytes(key_bytes);
                let ptr = key.as_ptr() as *const c_void;
                match pole {
                    Pole::Vanilla => with_ports_off(&["bfinifile", "std_containers", "ztscenario::keys"], || unsafe {
                        S_GET_KEY.vanilla()(ptr)
                    }),
                    Pole::Port => crate::ztscenario::keys::s_get_key(ptr as u32),
                    Pole::Hooked => unsafe { S_GET_KEY.hooked()(ptr) },
                }
            });
        }
    }
    finish_test("ZTSCENARIO_S_GET_KEY_LIVE", failures, failure_log)
}

/// Live real-vs-port test for `sSetKey` (`0x0048a80a`).
pub(crate) fn run_ztscenario_s_set_key_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    use openzt_detour::generated::standalone::S_SET_KEY;

    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::vanilla_string::VanillaString;

    let mut failures = Vec::new();
    {
        let mut path = RedirectedPath::new();
        let cases: [(&[u8], i32); 5] = [
            (b"key_new", 0),
            (b"key_existing", 1),
            (b"key_neg", -5),
            (b"key_large", 123456),
            (b"", 2),
        ];

        for (index, (key_bytes, value)) in cases.into_iter().enumerate() {
            let key_label = String::from_utf8_lossy(key_bytes);
            each_pole(&mut failures, &format!("sSetKey({key_label:?}, {value})"), |pole| {
                let file = path.point_at(
                    &format!("scenario_set_{index}_{pole:?}"),
                    "[scenario]\r\nkey_existing=3\r\n",
                );
                let key = VanillaString::from_bytes(key_bytes);
                let ptr = key.as_ptr() as *const c_void;
                match pole {
                    Pole::Vanilla => with_ports_off(&["bfinifile", "std_containers", "ztscenario::keys"], || unsafe {
                        S_SET_KEY.vanilla()(ptr, value);
                    }),
                    Pole::Port => crate::ztscenario::keys::s_set_key(ptr as u32, value),
                    Pole::Hooked => unsafe { S_SET_KEY.hooked()(ptr, value) },
                }
                file_text(&file)
            });
        }
    }
    finish_test("ZTSCENARIO_S_SET_KEY_LIVE", failures, failure_log)
}
