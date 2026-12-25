//! Live tests for the scenery and building entity-type classes (`ztscenerytype.rs`).
//!
//! - `ZTSCENERYTYPE_DETOURS_ENABLED`: `ztscenerytype::init()` ran from `reimplementation_tests::init()`, and every detour of
//!   the detour modules is enabled.
//! - `ZTSCENERYTYPE_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` of both classes over fixtures with the scenery and the
//!   building vtable, real vanilla against the port and against the answer worked out from the hierarchy. Each body is also
//!   run on the other class's fixture, which reaches the virtual `getClass` branch.
//! - `ZTSCENERYTYPE_ACCESSORS`: `getHelpID`, `getSwims`, `getOnlySwims`, `getNumThoughts` and `getRandomThought` over fixtures
//!   with a grid of field values, a thought vector of every length from none to four, and a user type; `getRandomThought`
//!   also compares the game RNG state it leaves.
//! - `ZTSCENERYTYPE_WALKABLE_BY`: `isWalkableBy` over every combination of the flag bytes it reads, with an animal entity, a
//!   non-animal entity and no entity.
//! - `ZTSCENERYTYPE_LIVE_TYPES` (live zoo): every accessor, the class slots, `isZooGate` and `getSoundRoot` over every live
//!   type that shares the address, and `isWalkableBy` over live entities.
//! - `ZTSCENERYTYPE_SLOT_QUERIES`: the six building slot queries over a building fixture with slot records of every shape
//!   (entrances or none, draw positions or none, exit on water or not), every index around the slot count and the extremes.
//! - `ZTSCENERYTYPE_LIVE_SLOT_QUERIES` (live zoo): the same checks over every live building type.
//! - `ZTSCENERYTYPE_UPGRADES`: `getUpgrade` over a building fixture with upgrade lists of length 0-5, every index around the
//!   length and the extremes, against the node addresses worked out from the list.
//! - `ZTSCENERYTYPE_LIVE_UPGRADES` (live zoo): the same over the real upgrade list of every live building type.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::mem::{offset_of, size_of};

use openzt_detour::generated::{
    ztbuildingtype::{
        GET_CLASS as BUILDING_GET_CLASS, GET_SLOT_DRAW_LOC, GET_SLOT_ENTRANCES, GET_SLOT_EXIT, GET_SLOT_IS_EXIT_ON_WATER, GET_SLOT_LOC, GET_SLOT_ORDERING, GET_UPGRADE,
        IS_CAST_CLASS as BUILDING_IS_CAST_CLASS, IS_CLASS as BUILDING_IS_CLASS,
    },
    ztscenerytype::{
        GET_CLASS, GET_HELP_ID, GET_NUM_THOUGHTS, GET_ONLY_SWIMS, GET_RANDOM_THOUGHT, GET_SOUND_ROOT, GET_SWIMS, IS_CAST_CLASS, IS_CLASS, IS_WALKABLE_BY, IS_ZOO_GATE,
    },
};

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{BFEntityType, ZTBuildingSlotType, ZTBuildingType, ZTSceneryType};
use crate::pool_vec::PoolVec;
use crate::bfunit::bfunit_offsets::MOVE_MODE;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztanimaltype::class_tag as animal_class_tag;
use crate::ztscenerytype::live_support::{building_real, detour_status, initialised, scenery_real, shared_real, slot_real, upgrade_real};
use crate::ztscenerytype::{building_class_tag, scenery_class_tag};
use crate::ztunittype::live_support::{build_standalone_unit_type, destroy_standalone_unit_type, UnitTypeKind};

use super::bfentity::warm_pool;
use super::bfentitytype_lifecycle::word;
use super::bfentitytype_lookup::OutString;
use super::bfunittype::string_object;
use super::ztanimaltype::{expect, fail};

const SCENERY_VTABLE_RVA: u32 = 0x0023_03f4;
const BUILDING_VTABLE_RVA: u32 = 0x0023_07e4;
const SCENERY_EXTENT: u32 = 0x168;
const BUILDING_EXTENT: u32 = 0x254;
const GAME_RNG_RVA: u32 = 0x0023_8060;
const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;

const VTABLE_GET_HELP_ID: u32 = 0x08;
const VTABLE_GET_SOUND_ROOT: u32 = 0x2c;
const VTABLE_IS_WALKABLE_BY: u32 = 0x40;
const VTABLE_GET_SWIMS: u32 = 0x44;
const VTABLE_GET_ONLY_SWIMS: u32 = 0x48;
const VTABLE_GET_NUM_THOUGHTS: u32 = 0x50;
const VTABLE_GET_RANDOM_THOUGHT: u32 = 0x54;

const VTABLE_GET_PURCHASE_COST: u32 = 0xa4;
const GET_PURCHASE_COST_RVA: u32 = 0xfbb6;
/// The type classes whose vtable holds `getPurchaseCost`.
const PURCHASE_COST_CLASSES: usize = 8;
const GET_HELP_ID_RVA: u32 = 0xe9e89;
const GET_SOUND_ROOT_RVA: u32 = 0xa9409;
const IS_WALKABLE_BY_RVA: u32 = 0x14810;
const GET_SWIMS_RVA: u32 = 0xf84cd;
const GET_ONLY_SWIMS_RVA: u32 = 0xf84bb;
const GET_NUM_THOUGHTS_RVA: u32 = 0xa84d0;
const GET_RANDOM_THOUGHT_RVA: u32 = 0xa8481;

const UPGRADES: u32 = offset_of!(ZTBuildingType, upgrades) as u32;
/// A list node is `{next, prev, payload...}`; the payload is `0x1c` bytes.
const UPGRADE_NODE_WORDS: usize = 9;
const UPGRADE_NODE_PAYLOAD: u32 = 8;
const SLOTS: u32 = offset_of!(ZTBuildingType, slots) as u32;
const SLOT_POSITION: u32 = offset_of!(ZTBuildingSlotType, position) as u32;
const SLOT_ENTRANCES: u32 = offset_of!(ZTBuildingSlotType, entrances) as u32;
const SLOT_EXIT: u32 = offset_of!(ZTBuildingSlotType, exit_position) as u32;
const SLOT_EXIT_ON_WATER: u32 = offset_of!(ZTBuildingSlotType, exit_on_water) as u32;
const SLOT_DRAW_POSITIONS: u32 = offset_of!(ZTBuildingSlotType, draw_positions) as u32;
const SLOT_DRAW_ORDERS: u32 = offset_of!(ZTBuildingSlotType, draw_orders) as u32;
const SLOT_SIZE: u32 = size_of::<ZTBuildingSlotType>() as u32;


const HELP_ID: u32 = offset_of!(ZTSceneryType, help_id) as u32;
pub(super) const NAME_ID: u32 = offset_of!(ZTSceneryType, name_id) as u32;
const SWIMS: u32 = offset_of!(ZTSceneryType, swims) as u32;
const ONLY_SWIMS: u32 = offset_of!(ZTSceneryType, only_swims) as u32;
const USED_THOUGHTS: u32 = offset_of!(ZTSceneryType, used_thoughts) as u32;
const USER_DATA: u32 = offset_of!(BFEntityType, user_data) as u32;
const WALKABLE: u32 = offset_of!(BFEntityType, walkable) as u32;
const WALKABLE_BY_TALL: u32 = offset_of!(BFEntityType, walkable_by_tall) as u32;
const IS_TALL: u32 = offset_of!(BFEntityType, is_tall) as u32;
const RUBBLEABLE: u32 = offset_of!(BFEntityType, rubbleable) as u32;
const ANIMAL_BLOCKED_BYTE: u32 = 0x3b0;

/// An id the type's own `getNameID` reports that `BFEntityType::isUserTypeID` accepts.
pub(super) const USER_TYPE_NAME_ID: u32 = 19001;
pub(super) const PLAIN_NAME_ID: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Scenery,
    Building,
}

