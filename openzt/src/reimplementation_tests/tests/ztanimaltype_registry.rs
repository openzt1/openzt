//! Live tests for the animal entity-type registry and factory (`ztanimaltype.rs`: `getTypeFromID`, `getRandomTypeID`,
//! `createEntity`).
//!
//! - `ZTANIMALTYPE_TYPE_FROM_ID` and `ZTANIMALTYPE_RANDOM_TYPE_ID`: the two registry readers over registries built in Rust
//!   memory and swapped in for the global one (empty, single, mixed special and ordinary types, keys across the unsigned
//!   range), real against the port against an independent model. `getRandomTypeID` also compares the RNG seed each leaves
//!   behind; the no-eligible-type case is checked on the port alone (vanilla divides by zero).
//! - `ZTANIMALTYPE_REGISTRY_LIVE` (live zoo): the same two entries over the real registry, with a seed sweep for the draw.
//! - `ZTANIMALTYPE_CREATE_ENTITY_LIVE` (live zoo): `createEntity` over real types, real against the port, every word the entity
//!   constructor writes compared, then every entity destroyed through `ZTAnimal`'s deleting destructor.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::collections::HashSet;
use std::mem::offset_of;

use openzt_detour::generated::{
    standalone::OPERATOR_NEW,
    ztanimal::{CONSTRUCTOR as ZTANIMAL_CONSTRUCTOR, DESTRUCTOR_1 as ZTANIMAL_DESTRUCTOR_1},
    ztanimaltype::{CREATE_ENTITY, GET_RANDOM_TYPE_ID, GET_TYPE_FROM_ID},
};

use crate::bfentitytype::ZTAnimalType;
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory};
use crate::ztanimal::ANIMAL_SIZE;
use crate::ztanimaltype::live_support::{real, registry_entries};
use crate::ztanimaltype::registry_container;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::word;
use super::ztanimaltype::{expect, fail};

const SEED_RVA: u32 = 0x0023_8060;
const IS_SPECIAL_ANIMAL_OFFSET: usize = offset_of!(ZTAnimalType, is_special_animal);
const SPECIES_OFFSET: u32 = offset_of!(ZTAnimalType, species) as u32;

/// A `map<uint, ZTAnimalType*>` in Rust memory: a balanced, read-only tree of `{colour, parent, left, right, key, value}`
/// nodes whose values point at blocks with only the `is_special_animal` byte set. Vanilla's two registry readers never
/// write the registry's nodes, so it is safe to swap this in for the global map while they run.
struct FakeRegistry {
    head: Box<[u32; 6]>,
    _nodes: Vec<Box<[u32; 6]>>,
    _types: Vec<FakeObject<class::AnyEntityType>>,
    /// `(key, type pointer, special)`, ascending by key.
    entries: Vec<(u32, u32, bool)>,
}

impl FakeRegistry {
    fn new(keys: &[(u32, bool)]) -> Self {
        let mut sorted = keys.to_vec();
        sorted.sort_by_key(|&(key, _)| key);
        sorted.dedup_by_key(|&mut (key, _)| key);
        let mut types: Vec<FakeObject<class::AnyEntityType>> = Vec::new();
        let mut nodes: Vec<Box<[u32; 6]>> = Vec::new();
        let mut entries = Vec::new();
        for &(key, special) in &sorted {
            let mut ty = FakeObject::<class::AnyEntityType>::new();
            ty.write(IS_SPECIAL_ANIMAL_OFFSET, special as u8);
            let ty_address = ty.as_ptr() as u32;
            types.push(ty);
            nodes.push(Box::new([1u32, 0, 0, 0, key, ty_address]));
            entries.push((key, ty_address, special));
        }
        let addresses: Vec<u32> = nodes.iter().map(|node| node.as_ptr() as u32).collect();
        let head = Box::new([0u32; 6]);
        let head_address = head.as_ptr() as u32;
        fn link(addresses: &[u32], parent: u32) -> u32 {
            if addresses.is_empty() {
                return 0;
            }
            let middle = addresses.len() / 2;
            let node = addresses[middle];
            save_to_memory(node + 4, parent);
            save_to_memory(node + 8, link(&addresses[..middle], node));
            save_to_memory(node + 12, link(&addresses[middle + 1..], node));
            node
        }
        let root = link(&addresses, head_address);
        save_to_memory(head_address, 0u32);
        save_to_memory(head_address + 4, root);
        save_to_memory(head_address + 8, addresses.first().copied().unwrap_or(head_address));
        save_to_memory(head_address + 12, addresses.last().copied().unwrap_or(head_address));
        FakeRegistry { head, _nodes: nodes, _types: types, entries }
    }

