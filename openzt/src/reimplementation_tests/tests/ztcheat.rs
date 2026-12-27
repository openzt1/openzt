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
        ztcheat::{ENTITY_REMOVED, LOAD, RENAME_ENTITY, RENAME_EXHIBIT, SAVE, START_OF_GAME, YOU_GET},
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
    ztworldmgr::mgr::stores::{building_map, object_lists},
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

/// `ZTCHEAT_CLEAR_LIVE`: compares `ZTCheat::clear` (`0x004c6a3e`) across `.vanilla()`, `ztcheat::clear`, and
/// `.hooked()` using recording fake sounds for both sound slots and checking both cleared flag bytes.
pub(crate) fn run_ztcheat_clear_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztcheat::CLEAR;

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
    let saved_slots: Vec<u32> = slots.iter().map(|&slot| word(slot)).collect();
    let flags = [base() + live_support::START_FLAG_RVAS[0], base() + live_support::START_FLAG_RVAS[2]];
    let saved_flags: [u8; 2] = [byte(flags[0]), byte(flags[1])];

    let mut calls_seen = 0;
    for present in [[false, false], [true, false], [false, true], [true, true]] {
        for answers in [(0, 0), (1, 0), (0, 1), (1, 1), (0x100, 1), (1, 0x100), (0xff01, 0x1201)] {
            *ANSWERS.lock().unwrap() = answers;
            let label = format!("clear sounds={present:?} answers={answers:x?}");
            let (calls, _, _) = compare_poles(&mut failures, &label, |pole| {
                save_to_memory(flags[0], 1u8);
                save_to_memory(flags[1], 1u8);
                for index in 0..2 {
                    save_to_memory(slots[index * 2], 0x1000 + index as u32);
                    save_to_memory(slots[index * 2 + 1], if present[index] { sounds[index].addr() } else { 0 });
                }
                take_calls();
                match pole {
                    Pole::Vanilla => unsafe { CLEAR.vanilla()() },
                    Pole::Port => ztcheat::clear(),
                    Pole::Hooked => unsafe { CLEAR.hooked()() },
                }
                (
                    take_calls(),
                    slots.iter().map(|&slot| word(slot)).collect::<Vec<_>>(),
                    [byte(flags[0]), byte(flags[1])],
                )
            });
            calls_seen += calls.len();
        }
    }

    for (&slot, &value) in slots.iter().zip(&saved_slots) {
        save_to_memory(slot, value);
    }
    save_to_memory(flags[0], saved_flags[0]);
    save_to_memory(flags[1], saved_flags[1]);
    if calls_seen == 0 {
        failures.push("vacuous run: no sound was called".to_string());
    }
    finish_test("ZTCHEAT_CLEAR_LIVE", failures, failure_log)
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

fn find_free_in_zoo_tiles(needed: usize) -> Vec<u32> {
    let world = type_setters::world();
    let map_x: i32 = get_from_memory(world + 0x34);
    let map_y: i32 = get_from_memory(world + 0x38);
    let tiles: u32 = get_from_memory(world + 0x40);
    let mut found = Vec::new();
    for y in 2..(map_y - 2) {
        for x in 2..(map_x - 2) {
            let tile = tiles + (map_x * y + x) as u32 * 0x8c;
            if !crate::bftile::is_in_zoo(tile, true) {
                continue;
            }
            let habitat = globals().zthabitatmgr().get_habitat_ptr(x, y);
            if habitat == 0 || byte(habitat + 0x2c) == 0 {
                continue;
            }
            let entity_count = crate::vanilla_list::nodes(word(tile)).count();
            if entity_count == 0 && byte(tile + 0x83) & 3 == 0 {
                found.push(tile);
                if found.len() >= needed {
                    return found;
                }
            }
        }
    }
    found
}

pub(crate) fn place_real_entity(entity_type: u32, tile: u32) -> Option<u32> {
    let world = type_setters::world();
    let create = unsafe { crate::util::virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, 0x24) };
    let entity = unsafe { create(entity_type, 0) };
    if entity == 0 {
        return None;
    }
    let offset = [0x20i32, 0x20, 0];
    let mut pos = [0i32; 3];
    let converted = unsafe {
        openzt_detour::generated::bfmap::TILE_TO_WORLD.vanilla()(
            (world + 8) as *const u32,
            pos.as_mut_ptr(),
            (tile + 0x34) as *const i32,
            offset.as_ptr(),
        )
    } as u32;
    let at = [get_from_memory::<i32>(converted), get_from_memory::<i32>(converted + 4), get_from_memory::<i32>(converted + 8)];
    unsafe {
        openzt_detour::generated::bfentity::SET_WORLD_POS.hooked()(entity as *const u32, at.as_ptr() as *const glam::i32::IVec3);
    }
    let add_entity = unsafe { crate::util::virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, 0x18) };
    if crate::util::low_byte_bool(unsafe { add_entity(world, entity) }) {
        Some(entity)
    } else {
        let dtor = unsafe { crate::util::virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, 0x18) };
        unsafe { dtor(entity, 1) };
        None
    }
}

pub(crate) fn remove_real_entity(entity: u32) {
    let world = type_setters::world();
    let mapview = crate::bfuimgr::map_view() as *const u32;
    unsafe {
        openzt_detour::generated::ztmapview::PREPARE_TO_DELETE_ENTITY.original()(mapview, entity as *const u32);
        crate::util::virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(world, 0x1c)(world, entity, 1);
    }
}

fn live_world_entities() -> Vec<u32> {
    let mut out = Vec::new();
    type_setters::for_each_entity(|e| out.push(e));
    out
}

