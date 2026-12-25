//! Real-vs-port comparisons for `openzt/src/ztcheat.rs` and `openzt/src/type_setters.rs`. Each case runs vanilla's own
//! body through `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the detour
//! glue). Every global, type field and world array a case changes is put back.
//!
//! - `ZTCHEAT_DETOURS_ENABLED`: every detour is installed.
//! - `ZTCHEAT_SAVE_LOAD`: `save` and `load` over scratch name sets and in-memory streams.
//! - `ZTCHEAT_ENTITY_REMOVED`: recording fakes as the two cheat sounds.
//! - `ZTCHEAT_TYPE_SETTERS_LIVE`: the research setters and `youGet` over every loaded type.
//! - `ZTCHEAT_CHEATS_LIVE`: `renameExhibit`, `startOfGame` and `permanentflyingobject` in a loaded zoo.
//! - `ZTCHEAT_ENTITY_WALKS_LIVE`: `pooRock` and the two recolouring helpers over fake entities of live types.

use std::{ffi::c_void, fmt::Debug, sync::Mutex};

use openzt_detour::{
    generated::{
        poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
        standalone::{
            ASSIGN_IF_POSITIVE, COLLOSEUM, GEORGE_W, HITCHCOCK, POO_ROCK, SET_AVAIL, SET_EFFECT_DISCOUNT, SET_ENTITY_CHARACTERISTIC,
            SET_FAMILY_CHARACTERISTIC, SET_FOOD_CHARACTERISTIC, SET_GENUS_CHARACTERISTIC, SET_TRICK_AVAILABLE,
        },
        ztcheat::{ENTITY_REMOVED, LOAD, RENAME_EXHIBIT, SAVE, START_OF_GAME, YOU_GET},
    },
    FunctionDef,
};

use super::ztunittype::{start_recording_trick_list_updates, stop_recording_trick_list_updates, take_trick_list_updates};
use crate::{
    globals::{get_module_base, globals},
    reimplementation_tests::{
        fake_object::{class, FakeObject},
        harness::{finish_test, write_battery_marker},
        io_redirect, type_snapshot,
    },
    type_setters, util::{get_from_memory, save_to_memory},
    vanilla_rbtree::{rb_string_set_clear, rb_string_set_insert, rb_validate, walk_nodes, STRING_SET_NODE_SIZE},
    vanilla_string::{object_bytes, VanillaString},
    ztcheat::{self, live_support, PERMANENT_FLYING_OBJECT},
    ztworldmgr::mgr::stores::object_lists,
};

const MAX_FAILURES: usize = 20;
const SET_ALL_GUEST_COLORS: FunctionDef<unsafe extern "cdecl" fn(u32, u32, u32)> = FunctionDef::new(0x0060_739a);
const SET_ALL_BUILDING_COLORS: FunctionDef<unsafe extern "cdecl" fn(u32, u32)> = FunctionDef::new(0x0060_72e4);

/// Set by vanilla's characteristic changes to have the staff panel redrawn.
const UI_UPDATE_FLAG_RVA: u32 = 0x0023_885c;
const HALLOWEEN_OBJECT_RVA: u32 = 0x0023_cb37;
const TYPE_FAMILY_ID: u32 = 0x54;
const ANIMAL_FAMILY: u32 = 0x1e4;
const ANIMAL_GENUS: u32 = 0x1e8;
const TRICK_LIST: u32 = 0x1ac;
const PROGRAM_COST: u32 = 0x34;
const AMBIENT_VECTOR: u32 = 0x20c;

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