    /// Runs `body` with this map installed as the global registry, restoring the real one afterwards.
    fn install_during<R>(&self, body: impl FnOnce() -> R) -> R {
        let container = registry_container();
        let saved = (get_from_memory::<u32>(container), get_from_memory::<u32>(container + 4));
        save_to_memory(container, self.head.as_ptr() as u32);
        save_to_memory(container + 4, self.entries.len() as u32);
        let result = body();
        save_to_memory(container, saved.0);
        save_to_memory(container + 4, saved.1);
        result
    }
}

fn seed_address() -> u32 {
    get_module_base("zoo.exe") as u32 + SEED_RVA
}

/// The seed vanilla's LCG leaves after one advance, and the 15-bit draw taken from it.
fn lcg_step(seed: u32) -> (u32, u32) {
    let next = seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    (next, (next >> 16) & 0x7fff)
}

/// Seeds worth drawing from: the extremes and a spread of generated ones.
fn seed_sweep() -> Vec<u32> {
    let mut seeds = vec![0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff, 0x269ec3];
    let mut state = 0x1234_5678u32;
    for _ in 0..40 {
        state = lcg_step(state).0;
        seeds.push(state);
    }
    seeds
}

/// Registry key sets: `(label, keys with their special flag)`.
fn registry_shapes() -> Vec<(&'static str, Vec<(u32, bool)>)> {
    vec![
        ("single", vec![(5, false)]),
        ("single special", vec![(9, true)]),
        ("pair", vec![(2, false), (7, false)]),
        ("mixed", vec![(3, false), (4, true), (11, false), (12, true), (40, false), (41, false), (100, true)]),
        ("unsigned range", vec![(0, false), (1, true), (0x7fff_ffff, false), (0x8000_0000, false), (0xffff_fffe, true), (0xffff_ffff, false)]),
        ("seventeen", (0..17).map(|index| (index * 13 + 2, index % 3 == 1)).collect()),
        ("thirty", (0..30).map(|index| (1000 + index * 7, index % 5 == 2)).collect()),
    ]
}

/// `ZTANIMALTYPE_TYPE_FROM_ID`
pub(crate) fn run_ztanimaltype_type_from_id_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_TYPE_FROM_ID";
    let mut failures: Vec<String> = Vec::new();

    let mut shapes = registry_shapes();
    shapes.push(("empty", Vec::new()));
    let (mut hits, mut misses) = (0u32, 0u32);
    for (label, keys) in &shapes {
        let registry = FakeRegistry::new(keys);
        let mut probes: Vec<u32> = vec![0, 1, 0x7fff_ffff, 0x8000_0000, 0xffff_ffff];
        for &(key, _, _) in &registry.entries {
            probes.extend([key, key.wrapping_sub(1), key.wrapping_add(1)]);
        }
        for probe in probes {
            let expected = registry.entries.iter().find(|&&(key, _, _)| key == probe).map_or(0, |&(_, ty, _)| ty);
            let (real_answer, port_answer, hooked_answer) = registry
                .install_during(|| (real::get_type_from_id(probe), crate::ztanimaltype::type_from_id(probe), unsafe { GET_TYPE_FROM_ID.hooked()(probe as i32) }));
            let probe_label = format!("{label} id {probe:#x}");
            expect(&mut failures, &format!("{probe_label}: real"), real_answer, expected);
            expect(&mut failures, &format!("{probe_label}: port"), port_answer, expected);
            expect(&mut failures, &format!("{probe_label}: at the vanilla address"), hooked_answer, expected);
            if expected == 0 {
                misses += 1;
            } else {
                hits += 1;
            }
        }
    }
    if hits == 0 || misses == 0 {
        fail(&mut failures, format!("vacuous run: hits={hits} misses={misses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: registries={} hits={hits} misses={misses}", shapes.len()));
    finish_test(test_name, failures, failure_log)
}

/// One `getRandomTypeID` draw over whatever registry is installed: `(id, seed afterwards)` for the real body, the port, and
/// the call at the vanilla address, each started from `seed`.
fn draw_all_poles(seed: u32) -> [(u32, u32); 3] {
    let run = |call: &dyn Fn() -> u32| {
        save_to_memory(seed_address(), seed);
        let id = call();
        (id, get_from_memory::<u32>(seed_address()))
    };
    [run(&real::get_random_type_id), run(&crate::ztanimaltype::random_type_id), run(&|| unsafe { GET_RANDOM_TYPE_ID.hooked()() } as u32)]
}

