//! Live tests for the scenery and building entity-type classes (`ztscenerytype.rs`).
//!
//! - `ZTSCENERYTYPE_DETOURS_ENABLED`: `ztscenerytype::init()` ran from `reimplementation_tests::init()`, and every detour of
//!   the three detour modules is enabled.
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

use std::mem::offset_of;

use openzt_detour::generated::{
    ztbuildingtype::{GET_CLASS as BUILDING_GET_CLASS, GET_ONLY_SWIMS, GET_SOUND_ROOT, GET_SWIMS, IS_CAST_CLASS as BUILDING_IS_CAST_CLASS, IS_CLASS as BUILDING_IS_CLASS},
    ztscenerytype::{GET_CLASS, GET_HELP_ID, GET_NUM_THOUGHTS, GET_RANDOM_THOUGHT, IS_CAST_CLASS, IS_CLASS, IS_WALKABLE_BY, IS_ZOO_GATE},
};

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{BFEntityType, ZTSceneryType};
use crate::bfunit::bfunit_offsets::MOVE_MODE;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztanimaltype::class_tag as animal_class_tag;
use crate::ztscenerytype::live_support::{building_real, detour_status, initialised, scenery_real, shared_real};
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

const GET_HELP_ID_RVA: u32 = 0xe9e89;
const GET_SOUND_ROOT_RVA: u32 = 0xa9409;
const IS_WALKABLE_BY_RVA: u32 = 0x14810;
const GET_SWIMS_RVA: u32 = 0xf84cd;
const GET_ONLY_SWIMS_RVA: u32 = 0xf84bb;
const GET_NUM_THOUGHTS_RVA: u32 = 0xa84d0;
const GET_RANDOM_THOUGHT_RVA: u32 = 0xa8481;

const HELP_ID: u32 = offset_of!(ZTSceneryType, help_id) as u32;
const NAME_ID: u32 = offset_of!(ZTSceneryType, name_id) as u32;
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
const USER_TYPE_NAME_ID: u32 = 19001;
const PLAIN_NAME_ID: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Scenery,
    Building,
}

impl Kind {
    fn vtable_rva(self) -> u32 {
        match self {
            Kind::Scenery => SCENERY_VTABLE_RVA,
            Kind::Building => BUILDING_VTABLE_RVA,
        }
    }

    fn extent(self) -> u32 {
        match self {
            Kind::Scenery => SCENERY_EXTENT,
            Kind::Building => BUILDING_EXTENT,
        }
    }

    fn tag(self) -> u32 {
        match self {
            Kind::Scenery => scenery_class_tag(),
            Kind::Building => building_class_tag(),
        }
    }
}

/// A type of `kind` over Rust-owned memory: the class's vtable, every other word of its extent set to `fill`, guard words
/// past the extent, and no constructor run. Buffers the fields point at are kept alive in `owned`.
struct TypeFixture {
    kind: Kind,
    words: Box<[u32]>,
    owned: Vec<Box<[u32]>>,
}

impl TypeFixture {
    fn new(kind: Kind, fill: u32) -> Self {
        let extent_words = kind.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        words[0] = get_module_base("zoo.exe") as u32 + kind.vtable_rva();
        Self { kind, words: words.into_boxed_slice(), owned: Vec::new() }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn guard_intact(&self) -> bool {
        self.words[self.kind.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }

    fn set_word(&mut self, offset: u32, value: u32) {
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

const FILLS: [u32; 2] = [0x0000_0000, 0xa5a5_a5a5];

/// `ZTSCENERYTYPE_DETOURS_ENABLED`
pub(crate) fn run_ztscenerytype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("ztscenerytype::init() was not called".to_string());
    }
    let status = detour_status();
    if status.len() != 14 {
        failures.push(format!("expected 14 detours, found {}", status.len()));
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
    expect(failures, &format!("{label} getSwims port"), unsafe { GET_SWIMS.hooked()(pointer) }, swims);
    expect(failures, &format!("{label} getOnlySwims real"), shared_real::get_only_swims(this), only_swims);
    expect(failures, &format!("{label} getOnlySwims port"), unsafe { GET_ONLY_SWIMS.hooked()(pointer) }, only_swims);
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
fn fake_entity(entity_type: u32, move_mode: u32, blocked: u8) -> Box<[u32]> {
    let mut words = vec![0u32; 0x100].into_boxed_slice();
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

fn shares(entity_type: u32, offset: u32, rva: u32) -> bool {
    slot_address(entity_type, offset) == get_module_base("zoo.exe") as u32 + rva
}

/// Every type of the loaded world.
fn live_types() -> Vec<u32> {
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
            let port_returned = unsafe { GET_SOUND_ROOT.hooked()(entity_type as *const u32, port_address as *const std::ffi::c_void) };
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
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={} class types={class_types} help ids={help_ids} swims={swim_types} thought types={thought_types} draws={thought_draws} sound roots={sound_roots} user types without a thought vector={faulting_user_types} zoo gate true={gate_trues} false={gate_falses} (of {scenery_types}) walkable true={walk_trues} false={walk_falses}",
            types.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}