fn compare_poles<T: PartialEq + Debug>(failures: &mut Vec<String>, label: &str, mut case: impl FnMut(Pole) -> T) -> T {
    let vanilla = case(Pole::Vanilla);
    for pole in [Pole::Port, Pole::Hooked] {
        let other = case(pole);
        if other != vanilla && failures.len() < MAX_FAILURES {
            let mut message = format!("{label}: {pole:?} {other:x?} != vanilla {vanilla:x?}");
            message.truncate(600);
            failures.push(message);
        }
    }
    vanilla
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

fn byte(address: u32) -> u8 {
    get_from_memory(address)
}

/// A name set's size word and each node's colour, name and whether it has children, in order.
type NameDump = (u32, Vec<(u8, Vec<u8>, bool, bool)>);

/// A scratch name set standing in for vanilla's while it lives.
struct ScratchNames {
    saved: [u32; 2],
    head: u32,
}

impl ScratchNames {
    fn set() -> u32 {
        base() + live_support::NAME_SET_RVA
    }

    fn new() -> Self {
        let saved: [u32; 2] = get_from_memory(Self::set());
        let head = unsafe { POOL_ALLOCATE.original()(STRING_SET_NODE_SIZE) } as u32;
        save_to_memory(head, [0u32, 0, head, head]);
        save_to_memory(Self::set(), [head, 0]);
        Self { saved, head }
    }

    fn fill(&self, names: &[Vec<u8>]) {
        rb_string_set_clear(Self::set());
        for name in names {
            rb_string_set_insert(Self::set(), name);
        }
    }

    fn dump(&self) -> NameDump {
        let nodes = walk_nodes(self.head)
            .map(|node| (byte(node), object_bytes(node + 0x10), word(node + 0x8) != 0, word(node + 0xc) != 0))
            .collect();
        (word(Self::set() + 4), nodes)
    }
}

impl Drop for ScratchNames {
    fn drop(&mut self) {
        rb_string_set_clear(Self::set());
        unsafe { POOL_DEALLOCATE.original()(self.head as *const u32, STRING_SET_NODE_SIZE) };
        save_to_memory(Self::set(), self.saved);
    }
}

fn name_sets() -> Vec<(&'static str, Vec<Vec<u8>>)> {
    let many: Vec<Vec<u8>> = (0..80u32)
        .map(|index| {
            let mixed = index.wrapping_mul(2_654_435_761) >> 8;
            format!("guest {}{}", mixed % 37, "a".repeat((mixed % 4) as usize)).into_bytes()
        })
        .collect();
    let named = |names: &[&[u8]]| names.iter().map(|name| name.to_vec()).collect::<Vec<_>>();
    vec![
        ("empty", Vec::new()),
        ("empty name", named(&[b""])),
        ("one", named(&[b"Bob"])),
        ("order", named(&[b"bob", b"Bob", b"Bo", b"Bobby", b"", b"\xe9mile", b"zed", b"Bob"])),
        ("many", many),
        ("longest", vec![vec![b'n'; 4095], b"a".to_vec(), b"z".to_vec()]),
        ("too long", vec![b"a".to_vec(), vec![b'n'; 4096], b"z".to_vec()]),
    ]
}

fn fake_file() -> usize {
    static FILE: [u8; 64] = [0; 64];
    FILE.as_ptr() as usize
}

fn save(pole: Pole) -> (bool, Vec<u8>) {
    let file = fake_file() as *const i8;
    io_redirect::begin_capture_for(file as usize);
    let answer = match pole {
        Pole::Vanilla => unsafe { SAVE.vanilla()(file) },
        Pole::Port => ztcheat::save(file),
        Pole::Hooked => unsafe { SAVE.hooked()(file) },
    };
    (answer, io_redirect::end_capture())
}

fn load(pole: Pole, stream: &[u8], version: u32) -> (bool, usize) {
    let file = fake_file() as *const u8;
    io_redirect::begin_replay_for(stream.to_vec(), file as usize);
    let answer = match pole {
        Pole::Vanilla => unsafe { LOAD.vanilla()(file, version) & 0xff != 0 },
        Pole::Port => ztcheat::load(file, version),
        Pole::Hooked => unsafe { LOAD.hooked()(file, version) & 0xff != 0 },
    };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();
    (answer, consumed)
}

fn stream(count: i32, records: &[(u32, &[u8])]) -> Vec<u8> {
    let mut bytes = count.to_le_bytes().to_vec();
    for (length, name) in records {
        bytes.extend(length.to_le_bytes());
        bytes.extend_from_slice(name);
    }
    bytes
}

pub(crate) fn run_ztcheat_save_load_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let scratch = ScratchNames::new();
    let previous = vec![b"old one".to_vec(), b"older one".to_vec()];

    let mut streams = Vec::new();
    for (label, names) in name_sets() {
        scratch.fill(&names);
        let (answer, bytes) = compare_poles(&mut failures, &format!("save {label}"), save);
        if answer == (label == "too long") {
            failures.push(format!("save {label}: answered {answer}"));
        }
        streams.push((label.to_string(), bytes));
    }

    let duplicates = stream(3, &[(3, b"Bob"), (0, b""), (3, b"Bob")]);
    for cut in 0..duplicates.len() {
        streams.push((format!("cut at {cut}"), duplicates[..cut].to_vec()));
    }
    streams.push(("duplicates".to_string(), duplicates));
    streams.push(("no records".to_string(), stream(0, &[])));
    streams.push(("negative count".to_string(), stream(-1, &[(1, b"a")])));
    streams.push(("over long".to_string(), stream(2, &[(1, b"a"), (0x1000, b"b")])));
    streams.push(("huge length".to_string(), stream(1, &[(u32::MAX, b"b")])));

    for (label, bytes) in &streams {
        for version in [0, 0x67, 0x68, 0x80] {
            compare_poles(&mut failures, &format!("load {label} version {version:#x}"), |pole| {
                scratch.fill(&previous);
                let answer = load(pole, bytes, version);
                if let Err(error) = rb_validate(ScratchNames::set()) {
                    return (answer, (0, vec![(0, error.into_bytes(), false, false)]));
                }
                (answer, scratch.dump())
            });
        }
    }
    drop(scratch);
    finish_test("ZTCHEAT_SAVE_LOAD", failures, failure_log)
}

/// `(slot, this, argument)` of every virtual call into a fake.
static CALLS: Mutex<Vec<(u32, u32, u32, u32)>> = Mutex::new(Vec::new());
/// What the fake sound's `valid` and `isPlaying` answer.
static ANSWERS: Mutex<(u32, u32)> = Mutex::new((0, 0));

fn record(slot: u32, this: u32, first: u32, second: u32) {
    CALLS.lock().unwrap().push((slot, this, first, second));
}

fn take_calls() -> Vec<(u32, u32, u32, u32)> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

unsafe extern "thiscall" fn sound_delete(this: u32, flags: u32) -> u32 {
    record(0, this, flags, 0);
    0
}

unsafe extern "thiscall" fn sound_valid(this: u32) -> u32 {
    record(0x14, this, 0, 0);
    ANSWERS.lock().unwrap().0
}

unsafe extern "thiscall" fn sound_is_playing(this: u32) -> u32 {
    record(0x50, this, 0, 0);
    ANSWERS.lock().unwrap().1
}

unsafe extern "thiscall" fn sound_stop(this: u32) -> u32 {
    record(0x60, this, 0, 0);
    0
}

unsafe extern "thiscall" fn entity_set_type(this: u32, entity_type: u32, flag: u32) {
    record(0x7c, this, entity_type, flag & 0xff);
}

