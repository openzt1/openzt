//! Compares `BFEntityType`'s lookups (production file `openzt/src/bfentitytype/lookup.rs`) against vanilla. The "real"
//! pole runs the pre-detour body through `bfentitytype::live_support::real_lookup`, the "port" pole runs the address
//! through `.hooked()`.
//!
//! `findAnim`/`findSound` run over scratch clones of each live entity type: the first `0x100` bytes are copied and the
//! vtable is replaced by a copy of the base vtable whose `getClass` (`+0x14`), `getAnimRoot`/`getSoundRoot` (`+0x28`,
//! `+0x2c`) and config slots (`+0x30`, `+0x34`) log the call and forward to the live type's own (possibly overridden)
//! slots. Each pole gets its own empty lookup tables, so both take the miss path; the strings and the `BFConfigFile`
//! copy keep pointing at the live type's, which the lookups only read. Clones and their table nodes are never freed.
//! After the miss both poles are run again (the hit path) and then across each other's tables.
//!
//! - `BFENTITYTYPE_LOOKUP_ROOTS`: `getAnimRoot`/`getSoundRoot` over fake types with every combination of empty and
//!   non-empty type and subtype names, and over the live types.
//! - `BFENTITYTYPE_UNIT_COUNT`: `getUnitCount` against the shared map, each pole inserting names the other then reads.
//! - `BFENTITYTYPE_FIND_ANIM_LIVE`: `findAnim` over the keys of each live type's animation section, a missing name,
//!   and no animations config; the vtable call order is compared.
//! - `BFENTITYTYPE_FIND_SOUND_LIVE`: `findSound` with a fake sound manager (both answers of the slot `DX8Sound::prepare`
//!   asks it), with the real manager when there is one, with no manager, no sound section, no sounds config, and with a
//!   valid and an invalid sound already in the table. The new sound's `DX8Sound` (including the file path it kept) is
//!   compared.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use openzt_detour::generated::{
    bfconfigfile::GET_KEYS,
    bfentitytype::{FIND_ANIM, FIND_SOUND, GET_ANIM_ROOT, GET_SOUND_ROOT, GET_UNIT_COUNT},
    msvc_std_basic_string::BASIC_STRING_0,
};

use crate::bfentitytype::live_support::real_lookup;
use crate::globals::{get_module_base, globals};
use crate::pool_vec::PoolVec;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{c_string_bytes, VanillaString};
use crate::ztworld::mgr::stores::counter_map;

const TYPE_WORDS: usize = 0x40;
const MAX_FAILURES: usize = 40;
const BASE_VTABLE: u32 = 0x0062_e28c;
const VTABLE_WORDS: usize = 0x50;
const ANIM_TABLE: u32 = 0xd0;
const ANIM_SECTION: u32 = 0xdc;
const SOUND_TABLE: u32 = 0xe8;
const SOUND_SECTION: u32 = 0xf4;
const TYPE_STRING: u32 = 0x98;
const SUBTYPE_STRING: u32 = 0xa4;
const SOUND_MANAGER_RVA: u32 = 0x0023_80a8;
const SND_SOUND_VTABLE: u32 = 0x0063_0bc0;
const NAMES_PER_TYPE: usize = 4;
const MAX_REAL_MANAGER_RUNS: usize = 8;

static LIVE: AtomicU32 = AtomicU32::new(0);
static CALLS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static ANIM_CONFIG_NULL: AtomicBool = AtomicBool::new(false);
static SOUND_CONFIG_NULL: AtomicBool = AtomicBool::new(false);
static MANAGER_FLAG: AtomicU32 = AtomicU32::new(0);
static FAKE_CLASS: AtomicU32 = AtomicU32::new(0);
static VALID_RESULT: AtomicU32 = AtomicU32::new(0);

