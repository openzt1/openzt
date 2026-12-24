//! Compares the ports that build a `BFConfigFile` (`parse`, `addBlock`, `addKeyVal`, the string table's `addString` and
//! the destructor) against vanilla. Each case runs three poles: vanilla with every `bfconfigfile` detour switched off, so
//! its `parse` reaches its own `addBlock`, `addKeyVal` and `addString`; the Rust function; and the address through
//! `.hooked()`.
//!
//! - `BFCONFIGFILE_BUILD_STEPS`: `addString`, `addBlock`, `addKeyVal` and the destructor on their own.
//! - `BFCONFIGFILE_PARSE`: `parse` over hand-written edge cases, seeded random text and shipped config files.

use std::fmt::Write as _;

use openzt_detour::generated::{
    bfconfigfile::{ADD_BLOCK, ADD_KEY_VAL, DESTRUCTOR, PARSE},
    bfconfigstringtable::ADD_STRING,
};

use crate::{
    bfconfigfile,
    bfunittype::ScratchConfig,
    globals::get_module_base,
    reimplementation_tests::{harness::finish_test, tests::app_config::shipped_config_paths},
    resource_manager::lazyresourcemap::get_file,
    util::get_from_memory,
    vanilla_rbtree::{rb_string_map_find, rb_validate},
    vanilla_string::c_string_bytes,
};

const MAX_FAILURES: usize = 20;
const FREELIST_TABLE_RVA: u32 = 0x0023_8000;
/// The freelist of the `0x20`-byte blocks every node of a config's trees comes from.
const NODE_FREELIST: u32 = (bfconfigfile::TREE_NODE_SIZE - 1) >> 3;
const RANDOM_CASES: usize = 300;

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

const POLES: [Pole; 3] = [Pole::Vanilla, Pole::Port, Pole::Hooked];

/// Runs `body` with every detour of the `bfconfigfile` module off, so a vanilla body reaches vanilla's own callees.
pub(super) fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    let switched = crate::detour_toggles::set_enabled(false, |module, _| module.contains("bfconfigfile"));
    let result = body();
    crate::detour_toggles::set_enabled(true, |module, name| switched.iter().any(|entry| *entry == format!("{module}::{name}")));
    result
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

pub(super) fn table_size() -> u32 {
    get_from_memory(bfconfigfile::string_table() + 4)
}

/// A config string: its text, its reference count in the string table and whether it is the table's own copy.
fn describe_string(string: u32, out: &mut String) {
    let bytes = c_string_bytes(string);
    let (interned, count) = rb_string_map_find(bfconfigfile::string_table(), &bytes)
        .map_or((false, 0), |node| (get_from_memory::<u32>(node + 0x10) == string, get_from_memory::<u32>(node + 0x1c)));
    let _ = write!(out, " \"{}\"x{count}{}", bytes.escape_ascii(), if interned { "" } else { "!" });
}

/// The subtree at `node` with its shape and colours.
fn dump_tree(node: u32, out: &mut String, payload: &dyn Fn(u32, &mut String)) {
    if node == 0 {
        out.push('-');
        return;
    }
    out.push('(');
    out.push(if get_from_memory::<u8>(node) == 0 { 'r' } else { 'b' });
    payload(node, out);
    dump_tree(get_from_memory(node + 0x8), out, payload);
    dump_tree(get_from_memory(node + 0xc), out, payload);
    out.push(')');
}

/// Everything a config holds. A tree that is not well formed says so in the dump.
pub(super) fn dump_config(config: u32) -> String {
    let mut out = String::new();
    if let Err(error) = rb_validate(config) {
        let _ = write!(out, "INVALID sections: {error} ");
    }
    let head: u32 = get_from_memory(config);
    let _ = write!(out, "{} sections ", get_from_memory::<u32>(config + 4));
    dump_tree(get_from_memory(head + 4), &mut out, &|section, out| {
        describe_string(get_from_memory(section + 0x10), out);
        if let Err(error) = rb_validate(section + 0x14) {
            let _ = write!(out, "INVALID keys: {error} ");
        }
        let keys: u32 = get_from_memory(section + 0x14);
        let _ = write!(out, " {} keys ", get_from_memory::<u32>(section + 0x18));
        dump_tree(get_from_memory(keys + 4), out, &|key, out| {
            describe_string(get_from_memory(key + 0x10), out);
            let (begin, end, capacity_end): (u32, u32, u32) = (get_from_memory(key + 0x14), get_from_memory(key + 0x18), get_from_memory(key + 0x1c));
            let _ = write!(out, " [{}/{}]", (end - begin) / 4, (capacity_end - begin) / 4);
            for slot in (begin..end).step_by(4) {
                describe_string(get_from_memory(slot), out);
            }
        });
    });
    out
}