pub(crate) fn run_ztcheat_entity_removed_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let mut vtable = [0u32; 25];
    vtable[0] = sound_delete as *const () as u32;
    vtable[0x14 / 4] = sound_valid as *const () as u32;
    vtable[0x50 / 4] = sound_is_playing as *const () as u32;
    vtable[0x60 / 4] = sound_stop as *const () as u32;
    let mut sounds = [FakeObject::<class::SndSound>::new(), FakeObject::<class::SndSound>::new()];
    for sound in &mut sounds {
        sound[0] = vtable.as_ptr() as u32;
    }
    let slots: Vec<u32> = live_support::CHEAT_SOUND_RVAS.iter().flat_map(|&(owner, sound)| [base() + owner, base() + sound]).collect();
    let saved: Vec<u32> = slots.iter().map(|&slot| word(slot)).collect();

    let mut calls_seen = 0;
    let owners = [[0x1000, 0x2000], [0x2000, 0x1000], [0x1000, 0x1000], [0x2000, 0x2000], [0, 0]];
    for owner in owners {
        for present in [[false, false], [true, false], [false, true], [true, true]] {
            for answers in [(0, 0), (1, 0), (0, 1), (1, 1), (0x100, 1), (1, 0x100), (0xff01, 0x1201)] {
                for entity in [0, 0x1000u32] {
                    *ANSWERS.lock().unwrap() = answers;
                    let label = format!("entityRemoved({entity:#x}) owners {owner:x?} sounds {present:?} answers {answers:x?}");
                    let (calls, _) = compare_poles(&mut failures, &label, |pole| {
                        for index in 0..2 {
                            save_to_memory(slots[index * 2], owner[index]);
                            save_to_memory(slots[index * 2 + 1], if present[index] { sounds[index].addr() } else { 0 });
                        }
                        take_calls();
                        match pole {
                            Pole::Vanilla => unsafe { ENTITY_REMOVED.vanilla()(entity as i32) },
                            Pole::Port => ztcheat::entity_removed(entity),
                            Pole::Hooked => unsafe { ENTITY_REMOVED.hooked()(entity as i32) },
                        }
                        (take_calls(), slots.iter().map(|&slot| word(slot)).collect::<Vec<_>>())
                    });
                    calls_seen += calls.len();
                }
            }
        }
    }
    for (&slot, &value) in slots.iter().zip(&saved) {
        save_to_memory(slot, value);
    }
    if calls_seen == 0 {
        failures.push("vacuous run: no sound was called".to_string());
    }
    finish_test("ZTCHEAT_ENTITY_REMOVED", failures, failure_log)
}

/// Every loaded type as `(class, address, size)`, with the bytes they held when captured.
struct LiveTypes {
    types: Vec<(&'static str, u32, u32)>,
    before: Vec<Vec<u8>>,
}

impl LiveTypes {
    fn capture() -> Self {
        let types: Vec<_> = type_snapshot::capture().types.iter().map(|record| (record.class, record.address, record.size)).collect();
        let before = types.iter().map(|&(_, address, size)| (address..address + size).map(byte).collect()).collect();
        Self { types, before }
    }

    fn of_class<'a>(&'a self, class: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.types.iter().filter(move |&&(label, _, _)| label == class).map(|&(_, address, _)| address)
    }

    /// The `(address, byte)` of everything that differs from the capture, putting each back.
    fn take_changes(&self) -> Vec<(u32, u8)> {
        let mut changes = Vec::new();
        for (&(_, address, _), before) in self.types.iter().zip(&self.before) {
            for (offset, &old) in before.iter().enumerate() {
                let at = address + offset as u32;
                let new = byte(at);
                if new != old {
                    changes.push((at, new));
                    save_to_memory(at, old);
                }
            }
        }
        changes
    }
}

/// Distinct values in order of first appearance, at most `limit` of them.
fn some_of<T: PartialEq + Copy>(values: impl Iterator<Item = T>, limit: usize) -> Vec<T> {
    let mut distinct = Vec::new();
    for value in values {
        if !distinct.contains(&value) {
            distinct.push(value);
        }
    }
    let step = distinct.len().div_ceil(limit).max(1);
    distinct.into_iter().step_by(step).collect()
}

/// Runs one setter case on each pole, comparing its answer and the type bytes it changed. Returns whether vanilla
/// changed any.
fn check_setter(failures: &mut Vec<String>, types: &LiveTypes, label: &str, mut case: impl FnMut(Pole) -> bool) -> bool {
    let (_, changes) = compare_poles(failures, label, |pole| {
        let answer = case(pole);
        (answer, types.take_changes())
    });
    !changes.is_empty()
}

fn check_availability(failures: &mut Vec<String>, types: &LiveTypes, coverage: &mut [u32; 8]) {
    let ids = some_of(types.types.iter().map(|&(_, address, _)| type_setters::type_id(address)), 25);
    for id in ids.into_iter().chain([-1]) {
        for available in [false, true] {
            coverage[0] += u32::from(check_setter(failures, types, &format!("setAvail({id:#x}, {available})"), |pole| {
                match pole {
                    Pole::Vanilla => unsafe { SET_AVAIL.vanilla()(id, u32::from(available)) },
                    Pole::Port => type_setters::set_available(id, u32::from(available)),
                    Pole::Hooked => unsafe { SET_AVAIL.hooked()(id, u32::from(available)) },
                }
                true
            }));
            check_setter(failures, types, &format!("youGet({id:#x}, {available})"), |pole| {
                match pole {
                    Pole::Vanilla => unsafe { YOU_GET.vanilla()(id, available) },
                    Pole::Port => type_setters::set_available(id, u32::from(available)),
                    Pole::Hooked => unsafe { YOU_GET.hooked()(id, available) },
                }
                true
            });
        }
    }
}

/// Characteristic `4` also updates live animals, which this fixture cannot put back.
const CHARACTERISTICS: [i32; 6] = [0, 1, 2, 3, 5, 6];
const CHANGES: [(i32, i32); 3] = [(5, 0), (40, 1), (25, 2)];

fn check_animal_setters(failures: &mut Vec<String>, types: &LiveTypes, coverage: &mut [u32; 8]) {
    let genera = some_of(types.of_class("ZTAnimalType").map(|animal| get_from_memory::<i32>(animal + ANIMAL_GENUS)), 4);
    let wide = some_of(types.of_class("ZTAnimalType").map(|animal| get_from_memory::<i32>(animal + ANIMAL_FAMILY)), 3);
    let narrow = some_of(types.of_class("ZTAnimalType").map(|animal| i32::from(byte(animal + TYPE_FAMILY_ID))), 3);
    for characteristic in CHARACTERISTICS {
        for (value, mode) in CHANGES {
            for genus in genera.iter().copied().chain([-7]) {
                let label = format!("setGenusCharacteristic({genus}, {characteristic}, {value}, {mode})");
                coverage[1] += u32::from(check_setter(failures, types, &label, |pole| match pole {
                    Pole::Vanilla => unsafe { SET_GENUS_CHARACTERISTIC.vanilla()(genus, characteristic, value, mode as i8) },
                    Pole::Port => type_setters::set_genus_characteristic(genus, characteristic, value, mode),
                    Pole::Hooked => unsafe { SET_GENUS_CHARACTERISTIC.hooked()(genus, characteristic, value, mode as i8) },
                }));
            }
            for family in wide.iter().chain(&narrow).copied().chain([99, 100, -1]) {
                let label = format!("setFamilyCharacteristic({family}, {characteristic}, {value}, {mode})");
                coverage[2] += u32::from(check_setter(failures, types, &label, |pole| match pole {
                    Pole::Vanilla => unsafe { SET_FAMILY_CHARACTERISTIC.vanilla()(family, characteristic, value, mode as i8) },
                    Pole::Port => type_setters::set_family_characteristic(family, characteristic, value, mode),
                    Pole::Hooked => unsafe { SET_FAMILY_CHARACTERISTIC.hooked()(family, characteristic, value, mode as i8) },
                }));
            }
        }
    }
}