const POLES: [&str; 3] = ["real", "port", "vanilla address"];

/// `ZTANIMALTYPE_RANDOM_TYPE_ID`
pub(crate) fn run_ztanimaltype_random_type_id_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_RANDOM_TYPE_ID";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let saved_seed: u32 = get_from_memory(seed_address());

    let mut draws = 0u32;
    let mut distinct: HashSet<(&'static str, u32)> = HashSet::new();
    let seeds = seed_sweep();
    let before = pool_lengths();
    for (label, keys) in registry_shapes() {
        let registry = FakeRegistry::new(&keys);
        let eligible: Vec<u32> = registry.entries.iter().filter(|&&(_, _, special)| !special).map(|&(key, _, _)| key).collect();
        for &seed in &seeds {
            if eligible.is_empty() {
                // Vanilla divides by zero here; the port returns 0 without advancing the seed.
                let port = registry.install_during(|| {
                    save_to_memory(seed_address(), seed);
                    let id = crate::ztanimaltype::random_type_id();
                    (id, get_from_memory::<u32>(seed_address()))
                });
                expect(&mut failures, &format!("{label} seed {seed:#x}: no eligible type"), port, (0, seed));
                continue;
            }
            let (next_seed, roll) = lcg_step(seed);
            let expected = (eligible[roll as usize % eligible.len()], next_seed);
            for (pole, answer) in POLES.into_iter().zip(registry.install_during(|| draw_all_poles(seed))) {
                expect(&mut failures, &format!("{label} seed {seed:#x}: {pole}"), answer, expected);
            }
            distinct.insert((label, expected.0));
            draws += 1;
        }
    }
    expect(&mut failures, "pool freelists balanced", pool_lengths(), before);
    save_to_memory(seed_address(), saved_seed);

    if draws == 0 || distinct.len() < 12 {
        fail(&mut failures, format!("vacuous run: draws={draws}, distinct (registry, id) pairs={}", distinct.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: draws={draws} distinct (registry, id) pairs={}", distinct.len()));
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMALTYPE_REGISTRY_LIVE`
pub(crate) fn run_ztanimaltype_registry_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_REGISTRY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let entries = registry_entries();
    if entries.is_empty() {
        fail(&mut failures, "vacuous run: the registry is empty".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let special = |ty: u32| get_from_memory::<u8>(ty + IS_SPECIAL_ANIMAL_OFFSET as u32) != 0;
    for &(key, ty) in &entries {
        let label = format!("key {key:#x}");
        expect(&mut failures, &format!("{label}: real"), real::get_type_from_id(key), ty);
        expect(&mut failures, &format!("{label}: port"), crate::ztanimaltype::type_from_id(key), ty);
        expect(&mut failures, &format!("{label}: at the vanilla address"), unsafe { GET_TYPE_FROM_ID.hooked()(key as i32) }, ty);
    }

    let eligible: Vec<u32> = entries.iter().filter(|&&(_, ty)| !special(ty)).map(|&(key, _)| key).collect();
    if eligible.is_empty() {
        fail(&mut failures, "vacuous run: every registered type is special".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let saved_seed: u32 = get_from_memory(seed_address());
    let mut ids = HashSet::new();
    for seed in seed_sweep() {
        let (next_seed, roll) = lcg_step(seed);
        let expected = (eligible[roll as usize % eligible.len()], next_seed);
        for (pole, answer) in POLES.into_iter().zip(draw_all_poles(seed)) {
            expect(&mut failures, &format!("seed {seed:#x}: {pole}"), answer, expected);
        }
        ids.insert(expected.0);
    }
    save_to_memory(seed_address(), saved_seed);
    if ids.len() < 4 {
        fail(&mut failures, format!("vacuous run: only {} distinct ids drawn", ids.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} eligible={} distinct draws={}", entries.len(), eligible.len(), ids.len()));
    finish_test(test_name, failures, failure_log)
}

const ENTITY_TYPE_OFFSET: u32 = 0x128;

/// How one word of an entity behaves under its constructor.
struct WrittenWord {
    offset: u32,
    /// Bytes written with the same value whatever the block held.
    stable_bytes: [bool; 4],
    /// All four bytes are written but differ between two entities (a pool pointer).
    pointer: bool,
}

/// A block of [`ANIMAL_SIZE`] bytes from vanilla's allocator, every word `fill`, with `ZTAnimal`'s constructor run over it.
fn construct_filled_animal(ty: u32, fill: u32) -> u32 {
    let block = unsafe { OPERATOR_NEW.original()(ANIMAL_SIZE) } as u32;
    for offset in (0..ANIMAL_SIZE).step_by(4) {
        save_to_memory::<u32>(block + offset, fill);
    }
    unsafe { ZTANIMAL_CONSTRUCTOR.original()(block as *const u32, ty) };
    block
}

fn destroy_animal(entity: u32) {
    unsafe { ZTANIMAL_DESTRUCTOR_1.original()(entity as *const u32, 1) };
}

/// The words the constructor writes for `ty`, found by building the entity over blocks filled with three patterns.
fn written_animal_words(ty: u32) -> Vec<WrittenWord> {
    const FILLS: [u8; 3] = [0x00, 0xff, 0xa5];
    let blocks = FILLS.map(|fill| construct_filled_animal(ty, u32::from_ne_bytes([fill; 4])));
    let byte = |block: usize, at: u32| get_from_memory::<u8>(blocks[block] + at);
    let mut written = Vec::new();
    for offset in (0..ANIMAL_SIZE).step_by(4) {
        let touched: [bool; 4] = std::array::from_fn(|i| (0..3).any(|block| byte(block, offset + i as u32) != FILLS[block]));
        let stable_bytes: [bool; 4] = std::array::from_fn(|i| touched[i] && (1..3).all(|block| byte(block, offset + i as u32) == byte(0, offset + i as u32)));
        let pointer = touched.iter().all(|&t| t) && !stable_bytes.iter().all(|&s| s);
        if stable_bytes.iter().any(|&s| s) || pointer {
            written.push(WrittenWord { offset, stable_bytes, pointer });
        }
    }
    for block in blocks {
        destroy_animal(block);
    }
    written
}

/// `ZTANIMALTYPE_CREATE_ENTITY_LIVE`
pub(crate) fn run_ztanimaltype_create_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMALTYPE_CREATE_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let mut types: Vec<u32> = registry_entries().iter().map(|&(_, ty)| ty).collect();
    types.sort_by_key(|&ty| get_from_memory::<u32>(ty + SPECIES_OFFSET));
    let step = (types.len() / 4).max(1);
    let subjects: Vec<u32> = types.iter().copied().step_by(step).take(4).collect();
    if subjects.is_empty() {
        fail(&mut failures, "vacuous run: the registry is empty".to_string());
    }

    let mut compared = 0usize;
    for &ty in &subjects {
        let label = format!("type {ty:#x}");
        let real_entity = real::create_entity(ty);
        let port_entity = unsafe { CREATE_ENTITY.hooked()(ty as *const u32) } as u32;
        let direct_entity = unsafe { crate::ztanimaltype::create_entity(ty) };
        if real_entity == 0 || port_entity == 0 || direct_entity == 0 || real_entity == port_entity || port_entity == direct_entity {
            fail(&mut failures, format!("{label}: real={real_entity:#x} port={port_entity:#x} direct={direct_entity:#x}"));
            continue;
        }
        expect(&mut failures, &format!("{label}: real entity type"), word(real_entity + ENTITY_TYPE_OFFSET), ty);
        expect(&mut failures, &format!("{label}: port entity type"), word(port_entity + ENTITY_TYPE_OFFSET), ty);
        expect(&mut failures, &format!("{label}: direct entity type"), word(direct_entity + ENTITY_TYPE_OFFSET), ty);
        if word(real_entity) == 0 {
            fail(&mut failures, format!("{label}: real entity has no vtable"));
        }
        let written = written_animal_words(ty);
        if written.len() < 0x20 {
            fail(&mut failures, format!("{label}: only {} words written by the constructor", written.len()));
        }
        for entry in &written {
            let (a, b) = (word(real_entity + entry.offset), word(port_entity + entry.offset));
            let same_stable_bytes = entry.pointer || (0..4).all(|i| !entry.stable_bytes[i] || (a >> (8 * i)) as u8 == (b >> (8 * i)) as u8);
            let pointers_ok = !entry.pointer || (crate::reimplementation_tests::tests::load_equivalence::strict_pointer(a) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(b));
            if !same_stable_bytes || !pointers_ok {
                fail(&mut failures, format!("{label}: word +{:#x} real={a:#x} port={b:#x} (stable bytes {:?}, pointer {})", entry.offset, entry.stable_bytes, entry.pointer));
            }
        }
        compared += written.len();
        destroy_animal(real_entity);
        destroy_animal(port_entity);
        destroy_animal(direct_entity);
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} words compared={compared}", subjects.len()));
    finish_test(test_name, failures, failure_log)
}
