//! Live tests for `getAnimRoot` of both type classes and `ZTBuildingType::resolveUserTypes` (`ztscenerytype.rs`). The "real"
//! pole is the pre-detour vanilla body (`ztscenerytype::live_support::*_real`), the "port" pole runs the address through
//! `.hooked()`.
//!
//! - `ZTSCENERYTYPE_ANIM_ROOTS`: both bodies over fixtures with the scenery and the building vtable (so the scenery body's
//!   virtual `getClass` answers both tags), under three fill patterns and subtypes that are null, empty, short and long.
//!   Text, returned pointer and pool freelist change must match vanilla's, and agree with the text worked out from the fixture.
//! - `ZTSCENERYTYPE_RESOLVE_USER_TYPES`: the building type's resolver over fixtures with zero, one and three slots whose name
//!   lists are null, empty, plain ids from `100` up, and names. The slot records' whole image, the ids and the pool freelists
//!   must match vanilla's after the same call; a type that is not a user type must be left untouched.
//! - `ZTSCENERYTYPE_LIVE_ANIM_ROOTS` (live zoo): `getAnimRoot` over every live type whose vtable shares either body.

use openzt_detour::generated::{
    poolalloc::DEALLOCATE as POOL_DEALLOCATE,
    ztbuildingtype::{GET_ANIM_ROOT as BUILDING_GET_ANIM_ROOT, RESOLVE_USER_TYPES as BUILDING_RESOLVE_USER_TYPES},
    ztscenerytype::GET_ANIM_ROOT as SCENERY_GET_ANIM_ROOT,
};

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_lookup::OutString;
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype::{live_types, shares, Kind, TypeFixture, FILLS, NAME_ID, PLAIN_NAME_ID, USER_TYPE_NAME_ID};
use super::ztunittype::pool_delta;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::object_bytes;
use crate::ztscenerytype::live_support::{building_real, scenery_real};

const SUBTYPE: u32 = 0xa4;
const VTABLE_GET_ANIM_ROOT: u32 = 0x28;
const SCENERY_GET_ANIM_ROOT_RVA: u32 = 0xf45e2;
const BUILDING_GET_ANIM_ROOT_RVA: u32 = 0xf43ca;

const SLOTS: u32 = 0x1ac;
const SLOT_SIZE: u32 = 0x88;
const SLOT_USER_TYPE_IDS: u32 = 0x18;
const SLOT_USER_TYPE_NAMES: u32 = 0x40;
/// Words of a slot record that stay as the fixture left them; the ids vector (`0x18..0x24`) starts empty.
const RECORD_MARKER_BASE: u32 = 0x1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Body {
    Scenery,
    Building,
}

fn call_real(body: Body, this: u32, out: u32) -> u32 {
    match body {
        Body::Scenery => scenery_real::get_anim_root(this, out),
        Body::Building => building_real::get_anim_root(this, out),
    }
}

fn call_port(body: Body, this: u32, out: u32) -> u32 {
    unsafe {
        match body {
            Body::Scenery => SCENERY_GET_ANIM_ROOT.hooked()(this as *const u32, out as *const std::ffi::c_void) as u32,
            Body::Building => BUILDING_GET_ANIM_ROOT.hooked()(this as *const u32, out) as u32,
        }
    }
}

/// A subtype string for a fixture: the buffer that backs it, and the `{begin, end, capacity}` words.
fn subtype_words(text: Option<&str>, owned: &mut Vec<Box<[u8]>>) -> [u32; 3] {
    let Some(text) = text else {
        return [0, 0, 0];
    };
    let buffer: Box<[u8]> = [text.as_bytes(), &[0u8]].concat().into_boxed_slice();
    let begin = buffer.as_ptr() as u32;
    owned.push(buffer);
    [begin, begin + text.len() as u32, begin + text.len() as u32 + 1]
}

/// The text `getAnimRoot` should produce for `body` on a fixture of `kind`.
fn expected_root(body: Body, kind: Kind, subtype: Option<&str>) -> Vec<u8> {
    let mut root = match body {
        Body::Building => b"objects/".to_vec(),
        Body::Scenery => [object_bytes(kind.tag()), b"/".to_vec()].concat(),
    };
    if let Some(subtype) = subtype.filter(|subtype| !subtype.is_empty()) {
        root.extend_from_slice(subtype.as_bytes());
        root.push(b'/');
    }
    root
}