fn check_food_and_entity_setters(failures: &mut Vec<String>, types: &LiveTypes, coverage: &mut [u32; 8]) {
    let families = some_of(types.of_class("ZTFoodType").map(|food| i32::from(byte(food + TYPE_FAMILY_ID))), 4);
    for (value, mode) in CHANGES {
        for family in families.iter().copied().chain([-1, 99, 100, 1000]) {
            let label = format!("setFoodCharacteristic({family}, 0, {value}, {mode})");
            coverage[3] += u32::from(check_setter(failures, types, &label, |pole| match pole {
                Pole::Vanilla => unsafe { SET_FOOD_CHARACTERISTIC.vanilla()(family, 0, value, mode as u32) },
                Pole::Port => type_setters::set_food_characteristic(family, 0, value, mode),
                Pole::Hooked => unsafe { SET_FOOD_CHARACTERISTIC.hooked()(family, 0, value, mode as u32) },
            }));
        }
    }

    let classes = [
        "ZTAnimalType", "ZTFenceType", "ZTKeeperType", "ZTMaintType", "ZTGuideType", "ZTFoodType", "ZTGuestType", "ZTSceneryType",
        "ZTTankFilterType",
    ];
    let ids: Vec<i32> = classes.iter().filter_map(|class| types.of_class(class).next()).map(type_setters::type_id).chain([-1]).collect();
    for id in ids {
        for characteristic in [0, 1] {
            for (value, mode) in CHANGES {
                let label = format!("setEntityCharacteristic({id:#x}, {characteristic}, {value}, {mode})");
                coverage[4] += u32::from(check_setter(failures, types, &label, |pole| match pole {
                    Pole::Vanilla => unsafe { SET_ENTITY_CHARACTERISTIC.vanilla()(id, characteristic, value, mode as u8) },
                    Pole::Port => type_setters::set_entity_characteristic(id, characteristic, value, mode),
                    Pole::Hooked => unsafe { SET_ENTITY_CHARACTERISTIC.hooked()(id, characteristic, value, mode as u8) },
                }));
            }
        }
    }
}

fn program_addresses() -> Vec<u32> {
    if globals().ztresearchmgr_ptr().is_null() {
        return Vec::new();
    }
    globals()
        .ztresearchmgr()
        .branches()
        .flat_map(|branch| branch.categories())
        .flat_map(|category| category.programs())
        .map(|program| program as *const _ as u32)
        .collect()
}

fn check_discount(failures: &mut Vec<String>, types: &LiveTypes, coverage: &mut [u32; 8]) {
    let programs = program_addresses();
    let costs: Vec<u32> = programs.iter().map(|&program| word(program + PROGRAM_COST)).collect();
    let staff: Vec<i32> = ["ZTKeeperType", "ZTMaintType", "ZTGuideType", "ZTAnimalType"]
        .iter()
        .filter_map(|class| types.of_class(class).next())
        .map(type_setters::type_id)
        .collect();
    for staff_id in staff {
        for ability in [-1, 0, 1, 2, 8, 16, 17, 33, 0x101] {
            for (effect_kind, discount) in [(99, 10), (7, 25), (0, -10)] {
                let label = format!("setEffectDiscount({effect_kind}, {discount}, {staff_id:#x}, {ability})");
                let (_, changes, discounted) = compare_poles(failures, &label, |pole| {
                    let answer = match pole {
                        Pole::Vanilla => unsafe { SET_EFFECT_DISCOUNT.vanilla()(effect_kind, discount, staff_id, ability) },
                        Pole::Port => type_setters::set_effect_discount(effect_kind, discount, staff_id, ability),
                        Pole::Hooked => unsafe { SET_EFFECT_DISCOUNT.hooked()(effect_kind, discount, staff_id, ability) },
                    };
                    let discounted: Vec<u32> = programs.iter().map(|&program| word(program + PROGRAM_COST)).collect();
                    for (&program, &cost) in programs.iter().zip(&costs) {
                        save_to_memory(program + PROGRAM_COST, cost);
                    }
                    (answer, types.take_changes(), discounted)
                });
                coverage[5] += u32::from(!changes.is_empty());
                coverage[6] += u32::from(discounted != costs);
            }
        }
    }
}

fn check_tricks(failures: &mut Vec<String>, types: &LiveTypes, coverage: &mut [u32; 8]) {
    if let Err(message) = start_recording_trick_list_updates() {
        failures.push(message);
        return;
    }
    let mut nodes = Vec::new();
    let mut queries = Vec::new();
    for &(_, address, size) in &types.types {
        if size < TRICK_LIST + 4 || !type_setters::is_cast_class(address, type_setters::UNIT_TAG_RVA) {
            continue;
        }
        let head = word(address + TRICK_LIST);
        let mut node = word(head);
        while node != head {
            nodes.push(node);
            queries.push((type_setters::type_id(address), u32::from(get_from_memory::<u16>(node + 0xe))));
            node = word(node);
        }
    }
    let flags: Vec<u8> = nodes.iter().map(|&node| byte(node + 0xc)).collect();
    let mut queries = some_of(queries.into_iter(), 30);
    queries.extend([(-1, 1), (queries.first().map_or(0, |query| query.0), 0xfffe)]);
    for (id, trick) in queries {
        // The flags start cleared so that making a trick available shows.
        compare_poles(failures, &format!("setTrickAvailable({id:#x}, {trick:#x})"), |pole| {
            for &node in &nodes {
                save_to_memory(node + 0xc, 0u8);
            }
            take_trick_list_updates();
            let answer = match pole {
                Pole::Vanilla => unsafe { SET_TRICK_AVAILABLE.vanilla()(id, trick) },
                Pole::Port => type_setters::set_trick_available(id, trick),
                Pole::Hooked => unsafe { SET_TRICK_AVAILABLE.hooked()(id, trick) },
            };
            let set: Vec<u32> = nodes.iter().copied().filter(|&node| byte(node + 0xc) != 0).collect();
            coverage[7] += u32::from(!set.is_empty());
            (answer, set, take_trick_list_updates(), types.take_changes())
        });
    }
    for (&node, &flag) in nodes.iter().zip(&flags) {
        save_to_memory(node + 0xc, flag);
    }
    stop_recording_trick_list_updates();
}