fn word(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

fn write_word(address: u32, value: u32) {
    save_to_memory::<u32>(address, value);
}

fn fail(failures: &mut Vec<String>, message: String) {
    if failures.len() < MAX_FAILURES {
        failures.push(message);
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, real_value: T, port_value: T) {
    if real_value != port_value {
        fail(failures, format!("{label}: real={real_value:?} port={port_value:?}"));
    }
}

fn log(call: &'static str) {
    CALLS.lock().unwrap().push(call);
}

fn take_calls() -> Vec<&'static str> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

fn forward(slot: u32) -> u32 {
    let live = LIVE.load(Ordering::SeqCst);
    let target: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(live, slot) };
    unsafe { target(live) }
}

fn forward_out(slot: u32, out: u32) -> u32 {
    let live = LIVE.load(Ordering::SeqCst);
    let target: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(live, slot) };
    unsafe { target(live, out) }
}

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    log("getClass");
    forward(0x14)
}

extern "thiscall" fn fake_get_anim_root(_this: u32, out: u32) -> u32 {
    log("getAnimRoot");
    forward_out(0x28, out)
}

extern "thiscall" fn fake_get_sound_root(_this: u32, out: u32) -> u32 {
    log("getSoundRoot");
    forward_out(0x2c, out)
}

extern "thiscall" fn fake_animations_config(_this: u32) -> u32 {
    log("getAnimationsAIFile");
    if ANIM_CONFIG_NULL.load(Ordering::SeqCst) {
        0
    } else {
        forward(0x30)
    }
}

extern "thiscall" fn fake_sounds_config(_this: u32) -> u32 {
    log("getSoundsAIFile");
    if SOUND_CONFIG_NULL.load(Ordering::SeqCst) {
        0
    } else {
        forward(0x34)
    }
}

fn fn_address<F: Copy>(f: F) -> u32 {
    assert_eq!(std::mem::size_of::<F>(), 4);
    unsafe { std::mem::transmute_copy::<F, u32>(&f) }
}

fn fixture_vtable() -> u32 {
    static VTABLE: OnceLock<u32> = OnceLock::new();
    *VTABLE.get_or_init(|| {
        let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| word(BASE_VTABLE + i * 4)).collect();
        slots[0x14 / 4] = fn_address(fake_get_class as extern "thiscall" fn(u32) -> u32);
        slots[0x28 / 4] = fn_address(fake_get_anim_root as extern "thiscall" fn(u32, u32) -> u32);
        slots[0x2c / 4] = fn_address(fake_get_sound_root as extern "thiscall" fn(u32, u32) -> u32);
        slots[0x30 / 4] = fn_address(fake_animations_config as extern "thiscall" fn(u32) -> u32);
        slots[0x34 / 4] = fn_address(fake_sounds_config as extern "thiscall" fn(u32) -> u32);
        Box::leak(slots.into_boxed_slice()).as_ptr() as u32
    })
}

/// An empty `map` header: a fresh head node (a copy of `source`'s with no root and itself as both ends), count `0`.
fn fresh_table(source: u32) -> [u32; 3] {
    let head = word(source);
    let words: Vec<u32> = (0..6).map(|i| word(head + i * 4)).collect();
    let node = Box::leak(words.into_boxed_slice()).as_ptr() as u32;
    write_word(node + 4, 0);
    write_word(node + 8, node);
    write_word(node + 0xc, node);
    [node, 0, word(source + 8)]
}

fn clone_type(live: u32) -> u32 {
    let words: Vec<u32> = (0..TYPE_WORDS as u32).map(|i| word(live + i * 4)).collect();
    let this = Box::leak(words.into_boxed_slice()).as_ptr() as u32;
    write_word(this, fixture_vtable());
    for table in [ANIM_TABLE, SOUND_TABLE] {
        for (index, value) in fresh_table(live + table).into_iter().enumerate() {
            write_word(this + table + index as u32 * 4, value);
        }
    }
    this
}