fn empty_config() -> ScratchConfig {
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    config
}

fn parse_pole(pole: Pole, config: u32, text: &[u8]) -> bool {
    let (data, size) = (text.as_ptr() as *const i8, text.len() as u32);
    match pole {
        Pole::Vanilla => with_vanilla(|| unsafe { PARSE.vanilla()(config as *const u32, data, size) }),
        Pole::Port => bfconfigfile::parse(config, text),
        Pole::Hooked => unsafe { PARSE.hooked()(config as *const u32, data, size) },
    }
}

/// Parses `texts` one after another into one config per pole. Returns the number of sections held at the end.
fn check_parse(failures: &mut Vec<String>, label: &str, texts: &[&[u8]]) -> u32 {
    let mut sections = 0;
    each_pole(failures, label, |pole| {
        let size_before = table_size();
        let config = empty_config();
        let loaded: Vec<bool> = texts.iter().map(|text| parse_pole(pole, config.address(), text)).collect();
        let dump = dump_config(config.address());
        let interned = table_size().wrapping_sub(size_before);
        sections = config.entries();
        unsafe { config.release() };
        let left_over = table_size().wrapping_sub(size_before);
        unsafe { config.tear_down() };
        (loaded, dump, interned, left_over)
    });
    sections
}

/// Texts whose handling differs from a conventional INI reader's, or that end part way through something.
const EDGE_CASES: &[&[u8]] = &[
    b"",
    b"\r\n",
    b"[a]\r\nk=v\r\n",
    b"[a]\nk=v",
    b"[a]",
    b"[",
    b"[a",
    b"[a\r\nk=v\r\n[b]\r\nx=1",
    b"[unterminated\nk = v\n[ok]\nk=w\n",
    b"[]\nk=v\n",
    b"[   ]\nk=v\n[x]\n",
    b"[ spaced name ] trailing junk\nk=v\n",
    b"[a]b=c\n",
    b"k=v before any section\n[a]\n",
    b"; comment\n  ; indented\n[a]\n;k=1\nkey ; not a comment = value ; also\n\t;x=y\n",
    b"[a]\nk\nk2 = \n=v\n = w = z\nk3= a = b \n",
    b"[a]\n==\n===x\n=\n",
    b"[a]\nk=1\nk=2\nk=3\nk=4\nk=5\n[b]\nk=1\n[a]\nk=6\nj=a\n",
    b"[a]\na=a\n[a]\n[k]\na=k\n",
    b"[B]\nB=1\nb=2\n[b]\n[A]\n[a]\n[_]\n[10]\n[9]\n",
    b"[\x80\xe9]\n\xff=\xa0v\x81\n",
    b"\x01\x02[a]\x1f\n\x00k\x00=\x00v\x00\n",
    b"[a]]\n[[b]\n[c] [d]\n",
    b"[a]\rk=v\r[b]\r",
    b"[a]\n\n\n\nk=v\n\n",
    b"[a;b]\nk;=v;\n",
    b";",
    b"[a]\nk=",
    b"[a]\n=",
];

/// Enough values of one key to outgrow the pool's small blocks, and enough sections and keys to rebalance both trees.
fn large_text() -> Vec<u8> {
    let mut text = String::from("[values]\r\n");
    for value in 0..70 {
        let _ = write!(text, "many = {value}\r\n");
    }
    for section in 0..40 {
        let _ = write!(text, "[s{}]\r\n", (section * 17) % 40);
        for key in 0..section {
            let _ = write!(text, "k{} = v{}\r\n", (key * 7) % 41, key % 3);
        }
    }
    text.into_bytes()
}

