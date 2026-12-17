//! Live tests for the animal entity-type mutators (`ztanimaltype.rs`: `loadData`, `resolveUserTypes`,
//! `changeCharacteristic`, `setIdleAnimation`, `setIdleAnimationBox`, `setIdleAnimationEgg`).
//!
//! - `ZTANIMALTYPE_LOAD_DATA`: `loadData` over animal fixtures holding strings in each vector, with the vtable swapped for the
//!   fake one whose load substeps are recording stubs; the vectors must end empty with their buffers kept, the substeps must
//!   run in order and the pool freelists must match the real body.
//! - `ZTANIMALTYPE_RESOLVE_USER_TYPES`: `resolveUserTypes` over fixtures with user and non-user name ids and name lists in Rust
//!   memory (prey ids, icon ids, category pairs), real against the port against an independent model of the ids, the category
//!   maps and the prey vector.
//! - `ZTANIMALTYPE_CHANGE_CHARACTERISTIC`: `changeCharacteristic` over a fixture type with a fake world manager swapped in for
//!   the global one (a recording `findTypes`, fake keeper types, fake entities of this type, of another animal type and of a
//!   non-animal type), real against the port against a model written from the `.asm`.
//! - `ZTANIMALTYPE_IDLE_ANIMATION`: `setIdleAnimationBox`/`Egg`/`setIdleAnimation` over fixtures whose vtable slots are
//!   recording stubs: the order of the calls, the AND of the low bytes and the miss path.
//! - `ZTANIMALTYPE_CHANGE_CHARACTERISTIC_LIVE` and `ZTANIMALTYPE_IDLE_ANIMATION_LIVE` (live zoo): the same entries over every real
//!   animal type and the real world manager, with every touched word put back after each call.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::ztanimaltype::{CHANGE_CHARACTERISTIC, LOAD_DATA, RESOLVE_USER_TYPES, SET_IDLE_ANIMATION, SET_IDLE_ANIMATION_BOX, SET_IDLE_ANIMATION_EGG};
use openzt_detour::generated::ztunittype::SET_IDLE_ANIMATION as UNIT_SET_IDLE_ANIMATION;

use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, low_byte_bool, save_to_memory};
use crate::vanilla_rbtree::walk_nodes;
use crate::ztanimaltype::live_support::{real, registry_entries};
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};
use crate::ztunittypes::live_support::{restore_staffinfo_refresh_state, staffinfo_refresh_state};
use crate::ztunittypes::{class_tag as unit_type_class_tag, TypeClass};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::word;
use super::bfunittype::{compare, forward_type, take_steps, LOAD_STEPS, VTABLE_GET_NAME_ID};
use super::ztanimaltype::{expect, fail};
use super::ztunittype::{fill_vector, pool_delta, LIFECYCLE_FILL, VECTOR_OFFSETS};

const TYPE_NAME: &str = "openzt_animal_mutators";
const SUBTYPE_NAME: &str = "x";
const TYPE_EXTENT: u32 = 0x49c;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const ANIMAL_VTABLE_SLOTS: usize = 57;
const WORLD_MGR_RVA: u32 = 0x0023_8040;

const EXPANSION: u32 = 0x54;
const NAME_ID: u32 = 0x130;
const ENTITY_TYPE: u32 = 0x128;
const DEATH_CHECK: u32 = 0x34c;
const DIRTY_FLAGS: u32 = 0x1f0;
const FAKE_FLAG: u32 = 0x60;
const ENTITY_WORDS: usize = 0x100;
const KEEPER_WORDS: usize = 0x80;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;
const VTABLE_FIND_TYPES: u32 = 0x14;
const VTABLE_SYMBOL_BOX: u32 = 0xd4;
const VTABLE_SYMBOL_EGG: u32 = 0xd8;
const VTABLE_SET_BOX: u32 = 0xdc;
const VTABLE_SET_EGG: u32 = 0xe0;

/// The comparator word that trails the `BFEntityType` tree header at `+0x94` and each category map at
/// `+0x2c0`/`+0x2cc`/`+0x2d8`. Vanilla's tree constructor fills it from an uninitialised stack slot (the copy of an empty
/// comparator object), so its value depends on whatever the stack held and differs between two otherwise identical builds.
const TRAILING_TREE_PAD_WORDS: [u32; 4] = [0x94, 0x2c8, 0x2d4, 0x2e0];

const USER_NAME_ID: i32 = 20_000;
const NON_USER_NAME_ID: i32 = 100;

const FIELD_OFFSETS: [(&str, u32); 6] = [
    ("keeper_arrives_change", 0x2fc),
    ("food_unit_value", 0x218),
    ("reproduction_chance", 0x278),
    ("sick_chance", 0x260),
    ("time_death", 0x384),
    ("number_animals_max", 0x2a0),
];

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read_image(address: u32, size: u32) -> Vec<u8> {
    (0..size).map(|offset| get_from_memory::<u8>(address + offset)).collect()
}