/// `ZTCHEAT_STAGE14_LIVE`: compares `.vanilla()`, Port, and `.hooked()` on `georgeW` (`0x00607174`),
/// `colloseum` (`0x006074ed`), and `hitchcock` (`0x00607552`) over controlled entity lists and real placed
/// foliage scenery, restoring all live game state afterwards.
pub(crate) fn run_ztcheat_stage14_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::harness::with_ports_off;

    const UPDATE_SLOT: usize = 0x28 / 4;
    const VALIDATE_POS_SLOT: usize = 0x84 / 4;
    static UPDATE_CALLS: Mutex<Vec<(u32, i32)>> = Mutex::new(Vec::new());
    unsafe extern "thiscall" fn record_update(this: u32, delta: i32) {
        UPDATE_CALLS.lock().unwrap().push((this, delta));
    }
    unsafe extern "thiscall" fn noop_send_event(_this: u32, _a: u32, _b: u32, _c: u32, _d: u32, _e: u32, _f: u32) {}
    unsafe extern "thiscall" fn noop_validate_pos(_this: u32, _flag: u32) -> u32 {
        1
    }

    let test_name = "ZTCHEAT_STAGE14_LIVE";
    let mut failures = Vec::new();
    let types = LiveTypes::capture();

    // 1. colloseum: deteriorating fence, non-deteriorating fence, and non-fence entity.
    let mut vtable = [0u32; VALIDATE_POS_SLOT + 1];
    vtable[0] = noop_send_event as *const () as u32;
    vtable[UPDATE_SLOT] = record_update as *const () as u32;
    vtable[VALIDATE_POS_SLOT] = noop_validate_pos as *const () as u32;
    let deteriorating_fence_type = types.of_class("ZTFenceType").find(|&t| {
        byte(t + 0x190) == 0
            && byte(t + 0x191) == 0
            && byte(t + 0x193) == 0
            && byte(t + 0x197) == 0
            && !unsafe { crate::ztscenerytype::is_zoo_gate(t) }
    });
    let guest_type = types.of_class("ZTGuestType").next();
    if let (Some(fence_type), Some(guest_type)) = (deteriorating_fence_type, guest_type) {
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

        let rng_addr = base() + 0x0023_8060;
        let saved_rng = word(rng_addr);
        let (_, _, calls) = compare_poles(&mut failures, "colloseum", |pole| {
            save_to_memory(rng_addr, 0x1234_5678u32);
            // Reset broken/strength fields on both fences before each pole.
            save_to_memory(f1_addr + 0x160, 100i32);
            save_to_memory(f1_addr + 0x164, 0u8);
            save_to_memory(f2_addr + 0x160, 0i32);
            save_to_memory(f2_addr + 0x164, 1u8);
            UPDATE_CALLS.lock().unwrap().clear();
            match pole {
                Pole::Vanilla => with_ports_off(&["ztfence"], || unsafe { COLLOSEUM.vanilla()() }),
                Pole::Port => ztcheat::colloseum(),
                Pole::Hooked => unsafe { COLLOSEUM.hooked()() },
            }
            let calls = UPDATE_CALLS.lock().unwrap().clone();
            (byte(f1_addr + 0x164), byte(f2_addr + 0x164), calls)
        });
        save_to_memory(rng_addr, saved_rng);
        if calls.is_empty() {
            failures.push("colloseum: no update call was recorded on deteriorating fence".into());
        }
    } else {
        failures.push("colloseum: missing deteriorating ZTFenceType or ZTGuestType in live zoo".into());
    }

    // 2. georgeW: place real foliage scenery + real non-foliage scenery on each pole so the removal loop runs,
    //    temporarily clearing +0x12a on all other ZTSceneryTypes so existing zoo foliage stays untouched.
    let live_types_in_world: std::collections::HashSet<u32> = live_world_entities().into_iter().map(|e| word(e + 0x128)).collect();
    let foliage_scenery = types
        .of_class("ZTSceneryType")
        .find(|&t| byte(t + 0x12a) != 0 && !live_types_in_world.contains(&t));
    let non_foliage_scenery = types.of_class("ZTSceneryType").find(|&t| byte(t + 0x12a) == 0);
    let free_tiles = find_free_in_zoo_tiles(3);
    if let (Some(foliage_type), Some(non_foliage_type)) = (foliage_scenery, non_foliage_scenery) {
        if free_tiles.len() < 3 {
            failures.push(format!("georgeW: needed 3 free in-zoo tiles, found {}", free_tiles.len()));
        } else {
            let saved_foliage_flags: Vec<(u32, u8)> = types.of_class("ZTSceneryType").map(|t| (t, byte(t + 0x12a))).collect();
            for &(t, _) in &saved_foliage_flags {
                save_to_memory(t + 0x12a, u8::from(t == foliage_type));
            }

            let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
            let saved_cash: u32 = word(game_mgr_ptr + 0xc);
            let live_status_ptr = game_mgr_ptr + 0x10;
            let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                .map(|o| byte(live_status_ptr + o))
                .collect();
            let flag_addr = base() + ztcheat::GEORGE_W_DELETING_FLAG_RVA;
            let saved_flag = byte(flag_addr);

            let (removed_f1, removed_f2, kept_nf, delta, _, _, _) = compare_poles(&mut failures, "georgeW", |pole| {
                let f1 = place_real_entity(foliage_type, free_tiles[0]);
                let f2 = place_real_entity(foliage_type, free_tiles[1]);
                let nf = place_real_entity(non_foliage_type, free_tiles[2]);
                let before = live_world_entities();

                save_to_memory(game_mgr_ptr + 0xc, 10000.0f32.to_bits());
                for (i, &b) in saved_status.iter().enumerate() {
                    save_to_memory(live_status_ptr + i as u32, b);
                }
                save_to_memory(flag_addr, 0u8);
                match pole {
                    Pole::Vanilla => with_ports_off(&["zoostatus", "ztgame", "std_vectors", "bfuimgr"], || unsafe {
                        GEORGE_W.vanilla()()
                    }),
                    Pole::Port => ztcheat::george_w(),
                    Pole::Hooked => unsafe { GEORGE_W.hooked()() },
                }
                let after = live_world_entities();
                let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                    .map(|o| byte(live_status_ptr + o))
                    .collect();
                let cash_after = word(game_mgr_ptr + 0xc);
                let flag_after = byte(flag_addr);

                let removed_f1 = f1.is_some_and(|e| !after.contains(&e));
                let removed_f2 = f2.is_some_and(|e| !after.contains(&e));
                let kept_nf = nf.is_some_and(|e| after.contains(&e));
                let delta = after.len() as isize - before.len() as isize;

                // Clean up any surviving placed entities.
                for e in [f1, f2, nf].into_iter().flatten() {
                    if after.contains(&e) {
                        remove_real_entity(e);
                    }
                }
                (removed_f1, removed_f2, kept_nf, delta, cash_after, flag_after, status_after)
            });

            if !removed_f1 || !removed_f2 || !kept_nf || delta != -2 {
                failures.push(format!(
                    "georgeW: expected both foliage removed and non-foliage kept (delta=-2), got removed=({removed_f1},{removed_f2}) kept_nf={kept_nf} delta={delta}"
                ));
            }

            for (t, orig) in saved_foliage_flags {
                save_to_memory(t + 0x12a, orig);
            }
            save_to_memory(game_mgr_ptr + 0xc, saved_cash);
            for (i, &b) in saved_status.iter().enumerate() {
                save_to_memory(live_status_ptr + i as u32, b);
            }
            save_to_memory(flag_addr, saved_flag);
        }
    } else {
        failures.push("georgeW: missing unused foliage or non-foliage ZTSceneryType in live zoo".into());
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
                Pole::Vanilla => with_ports_off(&["ztcheat", "ztworld"], || unsafe { HITCHCOCK.vanilla()() }),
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

/// `ZTCHEAT_RENAME_ENTITY_LIVE`: compares `ZTCheat::renameEntity` (`0x0044940b`) across `.vanilla()`,
/// `ztcheat::rename_entity` and `.hooked()` over guest, guide, maint (`Bob V`, `The Rock`), keeper (`Dr. Dolittle`,
/// `Dr. Scholl`, `Susan Kittleson`, `Chuck Frizelle`, `Dr. Frankenstein`), animal (`Deer`, `Comet`), null-entity,
/// and `DAT_00639040` cheat-name table paths, restoring all live game state afterwards.
pub(crate) fn run_ztcheat_rename_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeMap;

    const UPDATE_SLOT: usize = 0x28 / 4;
    const STOP_SLOT: usize = 0x198 / 4;
    const RESET_SLOT: usize = 0x38 / 4;
    const VALIDATE_POS_SLOT: usize = 0x84 / 4;
    const SET_SPEED_SLOT: usize = 0x1c0 / 4;
    const RUBBLE_SLOT: usize = 0x124 / 4;
    const GET_HABITAT_SLOT: usize = 0x24c / 4;

    static RENAME_CALLS: Mutex<Vec<(u32, u32, u32, u32, u32)>> = Mutex::new(Vec::new());
    static HABITAT_RET: Mutex<u32> = Mutex::new(0);

    unsafe extern "thiscall" fn rec_update(this: u32, delta: i32) {
        RENAME_CALLS.lock().unwrap().push((0x28, this, delta as u32, 0, 0));
    }
    unsafe extern "thiscall" fn noop_send_event(_this: u32, _a: u32, _b: u32, _c: u32, _d: u32, _e: u32, _f: u32) {}

    unsafe extern "thiscall" fn rec_stop(this: u32, a: u32, b: u32, c: u32) {
        RENAME_CALLS.lock().unwrap().push((0x198, this, a, b, c));
    }
    unsafe extern "thiscall" fn rec_reset(this: u32) {
        RENAME_CALLS.lock().unwrap().push((0x38, this, 0, 0, 0));
    }
    unsafe extern "thiscall" fn rec_validate_pos(this: u32, flag: u32) -> u32 {
        RENAME_CALLS.lock().unwrap().push((0x84, this, flag & 0xff, 0, 0));
        1
    }
    unsafe extern "thiscall" fn rec_set_speed(this: u32, speed: u32) {
        RENAME_CALLS.lock().unwrap().push((0x1c0, this, speed, 0, 0));
    }
    unsafe extern "thiscall" fn rec_rubble(this: u32) {
        RENAME_CALLS.lock().unwrap().push((0x124, this, 0, 0, 0));
    }
    unsafe extern "thiscall" fn rec_get_habitat(this: u32) -> u32 {
        let ret = *HABITAT_RET.lock().unwrap();
        RENAME_CALLS.lock().unwrap().push((0x24c, this, ret, 0, 0));
        ret
    }

    let call_rename = |pole: Pole, entity: u32, name: &[u8]| {
        let s = VanillaString::from_bytes(name);
        let ptr = s.as_ptr() as *const u8;
        match pole {
            Pole::Vanilla => crate::reimplementation_tests::harness::with_ports_off(
                &[
                    "ztcheat",
                    "ztfence",
                    "ztunit",
                    "zoostatus",
                    "ztgame",
                    "std_trees",
                    "std_vectors",
                    "std_containers",
                    "ztresearch",
                    "ztscenario::manager",
                    "ztworld::mgr::sweeps_and_placement",
                ],
                || unsafe { RENAME_ENTITY.vanilla()(entity as *const i32, 0, ptr) },
            ),
            Pole::Port => ztcheat::rename_entity(entity, 0, ptr as u32),
            Pole::Hooked => unsafe { RENAME_ENTITY.hooked()(entity as *const i32, 0, ptr) },
        }
    };

    let test_name = "ZTCHEAT_RENAME_ENTITY_LIVE";
    let mut failures = Vec::new();
    let mut types = LiveTypes::capture();
    let scratch_names = ScratchNames::new();

    // Temporarily intercept ZTUI::zoostatus::addCompletedResearch so research-completing cheats
    // record every completed program pointer across all three poles without mutating the UI list.
    type AddCompletedFn = unsafe extern "cdecl" fn(i32);
    static COMPLETED_PROGRAMS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static ADD_COMPLETED_DETOUR: std::sync::OnceLock<retour::GenericDetour<AddCompletedFn>> = std::sync::OnceLock::new();
    unsafe extern "cdecl" fn record_completed_research(program: i32) {
        COMPLETED_PROGRAMS.lock().unwrap().push(program as u32);
    }
    let completed_detour = ADD_COMPLETED_DETOUR.get_or_init(|| unsafe {
        retour::GenericDetour::new(
            openzt_detour::generated::ztui_zoostatus::ADD_COMPLETED_RESEARCH.vanilla(),
            record_completed_research as AddCompletedFn,
        )
        .expect("detour ADD_COMPLETED_RESEARCH")
    });

    // Save/restore all cheat flags touched by renameEntity.
    let flag_rvas = [
        live_support::EGGMAN_FLAG_RVA,
        live_support::ROSALIE_FLAG_RVA,
        live_support::DEER_FLAG_RVA,
        live_support::DOLITTLE_FLAG_RVA,
        live_support::SCHOLL_FLAG_RVA,
        live_support::KEEPER_FLAG_RVA,
        live_support::FRANKENSTEIN_FLAG_RVA,
        live_support::LOADING_FLAG_RVA,
        ztcheat::GEORGE_W_DELETING_FLAG_RVA,
    ];
    let saved_flags: Vec<u8> = flag_rvas.iter().map(|&rva| byte(base() + rva)).collect();
    let reset_flags = || {
        for &rva in &flag_rvas {
            save_to_memory(base() + rva, 0u8);
        }
    };
    let read_flags = || -> Vec<u8> { flag_rvas.iter().map(|&rva| byte(base() + rva)).collect() };

    let mut coverage = 0usize;

    // 1. Null entity: no crash, identical flags.
    compare_poles(&mut failures, "renameEntity(null, Nobody)", |pole| {
        reset_flags();
        call_rename(pole, 0, b"Nobody");
        read_flags()
    });

    // 2. Guest cheats: Eggman, Stinky, rpro, Boogyman, Yellowman, Redman, Mr. Pink..Blonde, Zeta Psi.
    let male_guest_type = types
        .of_class("ZTGuestType")
        .find(|&t| object_bytes(t + 0x98).first() == Some(&b'm'));
    let non_male_guest_type = types
        .of_class("ZTGuestType")
        .find(|&t| object_bytes(t + 0x98).first() != Some(&b'm'));
    if let (Some(m_guest), Some(f_guest)) = (male_guest_type, non_male_guest_type) {
        let mut guest_vt = [0u32; STOP_SLOT + 1];
        guest_vt[RESET_SLOT] = rec_reset as *const () as u32;
        guest_vt[STOP_SLOT] = rec_stop as *const () as u32;

        let mut g_male = FakeObject::<class::ZtGuest>::new();
        let mut g_female = FakeObject::<class::ZtGuest>::new();
        let mut g_busy = FakeObject::<class::ZtGuest>::new();
        let mut g_flagged = FakeObject::<class::ZtGuest>::new();
        let mut c_bufs = [[0x55u8; 4]; 4];
        for (idx, (g, ty)) in [(&mut g_male, m_guest), (&mut g_female, f_guest), (&mut g_busy, m_guest), (&mut g_flagged, m_guest)]
            .into_iter()
            .enumerate()
        {
            g.write(0x0, guest_vt.as_ptr() as u32);
            g.write(0x128, ty);
            let begin = c_bufs[idx].as_mut_ptr() as u32;
            g.write(0xfc, begin);
            g.write(0x100, begin + 3);
        }
        // g_busy has a building-use goal (0x68), g_flagged has +0x320 != 0.
        g_busy.write(0x1e4, 0x68u32);
        g_flagged.write(0x320, 1u32);

        let _swap = FakeEntities::new(vec![g_male.addr(), g_female.addr(), g_busy.addr(), g_flagged.addr(), 0]);

        for &(label, entity_addr, name) in &[
            ("guest Eggman", g_male.addr(), &b"Eggman"[..]),
            ("guest Stinky", g_male.addr(), b"Stinky"),
            ("guest rpro male", g_male.addr(), b"rpro"),
            ("guest rpro female", g_female.addr(), b"rpro"),
            ("guest Boogyman male", g_male.addr(), b"Boogyman"),
            ("guest Boogyman female", g_female.addr(), b"Boogyman"),
            ("guest Yellowman male", g_male.addr(), b"Yellowman"),
            ("guest Yellowman female", g_female.addr(), b"Yellowman"),
            ("guest Redman male", g_male.addr(), b"Redman"),
            ("guest Redman female", g_female.addr(), b"Redman"),
            ("guest Mr. Pink", g_male.addr(), b"Mr. Pink"),
            ("guest Mr. Orange", g_male.addr(), b"Mr. Orange"),
            ("guest Mr. Brown", g_male.addr(), b"Mr. Brown"),
            ("guest Mr. White", g_male.addr(), b"Mr. White"),
            ("guest Mr. Blue", g_male.addr(), b"Mr. Blue"),
            ("guest Mr. Blonde", g_male.addr(), b"Mr. Blonde"),
            ("guest Zeta Psi", g_male.addr(), b"Zeta Psi"),
        ] {
            let (flags, bits, scared, calls, _) = compare_poles(&mut failures, label, |pole| {
                reset_flags();
                for buf in &mut c_bufs {
                    *buf = [0x55; 4];
                }
                for addr in [g_male.addr(), g_female.addr(), g_busy.addr(), g_flagged.addr()] {
                    save_to_memory(addr + 0x336, 0u8);
                    save_to_memory(addr + 0x340, 0u8);
                }
                RENAME_CALLS.lock().unwrap().clear();
                call_rename(pole, entity_addr, name);
                let bits = [g_male.addr(), g_female.addr()].map(|a| byte(a + 0x340));
                let scared = [g_male.addr(), g_female.addr(), g_busy.addr(), g_flagged.addr()].map(|a| byte(a + 0x336));
                (read_flags(), bits, scared, RENAME_CALLS.lock().unwrap().clone(), c_bufs)
            });
            coverage += usize::from(flags.iter().any(|&b| b != 0) || bits != [0; 2] || scared != [0; 4] || !calls.is_empty());
        }

        // 2b. Guest research cheats: every category id 0x5aa1..=0x5aa7 plus 0x5aad and 0x5aae.
        {
            let programs = program_addresses();
            let saved_prog: Vec<(u32, u32, u32)> = programs.iter().map(|&p| (p, word(p + 0x34), word(p + 0x38))).collect();
            let mut trick_nodes = Vec::new();
            for &(_, address, size) in &types.types {
                if size < TRICK_LIST + 4 || !type_setters::is_cast_class(address, type_setters::UNIT_TAG_RVA) {
                    continue;
                }
                let head = word(address + TRICK_LIST);
                let mut node = word(head);
                while node != head {
                    trick_nodes.push((node, byte(node + 0xc)));
                    node = word(node);
                }
            }
            let research_cheats: [(&[u8], i32); 9] = [
                (b"Steve Serafino", 0x5aa1),
                (b"Charlie Peterson", 0x5aa2),
                (b"John Wheeler", 0x5aa3),
                (b"Andrew Binder", 0x5aa4),
                (b"Hank Howie", 0x5aa5),
                (b"Adam Levesque", 0x5aa6),
                (b"Lou Catanzaro", 0x5aa7),
                (b"Dinoman", 0x5aad),
                (b"Ron Propst", 0x5aae),
            ];
            unsafe { completed_detour.enable().expect("enable ADD_COMPLETED_RESEARCH stub") };
            let mut research_changed = 0usize;
            for &(cheat_name, cat_id) in &research_cheats {
                let label = format!("guest research {} ({cat_id:#x})", String::from_utf8_lossy(cheat_name));
                let (completed, prog_after, trick_after, type_changes) = compare_poles(&mut failures, &label, |pole| {
                    reset_flags();
                    COMPLETED_PROGRAMS.lock().unwrap().clear();
                    for &(p, cost, orig_progress) in &saved_prog {
                        save_to_memory(p + 0x34, cost);
                        save_to_memory(p + 0x38, orig_progress);
                    }
                    for &(node, flag) in &trick_nodes {
                        save_to_memory(node + 0xc, flag);
                    }
                    call_rename(pole, g_male.addr(), cheat_name);
                    let completed = std::mem::take(&mut *COMPLETED_PROGRAMS.lock().unwrap());
                    let prog_after: Vec<(u32, u32)> = saved_prog.iter().map(|&(p, _, _)| (word(p + 0x34), word(p + 0x38))).collect();
                    let trick_after: Vec<u8> = trick_nodes.iter().map(|&(n, _)| byte(n + 0xc)).collect();
                    let type_changes = types.take_changes();
                    for &(p, cost, orig_progress) in &saved_prog {
                        save_to_memory(p + 0x34, cost);
                        save_to_memory(p + 0x38, orig_progress);
                    }
                    for &(node, flag) in &trick_nodes {
                        save_to_memory(node + 0xc, flag);
                    }
                    (completed, prog_after, trick_after, type_changes)
                });
                if !completed.is_empty() {
                    research_changed += 1;
                } else {
                    failures.push(format!("{label}: no research program was completed"));
                }
                let _ = (prog_after, trick_after, type_changes);
                coverage += usize::from(!completed.is_empty());
            }
            unsafe { completed_detour.disable().expect("disable ADD_COMPLETED_RESEARCH stub") };
            if research_changed == 0 {
                failures.push("renameEntity research cheats: no category completed any program".into());
            }
        }

        // 2c. Guest Akiyama (unlockAllScenarios): captured with scenario_key_recorder, never real zoo.ini.
        {
            let keys = compare_poles(&mut failures, "guest Akiyama", |pole| {
                reset_flags();
                crate::reimplementation_tests::scenario_key_recorder::begin_capture(0);
                call_rename(pole, g_male.addr(), b"Akiyama");
                crate::reimplementation_tests::scenario_key_recorder::end_capture()
            });
            if keys.is_empty() {
                failures.push("guest Akiyama: scenario_key_recorder captured no sSetKey calls".into());
            }
            coverage += usize::from(!keys.is_empty());
        }

        // 2d. Guest Marwan Jubran (rubbleAllCars): fake car entity with recording rubble slot (+0x124).
        {
            const CAR_NAME_IDS: [i32; 6] = [0x17fa, 0x17fb, 0x17fc, 0x17fe, 0x1801, 0x1817];
            let car_type = types.of_class("ZTSceneryType").find(|&t| CAR_NAME_IDS.contains(&type_setters::type_id(t)));
            if let Some(ct) = car_type {
                let mut c_vt = [0u32; RUBBLE_SLOT + 1];
                c_vt[RUBBLE_SLOT] = rec_rubble as *const () as u32;
                let mut car = FakeObject::<class::ZtScenery>::new();
                car.write(0x0, c_vt.as_ptr() as u32);
                car.write(0x128, ct);
                let _swap_car = FakeEntities::new(vec![car.addr(), 0]);

                let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
                let saved_cash: u32 = word(game_mgr_ptr + 0xc);
                let live_status_ptr = game_mgr_ptr + 0x10;
                let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                    .map(|o| byte(live_status_ptr + o))
                    .collect();

                let (calls, _, _) = compare_poles(&mut failures, "guest Marwan Jubran", |pole| {
                    reset_flags();
                    save_to_memory(game_mgr_ptr + 0xc, 5000.0f32.to_bits());
                    for (i, &b) in saved_status.iter().enumerate() {
                        save_to_memory(live_status_ptr + i as u32, b);
                    }
                    RENAME_CALLS.lock().unwrap().clear();
                    call_rename(pole, g_male.addr(), b"Marwan Jubran");
                    let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                        .map(|o| byte(live_status_ptr + o))
                        .collect();
                    (RENAME_CALLS.lock().unwrap().clone(), word(game_mgr_ptr + 0xc), status_after)
                });
                if calls.is_empty() {
                    failures.push("guest Marwan Jubran: no rubble call recorded on fake car".into());
                }
                coverage += usize::from(!calls.is_empty());

                save_to_memory(game_mgr_ptr + 0xc, saved_cash);
                for (i, &b) in saved_status.iter().enumerate() {
                    save_to_memory(live_status_ptr + i as u32, b);
                }
            } else {
                failures.push("guest Marwan Jubran: missing car ZTSceneryType in live zoo".into());
            }
        }

        // 2e. Guest Russell C (colloseum): deteriorating fake fence with recording update slot (+0x28).
        {
            let det_fence_type = types.of_class("ZTFenceType").find(|&t| {
                byte(t + 0x190) == 0
                    && byte(t + 0x191) == 0
                    && byte(t + 0x193) == 0
                    && byte(t + 0x197) == 0
                    && !unsafe { crate::ztscenerytype::is_zoo_gate(t) }
            });
            if let Some(ft) = det_fence_type {
                let mut f_vt = [0u32; VALIDATE_POS_SLOT + 1];
                f_vt[0] = noop_send_event as *const () as u32;
                f_vt[UPDATE_SLOT] = rec_update as *const () as u32;
                f_vt[VALIDATE_POS_SLOT] = rec_validate_pos as *const () as u32;
                let mut f1 = FakeObject::<class::ZtFence>::new();
                f1.write(0x0, f_vt.as_ptr() as u32);
                f1.write(0x128, ft);
                let _swap_f = FakeEntities::new(vec![f1.addr(), 0]);
                let rng_addr = base() + 0x0023_8060;
                let saved_rng = word(rng_addr);
                let (broken, calls) = compare_poles(&mut failures, "guest Russell C", |pole| {
                    reset_flags();
                    save_to_memory(rng_addr, 0x1234_5678u32);
                    save_to_memory(f1.addr() + 0x160, 100i32);
                    save_to_memory(f1.addr() + 0x164, 0u8);
                    RENAME_CALLS.lock().unwrap().clear();
                    call_rename(pole, g_male.addr(), b"Russell C");
                    (byte(f1.addr() + 0x164), RENAME_CALLS.lock().unwrap().clone())
                });
                save_to_memory(rng_addr, saved_rng);
                if calls.is_empty() {
                    failures.push(format!("guest Russell C: no update call recorded (broken={broken})"));
                }
                coverage += usize::from(!calls.is_empty());
            } else {
                failures.push("guest Russell C: missing deteriorating ZTFenceType in live zoo".into());
            }
        }

        // 2f. Guest Alfred H (hitchcock): drop _swap so live world spawns/cleans up birds cleanly.
        drop(_swap);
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
            let (_, amb_added, spawned_count) = compare_poles(&mut failures, "guest Alfred H", |pole| {
                reset_flags();
                for &(g, _) in &live_guests {
                    save_to_memory(g + 0x33b, 0u8);
                }
                let ent_count_before = (word(world_ptr + 0x84) - word(world_ptr + 0x80)) / 4;
                let amb_len_before = word(amb_vec + 4) - word(amb_vec);
                call_rename(pole, g_male.addr(), b"Alfred H");
                let guest_flags: Vec<u8> = live_guests.iter().map(|&(g, _)| byte(g + 0x33b)).collect();
                let amb_added: Vec<u32> = (word(amb_vec) + amb_len_before..word(amb_vec + 4)).step_by(4).map(word).collect();
                let ent_begin = word(world_ptr + 0x80);
                let ent_count_after = (word(world_ptr + 0x84) - ent_begin) / 4;
                let spawned: Vec<u32> = (ent_count_before..ent_count_after)
                    .map(|i| word(ent_begin + i * 4))
                    .filter(|&e| e != 0)
                    .collect();
                let spawned_count = spawned.len();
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
            if amb_added.is_empty() && spawned_count == 0 {
                failures.push("guest Alfred H: no ambient birds were spawned".into());
            }
            coverage += usize::from(!amb_added.is_empty() || spawned_count > 0);
            // Alfred H loads the bird ambient types, which marks their loaded flag; refresh the baseline snapshot
            // so later tests comparing `types.take_changes()` do not attribute those bytes to their first pole.
            types = LiveTypes::capture();
        }
    } else {
        failures.push("renameEntity guest: missing male or non-male ZTGuestType".into());
    }

    // 3. Guide cheat: Rosalie (female matches, male does not).
    let f_guide = types.of_class("ZTGuideType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"f");
    let m_guide = types.of_class("ZTGuideType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"m");
    if let (Some(fg), Some(mg)) = (f_guide, m_guide) {
        let mut e_fg = FakeObject::<class::ZtGuide>::new();
        let mut e_mg = FakeObject::<class::ZtGuide>::new();
        e_fg.write(0x128, fg);
        e_mg.write(0x128, mg);
        for &(label, addr) in &[("guide Rosalie f", e_fg.addr()), ("guide Rosalie m", e_mg.addr())] {
            let flags = compare_poles(&mut failures, label, |pole| {
                reset_flags();
                call_rename(pole, addr, b"Rosalie");
                read_flags()
            });
            coverage += usize::from(flags.iter().any(|&b| b != 0));
        }
    } else {
        failures.push("renameEntity guide: missing female or male ZTGuideType in live zoo".into());
    }

    // 4. Maint cheats: George W (georgeW), Bob V (fixAllFences), and The Rock (rubbleAllBuildings).
    let m_maint = types.of_class("ZTMaintType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"m");
    let f_maint = types.of_class("ZTMaintType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"f");
    if let (Some(mm), Some(fm)) = (m_maint, f_maint) {
        let mut e_mm = FakeObject::<class::ZtMaint>::new();
        let mut e_fm = FakeObject::<class::ZtMaint>::new();
        e_mm.write(0x128, mm);
        e_fm.write(0x128, fm);

        // 4a. Bob V (fixAllFences): broken fence, damaged fence, over-max-strength fence.
        if let Some(fence_type) = types.of_class("ZTFenceType").next() {
            let mut f_vt = [0u32; VALIDATE_POS_SLOT + 1];
            f_vt[VALIDATE_POS_SLOT] = rec_validate_pos as *const () as u32;
            let max_str: i32 = get_from_memory(fence_type + 0x170);
            let mut f_broken = FakeObject::<class::ZtFence>::new();
            let mut f_low = FakeObject::<class::ZtFence>::new();
            let mut f_high = FakeObject::<class::ZtFence>::new();
            for f in [&mut f_broken, &mut f_low, &mut f_high] {
                f.write(0x0, f_vt.as_ptr() as u32);
                f.write(0x128, fence_type);
            }
            let _swap = FakeEntities::new(vec![f_broken.addr(), f_low.addr(), f_high.addr(), 0]);
            let rng_addr = base() + 0x0023_8060;
            let saved_rng = word(rng_addr);
            for &(label, maint_addr) in &[("maint Bob V m", e_mm.addr()), ("maint Bob V f", e_fm.addr())] {
                let (state, calls) = compare_poles(&mut failures, label, |pole| {
                    save_to_memory(rng_addr, 0x1234_5678u32);
                    save_to_memory(f_broken.addr() + 0x160, 0i32);
                    save_to_memory(f_broken.addr() + 0x164, 1u8);
                    save_to_memory(f_low.addr() + 0x160, max_str);
                    save_to_memory(f_low.addr() + 0x164, 0u8);
                    save_to_memory(f_high.addr() + 0x160, max_str + 50);
                    save_to_memory(f_high.addr() + 0x164, 0u8);
                    RENAME_CALLS.lock().unwrap().clear();
                    call_rename(pole, maint_addr, b"Bob V");
                    let state = [f_broken.addr(), f_low.addr(), f_high.addr()]
                        .map(|a| (get_from_memory::<i32>(a + 0x160), byte(a + 0x164)));
                    (state, RENAME_CALLS.lock().unwrap().clone())
                });
                coverage += usize::from(state[0].1 == 0 && !calls.is_empty());
            }
            save_to_memory(rng_addr, saved_rng);
        } else {
            failures.push("renameEntity maint Bob V: missing ZTFenceType in live zoo".into());
        }

        // 4b. The Rock (rubbleAllBuildings): compare via vanilla DAT_00639060 backend.
        let rubblable_bt = types.of_class("ZTBuildingType").find(|&t| byte(t + 0x59) != 0);
        let non_rubblable_bt = types.of_class("ZTBuildingType").find(|&t| byte(t + 0x59) == 0);
        if let Some(r_bt) = rubblable_bt {
            let mut b_vt = [0u32; RUBBLE_SLOT + 1];
            b_vt[RUBBLE_SLOT] = rec_rubble as *const () as u32;
            let mut b1 = FakeObject::<class::ZtBuilding>::new();
            let mut b2 = FakeObject::<class::ZtBuilding>::new();
            b1.write(0x0, b_vt.as_ptr() as u32);
            b1.write(0x128, r_bt);
            b2.write(0x0, b_vt.as_ptr() as u32);
            b2.write(0x128, non_rubblable_bt.unwrap_or(r_bt));

            let mut map = BTreeMap::new();
            map.insert(b"fun".to_vec(), vec![b2.addr(), b1.addr()]);
            map.insert(b"thirst".to_vec(), vec![b1.addr()]);
            building_map::replace_vanilla_map(&map);
            let calls = building_map::with_vanilla_backend(|| {
                compare_poles(&mut failures, "maint The Rock m", |pole| {
                    RENAME_CALLS.lock().unwrap().clear();
                    call_rename(pole, e_mm.addr(), b"The Rock");
                    RENAME_CALLS.lock().unwrap().clone()
                })
            });
            building_map::clear_vanilla_map();
            coverage += usize::from(!calls.is_empty());
        } else {
            failures.push("renameEntity maint The Rock: missing rubblable ZTBuildingType in live zoo".into());
        }

        // 4c. George W (georgeW): male maint triggers georgeW (+300 cash & construction refund), female does not.
        {
            let _swap_empty = FakeEntities::new(vec![0]);
            let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
            let saved_cash: u32 = word(game_mgr_ptr + 0xc);
            let live_status_ptr = game_mgr_ptr + 0x10;
            let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                .map(|o| byte(live_status_ptr + o))
                .collect();
            for &(label, maint_addr, expect_refund) in &[("maint George W m", e_mm.addr(), true), ("maint George W f", e_fm.addr(), false)] {
                let (cash_after, _) = compare_poles(&mut failures, label, |pole| {
                    reset_flags();
                    save_to_memory(game_mgr_ptr + 0xc, 10000.0f32.to_bits());
                    for (i, &b) in saved_status.iter().enumerate() {
                        save_to_memory(live_status_ptr + i as u32, b);
                    }
                    call_rename(pole, maint_addr, b"George W");
                    let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                        .map(|o| byte(live_status_ptr + o))
                        .collect();
                    (word(game_mgr_ptr + 0xc), status_after)
                });
                let got_refund = cash_after != 10000.0f32.to_bits();
                if got_refund != expect_refund {
                    failures.push(format!("{label}: expected refund={expect_refund}, cash_after={cash_after:#x}"));
                }
                coverage += usize::from(got_refund);
            }
            save_to_memory(game_mgr_ptr + 0xc, saved_cash);
            for (i, &b) in saved_status.iter().enumerate() {
                save_to_memory(live_status_ptr + i as u32, b);
            }
        }
    } else {
        failures.push("renameEntity maint: missing male or female ZTMaintType in live zoo".into());
    }

    // 5. Keeper cheats: Dr. Dolittle, Dr. Scholl, Susan Kittleson, Chuck Frizelle, Dr. Frankenstein.
    let m_keeper = types.of_class("ZTKeeperType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"m");
    let f_keeper = types.of_class("ZTKeeperType").find(|&t| object_bytes(t + 0xa4).as_slice() == b"f");
    let scientist_keeper = types.of_class("ZTKeeperType").find(|&t| type_setters::type_id(t) == 0x254f);
    if let (Some(mk), Some(fk)) = (m_keeper, f_keeper) {
        let mut k_vt = [0u32; SET_SPEED_SLOT + 1];
        k_vt[SET_SPEED_SLOT] = rec_set_speed as *const () as u32;
        let mut e_mk = FakeObject::<class::ZtKeeper>::new();
        let mut e_fk = FakeObject::<class::ZtKeeper>::new();
        e_mk.write(0x0, k_vt.as_ptr() as u32);
        e_mk.write(0x128, mk);
        e_mk.write(0x1f8, 12u32);
        e_fk.write(0x0, k_vt.as_ptr() as u32);
        e_fk.write(0x128, fk);
        e_fk.write(0x1f8, 12u32);

        let mut cases: Vec<(&str, u32, &[u8])> = vec![
            ("keeper Dr. Dolittle m", e_mk.addr(), b"Dr. Dolittle"),
            ("keeper Dr. Dolittle f", e_fk.addr(), b"Dr. Dolittle"),
            ("keeper Susan Kittleson f", e_fk.addr(), b"Susan Kittleson"),
            ("keeper Susan Kittleson m", e_mk.addr(), b"Susan Kittleson"),
            ("keeper Chuck Frizelle m", e_mk.addr(), b"Chuck Frizelle"),
            ("keeper Chuck Frizelle f", e_fk.addr(), b"Chuck Frizelle"),
        ];
        let mut e_sci = FakeObject::<class::ZtKeeper>::new();
        if let Some(sk) = scientist_keeper {
            e_sci.write(0x0, k_vt.as_ptr() as u32);
            e_sci.write(0x128, sk);
            e_sci.write(0x1f8, 15u32);
            cases.push(("keeper Dr. Scholl 0x254f", e_sci.addr(), b"Dr. Scholl"));
            cases.push(("keeper Dr. Frankenstein 0x254f", e_sci.addr(), b"Dr. Frankenstein"));
        } else {
            failures.push("renameEntity keeper: missing scientist ZTKeeperType (0x254f) in live zoo".into());
        }
        for (label, addr, name) in cases {
            let (flags, calls) = compare_poles(&mut failures, label, |pole| {
                reset_flags();
                RENAME_CALLS.lock().unwrap().clear();
                call_rename(pole, addr, name);
                (read_flags(), RENAME_CALLS.lock().unwrap().clone())
            });
            coverage += usize::from(flags.iter().any(|&b| b != 0) || !calls.is_empty());
        }
    } else {
        failures.push("renameEntity keeper: missing male or female ZTKeeperType in live zoo".into());
    }

    // 6. Animal cheats: Deer (0x1398 -> deerBear) and Comet (0x14b4 -> killDinos).
    if let Some(deer_type) = types.of_class("ZTAnimalType").find(|&t| type_setters::type_id(t) == 0x1398) {
        let mut a_vt = [0u32; GET_HABITAT_SLOT + 1];
        a_vt[GET_HABITAT_SLOT] = rec_get_habitat as *const () as u32;
        let mut e_deer = FakeObject::<class::ZtAnimal>::new();
        e_deer.write(0x0, a_vt.as_ptr() as u32);
        e_deer.write(0x128, deer_type);
        let mut fake_hab = [0u8; 0x40];
        *HABITAT_RET.lock().unwrap() = fake_hab.as_mut_ptr() as u32;
        let _swap = FakeEntities::new(vec![e_deer.addr(), 0]);

        for hab_flag_2c in [0u8, 1u8] {
            let (flags, hab_30, changes, calls) = compare_poles(&mut failures, &format!("animal Deer hab2c={hab_flag_2c}"), |pole| {
                reset_flags();
                fake_hab[0x2c] = hab_flag_2c;
                fake_hab[0x30] = 0;
                RENAME_CALLS.lock().unwrap().clear();
                call_rename(pole, e_deer.addr(), b"Deer");
                (read_flags(), fake_hab[0x30], types.take_changes(), RENAME_CALLS.lock().unwrap().clone())
            });
            coverage += usize::from(flags.iter().any(|&b| b != 0) || hab_30 != 0 || !changes.is_empty() || !calls.is_empty());
        }
        *HABITAT_RET.lock().unwrap() = 0;
    } else {
        failures.push("renameEntity animal Deer: missing ZTAnimalType 0x1398 in live zoo".into());
    }

    // Comet (killDinos): place a real dinosaur + a real non-dinosaur animal on each pole so the removal loop runs,
    // temporarily clearing +0x54 on any other dinosaur ZTAnimalTypes so existing zoo animals stay untouched.
    if let Some(comet_type) = types.of_class("ZTAnimalType").find(|&t| type_setters::type_id(t) == 0x14b4) {
        let live_types_in_world: std::collections::HashSet<u32> = live_world_entities().into_iter().map(|e| word(e + 0x128)).collect();
        let dino_type = types
            .of_class("ZTAnimalType")
            .find(|&t| byte(t + 0x54) == 1 && !live_types_in_world.contains(&t));
        let non_dino = types.of_class("ZTAnimalType").find(|&t| byte(t + 0x54) != 1);
        let free_tiles = find_free_in_zoo_tiles(2);
        if let (Some(dt), Some(nd)) = (dino_type, non_dino) {
            if free_tiles.len() < 2 {
                failures.push(format!("animal Comet: needed 2 free in-zoo tiles, found {}", free_tiles.len()));
            } else {
                let saved_family_ids: Vec<(u32, u8)> = types.of_class("ZTAnimalType").map(|t| (t, byte(t + 0x54))).collect();
                for &(t, orig) in &saved_family_ids {
                    if orig == 1 && t != dt {
                        save_to_memory(t + 0x54, 0u8);
                    }
                }

                let mut e_comet = FakeObject::<class::ZtAnimal>::new();
                e_comet.write(0x128, comet_type);
                let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
                let saved_cash: u32 = word(game_mgr_ptr + 0xc);
                let live_status_ptr = game_mgr_ptr + 0x10;
                let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                    .map(|o| byte(live_status_ptr + o))
                    .collect();

                let (removed_dino, kept_other, delta, _, _, _) = compare_poles(&mut failures, "animal Comet (real dino)", |pole| {
                    let dino = place_real_entity(dt, free_tiles[0]);
                    let other = place_real_entity(nd, free_tiles[1]);
                    let before = live_world_entities();

                    reset_flags();
                    save_to_memory(game_mgr_ptr + 0xc, 10000.0f32.to_bits());
                    for (i, &b) in saved_status.iter().enumerate() {
                        save_to_memory(live_status_ptr + i as u32, b);
                    }
                    call_rename(pole, e_comet.addr(), b"Comet");
                    let after = live_world_entities();
                    let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                        .map(|o| byte(live_status_ptr + o))
                        .collect();
                    let cash_after = word(game_mgr_ptr + 0xc);
                    let flags_after = read_flags();

                    let removed_dino = dino.is_some_and(|e| !after.contains(&e));
                    let kept_other = other.is_some_and(|e| after.contains(&e));
                    let delta = after.len() as isize - before.len() as isize;
                    for e in [dino, other].into_iter().flatten() {
                        if after.contains(&e) {
                            remove_real_entity(e);
                        }
                    }
                    (removed_dino, kept_other, delta, cash_after, flags_after, status_after)
                });
                if !removed_dino || !kept_other || delta != -1 {
                    failures.push(format!(
                        "animal Comet: expected dino removed and non-dino kept (delta=-1), got removed={removed_dino} kept_other={kept_other} delta={delta}"
                    ));
                }
                coverage += usize::from(removed_dino);

                for (t, orig) in saved_family_ids {
                    save_to_memory(t + 0x54, orig);
                }
                save_to_memory(game_mgr_ptr + 0xc, saved_cash);
                for (i, &b) in saved_status.iter().enumerate() {
                    save_to_memory(live_status_ptr + i as u32, b);
                }
            }
        } else {
            failures.push("renameEntity animal Comet: missing unused dinosaur or non-dinosaur ZTAnimalType in live zoo".into());
        }
    } else {
        failures.push("renameEntity animal Comet: missing ZTAnimalType 0x14b4 in live zoo".into());
    }

    // 7. Cheat-name table lookup: install a matching entry on BOTH sides (vanilla's DAT_00639040 RB-tree
    //    and Rust's CHEAT_NAME_TABLE) for the duration of the test, and test loading-flag skip, match +
    //    donation + colours + research + NAME_SET insert, and one-time duplicate skip across all three poles.
    {
        let cheat_map_addr = base() + live_support::CHEAT_NAME_MAP_RVA;
        let saved_cheat_map: [u32; 2] = get_from_memory(cheat_map_addr);
        let saved_rust_table = live_support::dump_cheat_table();

        let mut scratch_head = [0u32; 4];
        let mut scratch_node = [0u32; 0x54 / 4];
        let mut scratch_progs = [0i32; 1];
        let _scratch_strings: Option<(VanillaString, VanillaString, VanillaString)>;

        let chosen = if let Some(ty) = male_guest_type {
            let programs = program_addresses();
            let first_prog_id = programs.first().map(|&p| get_from_memory::<i32>(p + 0x30)).unwrap_or(0);
            scratch_progs[0] = first_prog_id;
            let type_bytes = object_bytes(ty + 0x98);
            let sub_bytes = object_bytes(ty + 0xa4);
            let s_name = VanillaString::from_bytes(b"TestSecretCheat");
            let s_type = VanillaString::from_bytes(&type_bytes);
            let s_sub = VanillaString::from_bytes(&sub_bytes);

            let head_ptr = scratch_head.as_mut_ptr() as u32;
            // Node: color=1 (black), parent=head, left=0, right=0.
            scratch_node[0] = 1;
            scratch_node[1] = head_ptr;
            scratch_node[2] = 0;
            scratch_node[3] = 0;
            let nw = s_name.words();
            let tw = s_type.words();
            let sw = s_sub.words();
            scratch_node[0x10 / 4..0x1c / 4].copy_from_slice(&nw);
            scratch_node[0x1c / 4..0x28 / 4].copy_from_slice(&tw);
            scratch_node[0x28 / 4..0x34 / 4].copy_from_slice(&sw);
            scratch_node[0x34 / 4] = 250u32;
            scratch_node[0x38 / 4] = 4u32;
            scratch_node[0x3c / 4] = 7u32;
            scratch_node[0x40 / 4] = 9u32;
            let p_begin = scratch_progs.as_ptr() as u32;
            let p_end = if first_prog_id != 0 { p_begin + 4 } else { p_begin };
            scratch_node[0x44 / 4] = p_begin;
            scratch_node[0x48 / 4] = p_end;
            scratch_node[0x4c / 4] = p_end;
            scratch_node[0x50 / 4] = 1u32;
            // Head: color=0 (red sentinel), parent=node, left=node, right=node.
            let node_ptr = scratch_node.as_ptr() as u32;
            save_to_memory(head_ptr, [0u32, node_ptr, node_ptr, node_ptr]);

            save_to_memory(cheat_map_addr, [head_ptr, 1u32]);
            let mut rust_table = std::collections::BTreeMap::new();
            rust_table.insert(
                b"TestSecretCheat".to_vec(),
                live_support::CheatNameEntry {
                    type_name: type_bytes,
                    sub_type_name: sub_bytes,
                    bonus_cash: 250,
                    color0: 4,
                    color1: 7,
                    color2: 9,
                    add_research: if first_prog_id != 0 { vec![first_prog_id] } else { Vec::new() },
                    one_time_bonus: true,
                },
            );
            live_support::replace_cheat_table(rust_table);
            _scratch_strings = Some((s_name, s_type, s_sub));
            Some((b"TestSecretCheat".to_vec(), ty))
        } else {
            _scratch_strings = None;
            None
        };

        if let Some((cheat_name, ty)) = chosen {
            let mut ent = FakeObject::<class::ZtGuest>::new();
            let mut colours = [0x55u8; 4];
            let begin = colours.as_mut_ptr() as u32;
            ent.write(0x128, ty);
            ent.write(0xfc, begin);
            ent.write(0x100, begin + 3);

            let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
            let saved_cash: u32 = word(game_mgr_ptr + 0xc);
            let live_status_ptr = game_mgr_ptr + 0x10;
            let saved_status: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                .map(|o| byte(live_status_ptr + o))
                .collect();
            let programs = program_addresses();
            let saved_prog: Vec<(u32, u32, u32)> = programs.iter().map(|&p| (p, word(p + 0x34), word(p + 0x38))).collect();
            types = LiveTypes::capture();

            unsafe { completed_detour.enable().expect("enable ADD_COMPLETED_RESEARCH stub") };
            for (loading, pre_insert) in [(1u8, false), (0u8, false), (0u8, true)] {
                let label = format!("cheat map {:?} loading={loading} pre={pre_insert}", String::from_utf8_lossy(&cheat_name));
                let (cash_after, _, _, _, _, _) = compare_poles(&mut failures, &label, |pole| {
                    reset_flags();
                    COMPLETED_PROGRAMS.lock().unwrap().clear();
                    save_to_memory(base() + live_support::LOADING_FLAG_RVA, loading);
                    save_to_memory(game_mgr_ptr + 0xc, 5000.0f32.to_bits());
                    for (i, &b) in saved_status.iter().enumerate() {
                        save_to_memory(live_status_ptr + i as u32, b);
                    }
                    colours = [0x55; 4];
                    if pre_insert {
                        scratch_names.fill(std::slice::from_ref(&cheat_name));
                    } else {
                        scratch_names.fill(&[]);
                    }
                    call_rename(pole, ent.addr(), &cheat_name);
                    let completed = std::mem::take(&mut *COMPLETED_PROGRAMS.lock().unwrap());
                    let type_changes = types.take_changes();
                    for &(p, cost, orig_progress) in &saved_prog {
                        save_to_memory(p + 0x34, cost);
                        save_to_memory(p + 0x38, orig_progress);
                    }
                    let status_after: Vec<u8> = (0..std::mem::size_of::<crate::zoostatus::ZooStatus>() as u32)
                        .map(|o| byte(live_status_ptr + o))
                        .collect();
                    (word(game_mgr_ptr + 0xc), colours, scratch_names.dump(), completed, type_changes, status_after)
                });
                if loading == 0 && !pre_insert && cash_after == 5000.0f32.to_bits() {
                    failures.push(format!("{label}: expected cheat map donation to change cash"));
                }
            }
            unsafe { completed_detour.disable().expect("disable ADD_COMPLETED_RESEARCH stub") };

            save_to_memory(game_mgr_ptr + 0xc, saved_cash);
            for (i, &b) in saved_status.iter().enumerate() {
                save_to_memory(live_status_ptr + i as u32, b);
            }
            coverage += 1;
        } else {
            failures.push("renameEntity cheat map: missing male ZTGuestType for scratch cheat map entry".into());
        }
        save_to_memory(cheat_map_addr, saved_cheat_map);
        live_support::replace_cheat_table(saved_rust_table);
    }

    for (&rva, &val) in flag_rvas.iter().zip(&saved_flags) {
        save_to_memory(base() + rva, val);
    }
    drop(scratch_names);
    write_battery_marker(failure_log, &format!("{test_name} coverage: active_cases={coverage}"));
    if coverage == 0 {
        failures.push("vacuous run: no renameEntity case had an observable effect".into());
    }
    finish_test(test_name, failures, failure_log)
}

/// ZTCHEAT_INIT_LIVE: compares `ZTCheat::init` (`0x00514554`) across `.vanilla()`, `ztcheat::init_cheat_table`,
/// and `.hooked()` on both the stock game's resources and synthetic multi-file `skeepr` `.cfg` resources
/// (covering create, update across files, `addresearch` append, `oneTimeBonus` default/0/1/2, and clearing).
pub(crate) fn run_ztcheat_init_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeMap;

    use openzt_detour::generated::ztcheat::INIT as ZTCHEAT_INIT;

    use crate::reimplementation_tests::{harness::with_all_ports_off, synthetic_config::SyntheticConfig};

    let test_name = "ZTCHEAT_INIT_LIVE";
    let cheat_map_addr = base() + live_support::CHEAT_NAME_MAP_RVA;

    let read_vanilla_map = || -> BTreeMap<Vec<u8>, live_support::CheatNameEntry> {
        let head: u32 = get_from_memory(cheat_map_addr);
        let mut out = BTreeMap::new();
        if head == 0 {
            return out;
        }
        for node in walk_nodes(head) {
            let key = object_bytes(node + 0x10);
            let mut add_research = Vec::new();
            let mut cursor: u32 = get_from_memory(node + 0x44);
            let end: u32 = get_from_memory(node + 0x48);
            while cursor != end {
                add_research.push(get_from_memory::<i32>(cursor));
                cursor = cursor.wrapping_add(4);
            }
            out.insert(
                key,
                live_support::CheatNameEntry {
                    type_name: object_bytes(node + 0x1c),
                    sub_type_name: object_bytes(node + 0x28),
                    bonus_cash: get_from_memory(node + 0x34),
                    color0: get_from_memory(node + 0x38),
                    color1: get_from_memory(node + 0x3c),
                    color2: get_from_memory(node + 0x40),
                    add_research,
                    one_time_bonus: get_from_memory::<u8>(node + 0x50) != 0,
                },
            );
        }
        out
    };

    let mut failures = Vec::new();

    // 1. Stock game resources (with all ports off on the vanilla pole).
    with_all_ports_off(&[], || unsafe { ZTCHEAT_INIT.vanilla()() });
    let van_stock = read_vanilla_map();
    ztcheat::init_cheat_table();
    let port_stock = live_support::dump_cheat_table();
    unsafe { ZTCHEAT_INIT.hooked()() };
    let hooked_stock = live_support::dump_cheat_table();
    if port_stock != van_stock {
        failures.push(format!("stock: port={port_stock:?} != vanilla={van_stock:?}"));
    }
    if hooked_stock != van_stock {
        failures.push(format!("stock: hooked={hooked_stock:?} != vanilla={van_stock:?}"));
    }

    // 2. Multi-file synthetic `skeepr` `.cfg` resources.
    {
        let _cfg_a = SyntheticConfig::at_path(
            "skeepr_stage30_a.cfg",
            "[Alpha]\n\
             type = guest\n\
             subtype = m\n\
             addresearch = 101\n\
             addresearch = 102\n\
             bonuscash = 500\n\
             color0 = 1\n\
             color1 = 2\n\
             color2 = 3\n\
             oneTimeBonus = 0\n\
             \n\
             [Beta]\n\
             type = keeper\n\
             bonuscash = 100\n\
             color0 = 4\n\
             color1 = 5\n\
             color2 = 6\n",
        );
        let _cfg_b = SyntheticConfig::at_path(
            "skeepr_stage30_b.cfg",
            "[Alpha]\n\
             subtype = f\n\
             addresearch = 203\n\
             bonuscash = 750\n\
             oneTimeBonus = 1\n\
             \n\
             [Gamma]\n\
             bonuscash = 0\n\
             color0 = 0\n\
             color1 = 0\n\
             color2 = 0\n\
             oneTimeBonus = 2\n\
             \n\
             [Delta]\n\
             type = guest\n",
        );

        with_all_ports_off(&["resource_manager"], || unsafe { ZTCHEAT_INIT.vanilla()() });
        let mut van_synth = read_vanilla_map();
        ztcheat::init_cheat_table();
        let mut port_synth = live_support::dump_cheat_table();
        unsafe { ZTCHEAT_INIT.hooked()() };
        let mut hooked_synth = live_support::dump_cheat_table();

        // Delta omits `bonuscash` and `color0`..`color2`: vanilla's ctor (`0x00607c5e`) leaves those four
        // fields uninitialized, whereas the port defaults them to zero. Compare Delta separately without
        // comparing vanilla's uninitialized fields.
        match (
            van_synth.remove(b"Delta".as_slice()),
            port_synth.remove(b"Delta".as_slice()),
            hooked_synth.remove(b"Delta".as_slice()),
        ) {
            (Some(vd), Some(pd), Some(hd)) => {
                if pd != hd {
                    failures.push(format!("synthetic Delta: port={pd:?} != hooked={hd:?}"));
                }
                if pd.bonus_cash != 0 || pd.color0 != 0 || pd.color1 != 0 || pd.color2 != 0 {
                    failures.push(format!("synthetic Delta: port should zero omitted cash/color fields: {pd:?}"));
                }
                if (pd.type_name, pd.sub_type_name, pd.add_research, pd.one_time_bonus)
                    != (vd.type_name, vd.sub_type_name, vd.add_research, vd.one_time_bonus)
                {
                    failures.push("synthetic Delta: initialized fields differ from vanilla".to_string());
                }
            }
            (vd, pd, hd) => {
                failures.push(format!(
                    "synthetic Delta missing: van={} port={} hooked={}",
                    vd.is_some(),
                    pd.is_some(),
                    hd.is_some()
                ));
            }
        }

        if !van_synth.contains_key(b"Alpha".as_slice())
            || !van_synth.contains_key(b"Beta".as_slice())
            || !van_synth.contains_key(b"Gamma".as_slice())
        {
            failures.push(format!("synthetic: vanilla missed expected entries: {van_synth:?}"));
        }
        if port_synth != van_synth {
            failures.push(format!("synthetic: port={port_synth:?} != vanilla={van_synth:?}"));
        }
        if hooked_synth != van_synth {
            failures.push(format!("synthetic: hooked={hooked_synth:?} != vanilla={van_synth:?}"));
        }
        if let Some(alpha) = port_synth.get(b"Alpha".as_slice()) {
            if alpha.type_name != b"guest"
                || alpha.sub_type_name != b"f"
                || alpha.add_research != [101, 102, 203]
                || alpha.bonus_cash != 750
                || !alpha.one_time_bonus
            {
                failures.push(format!("synthetic: unexpected merged Alpha entry: {alpha:?}"));
            }
        }
        if let Some(beta) = port_synth.get(b"Beta".as_slice()) {
            if !beta.one_time_bonus {
                failures.push(format!("synthetic: Beta oneTimeBonus should default to true: {beta:?}"));
            }
        }
        if let Some(gamma) = port_synth.get(b"Gamma".as_slice()) {
            if gamma.one_time_bonus {
                failures.push(format!("synthetic: Gamma oneTimeBonus=2 should be false: {gamma:?}"));
            }
        }
    }

    // 3. After dropping synthetics, re-init clears previous entries on both sides.
    with_all_ports_off(&[], || unsafe { ZTCHEAT_INIT.vanilla()() });
    let van_cleared = read_vanilla_map();
    ztcheat::init_cheat_table();
    let port_cleared = live_support::dump_cheat_table();
    if port_cleared != van_cleared || port_cleared.contains_key(b"Alpha".as_slice()) {
        failures.push(format!("clear: port={port_cleared:?} van={van_cleared:?}"));
    }

    finish_test(test_name, failures, failure_log)
}