/// Seeded short texts over the bytes the parser treats specially. A NUL only appears at the ends of lines: inside a name
/// vanilla's `strcmp`-ordered maps and its length-ordered string table disagree.
fn random_texts() -> impl Iterator<Item = Vec<u8>> {
    const PIECES: &[&[u8]] = &[b"[", b"]", b"=", b";", b"\n", b"\n", b"\r\n", b" ", b"\t", b"a", b"b", b"c", b"A", b"B", b"\x80", b"_", b"\x00\n"];
    let mut state = 0x2545_f491u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    };
    (0..RANDOM_CASES).map(move |_| {
        let length = next() % 100;
        let mut text = if next() % 4 == 0 { Vec::new() } else { b"[a]\n".to_vec() };
        for _ in 0..length {
            text.extend_from_slice(PIECES[next() % PIECES.len()]);
        }
        text
    })
}

pub(crate) fn run_bfconfigfile_parse_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCONFIGFILE_PARSE";
    let mut failures = Vec::new();
    let detours_off = with_vanilla(|| bfconfigfile::live_support::detour_status().into_iter().all(|(_, enabled)| !enabled));
    if !detours_off || !bfconfigfile::live_support::detour_status().into_iter().all(|(_, enabled)| enabled) {
        failures.push("the vanilla pole did not switch the detours off and back on".to_string());
    }

    let mut cases = 0;
    for (number, text) in EDGE_CASES.iter().enumerate() {
        check_parse(&mut failures, &format!("edge case {number} \"{}\"", text.escape_ascii()), &[text]);
        cases += 1;
    }
    let large = large_text();
    if check_parse(&mut failures, "large text", &[&large]) != 41 {
        failures.push("the large text did not give 41 sections".to_string());
    }
    // A second file adds to what the first left.
    check_parse(&mut failures, "two texts", &[&large, b"[s1]\nk0=again\n[extra]\nk=v\n[values]\nmany=70\n"]);
    for (number, text) in random_texts().enumerate() {
        check_parse(&mut failures, &format!("random {number} \"{}\"", text.escape_ascii()), &[&text]);
        cases += 1;
    }

    let mut files = 0;
    for path in shipped_config_paths() {
        let name = String::from_utf8_lossy(&path).into_owned();
        let Some((_, data)) = get_file(&name) else {
            continue;
        };
        if check_parse(&mut failures, &name, &[&data]) > 0 {
            files += 1;
        }
    }
    if files < 10 {
        failures.push(format!("only {files} shipped configs held a section"));
    }
    finish_test(&format!("{test_name} ({cases} texts, {files} shipped files)"), failures, failure_log)
}

fn check_add_string(failures: &mut Vec<String>) {
    let texts: [&[u8]; 3] = [&b"openztAddStringTRAILING"[..15], b"openzt add string", b"\xe9openzt\x80"];
    for text in texts {
        each_pole(failures, &format!("addString(\"{}\")", text.escape_ascii()), |pole| {
            let size_before = table_size();
            let add = || match pole {
                Pole::Vanilla => with_vanilla(|| unsafe { ADD_STRING.vanilla()(text.as_ptr() as *const i8, text.len() as u32) }),
                Pole::Port => bfconfigfile::add_string(text),
                Pole::Hooked => unsafe { ADD_STRING.hooked()(text.as_ptr() as *const i8, text.len() as u32) },
            };
            let (first, second) = (add(), add());
            let mut added = String::new();
            describe_string(first, &mut added);
            let grown = table_size().wrapping_sub(size_before);
            bfconfigfile::delete_string(first);
            bfconfigfile::delete_string(second);
            (first == second, added, grown, table_size().wrapping_sub(size_before))
        });
    }
}