/// The `(key, value)` pairs of a `map<const char*, T>` in order.
fn dump_table(table: u32) -> Vec<(u32, u32)> {
    fn visit(node: u32, out: &mut Vec<(u32, u32)>) {
        if node == 0 {
            return;
        }
        visit(word(node + 8), out);
        out.push((word(node + 0x10), word(node + 0x14)));
        visit(word(node + 0xc), out);
    }
    let mut pairs = Vec::new();
    visit(word(word(table) + 4), &mut pairs);
    pairs
}

fn table_size(table: u32) -> u32 {
    word(table + 4)
}

fn c_string(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn section_keys(config: u32, section: u32, limit: usize) -> Vec<Vec<u8>> {
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config as *const u32, keys.out_pointer() as *const u32, section as *const u8) };
    if keys.is_empty() {
        return Vec::new();
    }
    (keys.begin()..keys.end())
        .step_by(4)
        .take(limit)
        .map(|slot| {
            let mut name = c_string_bytes(word(slot));
            name.push(0);
            name
        })
        .collect()
}

fn live_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = word(slot);
        slot += 4;
        if entity_type != 0 && word(entity_type + 0x84) != 0 {
            types.push(entity_type);
        }
    }
    types
}

/// A vanilla string the vanilla destructor frees.
pub(super) struct OutString([u32; 3]);

impl OutString {
    pub(super) fn new() -> Self {
        Self([0; 3])
    }

    pub(super) fn address(&mut self) -> u32 {
        self.0.as_mut_ptr() as u32
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        let (begin, end) = unsafe { (self.0.as_ptr().read_volatile(), self.0.as_ptr().add(1).read_volatile()) };
        if begin == 0 || end <= begin {
            Vec::new()
        } else {
            (begin..end).map(get_from_memory::<u8>).collect()
        }
    }
}

impl Drop for OutString {
    fn drop(&mut self) {
        if unsafe { self.0.as_ptr().read_volatile() } != 0 {
            unsafe { BASIC_STRING_0.original()(self.0.as_ptr() as *const std::ffi::c_void) };
        }
    }
}

extern "thiscall" fn fake_class_name(_this: u32) -> u32 {
    FAKE_CLASS.load(Ordering::SeqCst)
}

/// A fake type with the given class, type and subtype names, whose `getClass` answers the class string.
fn fake_named_type(class: &str, type_name: &str, subtype: &str) -> u32 {
    let this = Box::leak(vec![0u32; TYPE_WORDS].into_boxed_slice()).as_ptr() as u32;
    let mut slots: Vec<u32> = (0..VTABLE_WORDS as u32).map(|i| word(BASE_VTABLE + i * 4)).collect();
    slots[0x14 / 4] = fn_address(fake_class_name as extern "thiscall" fn(u32) -> u32);
    write_word(this, Box::leak(slots.into_boxed_slice()).as_ptr() as u32);
    for (offset, text) in [(TYPE_STRING, type_name), (SUBTYPE_STRING, subtype)] {
        for (index, value) in VanillaString::new(text).release().into_iter().enumerate() {
            write_word(this + offset + index as u32 * 4, value);
        }
    }
    let class_object = Box::leak(Box::new(VanillaString::new(class).release())).as_ptr() as u32;
    FAKE_CLASS.store(class_object, Ordering::SeqCst);
    this
}

