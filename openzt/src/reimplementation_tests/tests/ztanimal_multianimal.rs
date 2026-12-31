//! `ZTAnimal::addToMap`, `removeFromMap`, `setDying` and `setName` against the real bodies. The multi-animal panel's
//! `std::set<ZTAnimal*>` (`DAT_00639460`) is shared state, so each case runs one pole at a time on its own animal and
//! compares what the pole left behind: whether and where the animal sits in the set, the set's size, the escaped-animal
//! list, and the animal's own bytes.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfentity::GET_TILE,
    msvc_std_listuint::INSERT as LIST_UINT_INSERT,
    msvc_std_setztanimal::{ERASE_RANGE_0X4FE4AF, INSERT_UNIQUE_0X453BCC, LOWER_BOUND_0X4FE4F5, UPPER_BOUND_0X4FE532 as UPPER_BOUND},
    ztanimal::{ADD_TO_MAP, IS_ON_GRASS, REMOVE_FROM_MAP, SET_DYING, SET_NAME},
};

use super::std_containers::{compare_poles, prime, Allocator, Pole};
use super::ztanimal::{base, build_animal, live_animal_types, live_animals};
use crate::{
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    vanilla_rbtree::{rb_erase_range, rb_set_insert, rb_tree_destroy, rb_validate, walk_nodes, SET_NODE_SIZE},
    ztanimal::{animal_set_insert, animal_set_lower_bound, animal_set_upper_bound, live_support::real, ZTAnimal},
};

const SET_RVA: u32 = 0x0023_9460;
const ESCAPE_LIST_RVA: u32 = 0x0023_8fb0;

fn set_object() -> u32 {
    base() + SET_RVA
}

/// The set's animals in order.
fn set_values() -> Vec<u32> {
    fn walk(node: u32, out: &mut Vec<u32>, depth: usize) {
        if node == 0 || depth > 64 {
            return;
        }
        walk(get_from_memory(node + 8), out, depth + 1);
        out.push(get_from_memory(node + 0x10));
        walk(get_from_memory(node + 0xc), out, depth + 1);
    }
    let head: u32 = get_from_memory(set_object());
    let mut out = Vec::new();
    walk(get_from_memory(head + 4), &mut out, 0);
    out
}

fn set_len() -> u32 {
    get_from_memory(set_object() + 4)
}

fn insert(animal: ZTAnimal) {
    let mut result = [0u32; 2];
    let key = animal.0;
    unsafe { INSERT_UNIQUE_0X453BCC.vanilla()(set_object() as *const u32, result.as_mut_ptr() as *const i8, &key as *const u32 as *const c_void) };
}

fn erase(animal: ZTAnimal) {
    let (mut upper, mut lower): (u32, u32) = (0, 0);
    let key = animal.0;
    unsafe {
        UPPER_BOUND.vanilla()(set_object() as *const u32, &mut upper as *mut u32 as *const i32, &key as *const u32 as *const c_void);
        LOWER_BOUND_0X4FE4F5.vanilla()(set_object() as *const u32, &mut lower as *mut u32 as *const i32, &key as *const u32);
        ERASE_RANGE_0X4FE4AF.vanilla()(set_object() as *const u32, lower as i32, upper as i32);
    }
}

fn escape_sentinel() -> u32 {
    get_from_memory(base() + ESCAPE_LIST_RVA)
}

fn escape_insert(animal: ZTAnimal) {
    let mut result: u32 = 0;
    unsafe { LIST_UINT_INSERT.vanilla()(&mut result as *mut u32 as *const i32, escape_sentinel() as i32, &animal.0 as *const u32 as *const i32) };
}

fn escape_count(animal: ZTAnimal) -> usize {
    let sentinel = escape_sentinel();
    let mut count = 0;
    let mut node: u32 = get_from_memory(sentinel);
    while node != sentinel {
        if get_from_memory::<u32>(node + 8) == animal.0 {
            count += 1;
        }
        node = get_from_memory(node);
    }
    count
}

/// Unlinks every escaped-list node of `animal` (the nodes are leaked).
fn escape_clear(animal: ZTAnimal) {
    let sentinel = escape_sentinel();
    let mut node: u32 = get_from_memory(sentinel);
    while node != sentinel {
        let next: u32 = get_from_memory(node);
        if get_from_memory::<u32>(node + 8) == animal.0 {
            let previous: u32 = get_from_memory(node + 4);
            save_to_memory(previous, next);
            save_to_memory(next + 4, previous);
        }
        node = next;
    }
}

/// What a pole left behind for `animal`, with the set's size relative to `len_before`.
type Observed = (Option<usize>, usize, i64, usize, u8, u32, u8);