/// `addBlock` at a position in a text, twice over so the second call meets an existing section.
fn check_add_block(failures: &mut Vec<String>) -> usize {
    let cases: [(&[u8], u32); 10] =
        [(b"[a]", 0), (b"xx[ name ]yy", 2), (b"[]", 0), (b"[ ]\n", 0), (b"[abc\nz", 0), (b"[abc", 0), (b"[", 0), (b"k[a]", 1), (b"ab", 2), (b"[a\x80]\n", 0)];
    for (text, start) in cases {
        each_pole(failures, &format!("addBlock(\"{}\", {start})", text.escape_ascii()), |pole| {
            let config = empty_config();
            let (data, size) = (text.as_ptr() as *const i8, text.len() as u32);
            let results: Vec<(String, u32, String)> = (0..2)
                .map(|_| {
                    let mut position = start;
                    let at = &raw mut position;
                    let name = match pole {
                        Pole::Vanilla => with_vanilla(|| unsafe { ADD_BLOCK.vanilla()(config.address() as *const u32, data, size, at) as u32 }),
                        Pole::Port => {
                            let (name, next) = bfconfigfile::add_block(config.address(), text, start as usize);
                            unsafe { at.write_volatile(next as u32) };
                            name
                        }
                        Pole::Hooked => unsafe { ADD_BLOCK.hooked()(config.address() as *const u32, data, size, at) as u32 },
                    };
                    let mut returned = String::new();
                    if name != 0 {
                        describe_string(name, &mut returned);
                    }
                    (returned, unsafe { at.read_volatile() }, dump_config(config.address()))
                })
                .collect();
            unsafe { config.release() };
            unsafe { config.tear_down() };
            results
        });
    }
    cases.len()
}

/// `addKeyVal` into a section the config does not hold yet, one line after another.
fn check_add_key_val(failures: &mut Vec<String>) -> usize {
    let section = c"openztLooseSection".as_ptr();
    let lines: [(&[u8], u32); 10] =
        [(b"k=v\nrest", 0), (b"=v", 0), (b"k", 0), (b"  \n", 0), (b"k =   \n", 0), (b"xxk=w", 2), (b"k=v", 9), (b"j = a b \n", 0), (b"", 0), (b"k=v\r\n", 0)];
    each_pole(failures, "addKeyVal", |pole| {
        let config = empty_config();
        let results: Vec<(u32, String)> = lines
            .iter()
            .map(|&(text, start)| {
                let mut position = start;
                let at = &raw mut position;
                let (data, size) = (text.as_ptr() as *const i8, text.len() as u32);
                match pole {
                    Pole::Vanilla => with_vanilla(|| unsafe { ADD_KEY_VAL.vanilla()(config.address() as *const u32, data, size, at, section) }),
                    Pole::Port => {
                        let next = bfconfigfile::add_key_val(config.address(), text, start as usize, section as u32);
                        unsafe { at.write_volatile(next as u32) };
                    }
                    Pole::Hooked => unsafe { ADD_KEY_VAL.hooked()(config.address() as *const u32, data, size, at, section) },
                }
                (unsafe { at.read_volatile() }, dump_config(config.address()))
            })
            .collect();
        unsafe { config.release() };
        unsafe { config.tear_down() };
        results
    });
    lines.len()
}

fn check_destructor(failures: &mut Vec<String>) {
    let freelist = get_module_base("zoo.exe") as u32 + FREELIST_TABLE_RVA + NODE_FREELIST * 4;
    let texts: [&[u8]; 3] = [b"", b"[a]\nk=v\nk=w\n", b"[openztDestroyed]\nopenztKey=openztValue\n[b]\n[c]\nx=1\n"];
    for text in texts {
        each_pole(failures, &format!("~BFConfigFile over \"{}\"", text.escape_ascii()), |pole| {
            let size_before = table_size();
            let config = empty_config();
            bfconfigfile::parse(config.address(), text);
            let head: u32 = get_from_memory(config.address());
            match pole {
                Pole::Vanilla => with_vanilla(|| unsafe { DESTRUCTOR.vanilla()(config.address() as *const u32) }),
                Pole::Port => bfconfigfile::destroy(config.address()),
                Pole::Hooked => unsafe { DESTRUCTOR.hooked()(config.address() as *const u32) },
            }
            // The head node is the last block returned, and the map's size stays behind in the object.
            (get_from_memory::<u32>(freelist) == head, config.entries(), table_size().wrapping_sub(size_before))
        });
    }
}

pub(crate) fn run_bfconfigfile_build_steps_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCONFIGFILE_BUILD_STEPS";
    let mut failures = Vec::new();
    check_add_string(&mut failures);
    let blocks = check_add_block(&mut failures);
    let lines = check_add_key_val(&mut failures);
    check_destructor(&mut failures);
    finish_test(&format!("{test_name} ({blocks} headers, {lines} lines)"), failures, failure_log)
}