pub(crate) fn run_bfentitytype_lookup_roots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_LOOKUP_ROOTS";
    let mut failures: Vec<String> = Vec::new();

    let mut runs = 0u32;
    for class in ["animals", ""] {
        for type_name in ["", "elephant"] {
            for subtype in ["", "f"] {
                let this = fake_named_type(class, type_name, subtype);
                let (mut real, mut port) = (OutString::new(), OutString::new());
                let label = format!("class={class:?} type={type_name:?} subtype={subtype:?}");
                let returned = real_lookup::get_anim_root(this, real.address());
                compare(&mut failures, &format!("{label} anim root returns out"), returned, real.address());
                let returned = unsafe { GET_ANIM_ROOT.hooked()(this as *const u32, port.address() as *const std::ffi::c_void) } as u32;
                compare(&mut failures, &format!("{label} anim root port returns out"), returned, port.address());
                compare(&mut failures, &format!("{label} anim root"), real.bytes(), port.bytes());

                let (mut real, mut port) = (OutString::new(), OutString::new());
                real_lookup::get_sound_root(this, real.address());
                unsafe { GET_SOUND_ROOT.hooked()(this as *const u32, port.address() as *const std::ffi::c_void) };
                compare(&mut failures, &format!("{label} sound root"), real.bytes(), port.bytes());
                runs += 1;
            }
        }
    }

    let types = live_types();
    let mut live_runs = 0u32;
    for &live in &types {
        let (mut real, mut port) = (OutString::new(), OutString::new());
        real_lookup::get_anim_root(live, real.address());
        unsafe { GET_ANIM_ROOT.hooked()(live as *const u32, port.address() as *const std::ffi::c_void) };
        compare(&mut failures, &format!("live type {live:#x} anim root"), real.bytes(), port.bytes());
        let (mut real, mut port) = (OutString::new(), OutString::new());
        real_lookup::get_sound_root(live, real.address());
        unsafe { GET_SOUND_ROOT.hooked()(live as *const u32, port.address() as *const std::ffi::c_void) };
        compare(&mut failures, &format!("live type {live:#x} sound root"), real.bytes(), port.bytes());
        live_runs += 1;
    }
    if runs != 8 {
        fail(&mut failures, format!("expected 8 fake runs, ran {runs}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: fake={runs} live={live_runs}"));
    finish_test(test_name, failures, failure_log)
}

fn unit_count_names() -> Vec<String> {
    let tag = std::process::id();
    ["m", "a", "z", "ab", "b", "mm", "", "zz", "aa", "ma", "openzt"].iter().map(|suffix| format!("openzt_lookup_test_{tag}_{suffix}")).collect()
}