fn write_image(address: u32, image: &[u8]) {
    for (chunk, offset) in image.chunks_exact(4).zip((0u32..).step_by(4)) {
        save_to_memory::<u32>(address + offset, u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
}

fn read_i32(address: u32) -> i32 {
    get_from_memory::<i32>(address)
}

fn first_difference(actual: &[u8], expected: &[u8]) -> Option<usize> {
    actual.iter().zip(expected).position(|(a, b)| a != b)
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

// ---------------------------------------------------------------------------------------------- //
// ZTANIMALTYPE_LOAD_DATA
// ---------------------------------------------------------------------------------------------- //

/// `ZTANIMALTYPE_LOAD_DATA`
pub(crate) fn run_ztanimaltype_load_data_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_LOAD_DATA";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let expected_steps: Vec<u32> = LOAD_STEPS.iter().copied().chain([VTABLE_GET_NAME_ID]).collect();
    let mut cycles = 0u32;
    for counts in [[0u32, 0, 0], [2, 0, 0], [0, 3, 0], [0, 0, 1], [1, 2, 3]] {
        for spare in [0u32, 2] {
            let label = format!("counts={counts:?} spare={spare}");
            let mut deltas: Vec<Vec<i64>> = Vec::new();
            let mut observed = Vec::new();
            for port in [false, true] {
                let cycle_before = pool_lengths();
                let fixture = build_standalone_unit_type(UnitTypeKind::Animal, LIFECYCLE_FILL, TYPE_NAME, SUBTYPE_NAME);
                let this = fixture.address();
                for (vector, count) in VECTOR_OFFSETS.into_iter().zip(counts) {
                    fill_vector(this, vector, count, spare);
                }
                let headers = |this: u32| -> Vec<[u32; 3]> { VECTOR_OFFSETS.iter().map(|&vector| [word(this + vector), word(this + vector + 4), word(this + vector + 8)]).collect() };
                let headers_before = headers(this);

                let real_vtable = word(this);
                save_to_memory::<u32>(this, word(forward_type()));
                take_steps();
                let before = pool_lengths();
                if port {
                    unsafe { LOAD_DATA.hooked()(this as *const u32) };
                } else {
                    real::load_data(this);
                }
                let after = pool_lengths();
                let steps = take_steps();
                save_to_memory::<u32>(this, real_vtable);

                deltas.push(pool_delta(&before, &after));
                for (index, (b, a)) in headers_before.iter().zip(headers(this)).enumerate() {
                    expect(&mut failures, &format!("{label}: port={port} vector {index} emptied, buffer kept"), a, [b[0], b[0], b[2]]);
                }
                expect(&mut failures, &format!("{label}: port={port} substeps"), steps.clone(), expected_steps.clone());
                observed.push(steps);

                expect(&mut failures, &format!("{label}: port={port} guard intact after destruction"), destroy_standalone_unit_type(fixture), true);
                expect(&mut failures, &format!("{label}: port={port} pool freelists balanced"), pool_lengths(), cycle_before);
            }
            compare(&mut failures, &format!("{label}: pool freelist change of loadData"), deltas[0].clone(), deltas[1].clone());
            compare(&mut failures, &format!("{label}: substeps"), observed[0].clone(), observed[1].clone());
            cycles += 1;
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cycles={cycles}"));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------- //
// ZTANIMALTYPE_RESOLVE_USER_TYPES
// ---------------------------------------------------------------------------------------------- //

/// A `{begin, end, capacity}` list of C-string pointers in Rust memory, with the strings.
struct StringList {
    header: Box<[u32; 3]>,
    _slots: Box<[u32]>,
    _strings: Vec<Box<[u8]>>,
}

impl StringList {
    fn new(texts: &[&str]) -> Self {
        let strings: Vec<Box<[u8]>> = texts.iter().map(|text| [text.as_bytes(), &[0u8]].concat().into_boxed_slice()).collect();
        let slots: Box<[u32]> = strings.iter().map(|string| string.as_ptr() as u32).collect::<Vec<u32>>().into_boxed_slice();
        let begin = slots.as_ptr() as u32;
        let end = begin + 4 * slots.len() as u32;
        Self { header: Box::new([begin, end, end]), _slots: slots, _strings: strings }
    }

    fn address(&self) -> u32 {
        self.header.as_ptr() as u32
    }
}

#[derive(Clone)]
struct UserTypeInput {
    name_id: i32,
    prey: Option<Vec<&'static str>>,
    icons: Option<Vec<&'static str>>,
    compatible: Option<Vec<&'static str>>,
    suitable: Option<Vec<&'static str>>,
}

struct Lists {
    prey: Option<StringList>,
    icons: Option<StringList>,
    compatible: Option<StringList>,
    suitable: Option<StringList>,
}

fn make_lists(input: &UserTypeInput) -> Lists {
    let build = |texts: &Option<Vec<&'static str>>| texts.as_ref().map(|texts| StringList::new(texts));
    Lists { prey: build(&input.prey), icons: build(&input.icons), compatible: build(&input.compatible), suitable: build(&input.suitable) }
}

/// What `resolveUserTypes` leaves behind, in a form comparable across two separately allocated fixtures.
#[derive(Debug, PartialEq, Clone)]
struct Resolved {
    prey: Vec<i32>,
    pref_icon_id: i32,
    compatible: Vec<(i32, i32)>,
    suitable: Vec<(i32, i32)>,
}

fn tree_entries(tree: u32) -> Vec<(i32, i32)> {
    walk_nodes(word(tree)).map(|node| (read_i32(node + 0x10), read_i32(node + 0x14))).collect()
}

fn read_resolved(this: u32) -> Resolved {
    let (begin, end) = (word(this + 0x2e4), word(this + 0x2e8));
    let prey = if begin == 0 { Vec::new() } else { (begin..end).step_by(4).map(read_i32).collect() };
    Resolved { prey, pref_icon_id: read_i32(this + 0x474), compatible: tree_entries(this + 0x2c0), suitable: tree_entries(this + 0x2cc) }
}

/// The ids a list of names with only plain numbers from `100` up converts to, when the model can know them.
fn model_ids(names: &[&str]) -> Option<Vec<i32>> {
    names.iter().map(|name| name.parse::<i32>().ok().filter(|&id| id >= 100)).collect()
}

/// Category pairs `{id name, value}` as a map: later pairs replace earlier ones, entries in key order. `None` when a name or
/// value is not a plain number the model knows.
fn model_pairs(texts: &[&str]) -> Option<Vec<(i32, i32)>> {
    let mut entries: Vec<(i32, i32)> = Vec::new();
    for pair in texts.chunks_exact(2) {
        let id = model_ids(&pair[..1])?[0];
        let value: i32 = pair[1].parse().ok()?;
        match entries.iter_mut().find(|(key, _)| *key == id) {
            Some(entry) => entry.1 = value,
            None => entries.push((id, value)),
        }
    }
    entries.sort();
    Some(entries)
}

fn build_user_type(input: &UserTypeInput, lists: &Lists) -> crate::ztunittype::live_support::StandaloneUnitType {
    let fixture = build_standalone_unit_type(UnitTypeKind::Animal, 0, TYPE_NAME, SUBTYPE_NAME);
    let this = fixture.address();
    save_to_memory::<i32>(this + NAME_ID, input.name_id);
    save_to_memory::<u32>(this + 0x48c, lists.prey.as_ref().map_or(0, StringList::address));
    save_to_memory::<u32>(this + 0x490, lists.icons.as_ref().map_or(0, StringList::address));
    save_to_memory::<u32>(this + 0x494, lists.compatible.as_ref().map_or(0, StringList::address));
    save_to_memory::<u32>(this + 0x498, lists.suitable.as_ref().map_or(0, StringList::address));
    save_to_memory::<i32>(this + 0x474, 0x55aa);
    fixture
}

/// Hands the fixture back to vanilla without the Rust-owned lists in it.
fn drop_user_type(fixture: crate::ztunittype::live_support::StandaloneUnitType) -> bool {
    let this = fixture.address();
    for offset in [0x48c, 0x490, 0x494, 0x498] {
        save_to_memory::<u32>(this + offset, 0);
    }
    destroy_standalone_unit_type(fixture)
}

fn user_input(prey: Option<&[&'static str]>, icons: Option<&[&'static str]>, compatible: Option<&[&'static str]>, suitable: Option<&[&'static str]>) -> UserTypeInput {
    UserTypeInput {
        name_id: USER_NAME_ID,
        prey: prey.map(<[_]>::to_vec),
        icons: icons.map(<[_]>::to_vec),
        compatible: compatible.map(<[_]>::to_vec),
        suitable: suitable.map(<[_]>::to_vec),
    }
}

/// `ZTANIMALTYPE_RESOLVE_USER_TYPES`
pub(crate) fn run_ztanimaltype_resolve_user_types_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_RESOLVE_USER_TYPES";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut scenarios: Vec<(&str, UserTypeInput)> = vec![
        ("all lists null", user_input(None, None, None, None)),
        ("all lists empty", user_input(Some(&[]), Some(&[]), Some(&[]), Some(&[]))),
        ("prey ids", user_input(Some(&["150", "2500", "300"]), None, None, None)),
        ("one icon id", user_input(None, Some(&["777"]), None, None)),
        ("icon names are plain numbers", user_input(None, Some(&["1500"]), None, None)),
        ("compatible pairs", user_input(None, None, Some(&["200", "3", "300", "-4"]), None)),
        ("suitable pairs, a duplicate key", user_input(None, None, None, Some(&["400", "1", "400", "9", "250", "5"]))),
        ("a one-word category list is a no-op", user_input(None, None, Some(&["200"]), Some(&["300"]))),
        (
            "everything at once",
            user_input(Some(&["1000", "1001"]), Some(&["888"]), Some(&["500", "7", "501", "8"]), Some(&["600", "-1"])),
        ),
        ("named ids register in the user-type map", user_input(Some(&["openzt_test_prey"]), Some(&["openzt_test_icon"]), Some(&["openzt_test_cat", "4"]), None)),
    ];
    scenarios.push(("not a user type", UserTypeInput { name_id: NON_USER_NAME_ID, ..user_input(Some(&["150"]), Some(&["777"]), Some(&["200", "3"]), Some(&["300", "4"])) }));

    let mut compared = 0u32;
    for (label, input) in &scenarios {
        let is_user = input.name_id == USER_NAME_ID;
        // Names below 100 register in the global user-type map the first time they are converted; a throwaway pass makes
        // both poles see the names already registered, so their allocations and the freelist balance are comparable.
        {
            let lists = make_lists(input);
            let fixture = build_user_type(input, &lists);
            real::resolve_user_types(fixture.address());
            drop_user_type(fixture);
        }
        let mut outcomes: Vec<(Resolved, Vec<u8>)> = Vec::new();
        let mut deltas: Vec<Vec<i64>> = Vec::new();
        for port in [false, true] {
            let cycle_before = pool_lengths();
            let lists = make_lists(input);
            let fixture = build_user_type(input, &lists);
            let this = fixture.address();
            let initial = read_image(this, TYPE_EXTENT);
            let before = pool_lengths();
            if port {
                unsafe { RESOLVE_USER_TYPES.hooked()(this as *const u32) };
            } else {
                real::resolve_user_types(this);
            }
            let after = pool_lengths();
            deltas.push(pool_delta(&before, &after));
            let resolved = read_resolved(this);
            let image = read_image(this, TYPE_EXTENT);
            outcomes.push((resolved.clone(), image.clone()));

            if !is_user {
                expect(&mut failures, &format!("{label}: port={port} a non-user type is left untouched"), first_difference(&image, &initial), None);
            } else {
                let icons = input.icons.as_deref().unwrap_or(&[]);
                if let Some(ids) = model_ids(icons) {
                    expect(&mut failures, &format!("{label}: port={port} pref icon id"), resolved.pref_icon_id, ids.first().copied().unwrap_or(0));
                }
                if let Some(ids) = input.prey.as_deref().map(model_ids).unwrap_or(Some(Vec::new())) {
                    expect(&mut failures, &format!("{label}: port={port} prey ids"), resolved.prey.clone(), ids);
                }
                for (name, texts, actual) in [("compatible animals", &input.compatible, &resolved.compatible), ("suitable objects", &input.suitable, &resolved.suitable)] {
                    if let Some(entries) = texts.as_deref().map(model_pairs).unwrap_or(Some(Vec::new())) {
                        expect(&mut failures, &format!("{label}: port={port} {name}"), actual.clone(), entries);
                    }
                }
            }
            expect(&mut failures, &format!("{label}: port={port} guard intact after destruction"), drop_user_type(fixture), true);
            expect(&mut failures, &format!("{label}: port={port} pool freelists balanced"), pool_lengths(), cycle_before);
        }
        compare(&mut failures, &format!("{label}: resolved ids and maps"), outcomes[0].0.clone(), outcomes[1].0.clone());
        compare(&mut failures, &format!("{label}: pool freelist change"), deltas[0].clone(), deltas[1].clone());
        for offset in (0..TYPE_EXTENT).step_by(4) {
            let word_at = |image: &[u8]| u32::from_le_bytes(image[offset as usize..offset as usize + 4].try_into().unwrap());
            let (a, b) = (word_at(&outcomes[0].1), word_at(&outcomes[1].1));
            let heap_pointers = a > 0x10000 && b > 0x10000;
            if a != b && !heap_pointers && !TRAILING_TREE_PAD_WORDS.contains(&offset) {
                fail(&mut failures, format!("{label}: word +{offset:#x} real={a:#x} port={b:#x}"));
            }
        }
        compared += 1;
    }

    // Two icon names: vanilla would store the second id over the start of `anim_root`; the port keeps the first only.
    {
        let input = user_input(None, Some(&["901", "902"]), None, None);
        let lists = make_lists(&input);
        let fixture = build_user_type(&input, &lists);
        let this = fixture.address();
        let anim_root_begin = word(this + 0x478);
        unsafe { RESOLVE_USER_TYPES.hooked()(this as *const u32) };
        expect(&mut failures, "two icon names: first id stored", read_i32(this + 0x474), 901);
        expect(&mut failures, "two icon names: anim_root untouched", word(this + 0x478), anim_root_begin);
        expect(&mut failures, "two icon names: guard intact after destruction", drop_user_type(fixture), true);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: scenarios={compared}"));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------- //
// ZTANIMALTYPE_CHANGE_CHARACTERISTIC
// ---------------------------------------------------------------------------------------------- //

static FIND_LOG: Mutex<Vec<[u32; 3]>> = Mutex::new(Vec::new());
static FAKE_KEEPERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// `BFWorldMgr::findTypes` stand-in: logs `(class tag, category, name)` and hands back the fake keeper types in a pool buffer
/// the caller returns to the pool.
extern "thiscall" fn fake_find_types(_world: u32, out: u32, class: u32, category: u32, name: u32) -> u32 {
    FIND_LOG.lock().unwrap().push([class, category, name]);
    let keepers = FAKE_KEEPERS.lock().unwrap().clone();
    if !keepers.is_empty() {
        let buffer = pool_buffer(4 * keepers.len() as u32);
        for (index, keeper) in keepers.iter().enumerate() {
            save_to_memory::<u32>(buffer + 4 * index as u32, *keeper);
        }
        let end = buffer + 4 * keepers.len() as u32;
        save_to_memory::<u32>(out, buffer);
        save_to_memory::<u32>(out + 4, end);
        save_to_memory::<u32>(out + 8, end);
    }
    out
}

/// A fake type's `isCastClass`: the word at `+0x60` as the answer, with garbage in the upper three bytes.
extern "thiscall" fn fake_is_cast_class(this: u32, _tag: u32) -> u32 {
    0xabcd_ef00 | (word(this + FAKE_FLAG) & 0xff)
}

fn thiscall_address_1(function: extern "thiscall" fn(u32, u32) -> u32) -> u32 {
    function as *const () as usize as u32
}

struct FakeWorld {
    words: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    _vtable: Box<[u32; 0x20]>,
    _slots: Box<[u32]>,
}

impl FakeWorld {
    fn new(entities: &[u32]) -> Self {
        let mut vtable = Box::new([0u32; 0x20]);
        vtable[VTABLE_FIND_TYPES as usize / 4] = (fake_find_types as extern "thiscall" fn(u32, u32, u32, u32, u32) -> u32) as *const () as usize as u32;
        let slots: Box<[u32]> = entities.to_vec().into_boxed_slice();
        let mut words = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        words[0] = vtable.as_ptr() as u32;
        words[0x20] = slots.as_ptr() as u32;
        words[0x21] = slots.as_ptr() as u32 + 4 * entities.len() as u32;
        Self { words, _vtable: vtable, _slots: slots }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }
}

/// Runs `body` with `GLOBAL_ZTWorldMgr` pointing at `world`.
fn with_world<R>(world: u32, body: impl FnOnce() -> R) -> R {
    let cell = module_address(WORLD_MGR_RVA);
    let saved: u32 = get_from_memory(cell);
    save_to_memory::<u32>(cell, world);
    let result = body();
    save_to_memory::<u32>(cell, saved);
    result
}

/// What a probe compares: the type's bytes, each keeper type's dirty word and each entity's bytes.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    image: Vec<u8>,
    dirty: Vec<u16>,
    entities: Vec<Vec<u8>>,
}

struct Scene {
    this: u32,
    keepers: Vec<(u32, bool)>,
    entities: Vec<(u32, bool)>,
    world: FakeWorld,
    _animal_fixtures: Vec<crate::ztunittype::live_support::StandaloneUnitType>,
    _blocks: Vec<Box<[u32]>>,
}

impl Scene {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            image: read_image(self.this, TYPE_EXTENT),
            dirty: self.keepers.iter().map(|&(keeper, _)| get_from_memory::<u16>(keeper + DIRTY_FLAGS)).collect(),
            entities: self.entities.iter().map(|&(entity, _)| read_image(entity, 4 * ENTITY_WORDS as u32)).collect(),
        }
    }

    fn restore(&self, snapshot: &Snapshot) {
        write_image(self.this, &snapshot.image);
        for (&(keeper, _), &dirty) in self.keepers.iter().zip(&snapshot.dirty) {
            save_to_memory::<u16>(keeper + DIRTY_FLAGS, dirty);
        }
        for (&(entity, _), image) in self.entities.iter().zip(&snapshot.entities) {
            write_image(entity, image);
        }
    }
}

/// A keeper-type stand-in: `passes` is its `isCastClass` answer, `expansion` its `+0x54` byte.
fn fake_keeper(vtable: u32, passes: bool, expansion: u8) -> Box<[u32]> {
    let block = vec![0xdddd_dddd_u32; KEEPER_WORDS].into_boxed_slice();
    let address = block.as_ptr() as u32;
    save_to_memory::<u32>(address, vtable);
    save_to_memory::<u32>(address + FAKE_FLAG, passes as u32);
    save_to_memory::<u8>(address + EXPANSION, expansion);
    save_to_memory::<u32>(address + DIRTY_FLAGS, 0);
    block
}

fn fake_entity(entity_type: u32, death_check: i32) -> Box<[u32]> {
    let block = vec![0x7777_7777_u32; ENTITY_WORDS].into_boxed_slice();
    let address = block.as_ptr() as u32;
    save_to_memory::<u32>(address + ENTITY_TYPE, entity_type);
    save_to_memory::<i32>(address + DEATH_CHECK, death_check);
    block
}

/// A type fixture of the animal class plus the fake world around it. `keeper_expansions` describes the fake keepers
/// `(passes isCastClass, expansion)`; entity slots are `Mine`, `Other` (another animal type), `NonAnimal` and `Null`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Slot {
    Mine,
    Other,
    NonAnimal,
    Null,
    MineWithNullType,
}

fn build_scene(keepers: &[(bool, u8)], slots: &[Slot], death_check: i32) -> Scene {
    let this_fixture = build_standalone_unit_type(UnitTypeKind::Animal, 0, TYPE_NAME, SUBTYPE_NAME);
    let other_fixture = build_standalone_unit_type(UnitTypeKind::Animal, 0, TYPE_NAME, SUBTYPE_NAME);
    let (this, other) = (this_fixture.address(), other_fixture.address());

    let type_vtable = {
        let mut vtable = vec![0u32; 0x20];
        vtable[VTABLE_IS_CAST_CLASS as usize / 4] = thiscall_address_1(fake_is_cast_class);
        leak_words(vtable)
    };
    let non_animal = fake_keeper(type_vtable, false, 0);
    let non_animal_address = non_animal.as_ptr() as u32;

    let mut blocks: Vec<Box<[u32]>> = vec![non_animal];
    let mut keeper_entries: Vec<(u32, bool)> = Vec::new();
    for &(passes, expansion) in keepers {
        let keeper = fake_keeper(type_vtable, passes, expansion);
        keeper_entries.push((keeper.as_ptr() as u32, passes));
        blocks.push(keeper);
    }
    let mut entity_entries: Vec<(u32, bool)> = Vec::new();
    let mut entity_slots: Vec<u32> = Vec::new();
    for (index, slot) in slots.iter().enumerate() {
        if *slot == Slot::Null {
            entity_slots.push(0);
            continue;
        }
        let (entity_type, mine) = match slot {
            Slot::Mine => (this, true),
            Slot::Other => (other, false),
            Slot::NonAnimal => (non_animal_address, false),
            Slot::MineWithNullType => (0, false),
            Slot::Null => unreachable!(),
        };
        let entity = fake_entity(entity_type, death_check + index as i32);
        entity_slots.push(entity.as_ptr() as u32);
        entity_entries.push((entity.as_ptr() as u32, mine));
        blocks.push(entity);
    }
    Scene { this, keepers: keeper_entries, entities: entity_entries, world: FakeWorld::new(&entity_slots), _animal_fixtures: vec![this_fixture, other_fixture], _blocks: blocks }
}

/// `setCharacteristic`'s arithmetic on one `i32`.
fn changed(current: i32, value: i32, change_type: u32) -> i32 {
    match change_type {
        0 => current.wrapping_add(value),
        1 => value,
        2 => current.wrapping_add(current.wrapping_mul(value) / 100),
        _ => current,
    }
}

/// `ZTAnimal::setDeathCheck`'s arithmetic.
fn changed_death_check(current: i32, value: i32, change_type: u32) -> i32 {
    match change_type {
        0 => current.wrapping_add(value),
        1 => value,
        2 if current > 0 => current.wrapping_mul(value).wrapping_div(100).wrapping_add(current),
        _ => current,
    }
}

fn write_i32_at(image: &mut [u8], offset: u32, value: i32) {
    image[offset as usize..offset as usize + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_i32_at(image: &[u8], offset: u32) -> i32 {
    i32::from_le_bytes(image[offset as usize..offset as usize + 4].try_into().unwrap())
}

/// The snapshot after `changeCharacteristic(kind, value, change_type)`, worked out from the `.asm`.
fn expected_after(scene: &Scene, initial: &Snapshot, kind: i32, value: i32, change_type: u32) -> Snapshot {
    let mut expected = initial.clone();
    let Some(&(_, field)) = usize::try_from(kind).ok().and_then(|index| FIELD_OFFSETS.get(index)) else {
        return expected;
    };
    let current = read_i32_at(&expected.image, field);
    write_i32_at(&mut expected.image, field, changed(current, value, change_type));
    if kind == 0 {
        let expansion = initial.image[EXPANSION as usize];
        for (index, &(keeper, passes)) in scene.keepers.iter().enumerate() {
            if passes && get_from_memory::<u8>(keeper + EXPANSION) == expansion {
                expected.dirty[index] |= 1;
            }
        }
    }
    if kind == 4 {
        for (index, &(_, mine)) in scene.entities.iter().enumerate() {
            if mine {
                let current = read_i32_at(&expected.entities[index], DEATH_CHECK);
                write_i32_at(&mut expected.entities[index], DEATH_CHECK, changed_death_check(current, value, change_type));
            }
        }
    }
    expected
}

fn describe_difference(actual: &Snapshot, expected: &Snapshot) -> Option<String> {
    if let Some(at) = first_difference(&actual.image, &expected.image) {
        return Some(format!("type image differs first at +{at:#x}: got {:#04x}, expected {:#04x}", actual.image[at], expected.image[at]));
    }
    if actual.dirty != expected.dirty {
        return Some(format!("keeper dirty words {:x?}, expected {:x?}", actual.dirty, expected.dirty));
    }
    for (index, (a, e)) in actual.entities.iter().zip(&expected.entities).enumerate() {
        if let Some(at) = first_difference(a, e) {
            return Some(format!("entity {index} differs first at +{at:#x}: got {:#04x}, expected {:#04x}", a[at], e[at]));
        }
    }
    None
}

/// One `changeCharacteristic` call through each pole from `initial`; each must produce the worked-out snapshot, call
/// `findTypes` only for kind `0` (with the keeper class tag and null category and name), refresh the staff-info panel
/// exactly for kind `0` and leave the pool freelists as they were. Leaves the scene at `initial`.
fn probe(failures: &mut Vec<String>, label: &str, scene: &Scene, initial: &Snapshot, kind: i32, value: i32, change_type: u32, poles: &[bool]) {
    let expected = expected_after(scene, initial, kind, value, change_type);
    for &real_pole in poles {
        let pole = if real_pole { "real" } else { "port" };
        scene.restore(initial);
        restore_staffinfo_refresh_state((0, 0));
        FIND_LOG.lock().unwrap().clear();
        let pool_before = pool_lengths();
        with_world(scene.world.address(), || {
            if real_pole {
                real::change_characteristic(scene.this, kind, value, change_type);
            } else {
                unsafe { CHANGE_CHARACTERISTIC.hooked()(scene.this as *const u32, kind, value, change_type) };
            }
        });
        let refresh = staffinfo_refresh_state();
        let found = std::mem::take(&mut *FIND_LOG.lock().unwrap());
        if let Some(difference) = describe_difference(&scene.snapshot(), &expected) {
            fail(failures, format!("{label} {pole}: {difference}"));
        }
        let keeper_calls: Vec<[u32; 3]> = if kind == 0 { vec![[unit_type_class_tag(TypeClass::Keeper), 0, 0]] } else { Vec::new() };
        if found != keeper_calls {
            fail(failures, format!("{label} {pole}: findTypes calls {found:x?}, expected {keeper_calls:x?}"));
        }
        let refreshed = refresh.0 == 1 || refresh.1 == 1000;
        if refreshed != (kind == 0) || (kind != 0 && refresh != (0, 0)) {
            fail(failures, format!("{label} {pole}: staff-info refresh state {refresh:?}, expected refreshed={}", kind == 0));
        }
        if pool_lengths() != pool_before {
            fail(failures, format!("{label} {pole}: pool freelists changed"));
        }
    }
    scene.restore(initial);
}

const KINDS: [i32; 9] = [-1, 0, 1, 2, 3, 4, 5, 6, 0x7fff_ffff];
const VALUES: [i32; 5] = [0, 7, -50, 150, 100_000_000];
const CHANGE_TYPES: [u32; 4] = [0, 1, 2, 3];

/// `ZTANIMALTYPE_CHANGE_CHARACTERISTIC`
pub(crate) fn run_ztanimaltype_change_characteristic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_CHANGE_CHARACTERISTIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let saved_refresh = staffinfo_refresh_state();
    let saved_world: u32 = get_from_memory(module_address(WORLD_MGR_RVA));
    let slots = [Slot::Null, Slot::Mine, Slot::Other, Slot::NonAnimal, Slot::Mine, Slot::Other, Slot::Mine];
    let mut calls = 0u32;
    for death_check in [10, -20] {
        let keepers = [(true, 0u8), (true, 1), (false, 1), (true, 2), (true, 1), (false, 0), (true, 0)];
        let scene = build_scene(&keepers, &slots, death_check);
        FAKE_KEEPERS.lock().unwrap().clear();
        // A null slot among the keepers, as the vector can hold one.
        FAKE_KEEPERS.lock().unwrap().extend(scene.keepers.iter().map(|&(keeper, _)| keeper));
        FAKE_KEEPERS.lock().unwrap().insert(2, 0);
        let constructed = scene.snapshot();
        for expansion in [0u8, 1, 2, 3] {
            for dirty in [0x0000_0000u16, 0xfffe] {
                for seed in [0i32, 10, -20, i32::MAX] {
                    let mut initial = constructed.clone();
                    initial.image[EXPANSION as usize] = expansion;
                    for (n, &(_, field)) in FIELD_OFFSETS.iter().enumerate() {
                        write_i32_at(&mut initial.image, field, seed.wrapping_add(3 * n as i32).wrapping_mul(1 + n as i32));
                    }
                    initial.dirty.iter_mut().for_each(|word| *word = dirty);
                    for kind in KINDS {
                        for value in VALUES {
                            for change_type in CHANGE_TYPES {
                                let label = format!("death={death_check} exp={expansion} dirty={dirty:#x} seed={seed} kind={kind} value={value} type={change_type}");
                                probe(&mut failures, &label, &scene, &initial, kind, value, change_type, &[true, false]);
                                calls += 1;
                            }
                        }
                    }
                }
            }
        }
        scene.restore(&constructed);
        FAKE_KEEPERS.lock().unwrap().clear();
    }

    // An entity whose type is null: vanilla reads the null type's vtable; the port skips the entity.
    {
        let scene = build_scene(&[], &[Slot::Mine, Slot::MineWithNullType, Slot::Mine], 10);
        let initial = scene.snapshot();
        probe(&mut failures, "null entity type", &scene, &initial, 4, 7, 0, &[false]);
    }

    restore_staffinfo_refresh_state(saved_refresh);
    save_to_memory::<u32>(module_address(WORLD_MGR_RVA), saved_world);
    write_battery_marker(failure_log, &format!("{test_name} coverage: probes={calls}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_CHANGE_CHARACTERISTIC_LIVE`: every real animal type, kinds `0` and `4` against the live world manager (its
/// real `findTypes` and entity vector), the type's bytes, every keeper type's dirty word and every animal of the type put back
/// after each call.
pub(crate) fn run_ztanimaltype_change_characteristic_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_CHANGE_CHARACTERISTIC_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let world = globals().ztworldmgr();
    let entity_type_vtable = module_address(ANIMAL_VTABLE_RVA);
    let keeper_vtable = module_address(TypeClass::Keeper.vtable_rva());
    let mut keepers: Vec<u32> = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && get_from_memory::<u32>(entity_type) == keeper_vtable {
            keepers.push(entity_type);
        }
    }
    let animals: Vec<u32> = {
        let mut animals = Vec::new();
        let mut cursor = world.entity_array_start;
        while cursor < world.entity_array_end {
            let entity: u32 = get_from_memory(cursor);
            cursor += 4;
            if entity != 0 && get_from_memory::<u32>(entity + ENTITY_TYPE) != 0 && get_from_memory::<u32>(get_from_memory::<u32>(entity + ENTITY_TYPE)) == entity_type_vtable {
                animals.push(entity);
            }
        }
        animals
    };

    let saved_refresh = staffinfo_refresh_state();
    let original_dirty: Vec<u16> = keepers.iter().map(|&keeper| get_from_memory::<u16>(keeper + DIRTY_FLAGS)).collect();
    for &keeper in &keepers {
        save_to_memory::<u16>(keeper + DIRTY_FLAGS, 0);
    }
    let (mut types, mut with_animals, mut flagged) = (0u32, 0u32, 0u32);
    for (_, ty) in registry_entries() {
        let image = read_image(ty, TYPE_EXTENT);
        let dirty_before: Vec<u16> = keepers.iter().map(|&keeper| get_from_memory::<u16>(keeper + DIRTY_FLAGS)).collect();
        let mine: Vec<u32> = animals.iter().copied().filter(|&animal| get_from_memory::<u32>(animal + ENTITY_TYPE) == ty).collect();
        let death_before: Vec<i32> = mine.iter().map(|&animal| read_i32(animal + DEATH_CHECK)).collect();
        let expansion = image[EXPANSION as usize];
        for (kind, value, change_type) in [(0, 7, 0u32), (0, -50, 2), (0, 9, 1), (4, 7, 0), (4, -50, 2), (4, 9, 1), (4, 12, 3), (2, 5, 0)] {
            let mut results = Vec::new();
            for real_pole in [true, false] {
                restore_staffinfo_refresh_state((0, 0));
                if real_pole {
                    real::change_characteristic(ty, kind, value, change_type);
                } else {
                    unsafe { CHANGE_CHARACTERISTIC.hooked()(ty as *const u32, kind, value, change_type) };
                }
                results.push((
                    read_image(ty, TYPE_EXTENT),
                    keepers.iter().map(|&keeper| get_from_memory::<u16>(keeper + DIRTY_FLAGS)).collect::<Vec<u16>>(),
                    mine.iter().map(|&animal| read_i32(animal + DEATH_CHECK)).collect::<Vec<i32>>(),
                    staffinfo_refresh_state() != (0, 0),
                ));
                write_image(ty, &image);
                for (&keeper, &dirty) in keepers.iter().zip(&dirty_before) {
                    save_to_memory::<u16>(keeper + DIRTY_FLAGS, dirty);
                }
                for (&animal, &death) in mine.iter().zip(&death_before) {
                    save_to_memory::<i32>(animal + DEATH_CHECK, death);
                }
            }
            let label = format!("type {ty:#x} kind={kind} value={value} change={change_type}");
            compare(&mut failures, &format!("{label}: type image"), results[0].0 == results[1].0, true);
            compare(&mut failures, &format!("{label}: keeper dirty words"), results[0].1.clone(), results[1].1.clone());
            compare(&mut failures, &format!("{label}: animal death checks"), results[0].2.clone(), results[1].2.clone());
            compare(&mut failures, &format!("{label}: staff-info refresh"), results[0].3, results[1].3);
            if kind == 0 {
                let expected_dirty: Vec<u16> =
                    keepers.iter().zip(&dirty_before).map(|(&keeper, &dirty)| if get_from_memory::<u8>(keeper + EXPANSION) == expansion { dirty | 1 } else { dirty }).collect();
                expect(&mut failures, &format!("{label}: keeper dirty words against the model"), results[1].1.clone(), expected_dirty);
                flagged += results[1].1.iter().zip(&dirty_before).filter(|(after, before)| after != before).count() as u32;
            } else if kind == 4 {
                let expected: Vec<i32> = death_before.iter().map(|&death| changed_death_check(death, value, change_type)).collect();
                expect(&mut failures, &format!("{label}: animal death checks against the model"), results[1].2.clone(), expected);
            }
        }
        expect(&mut failures, &format!("type {ty:#x}: restored"), read_image(ty, TYPE_EXTENT) == image, true);
        types += 1;
        with_animals += !mine.is_empty() as u32;
    }
    for (&keeper, &dirty) in keepers.iter().zip(&original_dirty) {
        save_to_memory::<u16>(keeper + DIRTY_FLAGS, dirty);
    }
    restore_staffinfo_refresh_state(saved_refresh);
    if types == 0 || keepers.is_empty() || with_animals == 0 || flagged == 0 {
        fail(&mut failures, format!("vacuous run: types={types} keeper types={} types with animals={with_animals} keeper words flagged={flagged}", keepers.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={types} keeper types={} animals={} with animals={with_animals} flagged={flagged}", keepers.len(), animals.len()));
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------- //
// ZTANIMALTYPE_IDLE_ANIMATION
// ---------------------------------------------------------------------------------------------- //

static SLOT_LOG: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static SCRIPT: Mutex<[u32; 2]> = Mutex::new([1, 1]);

fn take_slot_log() -> Vec<u32> {
    std::mem::take(&mut *SLOT_LOG.lock().unwrap())
}

/// The animation-name symbol getter's answer: a pointer to a `std::string`-shaped object whose first word is a C string.
fn symbol_object() -> u32 {
    let text = Box::leak(b"openzt_missing_idle\0".to_vec().into_boxed_slice());
    let begin = text.as_ptr() as u32;
    leak_words(vec![begin, begin + 19, begin + 20])
}

extern "thiscall" fn fake_get_class(_this: u32) -> u32 {
    SLOT_LOG.lock().unwrap().push(VTABLE_GET_CLASS);
    0
}

extern "thiscall" fn fake_symbol_box(_this: u32) -> u32 {
    SLOT_LOG.lock().unwrap().push(VTABLE_SYMBOL_BOX);
    symbol_object()
}

extern "thiscall" fn fake_symbol_egg(_this: u32) -> u32 {
    SLOT_LOG.lock().unwrap().push(VTABLE_SYMBOL_EGG);
    symbol_object()
}

extern "thiscall" fn fake_set_box(_this: u32) -> u32 {
    SLOT_LOG.lock().unwrap().push(VTABLE_SET_BOX);
    SCRIPT.lock().unwrap()[0]
}

extern "thiscall" fn fake_set_egg(_this: u32) -> u32 {
    SLOT_LOG.lock().unwrap().push(VTABLE_SET_EGG);
    SCRIPT.lock().unwrap()[1]
}

fn thiscall_address_0(function: extern "thiscall" fn(u32) -> u32) -> u32 {
    function as *const () as usize as u32
}

/// A copy of the animal vtable with the given slots replaced.
fn patched_animal_vtable(patches: &[(u32, extern "thiscall" fn(u32) -> u32)]) -> u32 {
    let source = module_address(ANIMAL_VTABLE_RVA);
    let mut vtable: Vec<u32> = (0..ANIMAL_VTABLE_SLOTS as u32).map(|slot| word(source + 4 * slot)).collect();
    for &(slot, function) in patches {
        vtable[slot as usize / 4] = thiscall_address_0(function);
    }
    leak_words(vtable)
}

/// `ZTANIMALTYPE_IDLE_ANIMATION`
pub(crate) fn run_ztanimaltype_idle_animation_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_IDLE_ANIMATION";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let symbol_vtable = patched_animal_vtable(&[(VTABLE_GET_CLASS, fake_get_class), (VTABLE_SYMBOL_BOX, fake_symbol_box), (VTABLE_SYMBOL_EGG, fake_symbol_egg)]);
    let step_vtable = patched_animal_vtable(&[(VTABLE_SET_BOX, fake_set_box), (VTABLE_SET_EGG, fake_set_egg)]);
    let fixture = build_standalone_unit_type(UnitTypeKind::Animal, 0, TYPE_NAME, SUBTYPE_NAME);
    let this = fixture.address();
    let real_vtable = word(this);

    // Box and egg steps against a type with no animations config: the lookup misses.
    for lays_eggs in [0u8, 1] {
        for (step, symbol_slot, field) in [("box", VTABLE_SYMBOL_BOX, 0x484u32), ("egg", VTABLE_SYMBOL_EGG, 0x488)] {
            let mut observed: Vec<(u32, Vec<u32>, u32)> = Vec::new();
            for real_pole in [true, false] {
                save_to_memory::<u32>(this, symbol_vtable);
                save_to_memory::<u8>(this + 0x404, lays_eggs);
                save_to_memory::<u32>(this + field, 0x1234_5678);
                take_slot_log();
                let result = match (step, real_pole) {
                    ("box", true) => real::set_idle_animation_box(this),
                    ("box", false) => unsafe { SET_IDLE_ANIMATION_BOX.hooked()(this as *const u32) },
                    (_, true) => real::set_idle_animation_egg(this),
                    (_, false) => unsafe { SET_IDLE_ANIMATION_EGG.hooked()(this as *const u32) },
                };
                observed.push((result & 0xff, take_slot_log(), word(this + field)));
            }
            let label = format!("{step} lays_eggs={lays_eggs}");
            compare(&mut failures, &format!("{label}: result, slot calls, stored animation"), observed[0].clone(), observed[1].clone());
            let skipped = step == "egg" && lays_eggs == 0;
            let (result, log, stored) = observed[1].clone();
            if skipped {
                expect(&mut failures, &format!("{label}: succeeds without a lookup"), (result, log, stored), (1, Vec::new(), 0x1234_5678));
            } else {
                expect(&mut failures, &format!("{label}: a miss returns false"), result, 0);
                expect(&mut failures, &format!("{label}: a miss stores nothing"), stored, 0x1234_5678);
                expect(&mut failures, &format!("{label}: asks the symbol getter first"), log.first().copied(), Some(symbol_slot));
                expect(&mut failures, &format!("{label}: a miss ends in getClass"), log.last().copied(), Some(VTABLE_GET_CLASS));
            }
        }
    }

    // setIdleAnimation: all three steps always run, the answer is the AND of the low bytes.
    save_to_memory::<u32>(this, real_vtable);
    let unit_answer = low_byte_bool(unsafe { UNIT_SET_IDLE_ANIMATION.original()(this as *const u32) });
    let scripted = [0u32, 1, 0xabcd_ef00, 0xabcd_ef01, 0xffff_ffff];
    let mut combos = 0u32;
    for &box_answer in &scripted {
        for &egg_answer in &scripted {
            let mut observed: Vec<(bool, Vec<u32>)> = Vec::new();
            for real_pole in [true, false] {
                *SCRIPT.lock().unwrap() = [box_answer, egg_answer];
                save_to_memory::<u32>(this, step_vtable);
                take_slot_log();
                let result = if real_pole { real::set_idle_animation(this) } else { unsafe { SET_IDLE_ANIMATION.hooked()(this as *const u32) } };
                save_to_memory::<u32>(this, real_vtable);
                observed.push((low_byte_bool(result), take_slot_log()));
            }
            let label = format!("box={box_answer:#x} egg={egg_answer:#x}");
            compare(&mut failures, &format!("{label}: result and slot calls"), observed[0].clone(), observed[1].clone());
            expect(&mut failures, &format!("{label}: answer"), observed[1].0, unit_answer && low_byte_bool(box_answer) && low_byte_bool(egg_answer));
            expect(&mut failures, &format!("{label}: both steps run, box first"), observed[1].1.clone(), vec![VTABLE_SET_BOX, VTABLE_SET_EGG]);
            combos += 1;
        }
    }
    save_to_memory::<u32>(this, real_vtable);
    expect(&mut failures, "guard intact after destruction", destroy_standalone_unit_type(fixture), true);
    write_battery_marker(failure_log, &format!("{test_name} coverage: combos={combos} unit step answer={unit_answer}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_IDLE_ANIMATION_LIVE`: the three steps over every real animal type: the answer and the animations the steps
/// store (`+0x484`, `+0x488`, the base `+0xb0` and the water `+0x1b0`), each pole starting from cleared words that are put
/// back afterwards.
pub(crate) fn run_ztanimaltype_idle_animation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const WORDS: [u32; 4] = [0x484, 0x488, 0xb0, 0x1b0];
    let test_name = "ZTANIMALTYPE_IDLE_ANIMATION_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let (mut types, mut found_box, mut found_egg, mut egg_types, mut all_true) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for (_, ty) in registry_entries() {
        let saved: Vec<u32> = WORDS.iter().map(|&offset| word(ty + offset)).collect();
        let lays_eggs = get_from_memory::<u8>(ty + 0x404) != 0;
        let run = |real_pole: bool, step: usize| -> (u32, Vec<u32>) {
            for &offset in &WORDS {
                save_to_memory::<u32>(ty + offset, 0);
            }
            let result = match (step, real_pole) {
                (0, true) => real::set_idle_animation_box(ty),
                (0, false) => unsafe { SET_IDLE_ANIMATION_BOX.hooked()(ty as *const u32) },
                (1, true) => real::set_idle_animation_egg(ty),
                (1, false) => unsafe { SET_IDLE_ANIMATION_EGG.hooked()(ty as *const u32) },
                (_, true) => real::set_idle_animation(ty),
                (_, false) => unsafe { SET_IDLE_ANIMATION.hooked()(ty as *const u32) },
            };
            (result & 0xff, WORDS.iter().map(|&offset| word(ty + offset)).collect())
        };
        for (step, name) in ["box", "egg", "all"].into_iter().enumerate() {
            let real_result = run(true, step);
            let port_result = run(false, step);
            compare(&mut failures, &format!("type {ty:#x} {name}: answer and stored animations"), real_result.clone(), port_result.clone());
            if step == 0 && real_result.0 == 1 && real_result.1[0] != 0 {
                found_box += 1;
            }
            if step == 1 && lays_eggs && real_result.0 == 1 && real_result.1[1] != 0 {
                found_egg += 1;
            }
            if step == 2 && real_result.0 == 1 {
                all_true += 1;
            }
        }
        for (&offset, &value) in WORDS.iter().zip(&saved) {
            save_to_memory::<u32>(ty + offset, value);
        }
        types += 1;
        egg_types += lays_eggs as u32;
    }
    if types == 0 || found_box == 0 || all_true == 0 {
        fail(&mut failures, format!("vacuous run: types={types} box animations found={found_box} composite answers true={all_true}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={types} box animations found={found_box} egg layers={egg_types} egg animations found={found_egg} composite true={all_true}"),
    );
    finish_test(test_name, failures, failure_log)
}