impl Kind {
    pub(super) fn vtable_rva(self) -> u32 {
        match self {
            Kind::Scenery => SCENERY_VTABLE_RVA,
            Kind::Building => BUILDING_VTABLE_RVA,
        }
    }

    pub(super) fn extent(self) -> u32 {
        match self {
            Kind::Scenery => SCENERY_EXTENT,
            Kind::Building => BUILDING_EXTENT,
        }
    }

    pub(super) fn tag(self) -> u32 {
        match self {
            Kind::Scenery => scenery_class_tag(),
            Kind::Building => building_class_tag(),
        }
    }
}

/// A type of `kind` over Rust-owned memory: the class's vtable, every other word of its extent set to `fill`, guard words
/// past the extent, and no constructor run. Buffers the fields point at are kept alive in `owned`.
pub(super) struct TypeFixture {
    pub(super) kind: Kind,
    words: Box<[u32]>,
    pub(super) owned: Vec<Box<[u32]>>,
}

impl TypeFixture {
    pub(super) fn new(kind: Kind, fill: u32) -> Self {
        let extent_words = kind.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        words[0] = get_module_base("zoo.exe") as u32 + kind.vtable_rva();
        Self { kind, words: words.into_boxed_slice(), owned: Vec::new() }
    }

    pub(super) fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    pub(super) fn guard_intact(&self) -> bool {
        self.words[self.kind.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }

    pub(super) fn set_word(&mut self, offset: u32, value: u32) {
        save_to_memory(self.address() + offset, value);
    }

    fn set_byte(&mut self, offset: u32, value: u8) {
        save_to_memory(self.address() + offset, value);
    }

    /// Keeps `ids` alive and returns the `{begin, end, capacity}` words of a vector over them.
    fn vector_over(&mut self, ids: &[u32]) -> [u32; 3] {
        let buffer: Box<[u32]> = ids.to_vec().into_boxed_slice();
        let begin = buffer.as_ptr() as u32;
        let end = begin + 4 * ids.len() as u32;
        self.owned.push(buffer);
        [begin, end, end]
    }

    /// Keeps a buffer of positions alive and returns its `(begin, end)`; an empty list is an unallocated vector.
    fn positions_over(&mut self, positions: &[[u32; 3]]) -> (u32, u32) {
        if positions.is_empty() {
            return (0, 0);
        }
        let buffer: Box<[u32]> = positions.iter().flatten().copied().collect::<Vec<u32>>().into_boxed_slice();
        let begin = buffer.as_ptr() as u32;
        self.owned.push(buffer);
        (begin, begin + positions.len() as u32 * 12)
    }

    /// Replaces the building type's slot vector with records built from `specs`. Every field the queries do not read holds
    /// a distinct marker word.
    fn set_slots(&mut self, specs: &[SlotSpec]) {
        let words_per_record = size_of::<ZTBuildingSlotType>() / 4;
        let mut records = vec![0u32; words_per_record * specs.len().max(1)].into_boxed_slice();
        for (index, spec) in specs.iter().enumerate() {
            let record = &mut records[index * words_per_record..(index + 1) * words_per_record];
            for (word, slot) in record.iter_mut().enumerate() {
                *slot = 0x5100_0000 + (index as u32) * 0x100 + word as u32;
            }
            let (entrances_begin, entrances_end) = self.positions_over(&spec.entrances);
            let (draw_begin, draw_end) = spec.draw.as_ref().map_or((0, 0), |draw| self.positions_over(draw));
            let words = |offset: u32| (offset / 4) as usize;
            record[words(SLOT_POSITION)..words(SLOT_POSITION) + 3].copy_from_slice(&spec.position);
            record[words(SLOT_EXIT)..words(SLOT_EXIT) + 3].copy_from_slice(&spec.exit);
            record[words(SLOT_ENTRANCES)..words(SLOT_ENTRANCES) + 3].copy_from_slice(&[entrances_begin, entrances_end, entrances_end]);
            record[words(SLOT_DRAW_POSITIONS)..words(SLOT_DRAW_POSITIONS) + 3].copy_from_slice(&[draw_begin, draw_end, draw_end]);
            let flags_word = &mut record[words(SLOT_EXIT_ON_WATER)];
            *flags_word = (*flags_word & !0xff) | spec.exit_on_water as u32;
        }
        let begin = records.as_ptr() as u32;
        self.owned.push(records);
        self.set_word(SLOTS, begin);
        self.set_word(SLOTS + 4, begin + specs.len() as u32 * size_of::<ZTBuildingSlotType>() as u32);
        self.set_word(SLOTS + 8, begin + specs.len().max(1) as u32 * size_of::<ZTBuildingSlotType>() as u32);
    }

    /// Replaces the building type's upgrade list with a circular list of `count` Rust-owned nodes plus a head node, and returns
    /// the node addresses in list order (not counting the head). Every payload word holds a marker.
    fn set_upgrades(&mut self, count: usize) -> Vec<u32> {
        let first_owned = self.owned.len();
        for node in 0..=count as u32 {
            let mut words = vec![0u32; UPGRADE_NODE_WORDS];
            for (word, slot) in words.iter_mut().enumerate().skip(2) {
                *slot = 0x7700_0000 + node * 0x100 + word as u32;
            }
            self.owned.push(words.into_boxed_slice());
        }
        let addresses: Vec<u32> = self.owned[first_owned..].iter().map(|node| node.as_ptr() as u32).collect();
        for (position, &address) in addresses.iter().enumerate() {
            save_to_memory(address, addresses[(position + 1) % addresses.len()]);
            save_to_memory(address + 4, addresses[(position + addresses.len() - 1) % addresses.len()]);
        }
        self.set_word(UPGRADES, addresses[0]);
        addresses[1..].to_vec()
    }

    fn set_plain_thoughts(&mut self, ids: &[u32]) {
        let [begin, end, capacity] = self.vector_over(ids);
        self.set_word(USED_THOUGHTS, begin);
        self.set_word(USED_THOUGHTS + 4, end);
        self.set_word(USED_THOUGHTS + 8, capacity);
        self.set_word(NAME_ID, PLAIN_NAME_ID);
    }

    /// A user type: its user-data block's first word points at the vector, and `getNameID` is in the user range. The type's own
    /// `used_thoughts` vector is left holding a different length, so a port that read it instead of the block fails.
    fn set_user_thoughts(&mut self, ids: &[u32], decoy: &[u32]) {
        let vector_words = self.vector_over(ids);
        let vector: Box<[u32]> = vector_words.to_vec().into_boxed_slice();
        let vector_address = vector.as_ptr() as u32;
        self.owned.push(vector);
        let block: Box<[u32]> = vec![vector_address, 0, 0, 0, 0].into_boxed_slice();
        let block_address = block.as_ptr() as u32;
        self.owned.push(block);
        self.set_word(USER_DATA, block_address);
        self.set_word(NAME_ID, USER_TYPE_NAME_ID);
        let [begin, end, capacity] = self.vector_over(decoy);
        self.set_word(USED_THOUGHTS, begin);
        self.set_word(USED_THOUGHTS + 4, end);
        self.set_word(USED_THOUGHTS + 8, capacity);
    }
}

fn rng_address() -> u32 {
    get_module_base("zoo.exe") as u32 + GAME_RNG_RVA
}

fn rng() -> u32 {
    get_from_memory(rng_address())
}

fn set_rng(value: u32) {
    save_to_memory(rng_address(), value);
}

pub(super) const FILLS: [u32; 2] = [0x0000_0000, 0xa5a5_a5a5];

/// `ZTSCENERYTYPE_DETOURS_ENABLED`
pub(crate) fn run_ztscenerytype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("ztscenerytype::init() was not called".to_string());
    }
    let status = detour_status();
    if status.len() != 40 {
        failures.push(format!("expected 40 detours, found {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    finish_test(test_name, failures, failure_log)
}

/// Name probes for `isClass`: the three tag texts and near misses of the scenery tag.
fn name_probes() -> Vec<(String, Vec<u8>, u32)> {
    let own = object_bytes(scenery_class_tag());
    let mut probes: Vec<(String, Vec<u8>)> = vec![
        ("scenery tag text".to_string(), own.clone()),
        ("building tag text".to_string(), object_bytes(building_class_tag())),
        ("animal tag text".to_string(), object_bytes(animal_class_tag())),
        ("empty".to_string(), Vec::new()),
        ("unrelated".to_string(), b"x".to_vec()),
    ];
    let mut longer = own.clone();
    longer.push(b'x');
    let mut shorter = own.clone();
    shorter.pop();
    let mut altered = own;
    if let Some(last) = altered.last_mut() {
        *last ^= 1;
    }
    probes.push(("scenery tag plus a byte".to_string(), longer));
    probes.push(("scenery tag minus a byte".to_string(), shorter));
    probes.push(("scenery tag with the last byte changed".to_string(), altered));
    probes
        .into_iter()
        .map(|(label, text)| {
            let object = string_object(&text);
            (label, text, object)
        })
        .collect()
}

/// Tag objects, a copy of the scenery tag's content, null and garbage, for `isCastClass`.
fn cast_probes() -> Vec<(String, u32)> {
    vec![
        ("scenery tag object".to_string(), scenery_class_tag()),
        ("building tag object".to_string(), building_class_tag()),
        ("animal tag object".to_string(), animal_class_tag()),
        ("copy of scenery tag".to_string(), string_object(&object_bytes(scenery_class_tag()))),
        ("null".to_string(), 0),
        ("garbage".to_string(), 0x1234_5678),
    ]
}

/// Compares both classes' three class-tag slots on the type at `this` (a `kind` fixture or a live type of that vtable) between
/// real vanilla and the port, and against the answer the hierarchy gives. Returns the number of true and false answers.
fn probe_class_slots(failures: &mut Vec<String>, label: &str, kind: Kind, this: u32, names: &[(String, Vec<u8>, u32)], casts: &[(String, u32)]) -> (u32, u32) {
    let (mut trues, mut falses) = (0u32, 0u32);
    let pointer = this as *const u32;
    let (scenery_tag, building_tag) = (scenery_class_tag(), building_class_tag());

    expect(failures, &format!("{label} scenery getClass real"), scenery_real::get_class(this), scenery_tag);
    expect(failures, &format!("{label} scenery getClass port"), unsafe { GET_CLASS.hooked()(pointer) } as u32, scenery_tag);
    expect(failures, &format!("{label} building getClass real"), building_real::get_class(this), building_tag);
    expect(failures, &format!("{label} building getClass port"), unsafe { BUILDING_GET_CLASS.hooked()(pointer) } as u32, building_tag);

    // The tag objects each body accepts: its own, the scenery one for the building body, and what the type's own getClass says.
    let scenery_body = [scenery_tag, kind.tag()];
    let building_body = [building_tag, scenery_tag, kind.tag()];
    let texts = |tags: &[u32]| -> Vec<Vec<u8>> { tags.iter().map(|&tag| object_bytes(tag)).collect() };
    let (scenery_texts, building_texts) = (texts(&scenery_body), texts(&building_body));

    for (name_label, text, object) in names {
        for (body, real_answer, port_answer, accepted) in [
            (
                "scenery",
                scenery_real::is_class(this, *object),
                unsafe { IS_CLASS.hooked()(pointer, *object as *const i8) },
                scenery_texts.contains(text),
            ),
            (
                "building",
                building_real::is_class(this, *object),
                unsafe { BUILDING_IS_CLASS.hooked()(pointer, *object as *const i8) },
                building_texts.contains(text),
            ),
        ] {
            expect(failures, &format!("{label} {body} isClass({name_label}) real"), real_answer, accepted as u32);
            expect(failures, &format!("{label} {body} isClass({name_label}) port"), port_answer, accepted as u32);
            if port_answer == 1 {
                trues += 1;
            } else {
                falses += 1;
            }
        }
    }
    for (cast_label, candidate) in casts {
        for (body, real_answer, port_answer, accepted) in [
            (
                "scenery",
                scenery_real::is_cast_class(this, *candidate),
                unsafe { IS_CAST_CLASS.hooked()(pointer, *candidate as *const i8) },
                scenery_body.contains(candidate),
            ),
            (
                "building",
                building_real::is_cast_class(this, *candidate),
                unsafe { BUILDING_IS_CAST_CLASS.hooked()(pointer, *candidate as *const i8) },
                building_body.contains(candidate),
            ),
        ] {
            expect(failures, &format!("{label} {body} isCastClass({cast_label}) real"), real_answer, accepted as u32);
            expect(failures, &format!("{label} {body} isCastClass({cast_label}) port"), port_answer, accepted as u32);
            if port_answer == 1 {
                trues += 1;
            } else {
                falses += 1;
            }
        }
    }
    (trues, falses)
}

/// `ZTSCENERYTYPE_CLASS_SLOTS`
pub(crate) fn run_ztscenerytype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let (mut trues, mut falses) = (0u32, 0u32);
    for kind in [Kind::Scenery, Kind::Building] {
        for fill in FILLS {
            let fixture = TypeFixture::new(kind, fill);
            let (class_trues, class_falses) = probe_class_slots(&mut failures, &format!("{kind:?} fill={fill:#x}"), kind, fixture.address(), &names, &casts);
            trues += class_trues;
            falses += class_falses;
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} guard intact"), fixture.guard_intact(), true);
        }
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: true answers={trues} false answers={falses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}

/// The four accessors that read one field, real against port and against the field.
fn check_field_getters(failures: &mut Vec<String>, label: &str, this: u32) {
    let pointer = this as *const u32;
    let help_id: u32 = get_from_memory(this + HELP_ID);
    expect(failures, &format!("{label} getHelpID real"), scenery_real::get_help_id(this), help_id);
    expect(failures, &format!("{label} getHelpID port"), unsafe { GET_HELP_ID.hooked()(pointer) }, help_id);
    let (swims, only_swims): (u8, u8) = (get_from_memory(this + SWIMS), get_from_memory(this + ONLY_SWIMS));
    expect(failures, &format!("{label} getSwims real"), shared_real::get_swims(this), swims);
    expect(failures, &format!("{label} getSwims port"), unsafe { GET_SWIMS.hooked()(pointer as *const std::ffi::c_void) }, swims);
    expect(failures, &format!("{label} getOnlySwims real"), shared_real::get_only_swims(this), only_swims);
    expect(failures, &format!("{label} getOnlySwims port"), unsafe { GET_ONLY_SWIMS.hooked()(pointer as *const std::ffi::c_void) }, only_swims);
}

/// `getNumThoughts` and `getRandomThought` on `this`, real against port, including the RNG state each leaves. Returns the
/// number of seeds that drew a thought.
fn check_thoughts(failures: &mut Vec<String>, label: &str, this: u32, expected_count: i32) -> u32 {
    let pointer = this as *const u32;
    let mut draws = 0u32;
    expect(failures, &format!("{label} getNumThoughts real"), scenery_real::get_num_thoughts(this), expected_count);
    expect(failures, &format!("{label} getNumThoughts port"), unsafe { GET_NUM_THOUGHTS.hooked()(pointer) }, expected_count);
    let saved = rng();
    for seed in [0u32, 1, 0x0012_3456, 0x1234_5678, 0xdead_beef, 0xffff_ffff] {
        set_rng(seed);
        let real_answer = scenery_real::get_random_thought(this);
        let real_rng = rng();
        set_rng(seed);
        let port_answer = unsafe { GET_RANDOM_THOUGHT.hooked()(pointer) };
        let port_rng = rng();
        expect(failures, &format!("{label} seed={seed:#x} getRandomThought"), port_answer, real_answer);
        expect(failures, &format!("{label} seed={seed:#x} getRandomThought rng state"), port_rng, real_rng);
        if expected_count == 0 {
            expect(failures, &format!("{label} seed={seed:#x} rng untouched without thoughts"), port_rng, seed);
        } else {
            draws += 1;
        }
    }
    set_rng(saved);
    draws
}

/// `ZTSCENERYTYPE_ACCESSORS`
pub(crate) fn run_ztscenerytype_accessors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_ACCESSORS";
    let mut failures: Vec<String> = Vec::new();
    let saved_rng = rng();
    let (mut runs, mut draws, mut distinct_picks) = (0u32, 0u32, std::collections::HashSet::new());
    for kind in [Kind::Scenery, Kind::Building] {
        for fill in FILLS {
            let mut fixture = TypeFixture::new(kind, fill);
            let this = fixture.address();

            for (index, value) in [0u32, 1, 0x1234_5678, 0xffff_ffff, 0x8000_0000].into_iter().enumerate() {
                fixture.set_word(HELP_ID, value);
                fixture.set_byte(SWIMS, (index % 2) as u8 * 0xf1);
                fixture.set_byte(ONLY_SWIMS, ((index + 1) % 3) as u8);
                check_field_getters(&mut failures, &format!("{kind:?} fill={fill:#x} value={value:#x}"), this);
                runs += 1;
            }

            for length in 0..=4usize {
                let ids: Vec<u32> = (0..length as u32).map(|i| 9000 + 7 * i).collect();
                fixture.set_plain_thoughts(&ids);
                let label = format!("{kind:?} fill={fill:#x} thoughts={length}");
                draws += check_thoughts(&mut failures, &label, this, length as i32);
                for seed in 0..40u32 {
                    set_rng(seed.wrapping_mul(0x9e37_79b9));
                    distinct_picks.insert((length, unsafe { GET_RANDOM_THOUGHT.hooked()(this as *const u32) }));
                }
                runs += 1;
            }

            for (length, decoy) in [(0usize, 3usize), (2, 0), (3, 1), (4, 4)] {
                let ids: Vec<u32> = (0..length as u32).map(|i| 11000 + i).collect();
                let decoys: Vec<u32> = (0..decoy as u32).map(|i| 5 + i).collect();
                fixture.set_user_thoughts(&ids, &decoys);
                let label = format!("{kind:?} fill={fill:#x} user thoughts={length} decoy={decoy}");
                draws += check_thoughts(&mut failures, &label, this, length as i32);
                runs += 1;
            }

            // A user type without a data block has no thoughts and draws nothing.
            fixture.set_word(NAME_ID, USER_TYPE_NAME_ID);
            fixture.set_word(USER_DATA, 0);
            check_thoughts(&mut failures, &format!("{kind:?} fill={fill:#x} user type without a block"), this, 0);
            runs += 1;

            expect(&mut failures, &format!("{kind:?} fill={fill:#x} guard intact"), fixture.guard_intact(), true);
        }
    }
    set_rng(saved_rng);
    if draws == 0 || distinct_picks.len() < 6 {
        fail(&mut failures, format!("vacuous run: draws={draws} distinct (length, pick) pairs={}", distinct_picks.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} draws={draws} picks={}", distinct_picks.len()));
    finish_test(test_name, failures, failure_log)
}

/// A fake entity whose type pointer is `entity_type`; only the type pointer, the unit move mode and the animal `+0x3b0` byte
/// are read.
fn fake_entity(entity_type: u32, move_mode: u32, blocked: u8) -> FakeObject<class::AnyUnit> {
    let mut words = FakeObject::<class::AnyUnit>::new();
    let address = words.as_mut_ptr() as u32;
    save_to_memory(address + ENTITY_TYPE, entity_type);
    save_to_memory(address + MOVE_MODE, move_mode);
    save_to_memory(address + ANIMAL_BLOCKED_BYTE, blocked);
    words
}

/// Sets the flag bytes `isWalkableBy` reads on `this` from the low bits of `bits`.
fn set_walkable_flags(this: u32, bits: u32) {
    save_to_memory::<u8>(this + WALKABLE, (bits & 1) as u8);
    save_to_memory::<u8>(this + WALKABLE_BY_TALL, ((bits >> 1) & 1) as u8);
    save_to_memory::<u8>(this + RUBBLEABLE, ((bits >> 2) & 1) as u8 * 0x80);
}

/// `ZTSCENERYTYPE_WALKABLE_BY`
pub(crate) fn run_ztscenerytype_walkable_by_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_WALKABLE_BY";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let (mut trues, mut falses, mut cases) = (0u32, 0u32, 0u32);

    let animal_type = build_standalone_unit_type(UnitTypeKind::Animal, 0, "openzt_walkable_animal", "x");
    let non_animal = TypeFixture::new(Kind::Building, 0);
    for kind in [Kind::Scenery, Kind::Building] {
        let fixture = TypeFixture::new(kind, 0);
        let this = fixture.address();
        for bits in 0..8u32 {
            set_walkable_flags(this, bits);
            for (entity_label, entity_type) in [("animal", animal_type.address()), ("non-animal", non_animal.address())] {
                for is_tall in [0u8, 1] {
                    save_to_memory::<u8>(entity_type + IS_TALL, is_tall);
                    for move_mode in [0u32, 1, 2] {
                        for blocked in [0u8, 1, 0xff] {
                            let entity = fake_entity(entity_type, move_mode, blocked);
                            let entity_address = entity.as_ptr() as u32;
                            let label = format!("{kind:?} flags={bits:#05b} {entity_label} tall={is_tall} move_mode={move_mode} blocked={blocked}");
                            let real_answer = scenery_real::is_walkable_by(this, entity_address);
                            let port_answer = unsafe { IS_WALKABLE_BY.hooked()(this as *const u32, entity_address as *const u32) };
                            expect(&mut failures, &format!("{label} isWalkableBy"), port_answer, real_answer);
                            if port_answer & 0xff == 0 {
                                falses += 1;
                            } else {
                                trues += 1;
                            }
                            cases += 1;
                        }
                    }
                }
            }
            // No entity at all.
            let real_answer = scenery_real::is_walkable_by(this, 0);
            let port_answer = unsafe { IS_WALKABLE_BY.hooked()(this as *const u32, std::ptr::null()) };
            expect(&mut failures, &format!("{kind:?} flags={bits:#05b} null entity isWalkableBy"), port_answer, real_answer);
            cases += 1;
        }
        expect(&mut failures, &format!("{kind:?} guard intact"), fixture.guard_intact(), true);
    }
    expect(&mut failures, "non-animal fixture guard intact", non_animal.guard_intact(), true);
    expect(&mut failures, "animal type guard intact after destruction", destroy_standalone_unit_type(animal_type), true);
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: true answers={trues} false answers={falses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: cases={cases} true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}

fn slot_address(entity_type: u32, offset: u32) -> u32 {
    get_from_memory(get_from_memory::<u32>(entity_type) + offset)
}

pub(super) fn shares(entity_type: u32, offset: u32, rva: u32) -> bool {
    slot_address(entity_type, offset) == get_module_base("zoo.exe") as u32 + rva
}

/// Every type of the loaded world.
pub(super) fn live_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0).collect()
}

/// Whether `getNumThoughts` on this type would read through a null thought-vector pointer in vanilla: a user type whose
/// user-data block exists but holds no vector.
fn user_type_without_thought_vector(entity_type: u32) -> bool {
    let data: u32 = word(entity_type + USER_DATA);
    let is_user_type = unsafe { openzt_detour::generated::bfentitytype::IS_USER_TYPE.hooked()(entity_type as *const u32) };
    is_user_type && data != 0 && word(data) == 0
}

/// `ZTSCENERYTYPE_LIVE_TYPES`
pub(crate) fn run_ztscenerytype_live_types_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LIVE_TYPES";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let base = get_module_base("zoo.exe") as u32;
    let (scenery_vtable, building_vtable) = (base + SCENERY_VTABLE_RVA, base + BUILDING_VTABLE_RVA);

    let types = live_types();
    let (mut help_ids, mut swim_types, mut thought_types, mut thought_draws) = (0u32, 0u32, 0u32, 0u32);
    let (mut class_types, mut gate_trues, mut gate_falses, mut sound_roots) = (0u32, 0u32, 0u32, 0u32);
    let (mut scenery_types, mut walk_trues, mut walk_falses) = (0u32, 0u32, 0u32);
    let mut faulting_user_types = 0u32;
    let mut cost_classes = std::collections::BTreeMap::<u32, u32>::new();
    let mut family: Vec<u32> = Vec::new();
    let mut walkable_types: Vec<u32> = Vec::new();

    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let vtable: u32 = get_from_memory(entity_type);
        let kind = if vtable == scenery_vtable {
            Some(Kind::Scenery)
        } else if vtable == building_vtable {
            Some(Kind::Building)
        } else {
            None
        };
        if let Some(kind) = kind {
            probe_class_slots(&mut failures, &format!("{label} {kind:?}"), kind, entity_type, &names, &casts);
            class_types += 1;
        }
        if shares(entity_type, VTABLE_GET_PURCHASE_COST, GET_PURCHASE_COST_RVA) {
            let cost: unsafe extern "thiscall" fn(u32) -> f32 = unsafe { virtual_method(entity_type, VTABLE_GET_PURCHASE_COST) };
            expect(&mut failures, &format!("{label} getPurchaseCost"), unsafe { cost(entity_type) }.to_bits(), scenery_real::get_purchase_cost(entity_type).to_bits());
            *cost_classes.entry(vtable).or_default() += 1;
        }
        if shares(entity_type, VTABLE_GET_HELP_ID, GET_HELP_ID_RVA) {
            expect(&mut failures, &format!("{label} getHelpID real"), scenery_real::get_help_id(entity_type), get_from_memory::<u32>(entity_type + HELP_ID));
            expect(&mut failures, &format!("{label} getHelpID port"), unsafe { GET_HELP_ID.hooked()(entity_type as *const u32) }, get_from_memory::<u32>(entity_type + HELP_ID));
            help_ids += 1;
        }
        if shares(entity_type, VTABLE_GET_SWIMS, GET_SWIMS_RVA) && shares(entity_type, VTABLE_GET_ONLY_SWIMS, GET_ONLY_SWIMS_RVA) {
            check_field_getters(&mut failures, &label, entity_type);
            swim_types += 1;
        }
        if shares(entity_type, VTABLE_GET_NUM_THOUGHTS, GET_NUM_THOUGHTS_RVA) && shares(entity_type, VTABLE_GET_RANDOM_THOUGHT, GET_RANDOM_THOUGHT_RVA) {
            family.push(entity_type);
            if user_type_without_thought_vector(entity_type) {
                // Vanilla dereferences the null vector pointer, so only the port's defined answer is checked.
                expect(&mut failures, &format!("{label} getNumThoughts port without a thought vector"), unsafe { GET_NUM_THOUGHTS.hooked()(entity_type as *const u32) }, 0);
                expect(&mut failures, &format!("{label} getRandomThought port without a thought vector"), unsafe { GET_RANDOM_THOUGHT.hooked()(entity_type as *const u32) }, 0);
                faulting_user_types += 1;
            } else {
                let virtual_count: unsafe extern "thiscall" fn(u32) -> i32 = unsafe { virtual_method(entity_type, VTABLE_GET_NUM_THOUGHTS) };
                let count = scenery_real::get_num_thoughts(entity_type);
                expect(&mut failures, &format!("{label} virtual getNumThoughts"), unsafe { virtual_count(entity_type) }, count);
                thought_draws += check_thoughts(&mut failures, &label, entity_type, count);
                thought_types += 1;
            }
        }
        if shares(entity_type, VTABLE_IS_WALKABLE_BY, IS_WALKABLE_BY_RVA) {
            walkable_types.push(entity_type);
        }
        if shares(entity_type, VTABLE_GET_SOUND_ROOT, GET_SOUND_ROOT_RVA) {
            let (mut real_out, mut port_out) = (OutString::new(), OutString::new());
            let (real_address, port_address) = (real_out.address(), port_out.address());
            let real_returned = shared_real::get_sound_root(entity_type, real_address);
            let port_returned = unsafe { GET_SOUND_ROOT.hooked()(entity_type as *const std::ffi::c_void, port_address as *const std::ffi::c_void) };
            expect(&mut failures, &format!("{label} getSoundRoot real returns its out pointer"), real_returned, real_address);
            expect(&mut failures, &format!("{label} getSoundRoot port returns its out pointer"), port_returned, port_address);
            expect(&mut failures, &format!("{label} getSoundRoot text"), port_out.bytes(), real_out.bytes());
            sound_roots += 1;
        }
    }

    // isZooGate is a plain function over a type, called by the fence code with scenery-family types.
    for &entity_type in &family {
        let label = format!("type {entity_type:#x}");
        let real_answer = scenery_real::is_zoo_gate(entity_type) & 0xff;
        let port_answer = unsafe { IS_ZOO_GATE.hooked()(entity_type as *const u32) };
        expect(&mut failures, &format!("{label} isZooGate"), port_answer, real_answer);
        if port_answer == 1 {
            gate_trues += 1;
        } else {
            gate_falses += 1;
        }
        scenery_types += 1;
    }

    // isWalkableBy against live entities.
    let world = globals().ztworldmgr();
    let entities: Vec<u32> = (world.entity_array_start()..world.entity_array_end()).step_by(4).map(word).filter(|&entity| entity != 0).collect();
    let stride = (entities.len() / 200).max(1);
    for &entity_type in walkable_types.iter().take(24) {
        for &entity in entities.iter().step_by(stride) {
            let real_answer = scenery_real::is_walkable_by(entity_type, entity);
            let port_answer = unsafe { IS_WALKABLE_BY.hooked()(entity_type as *const u32, entity as *const u32) };
            expect(&mut failures, &format!("type {entity_type:#x} entity {entity:#x} isWalkableBy"), port_answer, real_answer);
            if port_answer & 0xff == 0 {
                walk_falses += 1;
            } else {
                walk_trues += 1;
            }
        }
    }

    if class_types == 0 || help_ids == 0 || swim_types == 0 || thought_types == 0 || sound_roots == 0 {
        fail(
            &mut failures,
            format!("vacuous run: class types={class_types} help ids={help_ids} swims={swim_types} thoughts={thought_types} sound roots={sound_roots}"),
        );
    }
    if walk_trues == 0 || walk_falses == 0 {
        fail(&mut failures, format!("vacuous isWalkableBy run: true={walk_trues} false={walk_falses}"));
    }
    if cost_classes.len() != PURCHASE_COST_CLASSES {
        fail(&mut failures, format!("getPurchaseCost ran on {} of {PURCHASE_COST_CLASSES} classes", cost_classes.len()));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={} class types={class_types} help ids={help_ids} swims={swim_types} thought types={thought_types} draws={thought_draws} sound roots={sound_roots} user types without a thought vector={faulting_user_types} zoo gate true={gate_trues} false={gate_falses} (of {scenery_types}) walkable true={walk_trues} false={walk_falses} purchase costs={cost_classes:?}",
            types.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// One slot record of a building fixture; the fields the six slot queries read.
struct SlotSpec {
    position: [u32; 3],
    exit: [u32; 3],
    entrances: Vec<[u32; 3]>,
    draw: Option<Vec<[u32; 3]>>,
    exit_on_water: u8,
}

fn sample_specs(count: usize) -> Vec<SlotSpec> {
    let triple = |seed: u32| [seed, seed.wrapping_mul(3) ^ 0x8000_0001, seed + 7];
    (0..count as u32)
        .map(|slot| SlotSpec {
            position: triple(100 + slot),
            exit: triple(200 + slot),
            entrances: (0..slot % 4).map(|entrance| triple(1000 * (slot + 1) + entrance)).collect(),
            draw: (slot % 3 != 1).then(|| (0..2 + slot % 3).map(|order| triple(5000 * (slot + 1) + order)).collect()),
            exit_on_water: [0u8, 1, 0xff, 0x80][slot as usize % 4],
        })
        .collect()
}

const OUT_GARBAGE: u32 = 0xfeed_face;

/// A three-word out position with guard words after it.
struct OutPosition {
    words: Box<[u32; 5]>,
}

impl OutPosition {
    fn new() -> Self {
        let mut words = Box::new([GUARD_WORD; 5]);
        words[..3].fill(OUT_GARBAGE);
        Self { words }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn position(&self) -> [u32; 3] {
        [self.words[0], self.words[1], self.words[2]]
    }

    fn guard_intact(&self) -> bool {
        self.words[3..].iter().all(|&word| word == GUARD_WORD)
    }
}

/// A `{begin, end, capacity}` out vector of 12-byte elements, filled with garbage so a call that leaves it alone shows.
struct OutVector {
    words: Box<[u32; 3]>,
}

impl OutVector {
    fn new() -> Self {
        Self { words: Box::new([OUT_GARBAGE; 3]) }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    /// Compares the vector with `expected`, then returns its buffer to the pool.
    fn check_and_release(self, failures: &mut Vec<String>, label: &str, expected: &[[u32; 3]]) {
        let [begin, end, capacity] = *self.words;
        if begin == OUT_GARBAGE {
            fail(failures, format!("{label}: the out vector was not written"));
            return;
        }
        let length = end.wrapping_sub(begin);
        if length % 12 != 0 || length > 12 * 1000 || (begin == 0) != (length == 0) {
            fail(failures, format!("{label}: malformed vector begin={begin:#x} end={end:#x} capacity={capacity:#x}"));
            return;
        }
        let got = read_positions(begin, end);
        expect(failures, &format!("{label} elements"), got, expected.to_vec());
        expect(failures, &format!("{label} capacity bytes"), capacity.wrapping_sub(begin), length);
        drop(PoolVec::adopt_sized([begin, end, capacity], 12));
    }
}

#[derive(Default)]
struct SlotCoverage {
    in_range: u32,
    out_of_range: u32,
    entrance_elements: u32,
    draw_reads: u32,
    null_draw: u32,
    water_true: u32,
    water_false: u32,
    orderings: u32,
}

fn read_positions(begin: u32, end: u32) -> Vec<[u32; 3]> {
    if begin == 0 {
        return Vec::new();
    }
    (0..end.wrapping_sub(begin) / 12).map(|element| [0, 4, 8].map(|offset| word(begin + element * 12 + offset))).collect()
}

/// Real and port writing a position through `real(out)`/`port(out)`: both must write `expected`, return `out`, and stay
/// inside the three words.
fn check_position(failures: &mut Vec<String>, label: &str, real: impl FnOnce(u32) -> u32, port: impl FnOnce(u32) -> u32, expected: [u32; 3]) {
    let (real_out, port_out) = (OutPosition::new(), OutPosition::new());
    let (real_returned, port_returned) = (real(real_out.address()), port(port_out.address()));
    expect(failures, &format!("{label} real returns its out pointer"), real_returned, real_out.address());
    expect(failures, &format!("{label} port returns its out pointer"), port_returned, port_out.address());
    expect(failures, &format!("{label} real position"), real_out.position(), expected);
    expect(failures, &format!("{label} port position"), port_out.position(), expected);
    expect(failures, &format!("{label} real guard intact"), real_out.guard_intact(), true);
    expect(failures, &format!("{label} port guard intact"), port_out.guard_intact(), true);
}

/// The six slot queries on the building type at `this`, real against port and against the answer read from the slot
/// records, for every index around the slot count and the extremes.
fn check_slot_queries(failures: &mut Vec<String>, label: &str, this: u32, coverage: &mut SlotCoverage) {
    let (begin, end): (u32, u32) = (word(this + SLOTS), word(this + SLOTS + 4));
    let count = (end.wrapping_sub(begin) as i32 / SLOT_SIZE as i32) as u32;
    let mut indices: Vec<u32> = (0..=count + 1).collect();
    indices.extend([u32::MAX, 0x8000_0000, 0xffff_ff00, count.wrapping_add(0x1000_0000)]);

    for index in indices {
        let label = format!("{label} slot {index}");
        let record = (index < count).then(|| begin + index * SLOT_SIZE);
        if record.is_some() {
            coverage.in_range += 1;
        } else {
            coverage.out_of_range += 1;
        }
        let read_position = |offset: u32| record.map_or([0; 3], |record| [0, 4, 8].map(|extra| word(record + offset + extra)));

        check_position(
            failures,
            &format!("{label} getSlotLoc"),
            |out| slot_real::get_slot_loc(this, out, index),
            |out| unsafe { GET_SLOT_LOC.hooked()(this as *const u32, out as *const u32, index) as u32 },
            read_position(SLOT_POSITION),
        );
        check_position(
            failures,
            &format!("{label} getSlotExit"),
            |out| slot_real::get_slot_exit(this, out, index),
            |out| unsafe { GET_SLOT_EXIT.hooked()(this as *const u32, out as *const u32, index) as u32 },
            read_position(SLOT_EXIT),
        );

        let expected_entrances = record.map_or_else(Vec::new, |record| read_positions(word(record + SLOT_ENTRANCES), word(record + SLOT_ENTRANCES + 4)));
        coverage.entrance_elements += expected_entrances.len() as u32;
        let (real_out, port_out) = (OutVector::new(), OutVector::new());
        let real_returned = slot_real::get_slot_entrances(this, real_out.address(), index);
        let port_returned = unsafe { GET_SLOT_ENTRANCES.hooked()(this as *const u32, port_out.address() as *const u32, index) } as u32;
        expect(failures, &format!("{label} getSlotEntrances real returns its out pointer"), real_returned, real_out.address());
        expect(failures, &format!("{label} getSlotEntrances port returns its out pointer"), port_returned, port_out.address());
        real_out.check_and_release(failures, &format!("{label} getSlotEntrances real"), &expected_entrances);
        port_out.check_and_release(failures, &format!("{label} getSlotEntrances port"), &expected_entrances);

        for order in [0i32, 1, 2, 3, -1, 100] {
            let expected = record.map_or(0, |record| record.wrapping_add((order as u32).wrapping_mul(12)).wrapping_add(SLOT_DRAW_ORDERS));
            let real_answer = slot_real::get_slot_ordering(this, index, order);
            let port_answer = unsafe { GET_SLOT_ORDERING.hooked()(this as *const u32, index, order) } as u32;
            expect(failures, &format!("{label} getSlotOrdering({order}) real"), real_answer, expected);
            expect(failures, &format!("{label} getSlotOrdering({order}) port"), port_answer, expected);
            coverage.orderings += 1;
        }

        let water = record.map_or(0, |record| get_from_memory::<u8>(record + SLOT_EXIT_ON_WATER));
        expect(failures, &format!("{label} getSlotIsExitOnWater real"), slot_real::get_slot_is_exit_on_water(this, index) & 0xff, water as u32);
        expect(
            failures,
            &format!("{label} getSlotIsExitOnWater port"),
            unsafe { GET_SLOT_IS_EXIT_ON_WATER.hooked()(this as *const u32, index) } & 0xff,
            water as u32,
        );
        if record.is_some() {
            if water != 0 {
                coverage.water_true += 1;
            } else {
                coverage.water_false += 1;
            }
        }

        let draw = record.map(|record| (word(record + SLOT_DRAW_POSITIONS), word(record + SLOT_DRAW_POSITIONS + 4)));
        match draw {
            Some((draw_begin, draw_end)) if draw_begin != 0 => {
                for order in 0..draw_end.wrapping_sub(draw_begin) / 12 {
                    let expected = [0, 4, 8].map(|extra| word(draw_begin + order * 12 + extra));
                    check_position(
                        failures,
                        &format!("{label} getSlotDrawLoc({order})"),
                        |out| slot_real::get_slot_draw_loc(this, out, index, order as i32),
                        |out| unsafe { GET_SLOT_DRAW_LOC.hooked()(this as *const u32, out as *const u32, index, order as i32) as u32 },
                        expected,
                    );
                    coverage.draw_reads += 1;
                }
            }
            Some(_) => {
                // Vanilla dereferences the null draw-position pointer here, so only the port's zeros are checked.
                for order in [0i32, 3] {
                    let out = OutPosition::new();
                    let returned = unsafe { GET_SLOT_DRAW_LOC.hooked()(this as *const u32, out.address() as *const u32, index, order) as u32 };
                    expect(failures, &format!("{label} getSlotDrawLoc({order}) without draw positions returns its out pointer"), returned, out.address());
                    expect(failures, &format!("{label} getSlotDrawLoc({order}) without draw positions"), out.position(), [0; 3]);
                    expect(failures, &format!("{label} getSlotDrawLoc({order}) without draw positions guard intact"), out.guard_intact(), true);
                    coverage.null_draw += 1;
                }
            }
            None => {
                for order in [0i32, 5] {
                    check_position(
                        failures,
                        &format!("{label} getSlotDrawLoc({order}) out of range"),
                        |out| slot_real::get_slot_draw_loc(this, out, index, order),
                        |out| unsafe { GET_SLOT_DRAW_LOC.hooked()(this as *const u32, out as *const u32, index, order) as u32 },
                        [0; 3],
                    );
                }
            }
        }
    }
}

/// `ZTSCENERYTYPE_SLOT_QUERIES`
pub(crate) fn run_ztscenerytype_slot_queries_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_SLOT_QUERIES";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let mut coverage = SlotCoverage::default();
    for fill in FILLS {
        for slots in [0usize, 1, 3, 6] {
            let mut fixture = TypeFixture::new(Kind::Building, fill);
            fixture.set_slots(&sample_specs(slots));
            check_slot_queries(&mut failures, &format!("fill={fill:#x} slots={slots}"), fixture.address(), &mut coverage);
            expect(&mut failures, &format!("fill={fill:#x} slots={slots} guard intact"), fixture.guard_intact(), true);
        }
    }
    if coverage.in_range == 0
        || coverage.out_of_range == 0
        || coverage.entrance_elements == 0
        || coverage.draw_reads == 0
        || coverage.null_draw == 0
        || coverage.water_true == 0
        || coverage.water_false == 0
    {
        fail(
            &mut failures,
            format!(
                "vacuous run: in range={} out of range={} entrance elements={} draw reads={} null draw={} water true={} water false={}",
                coverage.in_range, coverage.out_of_range, coverage.entrance_elements, coverage.draw_reads, coverage.null_draw, coverage.water_true, coverage.water_false
            ),
        );
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: in range={} out of range={} entrance elements={} draw reads={} null draw={} orderings={}",
            coverage.in_range, coverage.out_of_range, coverage.entrance_elements, coverage.draw_reads, coverage.null_draw, coverage.orderings
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYTYPE_LIVE_SLOT_QUERIES`
pub(crate) fn run_ztscenerytype_live_slot_queries_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LIVE_SLOT_QUERIES";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let building_vtable = get_module_base("zoo.exe") as u32 + BUILDING_VTABLE_RVA;
    let mut coverage = SlotCoverage::default();
    let mut building_types = 0u32;
    for entity_type in live_types() {
        if get_from_memory::<u32>(entity_type) != building_vtable {
            continue;
        }
        check_slot_queries(&mut failures, &format!("type {entity_type:#x}"), entity_type, &mut coverage);
        building_types += 1;
    }
    if building_types == 0 || coverage.in_range == 0 || coverage.entrance_elements == 0 || coverage.draw_reads == 0 {
        fail(
            &mut failures,
            format!(
                "vacuous run: building types={building_types} in range={} entrance elements={} draw reads={}",
                coverage.in_range, coverage.entrance_elements, coverage.draw_reads
            ),
        );
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: building types={building_types} in range={} out of range={} entrance elements={} draw reads={} null draw={} water true={} water false={}",
            coverage.in_range, coverage.out_of_range, coverage.entrance_elements, coverage.draw_reads, coverage.null_draw, coverage.water_true, coverage.water_false
        ),
    );
    finish_test(test_name, failures, failure_log)
}

/// Indices around a list of `count` nodes, and the extremes.
fn upgrade_indices(count: i32) -> Vec<i32> {
    let mut indices: Vec<i32> = (-2..=count + 2).collect();
    indices.extend([i32::MAX, i32::MIN, i32::MAX - 1, -1000, count + 1000]);
    indices
}

/// Real against port for `getUpgrade` of the type at `this` whose list holds `nodes`, at every probe index. Returns how many
/// probes answered a node.
fn check_upgrades(failures: &mut Vec<String>, label: &str, this: u32, nodes: &[u32]) -> u32 {
    let mut hits = 0;
    for index in upgrade_indices(nodes.len() as i32) {
        let expected = usize::try_from(index).ok().and_then(|position| nodes.get(position)).map_or(0, |node| node + UPGRADE_NODE_PAYLOAD);
        let real_answer = upgrade_real::get_upgrade(this, index);
        let port_answer = unsafe { GET_UPGRADE.hooked()(this as *const u32, index) } as u32;
        expect(failures, &format!("{label} getUpgrade({index}) real"), real_answer, expected);
        expect(failures, &format!("{label} getUpgrade({index}) port"), port_answer, expected);
        if expected != 0 {
            hits += 1;
        }
    }
    hits
}

/// `ZTSCENERYTYPE_UPGRADES`
pub(crate) fn run_ztscenerytype_upgrades_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_UPGRADES";
    let mut failures: Vec<String> = Vec::new();
    let (mut hits, mut misses) = (0u32, 0u32);
    for fill in FILLS {
        for count in [0usize, 1, 2, 5] {
            let mut fixture = TypeFixture::new(Kind::Building, fill);
            let nodes = fixture.set_upgrades(count);
            let label = format!("fill={fill:#x} upgrades={count}");
            let answered = check_upgrades(&mut failures, &label, fixture.address(), &nodes);
            expect(&mut failures, &format!("{label} answered nodes"), answered, count as u32);
            hits += answered;
            misses += upgrade_indices(count as i32).len() as u32 - answered;
            expect(&mut failures, &format!("{label} guard intact"), fixture.guard_intact(), true);
        }
    }
    if hits == 0 || misses == 0 {
        fail(&mut failures, format!("vacuous run: hits={hits} misses={misses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: hits={hits} misses={misses}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYTYPE_LIVE_UPGRADES`
pub(crate) fn run_ztscenerytype_live_upgrades_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LIVE_UPGRADES";
    let mut failures: Vec<String> = Vec::new();
    let building_vtable = get_module_base("zoo.exe") as u32 + BUILDING_VTABLE_RVA;
    let (mut building_types, mut types_with_upgrades, mut hits) = (0u32, 0u32, 0u32);
    for entity_type in live_types() {
        if get_from_memory::<u32>(entity_type) != building_vtable {
            continue;
        }
        let head: u32 = word(entity_type + UPGRADES);
        let mut nodes = Vec::new();
        let mut node: u32 = word(head);
        while node != head && nodes.len() < 1000 {
            nodes.push(node);
            node = word(node);
        }
        building_types += 1;
        if !nodes.is_empty() {
            types_with_upgrades += 1;
        }
        hits += check_upgrades(&mut failures, &format!("type {entity_type:#x} ({} upgrades)", nodes.len()), entity_type, &nodes);
    }
    if building_types == 0 {
        fail(&mut failures, "vacuous run: no live building types".to_string());
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: building types={building_types} with upgrades={types_with_upgrades} node answers={hits}"),
    );
    finish_test(test_name, failures, failure_log)
}

/// Live real-vs-port test for `ZTBuildingUpgrade::ZTBuildingUpgrade` (`0x00590166`),
/// `ZTBuildingType::addUpgrade` (`0x0058ff14`), `ZTBuildingType::removeUpgrade` (`0x0059012d`),
/// and `setBuildingUpgrade` (`0x0058feb7`).
pub(crate) fn run_ztscenerytype_upgrades_mutation_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        standalone::SET_BUILDING_UPGRADE,
        ztbuildingtype::{ADD_UPGRADE, REMOVE_UPGRADE},
        ztbuildingupgrade::CONSTRUCTOR as UPGRADE_CTOR,
    };

    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::vanilla_list::{self, NodeList, UPGRADE_NODE_SIZE};
    use crate::vanilla_string;

    const PORTS: &[&str] = &["std_containers", "ztscenerytype"];
    let test_name = "ZTSCENERYTYPE_UPGRADES_MUTATION_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let dump_list = |btype: u32| -> Vec<(Vec<u8>, i32, i32, i32, i32)> {
        let sentinel: u32 = get_from_memory(btype + UPGRADES);
        NodeList::sized(sentinel, UPGRADE_NODE_SIZE)
            .nodes()
            .map(|node| {
                let payload = node + UPGRADE_NODE_PAYLOAD;
                (
                    vanilla_string::object_bytes(payload),
                    get_from_memory(payload + 0x0c),
                    get_from_memory(payload + 0x10),
                    get_from_memory(payload + 0x14),
                    get_from_memory(payload + 0x18),
                )
            })
            .collect()
    };

    // 1. ZTBuildingUpgrade::ZTBuildingUpgrade (null, empty, short <= 7, long > 7).
    let icon_cases: [(&str, Option<&[u8]>); 4] = [
        ("null", None),
        ("empty", Some(b"\0")),
        ("short", Some(b"ico\0")),
        ("long", Some(b"icons/upgrade_restaurant_tier2\0")),
    ];
    for (label, icon) in icon_cases {
        let icon_ptr = icon.map_or(std::ptr::null::<u32>(), |b| b.as_ptr() as *const u32);
        let run_ctor = |use_port: bool| {
            let mut buf = [0xAAu32; 7];
            let ptr = buf.as_mut_ptr() as *const u32;
            let ret = if use_port {
                unsafe { UPGRADE_CTOR.hooked()(ptr, 42 as *const u32, icon_ptr, 150 as *const u32, 7, -3) }
            } else {
                with_ports_off(PORTS, || unsafe {
                    UPGRADE_CTOR.vanilla()(ptr, 42 as *const u32, icon_ptr, 150 as *const u32, 7, -3)
                })
            };
            let ret_ok = ret == ptr;
            let text = vanilla_string::object_bytes(ptr as u32);
            let tail = [buf[3], buf[4], buf[5], buf[6]];
            vanilla_string::free_buffer(ptr as u32);
            (ret_ok, text, tail)
        };
        let real = run_ctor(false);
        let port = run_ctor(true);
        expect(&mut failures, &format!("ZTBuildingUpgrade::ctor({label})"), port, real);
    }

    // 2. ZTBuildingType::addUpgrade (duplicate skip + stable sort by upkeep) and removeUpgrade.
    let run_add_remove = |use_port: bool| {
        let fake = TypeFixture::new(Kind::Building, 0);
        let btype = fake.address();
        vanilla_list::construct(btype + UPGRADES, UPGRADE_NODE_SIZE);

        let entries: [(i32, &[u8], i32, i32, i32); 5] = [
            (1, b"u1\0", 300, 10, 5),
            (2, b"u2_long_icon_name\0", 100, 20, 10),
            (3, b"u3\0", 200, 30, 15),
            (4, b"u4\0", 100, 40, 20), // equal upkeep to id=2: must stay after id=2
            (2, b"dup\0", 50, 99, 99), // duplicate id=2: must be ignored
        ];
        for (id, icon, upkeep, adult, child) in entries {
            if use_port {
                unsafe { ADD_UPGRADE.hooked()(btype as *const u32, id, icon.as_ptr() as *const i8, upkeep, adult, child) };
            } else {
                with_ports_off(PORTS, || unsafe {
                    ADD_UPGRADE.vanilla()(btype as *const u32, id, icon.as_ptr() as *const i8, upkeep, adult, child);
                });
            }
        }
        let after_adds = dump_list(btype);

        for remove_id in [999i32, 3, 2] {
            if use_port {
                unsafe { REMOVE_UPGRADE.hooked()(btype as *const u32, remove_id as *const i32) };
            } else {
                with_ports_off(PORTS, || unsafe {
                    REMOVE_UPGRADE.vanilla()(btype as *const u32, remove_id as *const i32);
                });
            }
        }
        let after_removes = dump_list(btype);

        crate::std_containers::upgrade_destroy(btype + UPGRADES);
        (after_adds, after_removes)
    };

    let real_ar = run_add_remove(false);
    let port_ar = run_add_remove(true);
    expect(&mut failures, "ZTBuildingType::addUpgrade/removeUpgrade", port_ar, real_ar);

    // 3. setBuildingUpgrade: unknown id, non-building type, and a real live building type (restored afterwards).
    let building_vtable = get_module_base("zoo.exe") as u32 + BUILDING_VTABLE_RVA;
    let types = live_types();
    let sample_building = types.iter().copied().find(|&t| get_from_memory::<u32>(t) == building_vtable);
    let sample_other = types.iter().copied().find(|&t| get_from_memory::<u32>(t) != building_vtable);

    let call_set = |use_port: bool, target_id: i32, upgrade_id: i32, icon: &[u8], upkeep: i32, install: bool| -> bool {
        if use_port {
            unsafe { SET_BUILDING_UPGRADE.hooked()(target_id, upgrade_id, icon.as_ptr() as *const i8, upkeep, 4, 2, install as i8) }
        } else {
            with_ports_off(PORTS, || unsafe {
                SET_BUILDING_UPGRADE.vanilla()(target_id, upgrade_id, icon.as_ptr() as *const i8, upkeep, 4, 2, install as i8)
            })
        }
    };

    // Unknown target_id
    expect(
        &mut failures,
        "setBuildingUpgrade(unknown)",
        call_set(true, -999_999, 1, b"x\0", 10, true),
        call_set(false, -999_999, 1, b"x\0", 10, true),
    );

    if let Some(other) = sample_other {
        let other_id: i32 = get_from_memory(other + 0x9c);
        expect(
            &mut failures,
            "setBuildingUpgrade(non-building)",
            call_set(true, other_id, 1, b"x\0", 10, true),
            call_set(false, other_id, 1, b"x\0", 10, true),
        );
    }

    if let Some(btype) = sample_building {
        let btype_id: i32 = get_from_memory(btype + 0x9c);
        let saved_sentinel: u32 = get_from_memory(btype + UPGRADES);
        let run_live_set = |use_port: bool| {
            vanilla_list::construct(btype + UPGRADES, UPGRADE_NODE_SIZE);
            let r1 = call_set(use_port, btype_id, 701, b"ico_a\0", 200, true);
            let r2 = call_set(use_port, btype_id, 702, b"ico_b\0", 50, true);
            let after_add = dump_list(btype);
            let r3 = call_set(use_port, btype_id, 701, b"\0", 0, false);
            let after_rem = dump_list(btype);
            crate::std_containers::upgrade_destroy(btype + UPGRADES);
            (r1, r2, after_add, r3, after_rem)
        };
        let real_set = run_live_set(false);
        let port_set = run_live_set(true);
        save_to_memory(btype + UPGRADES, saved_sentinel);
        expect(&mut failures, "setBuildingUpgrade(live building)", port_set, real_set);
    } else {
        fail(&mut failures, "vacuous run: no live building type found".to_string());
    }

    finish_test(test_name, failures, failure_log)
}