pub(crate) fn run_bfentitytype_unit_count_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_UNIT_COUNT";
    let mut failures: Vec<String> = Vec::new();

    // Vanilla's body counts in vanilla's own map, the port in the Rust store; both are put back afterwards.
    let saved_store = counter_map::rust_snapshot();
    let saved_vanilla = counter_map::vanilla_map_snapshot();

    let names = unit_count_names();
    let mut runs = 0u32;
    for (index, name) in names.iter().enumerate() {
        let (real_name, port_name) = (VanillaString::new(&format!("{name}_real")), VanillaString::new(&format!("{name}_port")));
        let sequence = [false, true, true, false, true, false];
        for (step, increment) in sequence.into_iter().enumerate() {
            let real = real_lookup::get_unit_count(real_name.as_ptr() as u32, increment);
            let port = unsafe { GET_UNIT_COUNT.hooked()(port_name.as_ptr() as *const u8, increment as usize as *const i8) };
            compare(&mut failures, &format!("name #{index} step {step} increment={increment}"), real, port);
            runs += 1;
        }
        // The port's logic over entries vanilla's body inserted, and vanilla's body over entries the port's logic inserted
        // into vanilla's map (the port reaches it through the test-only vanilla backend).
        let first = counter_map::with_vanilla_backend(|| unsafe { GET_UNIT_COUNT.hooked()(real_name.as_ptr() as *const u8, 1 as *const i8) });
        compare(&mut failures, &format!("name #{index} port over real entry"), first, 4);
        counter_map::with_vanilla_backend(|| {
            for increment in sequence {
                unsafe { GET_UNIT_COUNT.hooked()(port_name.as_ptr() as *const u8, increment as usize as *const i8) };
            }
        });
        let second = real_lookup::get_unit_count(port_name.as_ptr() as u32, true);
        compare(&mut failures, &format!("name #{index} real over port entry"), second, 4);
        let a = real_lookup::get_unit_count(real_name.as_ptr() as u32, false);
        let b = counter_map::with_vanilla_backend(|| unsafe { GET_UNIT_COUNT.hooked()(real_name.as_ptr() as *const u8, 0 as *const i8) });
        compare(&mut failures, &format!("name #{index} shared read"), a, b);
    }

    // Unknown upper bytes of the flag argument do not matter, only the low byte does.
    let probe = VanillaString::new(&format!("openzt_lookup_test_{}_flag", std::process::id()));
    let high = unsafe { GET_UNIT_COUNT.hooked()(probe.as_ptr() as *const u8, 0x1234_5600usize as *const i8) };
    compare(&mut failures, "flag with clear low byte", high, 0);
    let high = unsafe { GET_UNIT_COUNT.hooked()(probe.as_ptr() as *const u8, 0x1234_5601usize as *const i8) };
    compare(&mut failures, "flag with set low byte", high, 1);

    counter_map::replace_rust_store(saved_store);
    counter_map::replace_vanilla_map(&saved_vanilla);
    if runs == 0 {
        fail(&mut failures, "vacuous run".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: names={} runs={runs}", names.len()));
    finish_test(test_name, failures, failure_log)
}

/// A sound table value without heap addresses: whether it is a vanilla `SNDSound`, and if it holds a `DX8Sound`, that
/// object's words (its file path's address replaced by the path's bytes, the flag byte's padding cleared).
#[derive(Debug, PartialEq)]
struct SoundState {
    is_sound: bool,
    dx8_words: Vec<u32>,
    path: Vec<u8>,
}

fn sound_state(value: u32) -> SoundState {
    if value == 0 || word(value) != SND_SOUND_VTABLE {
        return SoundState { is_sound: false, dx8_words: Vec::new(), path: Vec::new() };
    }
    let dx8 = word(value + 4);
    if dx8 == 0 {
        return SoundState { is_sound: true, dx8_words: Vec::new(), path: Vec::new() };
    }
    let mut dx8_words: Vec<u32> = (0..9).map(|i| word(dx8 + i * 4)).collect();
    dx8_words[1] = 0;
    // `+0x1c` is a flag byte; the three bytes after it are padding the allocator leaves as they were.
    dx8_words[7] &= 0xff;
    let path = if word(dx8 + 4) == 0 { Vec::new() } else { c_string_bytes(word(dx8 + 4)) };
    SoundState { is_sound: true, dx8_words, path }
}

fn sound_entries(table: u32) -> Vec<(u32, SoundState)> {
    dump_table(table).into_iter().map(|(key, value)| (key, sound_state(value))).collect()
}

fn find_anim_both(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, name: &[u8]) -> (u32, u32) {
    take_calls();
    let real = real_lookup::find_anim(real_this, name.as_ptr() as u32);
    let real_calls = take_calls();
    let port = unsafe { FIND_ANIM.hooked()(port_this as *const u32, name.as_ptr() as *const i8) } as u32;
    let port_calls = take_calls();
    compare(failures, &format!("{label} result"), real, port);
    compare(failures, &format!("{label} calls"), real_calls, port_calls);
    compare(failures, &format!("{label} table"), dump_table(real_this + ANIM_TABLE), dump_table(port_this + ANIM_TABLE));
    compare(failures, &format!("{label} table size"), table_size(real_this + ANIM_TABLE), table_size(port_this + ANIM_TABLE));
    (real, port)
}

pub(crate) fn run_bfentitytype_find_anim_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_FIND_ANIM_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut types, mut runs, mut found, mut inserted, mut misses, mut no_config) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut bench: Option<(u32, Vec<u8>)> = None;
    for live in live_types() {
        LIVE.store(live, Ordering::SeqCst);
        let animations: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(live, 0x30) };
        let config = unsafe { animations(live) };
        let mut names = if config == 0 { Vec::new() } else { section_keys(config, word(live + ANIM_SECTION), NAMES_PER_TYPE) };
        names.push(c_string("zz_openzt_missing_animation"));
        names.push(c_string(""));
        types += 1;
        for name in names {
            for config_null in [false, true] {
                ANIM_CONFIG_NULL.store(config_null, Ordering::SeqCst);
                let (real_this, port_this) = (clone_type(live), clone_type(live));
                let label = format!("type {live:#x} name {:?} config_null={config_null}", String::from_utf8_lossy(&name));
                let (real, _) = find_anim_both(&mut failures, &format!("{label} first"), real_this, port_this, &name);
                runs += 1;
                if config_null {
                    no_config += 1;
                    if real != 0 {
                        fail(&mut failures, format!("{label}: found an animation without a config"));
                    }
                    continue;
                }
                if real == 0 {
                    misses += 1;
                } else {
                    found += 1;
                }
                if table_size(port_this + ANIM_TABLE) != 0 {
                    inserted += 1;
                    if bench.is_none() {
                        bench = Some((port_this, name.clone()));
                    }
                }
                // The hit path, and each pole over the other's table.
                find_anim_both(&mut failures, &format!("{label} again"), real_this, port_this, &name);
                take_calls();
                let real_over_port = real_lookup::find_anim(port_this, name.as_ptr() as u32);
                let port_over_real = unsafe { FIND_ANIM.hooked()(real_this as *const u32, name.as_ptr() as *const i8) } as u32;
                take_calls();
                compare(&mut failures, &format!("{label} cross"), real_over_port, port_over_real);
                compare(&mut failures, &format!("{label} cross result"), real_over_port, real);
            }
        }
    }
    ANIM_CONFIG_NULL.store(false, Ordering::SeqCst);

    if types == 0 || found == 0 || misses == 0 || inserted == 0 || no_config == 0 {
        fail(&mut failures, format!("vacuous run: types={types} found={found} misses={misses} inserted={inserted} no_config={no_config}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} runs={runs} found={found} misses={misses} inserted={inserted} no_config={no_config}"));
    if let Some((this, name)) = bench {
        let rounds = 20_000u32;
        let started = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(real_lookup::find_anim(this, name.as_ptr() as u32));
        }
        let real_ns = started.elapsed().as_nanos() / u128::from(rounds);
        let started = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(unsafe { FIND_ANIM.hooked()(this as *const u32, name.as_ptr() as *const i8) });
        }
        let port_ns = started.elapsed().as_nanos() / u128::from(rounds);
        write_battery_marker(failure_log, &format!("{test_name} hit path per call: real={real_ns}ns port={port_ns}ns"));
    }
    finish_test(test_name, failures, failure_log)
}