fn observe(animal: ZTAnimal, len_before: u32) -> Observed {
    let values = set_values();
    let rank = values.iter().position(|&value| value == animal.0);
    (
        rank,
        values.iter().filter(|&&value| value == animal.0).count(),
        i64::from(set_len()) - i64::from(len_before),
        escape_count(animal),
        get_from_memory(animal.0 + 0x3a6),
        get_from_memory(animal.0 + 0x398),
        get_from_memory(animal.0 + 0x3a7),
    )
}

fn cleanup(animal: ZTAnimal) {
    erase(animal);
    escape_clear(animal);
}

/// `ZTANIMAL_MULTIANIMAL_SET_LIVE`: `setDying`, `removeFromMap(true)` and `setName` over fixtures, with and without the
/// animal in the panel's set (and the escaped list), for each exclusion byte and egg state. Real, port and hooked agree.
pub(crate) fn run_ztanimal_multianimal_set_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_MULTIANIMAL_SET_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(1);
    let Some(&ty) = types.first() else {
        failures.push("the live world holds no animal type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let mut cases = 0usize;
    let mut seen_removed = false;
    // Runs `body` per pole on a fresh fixture prepared by `prepare` and compares the observations.
    let mut run = |label: String, prepare: &dyn Fn(ZTAnimal), body: &dyn Fn(ZTAnimal, usize), failures: &mut Vec<String>| {
        let mut outcomes: Vec<Observed> = Vec::new();
        let mut before_ranks = None;
        for pole in 0..3usize {
            let animal = build_animal(ty);
            prepare(animal);
            let len_before = set_len();
            before_ranks = before_ranks.or(Some(observe(animal, len_before).0));
            body(animal, pole);
            outcomes.push(observe(animal, len_before));
            cleanup(animal);
        }
        seen_removed |= before_ranks.flatten().is_some() && outcomes[0].0.is_none();
        if outcomes[0] != outcomes[1] || outcomes[0] != outcomes[2] {
            failures.push(format!("{label}: (rank, count, set delta, escaped, +0x3a6, +0x398, +0x3a7) real {:?}, port {:?}, hooked {:?}", outcomes[0], outcomes[1], outcomes[2]));
        }
        cases += 1;
    };

    for flag in [false, true] {
        for egg in [0u8, 1] {
            for listed in [false, true] {
                run(
                    format!("setDying({flag}) egg {egg} listed {listed}"),
                    &|animal| {
                        save_to_memory(animal.0 + 0x395, egg);
                        save_to_memory(animal.0 + 0x398, 7u32);
                        if listed {
                            insert(animal);
                        }
                    },
                    &|animal, pole| match pole {
                        0 => real::set_dying(animal.0, flag),
                        1 => animal.set_dying(flag),
                        _ => unsafe { SET_DYING.hooked()(animal.0 as *const u32, flag) },
                    },
                    &mut failures,
                );
            }
        }
    }
    for (a, b) in [(0u8, 0u8), (1, 0), (0, 1)] {
        for listed in [false, true] {
            for escaped in [false, true] {
                run(
                    format!("removeFromMap(true) +0x142 {a} +0x143 {b} listed {listed} escaped {escaped}"),
                    &|animal| {
                        save_to_memory(animal.0 + 0x142, a);
                        save_to_memory(animal.0 + 0x143, b);
                        if listed {
                            insert(animal);
                        }
                        if escaped {
                            escape_insert(animal);
                        }
                    },
                    &|animal, pole| match pole {
                        0 => real::remove_from_map(animal.0, true),
                        1 => animal.remove_from_map(true),
                        _ => unsafe { REMOVE_FROM_MAP.hooked()(animal.0 as *const u32, true) },
                    },
                    &mut failures,
                );
            }
        }
    }
    for name in ["Zed", "Aardvark", "Mm"] {
        for listed in [false, true] {
            run(
                format!("setName({name}) listed {listed}"),
                &|animal| {
                    if listed {
                        insert(animal);
                    }
                },
                &|animal, pole| {
                    let text = VanillaString::new(name);
                    let pointer = text.as_ptr() as u32;
                    match pole {
                        0 => real::set_name(animal.0, pointer),
                        1 => animal.set_name(pointer),
                        _ => unsafe { SET_NAME.hooked()(animal.0 as *const u32, pointer as *const u32) },
                    }
                },
                &mut failures,
            );
        }
    }
    if !seen_removed {
        failures.push("no case removed a listed animal from the set".to_string());
    }
    failures.truncate(40);
    finish_test(&format!("{test_name} ({cases} cases)"), failures, failure_log)
}

/// `ZTANIMAL_IS_ON_GRASS_LIVE`: `isOnGrass` on live animals with each terrain byte written to their tile (and restored),
/// and on a fixture off the map. Real, port and hooked agree.
pub(crate) fn run_ztanimal_is_on_grass_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_IS_ON_GRASS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let answers = |animal: ZTAnimal| (real::is_on_grass(animal.0), animal.is_on_grass(), unsafe { IS_ON_GRASS.hooked()(animal.0 as *const c_void) });
    let (mut grass, mut other) = (0u32, 0u32);
    for address in live_animals().into_iter().take(4) {
        let tile = unsafe { GET_TILE.vanilla()(address as *const u32) } as u32;
        if tile == 0 {
            continue;
        }
        let saved: u8 = get_from_memory(tile + 0x80);
        for terrain in (0u8..0x20).chain([0x80, 0xff]) {
            save_to_memory(tile + 0x80, terrain);
            let (real_answer, port, hooked) = answers(ZTAnimal(address));
            if (port != real_answer || hooked != real_answer) && failures.len() < 20 {
                failures.push(format!("animal {address:#x} terrain {terrain:#x}: real {real_answer} port {port} hooked {hooked}"));
            }
            if real_answer {
                grass += 1;
            } else {
                other += 1;
            }
        }
        save_to_memory(tile + 0x80, saved);
    }
    if let Some(&ty) = live_animal_types(1).first() {
        let animal = build_animal(ty);
        save_to_memory(animal.0 + 0x114, -100_000i32);
        save_to_memory(animal.0 + 0x118, -100_000i32);
        if answers(animal) != (false, false, false) {
            failures.push(format!("off the map: (real, port, hooked) = {:?}", answers(animal)));
        }
    }
    if grass == 0 || other == 0 {
        failures.push(format!("the cases did not answer both ways: grass {grass}, other {other}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMAL_SET_BOUNDS_LIVE`: `lower_bound` and `upper_bound` of the panel's set, for members with distinct and equal
/// names and for an animal that is not in it. Real, port and hooked return the same node.
pub(crate) fn run_ztanimal_set_bounds_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_SET_BOUNDS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["the live world holds no animal type".to_string()], failure_log);
    }
    let animals: Vec<ZTAnimal> = ["Mm", "Aardvark", "Zed", "Mm", "Nn", "Absent"]
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let animal = build_animal(types[index % types.len()]);
            let text = VanillaString::new(name);
            animal.set_name(text.as_ptr() as u32);
            animal
        })
        .collect();
    let members = &animals[..5];
    let head: u32 = get_from_memory(set_object());
    let mut found = 0u32;
    for filled in [false, true] {
        if filled {
            members.iter().for_each(|&animal| insert(animal));
        }
        for animal in &animals {
            let hooked = |upper: bool| {
                let (mut out, key) = (0u32, animal.0);
                let slot = &mut out as *mut u32;
                let set = set_object() as *const u32;
                let returned = unsafe {
                    if upper {
                        crate::ztanimal::UPPER_BOUND_0X4FE532.hooked()(set, slot.cast(), (&raw const key).cast())
                    } else {
                        crate::ztanimal::LOWER_BOUND_0X4FE4F5.hooked()(set, slot.cast(), &key)
                    }
                };
                (out, returned == slot.cast())
            };
            let lower = (real::set_lower_bound(set_object(), animal.0), animal_set_lower_bound(set_object(), animal.0), hooked(false));
            let upper = (real::set_upper_bound(set_object(), animal.0), animal_set_upper_bound(set_object(), animal.0), hooked(true));
            for (which, (from_real, port, through_hook)) in [("lower_bound", lower), ("upper_bound", upper)] {
                if from_real != (port, true) || through_hook != (port, true) {
                    failures.push(format!("{which} of {:#x} (filled {filled}): real {from_real:x?} port {port:#x} hooked {through_hook:x?}", animal.0));
                }
                found += u32::from(port != head);
            }
        }
    }
    members.iter().for_each(|&animal| erase(animal));
    if found == 0 {
        failures.push("no bound was a node of the set".to_string());
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMAL_ADD_REMOVE_LIVE`: one live animal is taken off the map by the real body, put back by each pole, then taken
/// off by each pole (with the flag clear and set) and put back by the real body. The set, the escaped list, the animal's
/// own bytes and the tile bytes `addToMap` edits agree between real, port and hooked.
pub(crate) fn run_ztanimal_add_remove_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_ADD_REMOVE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(&animal_address) = live_animals().first() else {
        failures.push("the live world holds no animal".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let animal = ZTAnimal(animal_address);
    let tile = unsafe { GET_TILE.vanilla()(animal.0 as *const u32) } as u32;
    if tile == 0 {
        failures.push("the live animal has no tile".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let snapshot = |len_before: u32| -> (Observed, Vec<u8>, Vec<u8>) {
        (
            observe(animal, len_before),
            (0x288u32..0x3b8).filter(|o| !(0x26c..0x290).contains(o) && !(0x384..0x390).contains(o)).map(|o| get_from_memory::<u8>(animal.0 + o)).collect(),
            (0x80u32..0x88).map(|o| get_from_memory::<u8>(tile + o)).collect(),
        )
    };
    // A first add and remove changes some of the animal's fields, so one runs before the poles are compared.
    real::remove_from_map(animal.0, true);
    real::add_to_map(animal.0);
    real::remove_from_map(animal.0, false);
    real::add_to_map(animal.0);
    for flag in [false, true] {
        let mut outcomes = Vec::new();
        for pole in 0..3usize {
            real::remove_from_map(animal.0, true);
            let len_before = set_len();
            match pole {
                0 => {
                    real::add_to_map(animal.0);
                }
                1 => {
                    animal.add_to_map();
                }
                _ => {
                    unsafe { ADD_TO_MAP.hooked()(animal.0 as *const u32) };
                }
            }
            let added = snapshot(len_before);
            let len_before = set_len();
            match pole {
                0 => real::remove_from_map(animal.0, flag),
                1 => animal.remove_from_map(flag),
                _ => unsafe { REMOVE_FROM_MAP.hooked()(animal.0 as *const u32, flag) },
            }
            let removed = snapshot(len_before);
            real::add_to_map(animal.0);
            outcomes.push((added, removed));
        }
        // The real body must have put the animal in the set and taken it out again, or the comparison is empty.
        let ((added_state, _, _), (removed_state, _, _)) = (&outcomes[0].0, &outcomes[0].1);
        let animal_excluded = get_from_memory::<u8>(animal.0 + 0x142) != 0 || get_from_memory::<u8>(animal.0 + 0x143) != 0 || get_from_memory::<u8>(animal.0 + 0x3a6) != 0;
        if !animal_excluded && (added_state.0.is_none() || removed_state.0.is_some()) {
            failures.push(format!("flag {flag}: added rank {:?}, removed rank {:?}", added_state.0, removed_state.0));
        }
        if outcomes[0] != outcomes[1] || outcomes[0] != outcomes[2] {
            failures.push(format!("flag {flag}: real {:?}, port {:?}, hooked {:?}", outcomes[0], outcomes[1], outcomes[2]));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMAL_SET_INSERT_LIVE`: the set's `insert` over private sets, one per pole, fed the same animals in several
/// orders with repeats. Real, port and hooked answer the same `{node key, inserted}` pairs and build the same tree.
pub(crate) fn run_ztanimal_set_insert_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_SET_INSERT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let types = live_animal_types(2);
    if types.is_empty() {
        return finish_test(test_name, vec!["the live world holds no animal type".to_string()], failure_log);
    }
    let animals: Vec<ZTAnimal> = (0..24)
        .map(|index| {
            let animal = build_animal(types[index % types.len()]);
            let text = VanillaString::new(["Mm", "Aardvark", "Zed", "Nn", "Bb", "Yy", "Kit"][index % 7]);
            animal.set_name(text.as_ptr() as u32);
            animal
        })
        .collect();
    let (mut inserted, mut refused) = (0u32, 0u32);
    for (stride, start) in [(1usize, 0usize), (5, 3), (23, 23), (7, 11)] {
        let mut outcomes = Vec::new();
        for pole in 0..3 {
            let head = crate::vanilla_pool::allocate_small(SET_NODE_SIZE);
            save_to_memory(head, 0u8);
            save_to_memory(head + 4, 0u32);
            save_to_memory(head + 8, head);
            save_to_memory(head + 0xc, head);
            let set = [head, 0u32];
            let set_address = set.as_ptr() as u32;
            let mut answers = Vec::new();
            for step in 0..animals.len() * 2 {
                let key = animals[(start + step * stride) % animals.len()].0;
                let (node, was_inserted) = match pole {
                    0 => {
                        let (out, returned) = real::set_insert(set_address, key);
                        assert!(returned);
                        (out[0], out[1] & 0xff != 0)
                    }
                    1 => {
                        let mut out = [0u32; 2];
                        animal_set_insert(set_address, out.as_mut_ptr() as u32, key);
                        (out[0], out[1] & 0xff != 0)
                    }
                    _ => {
                        let mut out = [0u32; 2];
                        unsafe { INSERT_UNIQUE_0X453BCC.hooked()(set_address as *const u32, out.as_mut_ptr() as *const i8, &key as *const u32 as *const c_void) };
                        (out[0], out[1] & 0xff != 0)
                    }
                };
                inserted += u32::from(was_inserted);
                refused += u32::from(!was_inserted);
                answers.push((get_from_memory::<u32>(node + 0x10), was_inserted));
            }
            if let Err(error) = rb_validate(set_address) {
                failures.push(format!("pole {pole} stride {stride}: {error}"));
            }
            let shape: Vec<(u32, u8, u32)> = walk_nodes(head)
                .map(|node| {
                    let parent: u32 = get_from_memory(node + 4);
                    (get_from_memory(node + 0x10), get_from_memory(node), if parent == head { 0 } else { get_from_memory(parent + 0x10) })
                })
                .collect();
            rb_tree_destroy(set_address, SET_NODE_SIZE);
            outcomes.push((answers, shape));
        }
        if outcomes[0] != outcomes[1] || outcomes[0] != outcomes[2] {
            failures.push(format!("stride {stride} from {start}: real {:x?}, port {:x?}, hooked {:x?}", outcomes[0].1, outcomes[1].1, outcomes[2].1));
        }
    }
    if inserted == 0 || refused == 0 {
        failures.push(format!("the cases did not answer both ways: inserted {inserted}, refused {refused}"));
    }
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// `ZTANIMAL_SET_ERASE_RANGE_LIVE`: the set's `erase(first, last)` over private sets, for ranges of sets of several
/// sizes. Real, port and hooked leave the same tree, size and freelist.
pub(crate) fn run_ztanimal_set_erase_range_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTANIMAL_SET_ERASE_RANGE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    prime(SET_NODE_SIZE);
    let (mut cases, mut whole, mut partial) = (0u32, 0u32, 0u32);
    for count in [0u32, 1, 2, 3, 7, 12, 25] {
        let step = if count > 12 { 3 } else { 1 };
        for first in (0..=count).step_by(step) {
            for last in (first..count).step_by(step).chain(std::iter::once(count)) {
                let label = format!("erase {first}..{last} of {count}");
                let invalid = std::cell::RefCell::new(None);
                compare_poles(&mut failures, &label, SET_NODE_SIZE, |pole| {
                    let head = crate::vanilla_pool::allocate_small(SET_NODE_SIZE);
                    save_to_memory(head, 0u8);
                    save_to_memory(head + 4, 0u32);
                    save_to_memory(head + 8, head);
                    save_to_memory(head + 0xc, head);
                    let mut set = [head, 0u32];
                    let set_address = set.as_mut_ptr() as u32;
                    for index in 0..count {
                        rb_set_insert(set_address, (index * 11) % count + 1);
                    }
                    let nodes: Vec<u32> = walk_nodes(head).collect();
                    let at = |index: u32| nodes.get(index as usize).copied().unwrap_or(head);
                    let (from, to) = (at(first), at(last));
                    match pole {
                        Pole::Vanilla => real::set_erase_range(set_address, from, to),
                        Pole::Port => rb_erase_range(set_address, from, to, SET_NODE_SIZE),
                        Pole::Hooked => unsafe { ERASE_RANGE_0X4FE4AF.hooked()(set_address as *const u32, from as i32, to as i32) },
                    }
                    if let Err(error) = rb_validate(set_address) {
                        *invalid.borrow_mut() = Some(error);
                    }
                    let mut log = vec![vec![get_from_memory(set_address + 4), get_from_memory(head + 4), get_from_memory(head + 8), get_from_memory(head + 0xc)]];
                    log.extend(walk_nodes(head).map(|node| {
                        let [parent, left, right, key]: [u32; 4] = get_from_memory(node + 4);
                        vec![node, u32::from(get_from_memory::<u8>(node)), parent, left, right, key]
                    }));
                    log.push(Allocator::dump(SET_NODE_SIZE));
                    rb_tree_destroy(set_address, SET_NODE_SIZE);
                    log
                });
                if let Some(error) = invalid.into_inner() {
                    failures.push(format!("{label}: {error}"));
                }
                cases += 1;
                whole += u32::from(first == 0 && last == count && count != 0);
                partial += u32::from(first < last && last - first < count);
            }
        }
    }
    if whole == 0 || partial == 0 {
        failures.push(format!("the cases did not cover both paths: whole {whole}, partial {partial}"));
    }
    failures.truncate(20);
    finish_test(&format!("{test_name} ({cases} cases)"), failures, failure_log)
}