pub(crate) fn run_ztcheat_type_setters_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTCHEAT_TYPE_SETTERS_LIVE";
    let mut failures = Vec::new();
    let ui_flag: u8 = byte(base() + UI_UPDATE_FLAG_RVA);
    let types = LiveTypes::capture();
    let mut coverage = [0u32; 8];
    check_availability(&mut failures, &types, &mut coverage);
    check_animal_setters(&mut failures, &types, &mut coverage);
    check_food_and_entity_setters(&mut failures, &types, &mut coverage);
    check_discount(&mut failures, &types, &mut coverage);
    check_tricks(&mut failures, &types, &mut coverage);
    save_to_memory(base() + UI_UPDATE_FLAG_RVA, ui_flag);

    let labels = ["avail", "genus", "family", "food", "entity", "discount bits", "discounted costs", "tricks"];
    let summary: Vec<String> = labels.iter().zip(coverage).map(|(label, count)| format!("{label}={count}")).collect();
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} {}", types.types.len(), summary.join(" ")));
    for (label, count) in labels.iter().zip(coverage) {
        if count == 0 {
            failures.push(format!("vacuous run: no {label} case changed anything"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// The world's entity array replaced by `entities` while it lives.
struct FakeEntities {
    saved: [u32; 2],
    _entities: Box<[u32]>,
}

impl FakeEntities {
    fn new(entities: Vec<u32>) -> Self {
        let entities = entities.into_boxed_slice();
        let array = type_setters::world() + 0x80;
        let saved: [u32; 2] = get_from_memory(array);
        let begin = entities.as_ptr() as u32;
        save_to_memory(array, [begin, begin + entities.len() as u32 * 4]);
        Self { saved, _entities: entities }
    }
}

impl Drop for FakeEntities {
    fn drop(&mut self) {
        save_to_memory(type_setters::world() + 0x80, self.saved);
    }
}

fn set_vtable() -> [u32; 32] {
    let mut vtable = [0u32; 32];
    vtable[0x7c / 4] = entity_set_type as *const () as u32;
    vtable
}

/// Fake piles and other scenery of the live types, each listed under the name its pile's object list has.
struct PooFixture {
    entities: Vec<FakeObject<class::ZtScenery>>,
    lists: Vec<(Vec<u8>, u32)>,
}

impl PooFixture {
    fn new(types: &LiveTypes, vtable: &[u32; 32]) -> Self {
        let poo = types.types.iter().filter(|&&(_, address, _)| (0x17ce..=0x17d0).contains(&type_setters::type_id(address)));
        let other = types.of_class("ZTSceneryType").filter(|&address| !(0x17ce..=0x17d0).contains(&type_setters::type_id(address)));
        let chosen: Vec<u32> = poo.map(|&(_, address, _)| address).chain(other.take(2)).chain(types.of_class("ZTAnimalType").take(1)).collect();
        let mut entities = Vec::new();
        let mut lists = Vec::new();
        for entity_type in chosen.iter().chain(&chosen) {
            let mut entity = FakeObject::<class::ZtScenery>::new();
            entity[0] = vtable.as_ptr() as u32;
            entity[0x128 / 4] = *entity_type;
            let mut name = object_bytes(type_setters::class_name(*entity_type));
            name.extend(object_bytes(entity_type + 0x98));
            name.extend_from_slice(b"poo");
            lists.push((name, entity.addr()));
            entities.push(entity);
        }
        Self { entities, lists }
    }

    fn list(&self) {
        for (name, entity) in &self.lists {
            object_lists::add(name, *entity);
        }
    }

    /// Which entities are still listed, unlisting them.
    fn take_listed(&self) -> Vec<bool> {
        self.lists
            .iter()
            .map(|(name, entity)| {
                let listed = object_lists::get(name).is_some_and(|list| list.contains(entity));
                if listed {
                    object_lists::remove(name, *entity);
                }
                listed
            })
            .collect()
    }

    fn addresses(&self) -> Vec<u32> {
        [0].into_iter().chain(self.entities.iter().map(|entity| entity.addr())).collect()
    }
}

fn check_poo_rock(failures: &mut Vec<String>, types: &LiveTypes) -> usize {
    let vtable = set_vtable();
    let fixture = PooFixture::new(types, &vtable);
    let _swap = FakeEntities::new(fixture.addresses());
    let (calls, _) = compare_poles(failures, "pooRock", |pole| {
        fixture.list();
        take_calls();
        match pole {
            Pole::Vanilla => unsafe { POO_ROCK.vanilla()() },
            Pole::Port => ztcheat::poo_rock(),
            Pole::Hooked => unsafe { POO_ROCK.hooked()() },
        }
        (take_calls(), fixture.take_listed())
    });
    calls.len()
}

fn check_guest_colours(failures: &mut Vec<String>, types: &LiveTypes) -> usize {
    let guests: Vec<u32> = types.of_class("ZTGuestType").take(2).chain(types.of_class("ZTAnimalType").take(1)).collect();
    let mut entities = Vec::new();
    let mut colours = vec![[0u8; 4]; guests.len() * 8];
    let mut slot = 0;
    for &guest in &guests {
        for count in 0..4u32 {
            for alternate in [0, 0x100] {
                let mut entity = FakeObject::<class::ZtGuest>::new();
                let begin = colours[slot].as_mut_ptr() as u32;
                entity[0x128 / 4] = guest;
                entity[0xfc / 4] = begin;
                entity[0x100 / 4] = begin + count;
                entity[0x320 / 4] = alternate;
                entities.push(entity);
                slot += 1;
            }
        }
    }
    let _swap = FakeEntities::new(entities.iter().map(|entity| entity.addr()).chain([0]).collect());
    let buffer = colours.as_mut_ptr() as u32;
    let length = colours.len() as u32 * 4;
    let mut written = 0;
    for (first, second, alternate) in [(10, 2, 0xb), (0xff, 0, 1)] {
        let result = compare_poles(failures, &format!("setAllGuestColors({first}, {second}, {alternate})"), |pole| {
            for offset in 0..length {
                save_to_memory(buffer + offset, 0x55u8);
            }
            match pole {
                Pole::Vanilla => unsafe { SET_ALL_GUEST_COLORS.vanilla()(first, second, alternate) },
                Pole::Port | Pole::Hooked => ztcheat::set_all_guest_colors(first as u8, second as u8, alternate as u8),
            }
            (buffer..buffer + length).map(byte).collect::<Vec<_>>()
        });
        written += result.iter().filter(|&&colour| colour != 0x55).count();
    }
    written
}

fn check_building_colours(failures: &mut Vec<String>, types: &LiveTypes) -> usize {
    let buildings: Vec<u32> = types.of_class("ZTBuildingType").chain(types.of_class("ZTAnimalType").take(1)).collect();
    let mut entities = Vec::new();
    let mut colours = vec![[0u8; 4]; buildings.len() * 4];
    let mut slot = 0;
    for &building in &buildings {
        for count in 0..4u32 {
            let mut entity = FakeObject::<class::ZtBuilding>::new();
            let begin = colours[slot].as_mut_ptr() as u32;
            entity[0x128 / 4] = building;
            entity[0xfc / 4] = begin;
            entity[0x100 / 4] = begin + count;
            entities.push(entity);
            slot += 1;
        }
    }
    let _swap = FakeEntities::new(entities.iter().map(|entity| entity.addr()).chain([0]).collect());
    let buffer = colours.as_mut_ptr() as u32;
    let length = colours.len() as u32 * 4;
    let result = compare_poles(failures, "setAllBuildingColors(7, 5)", |pole| {
        for offset in 0..length {
            save_to_memory(buffer + offset, 0x55u8);
        }
        match pole {
            Pole::Vanilla => unsafe { SET_ALL_BUILDING_COLORS.vanilla()(7, 5) },
            Pole::Port | Pole::Hooked => ztcheat::set_all_building_colors(7, 5),
        }
        (buffer..buffer + length).map(byte).collect::<Vec<_>>()
    });
    result.iter().filter(|&&colour| colour != 0x55).count()
}

pub(crate) fn run_ztcheat_entity_walks_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTCHEAT_ENTITY_WALKS_LIVE";
    let mut failures = Vec::new();
    let types = LiveTypes::capture();
    let retyped = check_poo_rock(&mut failures, &types);
    let guest_bytes = check_guest_colours(&mut failures, &types);
    let building_bytes = check_building_colours(&mut failures, &types);
    write_battery_marker(failure_log, &format!("{test_name} coverage: retyped={retyped} guest bytes={guest_bytes} building bytes={building_bytes}"));
    if retyped == 0 || guest_bytes == 0 || building_bytes == 0 {
        failures.push(format!("vacuous run: retyped={retyped} guest bytes={guest_bytes} building bytes={building_bytes}"));
    }
    finish_test(test_name, failures, failure_log)
}

fn check_rename(failures: &mut Vec<String>, types: &LiveTypes) -> usize {
    let vtable = set_vtable();
    let fixture = PooFixture::new(types, &vtable);
    let _swap = FakeEntities::new(fixture.addresses());
    let flags = [live_support::WONDERLAND_FLAG_RVA, live_support::MICROSOFT_FLAG_RVA, live_support::BLUE_FANG_FLAG_RVA].map(|rva| base() + rva);
    let saved: [u8; 3] = flags.map(byte);
    let names: [&[u8]; 16] = [
        b"wonderland", b"Microsoft", b"Blue Fang", b"Xanadu", b"Cretaceous Corral", b"Kathmandu", b"Copralite Corner", b"Super Croc",
        b"", b"wonderlan", b"wonderland ", b"Wonderland", b"Blue Fan", b"xanadu", b"Super Crocs", b"Exhibit 1",
    ];
    let mut effects = 0;
    for name in names {
        let string = VanillaString::from_bytes(name);
        // Both settings of the reward types, so that the unlocking shows.
        for locked in [false, true] {
            let label = format!("renameExhibit({:?}) locked={locked}", String::from_utf8_lossy(name));
            let (set, changes, calls, _) = compare_poles(failures, &label, |pole| {
                for flag in flags {
                    save_to_memory(flag, 0u8);
                }
                if locked {
                    for id in [0x13b6, 0x13b7, 0x13b9, 0x14d4] {
                        type_setters::set_available(id, 0);
                    }
                }
                fixture.list();
                take_calls();
                let pointer = string.as_ptr() as *const i8;
                match pole {
                    Pole::Vanilla => unsafe { RENAME_EXHIBIT.vanilla()(0, 0, pointer) },
                    Pole::Port => ztcheat::rename_exhibit(pointer as u32),
                    Pole::Hooked => unsafe { RENAME_EXHIBIT.hooked()(0, 0, pointer) },
                }
                (flags.map(byte), types.take_changes(), take_calls(), fixture.take_listed())
            });
            effects += usize::from(set != [0; 3] || !changes.is_empty() || !calls.is_empty());
        }
    }
    for (flag, value) in flags.into_iter().zip(saved) {
        save_to_memory(flag, value);
    }
    effects
}

fn check_start_of_game(failures: &mut Vec<String>, types: &LiveTypes) {
    let flags = live_support::START_FLAG_RVAS.map(|rva| base() + rva);
    let saved: [u8; 3] = flags.map(byte);
    let halloween = base() + HALLOWEEN_OBJECT_RVA;
    let saved_halloween = byte(halloween);
    compare_poles(failures, "startOfGame", |pole| {
        for flag in flags {
            save_to_memory(flag, 0xaau8);
        }
        for id in [0x1ba5, 0x1ba6, 0x1ba7, 0x2397] {
            type_setters::set_available(id, 1);
        }
        match pole {
            Pole::Vanilla => unsafe { START_OF_GAME.vanilla()() },
            Pole::Port => ztcheat::start_of_game(),
            Pole::Hooked => unsafe { START_OF_GAME.hooked()() },
        }
        (flags.map(byte), byte(halloween), types.take_changes())
    });
    for (flag, value) in flags.into_iter().zip(saved) {
        save_to_memory(flag, value);
    }
    save_to_memory(halloween, saved_halloween);
}

fn check_permanent_flying_object(failures: &mut Vec<String>, types: &LiveTypes) -> usize {
    let vector = type_setters::world() + AMBIENT_VECTOR;
    let ambient = types.of_class("ZTAmbientType").next().map(type_setters::type_id);
    let mut stored = 0;
    for id in [0x13dc, -1].into_iter().chain(ambient) {
        let (pairs, changes) = compare_poles(failures, &format!("permanentflyingobject({id:#x})"), |pole| {
            let length = word(vector + 4) - word(vector);
            match pole {
                Pole::Vanilla => unsafe { PERMANENT_FLYING_OBJECT.vanilla()(id, 0x1234) },
                Pole::Port => ztcheat::permanent_flying_object(id, 0x1234),
                Pole::Hooked => unsafe { PERMANENT_FLYING_OBJECT.hooked()(id, 0x1234) },
            }
            let pairs: Vec<u32> = (word(vector) + length..word(vector + 4)).step_by(4).map(word).collect();
            save_to_memory(vector + 4, word(vector) + length);
            (pairs, types.take_changes())
        });
        stored += usize::from(pairs.len() == 2 && !changes.is_empty());
    }
    stored
}

pub(crate) fn run_ztcheat_cheats_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTCHEAT_CHEATS_LIVE";
    let mut failures = Vec::new();
    let types = LiveTypes::capture();
    let effects = check_rename(&mut failures, &types);
    check_start_of_game(&mut failures, &types);
    let stored = check_permanent_flying_object(&mut failures, &types);
    write_battery_marker(failure_log, &format!("{test_name} coverage: renames with an effect={effects} ambient values stored={stored}"));
    if effects == 0 || stored == 0 {
        failures.push(format!("vacuous run: renames with an effect={effects} ambient values stored={stored}"));
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztcheat_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let disabled = live_support::detour_status()
        .into_iter()
        .chain(type_setters::live_support::detour_status())
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| format!("{name} not enabled"));
    finish_test("ZTCHEAT_DETOURS_ENABLED", disabled.collect(), failure_log)
}

/// `ZTCHEAT_STAGE14_LIVE`: compares `.vanilla()`, Port, and `.hooked()` on `georgeW` (`0x00607174`),
/// `colloseum` (`0x006074ed`), and `hitchcock` (`0x00607552`) over controlled fake entity lists, restoring all
/// live game state afterwards.
pub(crate) fn run_ztcheat_stage14_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::detour_toggles;

    const UPDATE_SLOT: usize = 0x28 / 4;
    static UPDATE_CALLS: Mutex<Vec<(u32, i32)>> = Mutex::new(Vec::new());
    unsafe extern "thiscall" fn record_update(this: u32, delta: i32) {
        UPDATE_CALLS.lock().unwrap().push((this, delta));
    }

    let test_name = "ZTCHEAT_STAGE14_LIVE";
    let mut failures = Vec::new();
    let types = LiveTypes::capture();

    // 1. colloseum: deteriorating fence, non-deteriorating fence, and non-fence entity.
    let mut vtable = [0u32; UPDATE_SLOT + 1];
    vtable[UPDATE_SLOT] = record_update as *const () as u32;
    let fence_types: Vec<u32> = types.of_class("ZTFenceType").collect();
    let guest_type = types.of_class("ZTGuestType").next();
    if let (Some(&fence_type), Some(guest_type)) = (fence_types.first(), guest_type) {
        let mut f1 = FakeObject::<class::ZtFence>::new();
        let mut f2 = FakeObject::<class::ZtFence>::new();
        let mut g1 = FakeObject::<class::ZtGuest>::new();
        for f in [&mut f1, &mut f2] {
            f.write(0x0, vtable.as_ptr() as u32);
            f.write(0x128, fence_type);
        }
        g1.write(0x0, vtable.as_ptr() as u32);
        g1.write(0x128, guest_type);
        let f1_addr = f1.addr();
        let f2_addr = f2.addr();
        let _swap = FakeEntities::new(vec![f1_addr, f2_addr, g1.addr(), 0]);

        compare_poles(&mut failures, "colloseum", |pole| {
            // Reset broken/strength fields on both fences before each pole.
            save_to_memory(f1_addr + 0x160, 100i32);
            save_to_memory(f1_addr + 0x164, 0u8);
            save_to_memory(f2_addr + 0x160, 0i32);
            save_to_memory(f2_addr + 0x164, 1u8);
            UPDATE_CALLS.lock().unwrap().clear();
            match pole {
                Pole::Vanilla => detour_toggles::with_disabled(
                    |module, _| module.contains("ztfence"),
                    || unsafe { COLLOSEUM.vanilla()() },
                ),
                Pole::Port => ztcheat::colloseum(),
                Pole::Hooked => unsafe { COLLOSEUM.hooked()() },
            }
            let calls = UPDATE_CALLS.lock().unwrap().clone();
            (byte(f1_addr + 0x164), byte(f2_addr + 0x164), calls)
        });
    } else {
        failures.push("colloseum: missing ZTFenceType or ZTGuestType in live zoo".into());
    }

    // 2. georgeW: non-foliage scenery + non-scenery entity (exercises scan, DAT_0063b954, refundConstruction(300), addCash(300)).
    let non_foliage_scenery = types.of_class("ZTSceneryType").find(|&t| byte(t + 0x12a) == 0);
    if let (Some(scenery_type), Some(guest_type)) = (non_foliage_scenery, guest_type) {
        let mut s1 = FakeObject::<class::ZtScenery>::new();
        s1.write(0x128, scenery_type);
        let mut g1 = FakeObject::<class::ZtGuest>::new();
        g1.write(0x128, guest_type);
        let _swap = FakeEntities::new(vec![s1.addr(), g1.addr(), 0]);

        let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
        let saved_cash: u32 = word(game_mgr_ptr + 0x8);
        let live_status_ptr = game_mgr_ptr + 0x10;
        let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
            .map(|o| byte(live_status_ptr + o))
            .collect();
        let flag_addr = base() + ztcheat::GEORGE_W_DELETING_FLAG_RVA;
        let saved_flag = byte(flag_addr);

        compare_poles(&mut failures, "georgeW", |pole| {
            save_to_memory(game_mgr_ptr + 0x8, 10000.0f32.to_bits());
            for (i, &b) in saved_status.iter().enumerate() {
                save_to_memory(live_status_ptr + i as u32, b);
            }
            save_to_memory(flag_addr, 0u8);
            match pole {
                Pole::Vanilla => detour_toggles::with_disabled(
                    |module, _| {
                        module.contains("zoostatus")
                            || module.contains("ztgame")
                            || module.contains("std_vectors")
                            || module.contains("bfuimgr")
                    },
                    || unsafe { GEORGE_W.vanilla()() },
                ),
                Pole::Port => ztcheat::george_w(),
                Pole::Hooked => unsafe { GEORGE_W.hooked()() },
            }
            let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                .map(|o| byte(live_status_ptr + o))
                .collect();
            (word(game_mgr_ptr + 0x8), byte(flag_addr), status_after)
        });

        save_to_memory(game_mgr_ptr + 0x8, saved_cash);
        for (i, &b) in saved_status.iter().enumerate() {
            save_to_memory(live_status_ptr + i as u32, b);
        }
        save_to_memory(flag_addr, saved_flag);
    } else {
        failures.push("georgeW: missing non-foliage ZTSceneryType or ZTGuestType in live zoo".into());
    }

    // 3. hitchcock: guest +0x33b flag + ambient vector entries on the live world, cleaning up spawned birds after each pole.
    {
        const WORLD_REMOVE_ENTITY_SLOT: u32 = 0x1c;
        let world_ptr = type_setters::world();
        let amb_vec = world_ptr + AMBIENT_VECTOR;
        let mut live_guests = Vec::new();
        type_setters::for_each_entity(|entity| {
            if type_setters::is_cast_class(word(entity + 0x128), 0x0063_8700 - 0x40_0000) {
                live_guests.push((entity, byte(entity + 0x33b)));
            }
        });

        compare_poles(&mut failures, "hitchcock", |pole| {
            for &(g, _) in &live_guests {
                save_to_memory(g + 0x33b, 0u8);
            }
            let ent_count_before = (word(world_ptr + 0x84) - word(world_ptr + 0x80)) / 4;
            let amb_len_before = word(amb_vec + 4) - word(amb_vec);
            match pole {
                Pole::Vanilla => detour_toggles::with_disabled(
                    |module, _| module.contains("ztcheat") || module.contains("ztworld"),
                    || unsafe { HITCHCOCK.vanilla()() },
                ),
                Pole::Port => ztcheat::hitchcock(),
                Pole::Hooked => unsafe { HITCHCOCK.hooked()() },
            }
            let guest_flags: Vec<u8> = live_guests.iter().map(|&(g, _)| byte(g + 0x33b)).collect();
            let amb_added: Vec<u32> = (word(amb_vec) + amb_len_before..word(amb_vec + 4)).step_by(4).map(word).collect();
            let ent_begin = word(world_ptr + 0x80);
            let ent_count_after = (word(world_ptr + 0x84) - ent_begin) / 4;
            let spawned: Vec<u32> = (ent_count_before..ent_count_after)
                .map(|i| word(ent_begin + i * 4))
                .filter(|&e| e != 0)
                .collect();
            let spawned_count = spawned.len();
            // Clean up spawned bird entities through BFWorldMgr::removeEntity(entity, true).
            let remove_entity = unsafe {
                crate::util::virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32) -> u32>(world_ptr, WORLD_REMOVE_ENTITY_SLOT)
            };
            for bird in spawned.into_iter().rev() {
                unsafe { remove_entity(world_ptr, bird, 1) };
            }
            save_to_memory(amb_vec + 4, word(amb_vec) + amb_len_before);
            (guest_flags, amb_added, spawned_count)
        });

        for (g, saved) in live_guests {
            save_to_memory(g + 0x33b, saved);
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `ZTCHEAT_ASSIGN_IF_POSITIVE_LIVE`: compares `standalone::ASSIGN_IF_POSITIVE` (`0x0060875c`) across `.vanilla()`,
/// `ztcheat::assign_if_positive` and `.hooked()` on fake entities with empty, single-byte and 4-byte colour vectors
/// over in-bounds, boundary and out-of-bounds indices.
pub(crate) fn run_ztcheat_assign_if_positive_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    for len in [0usize, 1, 4] {
        for &(index, colour) in &[(0i32, 0x0au8), (1, 0x0b), (3, 0x0c), (4, 0x0d), (100, 0x0e)] {
            compare_poles(&mut failures, &format!("assignIfPositive(len={len}, index={index}, colour={colour})"), |pole| {
                let mut buf = vec![0x55u8; len.max(1)];
                let begin = buf.as_mut_ptr() as u32;
                let end = begin + len as u32;
                let mut entity = FakeObject::<class::ZtGuest>::new();
                entity.write(0xfc, begin);
                entity.write(0x100, end);
                match pole {
                    Pole::Vanilla => unsafe { ASSIGN_IF_POSITIVE.vanilla()(entity.addr() as *const c_void, index, colour) },
                    Pole::Port => ztcheat::assign_if_positive(entity.addr(), index, colour),
                    Pole::Hooked => unsafe { ASSIGN_IF_POSITIVE.hooked()(entity.addr() as *const c_void, index, colour) },
                }
                buf
            });
        }
    }
    finish_test("ZTCHEAT_ASSIGN_IF_POSITIVE_LIVE", failures, failure_log)
}