/// The manager slot `DX8Sound::prepare` calls (`+0x28`): its low byte decides whether the kept path gets a prefix.
extern "thiscall" fn fake_manager_flag(_manager: u32) -> u32 {
    0x5a5a_5a00 | MANAGER_FLAG.load(Ordering::SeqCst)
}

extern "thiscall" fn fake_valid(_sound: u32) -> u32 {
    VALID_RESULT.load(Ordering::SeqCst)
}

fn fake_valid_sound() -> u32 {
    static SOUND: OnceLock<u32> = OnceLock::new();
    *SOUND.get_or_init(|| {
        let mut table = vec![0u32; 0x40];
        table[0x14 / 4] = fn_address(fake_valid as extern "thiscall" fn(u32) -> u32);
        let table = Box::leak(table.into_boxed_slice()).as_ptr() as u32;
        { let mut o = FakeObject::<class::Dx8Sound>::new(); o[0] = table; o.leak() }
    })
}

/// Points the game's sound manager at a fake (or null), and restores the real one on drop.
struct SoundManager {
    address: u32,
    saved: u32,
}

impl SoundManager {
    fn install(fake: bool) -> Self {
        let address = get_module_base("zoo.exe") as u32 + SOUND_MANAGER_RVA;
        let saved = word(address);
        let replacement = if fake {
            let mut table = vec![0u32; 0x40];
            table[0x28 / 4] = fn_address(fake_manager_flag as extern "thiscall" fn(u32) -> u32);
            let table = Box::leak(table.into_boxed_slice()).as_ptr() as u32;
            { let mut o = FakeObject::<class::DxSndMgr>::new(); o[0] = table; o.leak() }
        } else {
            0
        };
        write_word(address, replacement);
        Self { address, saved }
    }
}