/// `ZTSCENERYTYPE_ANIM_ROOTS`
pub(crate) fn run_ztscenerytype_anim_roots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_ANIM_ROOTS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let long = "a_rather_long_subtype_name_that_needs_its_own_buffer_and_then_some_0123456789";
    let subtypes: [Option<&str>; 6] = [None, Some(""), Some("f"), Some("male"), Some("a/b"), Some(long)];
    let mut cases = 0u32;
    for fixture_kind in [Kind::Scenery, Kind::Building] {
        for fill in FILLS {
            for subtype in subtypes {
                let mut backing: Vec<Box<[u8]>> = Vec::new();
                let mut fixture = TypeFixture::new(fixture_kind, fill);
                let [begin, end, capacity] = subtype_words(subtype, &mut backing);
                fixture.set_word(SUBTYPE, begin);
                fixture.set_word(SUBTYPE + 4, end);
                fixture.set_word(SUBTYPE + 8, capacity);
                let this = fixture.address();
                for body in [Body::Scenery, Body::Building] {
                    let label = format!("fixture={fixture_kind:?} fill={fill:#x} subtype={subtype:?} body={body:?}");
                    let (mut real, mut port) = (OutString::new(), OutString::new());
                    let (real_out, port_out) = (real.address(), port.address());
                    // Vanilla writes the out string without reading it first.
                    for word_index in 0..3 {
                        save_to_memory::<u32>(real_out + word_index * 4, 0xdddd_dddd);
                        save_to_memory::<u32>(port_out + word_index * 4, 0xdddd_dddd);
                    }
                    let before = pool_lengths();
                    let real_returned = call_real(body, this, real_out);
                    let middle = pool_lengths();
                    let port_returned = call_port(body, this, port_out);
                    let after = pool_lengths();
                    expect(&mut failures, &format!("{label}: real returns out"), real_returned, real_out);
                    expect(&mut failures, &format!("{label}: port returns out"), port_returned, port_out);
                    let expected = expected_root(body, fixture_kind, subtype);
                    expect(&mut failures, &format!("{label}: real text"), real.bytes(), expected.clone());
                    expect(&mut failures, &format!("{label}: port text"), port.bytes(), expected);
                    expect(&mut failures, &format!("{label}: pool freelist change"), pool_delta(&middle, &after), pool_delta(&before, &middle));
                    expect(&mut failures, &format!("{label}: guard intact"), fixture.guard_intact(), true);
                    cases += 1;
                }
            }
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cases={cases}"));
    finish_test(test_name, failures, failure_log)
}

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

/// One slot's name list: `None` is a null pointer.
type SlotNames = Option<Vec<&'static str>>;

struct ResolveFixture {
    fixture: TypeFixture,
    lists: Vec<Option<StringList>>,
    records: Box<[u32]>,
}

/// A building fixture of the given user-ness whose slot vector holds one record per entry of `slots`.
fn build_resolve_fixture(user: bool, slots: &[SlotNames]) -> ResolveFixture {
    let mut fixture = TypeFixture::new(Kind::Building, 0);
    fixture.set_word(NAME_ID, if user { USER_TYPE_NAME_ID } else { PLAIN_NAME_ID });
    let lists: Vec<Option<StringList>> = slots.iter().map(|names| names.as_ref().map(|texts| StringList::new(texts))).collect();
    let words_per_record = (SLOT_SIZE / 4) as usize;
    let mut records = vec![0u32; words_per_record * slots.len().max(1)].into_boxed_slice();
    for (index, list) in lists.iter().enumerate() {
        let record = &mut records[index * words_per_record..(index + 1) * words_per_record];
        for (word_index, slot) in record.iter_mut().enumerate() {
            *slot = RECORD_MARKER_BASE + index as u32 * 0x100 + word_index as u32;
        }
        record[(SLOT_USER_TYPE_IDS / 4) as usize..(SLOT_USER_TYPE_IDS / 4) as usize + 3].fill(0);
        record[(SLOT_USER_TYPE_NAMES / 4) as usize] = list.as_ref().map_or(0, StringList::address);
    }
    let begin = records.as_ptr() as u32;
    fixture.set_word(SLOTS, begin);
    fixture.set_word(SLOTS + 4, begin + slots.len() as u32 * SLOT_SIZE);
    fixture.set_word(SLOTS + 8, begin + slots.len().max(1) as u32 * SLOT_SIZE);
    ResolveFixture { fixture, lists, records }
}

impl ResolveFixture {
    fn address(&self) -> u32 {
        self.fixture.address()
    }

    fn record(&self, index: usize) -> u32 {
        self.records.as_ptr() as u32 + index as u32 * SLOT_SIZE
    }

    /// Every slot's id vector contents, and the slot records' words as they are now.
    fn outcome(&self) -> (Vec<Vec<i32>>, Vec<u32>) {
        let ids = (0..self.lists.len())
            .map(|index| {
                let vector = self.record(index) + SLOT_USER_TYPE_IDS;
                let (begin, end): (u32, u32) = (get_from_memory(vector), get_from_memory(vector + 4));
                if begin == 0 {
                    Vec::new()
                } else {
                    (begin..end).step_by(4).map(get_from_memory::<i32>).collect()
                }
            })
            .collect();
        let words = self.records.iter().map(|word| unsafe { std::ptr::read_volatile(word) }).collect();
        (ids, words)
    }

    /// Returns the id vectors vanilla's resolver allocated to the pool.
    fn release_ids(&self) {
        for index in 0..self.lists.len() {
            let vector = self.record(index) + SLOT_USER_TYPE_IDS;
            let begin: u32 = get_from_memory(vector);
            if begin != 0 {
                let capacity: u32 = get_from_memory(vector + 8);
                let bytes = (capacity - begin) / 4 * 4;
                unsafe { POOL_DEALLOCATE.original()(begin as *const u32, bytes) };
            }
            for offset in 0..3 {
                save_to_memory::<u32>(vector + offset * 4, 0);
            }
        }
    }
}

fn model_ids(names: &[&str]) -> Option<Vec<i32>> {
    names.iter().map(|name| name.parse::<i32>().ok().filter(|&id| id >= 100)).collect()
}

fn run_resolve(port: bool, this: u32) {
    if port {
        unsafe { BUILDING_RESOLVE_USER_TYPES.hooked()(this as *const u32) };
    } else {
        building_real::resolve_user_types(this);
    }
}

/// `ZTSCENERYTYPE_RESOLVE_USER_TYPES`
pub(crate) fn run_ztscenerytype_resolve_user_types_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_RESOLVE_USER_TYPES";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let scenarios: Vec<(&str, bool, Vec<SlotNames>)> = vec![
        ("no slots", true, vec![]),
        ("one slot, null list", true, vec![None]),
        ("one slot, empty list", true, vec![Some(vec![])]),
        ("one slot, plain ids", true, vec![Some(vec!["150", "2500", "300"])]),
        ("three slots mixed", true, vec![Some(vec!["200"]), None, Some(vec!["1000", "1001"])]),
        ("named ids register in the user-type map", true, vec![Some(vec!["openzt_test_slot_a", "openzt_test_slot_b"]), Some(vec!["400"])]),
        ("not a user type", false, vec![Some(vec!["150"]), Some(vec!["200", "300"])]),
    ];

    let mut compared = 0u32;
    for (label, user, slots) in &scenarios {
        // Names below 100 register in the global user-type map the first time they are converted; a throwaway pass makes
        // both poles see them already registered.
        {
            let fixture = build_resolve_fixture(*user, slots);
            run_resolve(false, fixture.address());
            fixture.release_ids();
        }
        let mut outcomes: Vec<(Vec<Vec<i32>>, Vec<u32>)> = Vec::new();
        let mut deltas: Vec<Vec<i64>> = Vec::new();
        for port in [false, true] {
            let cycle_before = pool_lengths();
            let fixture = build_resolve_fixture(*user, slots);
            let before = pool_lengths();
            let initial = fixture.outcome();
            run_resolve(port, fixture.address());
            let after = pool_lengths();
            deltas.push(pool_delta(&before, &after));
            let outcome = fixture.outcome();

            if *user {
                for (index, names) in slots.iter().enumerate() {
                    let Some(names) = names else { continue };
                    if let Some(ids) = model_ids(names) {
                        expect(&mut failures, &format!("{label}: port={port} slot {index} ids"), outcome.0[index].clone(), ids);
                    }
                }
            } else {
                expect(&mut failures, &format!("{label}: port={port} a non-user type is left untouched"), outcome.clone(), initial);
            }
            expect(&mut failures, &format!("{label}: port={port} guard intact"), fixture.fixture.guard_intact(), true);
            outcomes.push(outcome);
            fixture.release_ids();
            expect(&mut failures, &format!("{label}: port={port} pool freelists balanced"), pool_lengths(), cycle_before);
        }
        expect(&mut failures, &format!("{label}: ids"), outcomes[1].0.clone(), outcomes[0].0.clone());
        expect(&mut failures, &format!("{label}: pool freelist change"), deltas[1].clone(), deltas[0].clone());
        for (index, (real_word, port_word)) in outcomes[0].1.iter().zip(&outcomes[1].1).enumerate() {
            let heap_pointers = crate::reimplementation_tests::tests::load_equivalence::strict_pointer(*real_word) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(*port_word);
            if real_word != port_word && !heap_pointers {
                fail(&mut failures, format!("{label}: record word {index} real={real_word:#x} port={port_word:#x}"));
            }
        }
        compared += 1;
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: scenarios={compared}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYTYPE_LIVE_ANIM_ROOTS`
pub(crate) fn run_ztscenerytype_live_anim_roots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LIVE_ANIM_ROOTS";
    let mut failures: Vec<String> = Vec::new();
    let types = live_types();
    let (mut scenery_roots, mut building_roots, mut virtual_checks) = (0u32, 0u32, 0u32);
    for &entity_type in &types {
        let body = if shares(entity_type, VTABLE_GET_ANIM_ROOT, SCENERY_GET_ANIM_ROOT_RVA) {
            Body::Scenery
        } else if shares(entity_type, VTABLE_GET_ANIM_ROOT, BUILDING_GET_ANIM_ROOT_RVA) {
            Body::Building
        } else {
            continue;
        };
        let label = format!("type {entity_type:#x} {body:?}");
        let (mut real, mut port) = (OutString::new(), OutString::new());
        let (real_out, port_out) = (real.address(), port.address());
        let real_returned = call_real(body, entity_type, real_out);
        let port_returned = call_port(body, entity_type, port_out);
        expect(&mut failures, &format!("{label}: real returns out"), real_returned, real_out);
        expect(&mut failures, &format!("{label}: port returns out"), port_returned, port_out);
        expect(&mut failures, &format!("{label}: text"), port.bytes(), real.bytes());
        if real.bytes().is_empty() {
            fail(&mut failures, format!("{label}: vanilla produced an empty root"));
        }

        // Callers reach it through the slot.
        let (mut slot_out, mut slot_expected) = (OutString::new(), OutString::new());
        let slot_out_address = slot_out.address();
        let through_slot: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { crate::util::virtual_method(entity_type, VTABLE_GET_ANIM_ROOT) };
        unsafe { through_slot(entity_type, slot_out_address) };
        call_real(body, entity_type, slot_expected.address());
        expect(&mut failures, &format!("{label}: through the vtable slot"), slot_out.bytes(), slot_expected.bytes());
        virtual_checks += 1;
        match body {
            Body::Scenery => scenery_roots += 1,
            Body::Building => building_roots += 1,
        }
    }
    if scenery_roots == 0 || building_roots == 0 {
        fail(&mut failures, format!("vacuous run: scenery roots={scenery_roots} building roots={building_roots}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} scenery roots={scenery_roots} building roots={building_roots} slot calls={virtual_checks}", types.len()));
    finish_test(test_name, failures, failure_log)
}