impl Drop for SoundManager {
    fn drop(&mut self) {
        write_word(self.address, self.saved);
    }
}

fn find_sound_both(failures: &mut Vec<String>, label: &str, real_this: u32, port_this: u32, name: &[u8]) -> (u32, u32) {
    take_calls();
    let real = real_lookup::find_sound(real_this, name.as_ptr() as u32);
    let real_calls = take_calls();
    let port = unsafe { FIND_SOUND.hooked()(port_this as *const u32, name.as_ptr() as *const i8) } as u32;
    let port_calls = take_calls();
    compare(failures, &format!("{label} result is null"), real == 0, port == 0);
    compare(failures, &format!("{label} result state"), sound_state(real), sound_state(port));
    compare(failures, &format!("{label} calls"), real_calls, port_calls);
    compare(failures, &format!("{label} table"), sound_entries(real_this + SOUND_TABLE), sound_entries(port_this + SOUND_TABLE));
    compare(failures, &format!("{label} table size"), table_size(real_this + SOUND_TABLE), table_size(port_this + SOUND_TABLE));
    (real, port)
}

/// Stores `value` in the entry for `name` (NUL-terminated) of the sound table of `this`.
fn set_table_value(this: u32, name: &[u8], value: u32) -> bool {
    let wanted = &name[..name.len() - 1];
    let mut node = word(word(this + SOUND_TABLE) + 4);
    while node != 0 {
        match wanted.cmp(c_string_bytes(word(node + 0x10)).as_slice()) {
            std::cmp::Ordering::Equal => {
                write_word(node + 0x14, value);
                return true;
            }
            std::cmp::Ordering::Less => node = word(node + 8),
            std::cmp::Ordering::Greater => node = word(node + 0xc),
        }
    }
    false
}

pub(crate) fn run_bfentitytype_find_sound_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFENTITYTYPE_FIND_SOUND_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut types, mut runs, mut loads, mut valid_hits, mut invalid_replaced, mut no_manager, mut no_config, mut no_section, mut real_runs, mut real_valid) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0usize, 0u32);
    let real_manager_present = word(get_module_base("zoo.exe") as u32 + SOUND_MANAGER_RVA) != 0;
    for live in live_types() {
        LIVE.store(live, Ordering::SeqCst);
        let sounds: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(live, 0x34) };
        let config = unsafe { sounds(live) };
        let section_present = word(live + SOUND_SECTION) != word(live + SOUND_SECTION + 4);
        let mut names = if config == 0 || !section_present { Vec::new() } else { section_keys(config, word(live + SOUND_SECTION), NAMES_PER_TYPE) };
        names.push(c_string("zz_openzt_missing_sound"));
        types += 1;
        for name in names {
            let label = format!("type {live:#x} name {:?}", String::from_utf8_lossy(&name));

            let _fake = SoundManager::install(true);
            MANAGER_FLAG.store(1, Ordering::SeqCst);
            let (real_this, port_this) = (clone_type(live), clone_type(live));
            find_sound_both(&mut failures, &format!("{label} first flag=1"), real_this, port_this, &name);
            MANAGER_FLAG.store(0, Ordering::SeqCst);
            let (real_this, port_this) = (clone_type(live), clone_type(live));
            find_sound_both(&mut failures, &format!("{label} first"), real_this, port_this, &name);
            runs += 1;
            let entry_created = table_size(port_this + SOUND_TABLE) != 0;
            if entry_created {
                loads += 1;
                // A sound the table already holds and that is valid is returned as it is, with no other call.
                VALID_RESULT.store(0xdead_be01, Ordering::SeqCst);
                if set_table_value(real_this, &name, fake_valid_sound()) && set_table_value(port_this, &name, fake_valid_sound()) {
                    let (real, port) = find_sound_both(&mut failures, &format!("{label} valid"), real_this, port_this, &name);
                    compare(&mut failures, &format!("{label} valid result"), (real, port), (fake_valid_sound(), fake_valid_sound()));
                    valid_hits += 1;
                    // The same sound reporting it holds nothing is replaced by a new one and loaded again.
                    VALID_RESULT.store(0xdead_be00, Ordering::SeqCst);
                    let (real, port) = find_sound_both(&mut failures, &format!("{label} invalid"), real_this, port_this, &name);
                    compare(&mut failures, &format!("{label} invalid result"), (real == fake_valid_sound(), port == fake_valid_sound()), (false, false));
                    invalid_replaced += 1;
                } else {
                    fail(&mut failures, format!("{label}: could not set the table value"));
                }
            }
            drop(_fake);

            // No sound manager: both return null before building anything.
            let _none = SoundManager::install(false);
            let (real_this, port_this) = (clone_type(live), clone_type(live));
            let (real, port) = find_sound_both(&mut failures, &format!("{label} no manager"), real_this, port_this, &name);
            compare(&mut failures, &format!("{label} no manager result"), (real, port), (0, 0));
            no_manager += 1;
            drop(_none);

            // No sounds config: the roots are still built, nothing else happens.
            let _fake = SoundManager::install(true);
            SOUND_CONFIG_NULL.store(true, Ordering::SeqCst);
            let (real_this, port_this) = (clone_type(live), clone_type(live));
            let (real, port) = find_sound_both(&mut failures, &format!("{label} no config"), real_this, port_this, &name);
            SOUND_CONFIG_NULL.store(false, Ordering::SeqCst);
            compare(&mut failures, &format!("{label} no config result"), (real, port), (0, 0));
            if section_present {
                no_config += 1;
            }

            // No sound section: nothing but the table lookup.
            let (real_this, port_this) = (clone_type(live), clone_type(live));
            for this in [real_this, port_this] {
                write_word(this + SOUND_SECTION + 4, word(this + SOUND_SECTION));
            }
            let (real, port) = find_sound_both(&mut failures, &format!("{label} no section"), real_this, port_this, &name);
            compare(&mut failures, &format!("{label} no section result"), (real, port), (0, 0));
            no_section += 1;
            drop(_fake);

            // The real sound manager, when there is one: both poles load the file and agree on every observable.
            if real_manager_present && entry_created && real_runs < MAX_REAL_MANAGER_RUNS {
                let (real_this, port_this) = (clone_type(live), clone_type(live));
                let (real, _) = find_sound_both(&mut failures, &format!("{label} real manager"), real_this, port_this, &name);
                real_runs += 1;
                if real != 0 {
                    real_valid += 1;
                }
            }
        }
    }
    SOUND_CONFIG_NULL.store(false, Ordering::SeqCst);

    if types == 0 || loads == 0 || valid_hits == 0 || invalid_replaced == 0 || no_manager == 0 || no_config == 0 || no_section == 0 {
        fail(&mut failures, format!("vacuous run: types={types} loads={loads} valid={valid_hits} invalid={invalid_replaced} no_manager={no_manager} no_config={no_config} no_section={no_section}"));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={types} runs={runs} loads={loads} valid_hits={valid_hits} invalid_replaced={invalid_replaced} no_manager={no_manager} no_config={no_config} no_section={no_section} real_manager_present={real_manager_present} real_manager_runs={real_runs} real_manager_valid={real_valid}"
        ),
    );
    finish_test(test_name, failures, failure_log)
}
