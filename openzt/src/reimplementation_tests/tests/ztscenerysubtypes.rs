//! Live tests for the fence, path, food, tank wall, tank filter and rubble entity-type classes (`ztscenerysubtypes.rs`).
//!
//! - `ZTSCENERYSUBTYPES_DETOURS_ENABLED`: `ztscenerysubtypes::init()` ran from `reimplementation_tests::init()`, and every
//!   detour of the six detour modules is enabled.
//! - `ZTSCENERYSUBTYPES_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` of all six classes over fixtures carrying each
//!   class's vtable and the animal vtable (a receiver of another class, which reaches the virtual `getClass` miss path), real
//!   vanilla against the port and against the answer worked out from the hierarchy. Each body is run on every receiver, and the
//!   vtable slots of each receiver are checked to reach its own class's body.
//! - `ZTSCENERYSUBTYPES_LIVE_TYPES` (live zoo): the same probes over every live type, with the receiver's own tag read through
//!   its virtual `getClass`. Fails if any of the six classes has no live type.
//! - `ZTSCENERYSUBTYPES_RUBBLE_IS_WALKABLE_BY`, `..._FOOD_CHANGE_CHARACTERISTIC`, `..._TANK_FILTER_CHANGE_CHARACTERISTIC` and the
//!   live `..._BEHAVIOUR_LIVE`: the three behaviour entries.
//! - `ZTSCENERYSUBTYPES_CREATE_ENTITY_LIVE` (live zoo): the six `createEntity` factories over live types. Instance
//!   constructors read live type state (strings, sounds, the world), so there is no fixture variant.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::Mutex;

use openzt_detour::generated::{
    msvc_std_basic_string::BASIC_STRING_0,
    standalone::OPERATOR_NEW,
    ztfencetype, ztfoodtype, ztpathtype, ztrubbletype, zttankfiltertype, zttankwalltype,
};

use crate::bfentity::ENTITY_TYPE;
use crate::bfentitytype::{ZTFenceType, ZTFoodType, ZTPathType, ZTRubbleType, ZTTankFilterType, ZTTankWallType};
use crate::globals::get_module_base;
use crate::reimplementation_tests::alloc_poison;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::reimplementation_tests::synthetic_config::SyntheticConfig;
use crate::vanilla_rbtree::rb_int_map_insert;
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztanimaltype::class_tag as animal_class_tag;
use crate::ztfence::{VTABLE_ZTFENCE, ZTFENCE_SIZE};
use crate::ztfood::{VTABLE_ZTFOOD, ZTFOOD_SIZE};
use crate::ztpath::{VTABLE_ZTPATH, ZTPATH_SIZE};
use crate::ztrubble::{VTABLE_ZTRUBBLE, ZTRUBBLE_SIZE};
use crate::zttankfilter::{VTABLE_ZTTANKFILTER, ZTTANKFILTER_SIZE};
use crate::zttankwall::{VTABLE_ZTTANKWALL, ZTTANKWALL_SIZE};
use crate::ztscenerysubtypes::live_support::{detour_status, fence_real, food_real, initialised, path_real, rubble_real, tank_filter_real, tank_wall_real};
use crate::ztscenerysubtypes::live_support::{with_vanilla_constructors, with_vanilla_destructors};
use crate::ztscenerysubtypes::{
    fence_class_tag, fence_create_entity, food_class_tag, food_create_entity, path_class_tag, path_create_entity, rubble_class_tag, rubble_create_entity,
    tank_filter_class_tag, tank_filter_create_entity, tank_wall_class_tag, tank_wall_create_entity,
};
use crate::ztscenerytype::scenery_class_tag;
use crate::ztunittypes::live_support::{restore_staffinfo_refresh_state, staffinfo_refresh_state};
use crate::ztunittypes::{class_tag as unit_type_class_tag, TypeClass};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{c_string, string_state, word, NAME_CASES};
use super::bfunittype::string_object;
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype::{live_types, FILLS};
use super::ztscenerytype_factory::{populate_type, set_vector, take_image_releases, Kind, Members, OwnedImage, Teardown};

const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;
/// The animal receiver only has its vtable read, so a small zeroed extent is enough.
const ANIMAL_EXTENT: u32 = 0x40;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;

const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_IS_CLASS: u32 = 0x18;
const VTABLE_IS_CAST_CLASS: u32 = 0x1c;

type IsClassFn = unsafe extern "thiscall" fn(*const u32, *const i8) -> u32;
type GetClassFn = unsafe extern "thiscall" fn(*const u32) -> *const u32;

/// The six classes under test plus the animal type as a foreign receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Fence,
    Path,
    Food,
    TankWall,
    TankFilter,
    Rubble,
    Animal,
}

const TESTED: [Class; 6] = [Class::Fence, Class::Path, Class::Food, Class::TankWall, Class::TankFilter, Class::Rubble];
const RECEIVERS: [Class; 7] = [Class::Fence, Class::Path, Class::Food, Class::TankWall, Class::TankFilter, Class::Rubble, Class::Animal];

impl Class {
    fn vtable_rva(self) -> u32 {
        match self {
            Class::Fence => 0x0023_034c,
            Class::Path => 0x0023_049c,
            Class::Food => 0x0023_0544,
            Class::TankWall => 0x0023_05ec,
            Class::TankFilter => 0x0023_0694,
            Class::Rubble => 0x0023_073c,
            Class::Animal => ANIMAL_VTABLE_RVA,
        }
    }

    fn extent(self) -> u32 {
        (match self {
            Class::Fence => size_of::<ZTFenceType>(),
            Class::Path => size_of::<ZTPathType>(),
            Class::Food => size_of::<ZTFoodType>(),
            Class::TankWall => size_of::<ZTTankWallType>(),
            Class::TankFilter => size_of::<ZTTankFilterType>(),
            Class::Rubble => size_of::<ZTRubbleType>(),
            Class::Animal => ANIMAL_EXTENT as usize,
        }) as u32
    }

    /// The tag object the class's own virtual `getClass` answers.
    fn tag(self) -> u32 {
        match self {
            Class::Fence => fence_class_tag(),
            Class::Path => path_class_tag(),
            Class::Food => food_class_tag(),
            Class::TankWall => tank_wall_class_tag(),
            Class::TankFilter => tank_filter_class_tag(),
            Class::Rubble => rubble_class_tag(),
            Class::Animal => animal_class_tag(),
        }
    }

    /// The tag objects the class's own bodies accept on any receiver: its own tag, then each ancestor's.
    fn accepted_tags(self) -> Vec<u32> {
        match self {
            Class::TankWall => vec![tank_wall_class_tag(), fence_class_tag(), scenery_class_tag()],
            Class::Animal => Vec::new(),
            other => vec![other.tag(), scenery_class_tag()],
        }
    }

    /// The real and ported entries of the class's three class-tag slots.
    fn slots(self) -> Slots {
        macro_rules! slots {
            ($generated:ident, $real:ident) => {
                Slots {
                    real_get_class: $real::get_class,
                    real_is_class: $real::is_class,
                    real_is_cast_class: $real::is_cast_class,
                    port_get_class: unsafe { $generated::GET_CLASS.hooked() },
                    port_is_class: unsafe { $generated::IS_CLASS.hooked() },
                    port_is_cast_class: unsafe { $generated::IS_CAST_CLASS.hooked() },
                }
            };
        }
        match self {
            Class::Fence => slots!(ztfencetype, fence_real),
            Class::Path => slots!(ztpathtype, path_real),
            Class::Food => slots!(ztfoodtype, food_real),
            Class::TankWall => slots!(zttankwalltype, tank_wall_real),
            Class::TankFilter => slots!(zttankfiltertype, tank_filter_real),
            Class::Rubble => slots!(ztrubbletype, rubble_real),
            Class::Animal => unreachable!("the animal type is only a receiver"),
        }
    }
}

struct Slots {
    real_get_class: fn(u32) -> u32,
    real_is_class: fn(u32, u32) -> u32,
    real_is_cast_class: fn(u32, u32) -> u32,
    port_get_class: GetClassFn,
    port_is_class: IsClassFn,
    port_is_cast_class: IsClassFn,
}

/// A receiver over Rust-owned memory: its vtable, every other word of its extent set to `fill`, guard words past the extent,
/// and no constructor run.
struct ReceiverFixture {
    class: Class,
    words: Box<[u32]>,
}

impl ReceiverFixture {
    fn new(class: Class, fill: u32) -> Self {
        let extent_words = class.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        words[0] = get_module_base("zoo.exe") as u32 + class.vtable_rva();
        Self { class, words: words.into_boxed_slice() }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn guard_intact(&self) -> bool {
        self.words[self.class.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }
}

fn virtual_get_class(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `ZTSCENERYSUBTYPES_DETOURS_ENABLED`
pub(crate) fn run_ztscenerysubtypes_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("ztscenerysubtypes::init() was not called".to_string());
    }
    let status = detour_status();
    if status.len() != 50 {
        failures.push(format!("expected 50 detours, found {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    finish_test(test_name, failures, failure_log)
}
/// Name probes for `isClass`: every tag's text and near misses of each tested class's tag and the scenery tag.
fn name_probes() -> Vec<(String, Vec<u8>, u32)> {
    let mut probes: Vec<(String, Vec<u8>)> = Vec::new();
    for class in TESTED {
        probes.push((format!("{class:?} tag text"), object_bytes(class.tag())));
    }
    probes.push(("scenery tag text".to_string(), object_bytes(scenery_class_tag())));
    probes.push(("animal tag text".to_string(), object_bytes(animal_class_tag())));
    probes.push(("empty".to_string(), Vec::new()));
    probes.push(("unrelated".to_string(), b"x".to_vec()));
    let mut near_misses: Vec<(String, Vec<u8>)> = TESTED.iter().map(|class| (format!("{class:?}"), object_bytes(class.tag()))).collect();
    near_misses.push(("scenery".to_string(), object_bytes(scenery_class_tag())));
    for (label, tag) in near_misses {
        let mut longer = tag.clone();
        longer.push(b'x');
        let mut shorter = tag.clone();
        shorter.pop();
        let mut altered = tag;
        if let Some(last) = altered.last_mut() {
            *last ^= 1;
        }
        probes.push((format!("{label} tag plus a byte"), longer));
        probes.push((format!("{label} tag minus a byte"), shorter));
        probes.push((format!("{label} tag with the last byte changed"), altered));
    }
    probes
        .into_iter()
        .map(|(label, text)| {
            let object = string_object(&text);
            (label, text, object)
        })
        .collect()
}

/// Every tag object, copies of each tested tag's content (equal text, different address), null and garbage, for `isCastClass`.
fn cast_probes() -> Vec<(String, u32)> {
    let mut probes: Vec<(String, u32)> = TESTED.iter().map(|class| (format!("{class:?} tag object"), class.tag())).collect();
    probes.push(("scenery tag object".to_string(), scenery_class_tag()));
    probes.push(("animal tag object".to_string(), animal_class_tag()));
    for class in TESTED {
        probes.push((format!("copy of {class:?} tag"), string_object(&object_bytes(class.tag()))));
    }
    probes.push(("null".to_string(), 0));
    probes.push(("garbage".to_string(), 0x1234_5678));
    probes
}

/// Compares the six classes' class-tag slots on the receiver at `this`, whose own virtual `getClass` answers `receiver_tag`,
/// between real vanilla and the port, and against the answer the hierarchy gives. Returns the number of true and false answers.
fn probe_class_slots(failures: &mut Vec<String>, label: &str, receiver_tag: u32, this: u32, names: &[(String, Vec<u8>, u32)], casts: &[(String, u32)]) -> (u32, u32) {
    let (mut trues, mut falses) = (0u32, 0u32);
    let pointer = this as *const u32;
    for body in TESTED {
        let slots = body.slots();
        let mut accepted_objects = body.accepted_tags();
        accepted_objects.push(receiver_tag);
        let accepted_texts: Vec<Vec<u8>> = accepted_objects.iter().map(|&tag| object_bytes(tag)).collect();
        let body_label = format!("{label} {body:?}");

        expect(failures, &format!("{body_label} getClass real"), (slots.real_get_class)(this), body.tag());
        expect(failures, &format!("{body_label} getClass port"), unsafe { (slots.port_get_class)(pointer) } as u32, body.tag());

        for (name_label, text, object) in names {
            let accepted = accepted_texts.contains(text) as u32;
            let real_answer = (slots.real_is_class)(this, *object);
            let port_answer = unsafe { (slots.port_is_class)(pointer, *object as *const i8) };
            expect(failures, &format!("{body_label} isClass({name_label}) real"), real_answer, accepted);
            expect(failures, &format!("{body_label} isClass({name_label}) port"), port_answer, accepted);
            if port_answer == 1 {
                trues += 1;
            } else {
                falses += 1;
            }
        }
        for (cast_label, candidate) in casts {
            let accepted = accepted_objects.contains(candidate) as u32;
            let real_answer = (slots.real_is_cast_class)(this, *candidate);
            let port_answer = unsafe { (slots.port_is_cast_class)(pointer, *candidate as *const i8) };
            expect(failures, &format!("{body_label} isCastClass({cast_label}) real"), real_answer, accepted);
            expect(failures, &format!("{body_label} isCastClass({cast_label}) port"), port_answer, accepted);
            if port_answer == 1 {
                trues += 1;
            } else {
                falses += 1;
            }
        }
    }
    (trues, falses)
}

/// The receiver's own vtable slots: `getClass` answers the class's tag, and `isClass` and `isCastClass` accept it and reject a
/// wrong tag, so the slot reaches the class's own body and not an inherited one.
fn check_vtable_slots(failures: &mut Vec<String>, label: &str, class: Class, this: u32) {
    let tag = class.tag();
    expect(failures, &format!("{label} virtual getClass"), virtual_get_class(this), tag);
    let is_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_IS_CLASS) };
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(this, VTABLE_IS_CAST_CLASS) };
    let wrong = string_object(b"x");
    expect(failures, &format!("{label} virtual isClass(own tag)"), unsafe { is_class(this, tag) }, 1);
    expect(failures, &format!("{label} virtual isClass(scenery tag)"), unsafe { is_class(this, scenery_class_tag()) }, 1);
    expect(failures, &format!("{label} virtual isClass(wrong)"), unsafe { is_class(this, wrong) }, 0);
    expect(failures, &format!("{label} virtual isCastClass(own tag)"), unsafe { is_cast_class(this, tag) }, 1);
    expect(failures, &format!("{label} virtual isCastClass(scenery tag)"), unsafe { is_cast_class(this, scenery_class_tag()) }, 1);
    expect(failures, &format!("{label} virtual isCastClass(wrong)"), unsafe { is_cast_class(this, wrong) }, 0);
}

/// `ZTSCENERYSUBTYPES_CLASS_SLOTS`
pub(crate) fn run_ztscenerysubtypes_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let (mut trues, mut falses) = (0u32, 0u32);
    for receiver in RECEIVERS {
        for fill in FILLS {
            let fixture = ReceiverFixture::new(receiver, fill);
            let label = format!("{receiver:?} fill={fill:#x}");
            expect(&mut failures, &format!("{label} virtual getClass"), virtual_get_class(fixture.address()), receiver.tag());
            if receiver != Class::Animal {
                check_vtable_slots(&mut failures, &label, receiver, fixture.address());
            }
            let (receiver_trues, receiver_falses) = probe_class_slots(&mut failures, &label, receiver.tag(), fixture.address(), &names, &casts);
            trues += receiver_trues;
            falses += receiver_falses;
            expect(&mut failures, &format!("{label} guard intact"), fixture.guard_intact(), true);
        }
    }
    if trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: true answers={trues} false answers={falses}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: true={trues} false={falses}"));
    finish_test(test_name, failures, failure_log)
}
/// `ZTSCENERYSUBTYPES_LIVE_TYPES`
pub(crate) fn run_ztscenerysubtypes_live_types_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_LIVE_TYPES";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let base = get_module_base("zoo.exe") as u32;

    let types = live_types();
    let mut per_class = [0u32; TESTED.len()];
    let (mut probed, mut trues, mut falses) = (0u32, 0u32, 0u32);
    for &entity_type in &types {
        let label = format!("type {entity_type:#x}");
        let receiver_tag = virtual_get_class(entity_type);
        let mut live_names = names.clone();
        let mut live_casts = casts.clone();
        let receiver_text = object_bytes(receiver_tag);
        live_names.push(("receiver tag text".to_string(), receiver_text.clone(), string_object(&receiver_text)));
        live_casts.push(("receiver tag object".to_string(), receiver_tag));
        let (type_trues, type_falses) = probe_class_slots(&mut failures, &label, receiver_tag, entity_type, &live_names, &live_casts);
        trues += type_trues;
        falses += type_falses;
        probed += 1;

        let vtable: u32 = get_from_memory(entity_type);
        for (index, class) in TESTED.iter().enumerate() {
            if vtable == base + class.vtable_rva() {
                check_vtable_slots(&mut failures, &format!("{label} {class:?}"), *class, entity_type);
                per_class[index] += 1;
            }
        }
    }

    for (index, class) in TESTED.iter().enumerate() {
        if per_class[index] == 0 {
            fail(&mut failures, format!("vacuous run: no live {class:?} type"));
        }
    }
    if probed == 0 || trues == 0 || falses == 0 {
        fail(&mut failures, format!("vacuous run: types={probed} true={trues} false={falses}"));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={probed} fence={} path={} food={} tank wall={} tank filter={} rubble={} true={trues} false={falses}",
            per_class[0], per_class[1], per_class[2], per_class[3], per_class[4], per_class[5]
        ),
    );
    finish_test(test_name, failures, failure_log)
}
// ---------------------------------------------------------------------------------------------- //
// Behaviour entries: ZTRubbleType::isWalkableBy, ZTFoodType::changeCharacteristic and
// ZTTankFilterType::changeCharacteristic
// ---------------------------------------------------------------------------------------------- //

const ENTITY_TYPE_OFFSET: u32 = 0x128;
const TYPE_WALKABLE: u32 = 0x56;
const TYPE_WALKABLE_BY_TALL: u32 = 0x57;
const TYPE_IS_TALL: u32 = 0x58;
const RAMPAGE_CHANCE: u32 = 0x3f8;
const ANIMAL_TYPE_EXTENT: u32 = 0x410;
const FAKE_UNIT_FLAG: u32 = 0x60;
const FAKE_ANIMAL_FLAG: u32 = 0x64;
const FAKE_MAINT_FLAG: u32 = 0x60;
const ENTITY_WORDS: usize = 0x100;
const PURCHASE_COST: u32 = 0x100;
const DIRTY_FLAGS: u32 = 0x1f0;
const DECAY_TIME: u32 = 0x170;
const MAINT_WORDS: usize = 0x80;
const WORLD_VTABLE_FIND_TYPES: u32 = 0x14;
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const WORLD_ENTITY_BEGIN: u32 = 0x80;
const WORLD_ENTITY_END: u32 = 0x84;
const UNIT_TYPE_TAG_RVA: u32 = 0x0023_86b0;
const MOVE_MODE_FREE: u32 = 1;
const MOVE_MODE_PATH: u32 = 2;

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

fn first_difference(actual: &[u8], expected: &[u8]) -> Option<usize> {
    actual.iter().zip(expected).position(|(a, b)| a != b)
}

fn leak_words(words: Vec<u32>) -> u32 {
    Box::leak(words.into_boxed_slice()).as_ptr() as u32
}

fn thiscall_address_1(function: extern "thiscall" fn(u32, u32) -> u32) -> u32 {
    function as *const () as usize as u32
}

/// A fake type's `isCastClass`: the unit flag for the unit tag, the animal flag for the animal tag, zero for any other tag, with
/// garbage in the upper three bytes.
extern "thiscall" fn fake_cast_by_tag(this: u32, tag: u32) -> u32 {
    let answer = if tag == module_address(UNIT_TYPE_TAG_RVA) {
        get_from_memory::<u32>(this + FAKE_UNIT_FLAG)
    } else if tag == animal_class_tag() {
        get_from_memory::<u32>(this + FAKE_ANIMAL_FLAG)
    } else {
        0
    };
    0xabcd_ef00 | (answer & 0xff)
}

/// A maintenance-type stand-in's `isCastClass`: the flag at `+0x60` whatever the tag, garbage in the upper three bytes.
extern "thiscall" fn fake_cast_by_flag(this: u32, _tag: u32) -> u32 {
    0xabcd_ef00 | (get_from_memory::<u32>(this + FAKE_MAINT_FLAG) & 0xff)
}

// ----------------------------------------------- rubble isWalkableBy ----------------------------------------------- //

#[derive(Clone, Copy, Debug)]
struct RubbleCase {
    is_unit: bool,
    is_animal: bool,
    move_mode: u32,
    is_tall: u8,
    walkable: u8,
    walkable_by_tall: u8,
    rampage_chance: i32,
}

/// The answer's low byte worked out from the `.asm`.
fn rubble_model(case: RubbleCase) -> u32 {
    let base = if case.is_unit && case.move_mode == MOVE_MODE_FREE {
        1
    } else if case.is_tall != 0 {
        case.walkable_by_tall as u32
    } else {
        case.walkable as u32
    };
    if base != 0 || !case.is_animal {
        return base;
    }
    (case.rampage_chance > 0) as u32
}

/// A rubble receiver, a fake entity type and a fake entity configured by `case`.
struct RubbleScene {
    rubble: ReceiverFixture,
    _type_block: FakeObject<class::AnyEntityType>,
    entity_block: Box<[u32]>,
}

fn rubble_scene(case: RubbleCase) -> RubbleScene {
    let rubble = ReceiverFixture::new(Class::Rubble, 0);
    let vtable = {
        let mut vtable = vec![0u32; 0x20];
        vtable[VTABLE_IS_CAST_CLASS as usize / 4] = thiscall_address_1(fake_cast_by_tag);
        leak_words(vtable)
    };
    let type_block = FakeObject::<class::AnyEntityType>::new();
    let type_address = type_block.as_ptr() as u32;
    save_to_memory::<u32>(type_address, vtable);
    save_to_memory::<u32>(type_address + FAKE_UNIT_FLAG, case.is_unit as u32);
    save_to_memory::<u32>(type_address + FAKE_ANIMAL_FLAG, case.is_animal as u32);
    save_to_memory::<u8>(type_address + TYPE_IS_TALL, case.is_tall);
    save_to_memory::<i32>(type_address + RAMPAGE_CHANCE, case.rampage_chance);
    let entity_block = vec![0x7777_7777u32; ENTITY_WORDS].into_boxed_slice();
    let entity_address = entity_block.as_ptr() as u32;
    save_to_memory::<u32>(entity_address + ENTITY_TYPE_OFFSET, type_address);
    save_to_memory::<u32>(entity_address + crate::bfunit::bfunit_offsets::MOVE_MODE, case.move_mode);
    save_to_memory::<u8>(rubble.address() + TYPE_WALKABLE, case.walkable);
    save_to_memory::<u8>(rubble.address() + TYPE_WALKABLE_BY_TALL, case.walkable_by_tall);
    RubbleScene { rubble, _type_block: type_block, entity_block }
}

/// `(real, port)` low bytes of `ZTRubbleType::isWalkableBy(this, entity)`.
fn rubble_is_walkable_by_poles(this: u32, entity: u32) -> (u32, u32) {
    let real = rubble_real::is_walkable_by(this, entity) & 0xff;
    let port = unsafe { ztrubbletype::IS_WALKABLE_BY.hooked()(this as *const u32, entity as *const u32) } & 0xff;
    (real, port)
}

/// `ZTSCENERYSUBTYPES_RUBBLE_IS_WALKABLE_BY`
pub(crate) fn run_ztscenerysubtypes_rubble_is_walkable_by_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_RUBBLE_IS_WALKABLE_BY";
    let mut failures: Vec<String> = Vec::new();
    let (mut probes, mut trues, mut falses, mut rampage_trues) = (0u32, 0u32, 0u32, 0u32);
    for is_unit in [false, true] {
        for is_animal in [false, true] {
            for move_mode in [MOVE_MODE_FREE, MOVE_MODE_PATH] {
                for is_tall in [0u8, 1] {
                    for walkable in [0u8, 1] {
                        for walkable_by_tall in [0u8, 1] {
                            for rampage_chance in [i32::MIN, -5, 0, 1, 100, i32::MAX] {
                                let case = RubbleCase { is_unit, is_animal, move_mode, is_tall, walkable, walkable_by_tall, rampage_chance };
                                let scene = rubble_scene(case);
                                let (real, port) = rubble_is_walkable_by_poles(scene.rubble.address(), scene.entity_block.as_ptr() as u32);
                                let expected = rubble_model(case);
                                let label = format!("{case:?}");
                                expect(&mut failures, &format!("{label} real"), real, expected);
                                expect(&mut failures, &format!("{label} port"), port, expected);
                                expect(&mut failures, &format!("{label} guard intact"), scene.rubble.guard_intact(), true);
                                probes += 1;
                                if port == 1 {
                                    trues += 1;
                                    let base_refuses = !(is_unit && move_mode == MOVE_MODE_FREE) && (if is_tall != 0 { walkable_by_tall } else { walkable }) == 0;
                                    if is_animal && base_refuses {
                                        rampage_trues += 1;
                                    }
                                } else {
                                    falses += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // A null entity: the base answer alone (the type's `walkable` byte).
    for walkable in [0u8, 1] {
        let scene = rubble_scene(RubbleCase { is_unit: false, is_animal: true, move_mode: MOVE_MODE_PATH, is_tall: 0, walkable, walkable_by_tall: 0, rampage_chance: 100 });
        let (real, port) = rubble_is_walkable_by_poles(scene.rubble.address(), 0);
        expect(&mut failures, &format!("null entity walkable={walkable} real"), real, walkable as u32);
        expect(&mut failures, &format!("null entity walkable={walkable} port"), port, walkable as u32);
    }

    // An entity whose type is null: vanilla reads the null type's vtable; the port answers the base's `0`.
    {
        let scene = rubble_scene(RubbleCase { is_unit: false, is_animal: true, move_mode: MOVE_MODE_PATH, is_tall: 0, walkable: 0, walkable_by_tall: 0, rampage_chance: 100 });
        let entity = scene.entity_block.as_ptr() as u32;
        save_to_memory::<u32>(entity + ENTITY_TYPE_OFFSET, 0);
        let port = unsafe { ztrubbletype::IS_WALKABLE_BY.hooked()(scene.rubble.address() as *const u32, entity as *const u32) } & 0xff;
        expect(&mut failures, "null entity type port", port, 0);
    }

    if trues == 0 || falses == 0 || rampage_trues == 0 {
        fail(&mut failures, format!("vacuous run: true={trues} false={falses} rampage-only true={rampage_trues}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: probes={probes} true={trues} false={falses} rampage={rampage_trues}"));
    finish_test(test_name, failures, failure_log)
}
// ------------------------------------------- food changeCharacteristic -------------------------------------------- //

/// `setCharacteristic`'s arithmetic on one `i32`.
fn changed(current: i32, value: i32, change_type: u32) -> i32 {
    match change_type {
        0 => current.wrapping_add(value),
        1 => value,
        2 => current.wrapping_add(current.wrapping_mul(value) / 100),
        _ => current,
    }
}

/// The cost after `changeCharacteristic(0, value, change_type)` for the cases where every step is exact in `f32` (the
/// whole-cent integers stay within 24 bits); `None` elsewhere.
fn food_model(cost: f32, value: i32, change_type: u32) -> Option<f32> {
    let cents = (cost * 100.0).trunc();
    if !(-16_777_216.0..=16_777_216.0).contains(&cents) {
        return None;
    }
    let after = changed(cents as i32, value, change_type);
    if after.unsigned_abs() > 1 << 24 {
        return None;
    }
    Some(after as f32 * 0.01)
}

const COSTS: [f32; 17] = [
    0.0, 1.0, 0.01, 0.29, 12.34, 99.99, 250.5, 1234.5678, 100_000.0, 167_772.0, 21_474_836.0, 43_000_000.0, 1.0e12, 1.0e20, -5.5, -1.0e20, f32::NAN,
];
const CHARACTERISTICS: [i32; 5] = [-1, 0, 1, 2, i32::MAX];
const VALUES: [i32; 7] = [0, 7, -50, 150, 100_000_000, i32::MAX, i32::MIN];
const CHANGE_TYPES: [u32; 4] = [0, 1, 2, 3];

/// `ZTSCENERYSUBTYPES_FOOD_CHANGE_CHARACTERISTIC`
pub(crate) fn run_ztscenerysubtypes_food_change_characteristic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_FOOD_CHANGE_CHARACTERISTIC";
    let mut failures: Vec<String> = Vec::new();
    let (mut probes, mut modelled, mut changed_costs, mut out_of_range) = (0u32, 0u32, 0u32, 0u32);
    let extent = Class::Food.extent();
    for fill in FILLS {
        let fixture = ReceiverFixture::new(Class::Food, fill);
        let this = fixture.address();
        for cost in COSTS {
            let mut initial = read_image(this, extent);
            initial[PURCHASE_COST as usize..PURCHASE_COST as usize + 4].copy_from_slice(&cost.to_bits().to_le_bytes());
            for characteristic in CHARACTERISTICS {
                for value in VALUES {
                    for change_type in CHANGE_TYPES {
                        let label = format!("fill={fill:#x} cost={cost} characteristic={characteristic} value={value} type={change_type}");
                        write_image(this, &initial);
                        food_real::change_characteristic(this, characteristic, value, change_type);
                        let real = read_image(this, extent);
                        write_image(this, &initial);
                        unsafe { ztfoodtype::CHANGE_CHARACTERISTIC.hooked()(this as *const u32, characteristic, value, change_type) };
                        let port = read_image(this, extent);
                        if let Some(at) = first_difference(&port, &real) {
                            fail(&mut failures, format!("{label}: port image differs from real first at +{at:#x}: {:#04x} against {:#04x}", port[at], real[at]));
                        }
                        probes += 1;
                        if characteristic != 0 {
                            if port != initial {
                                fail(&mut failures, format!("{label}: a characteristic other than 0 changed the type"));
                            }
                            continue;
                        }
                        let cost_range = PURCHASE_COST as usize..PURCHASE_COST as usize + 4;
                        if port[..cost_range.start] != initial[..cost_range.start] || port[cost_range.end..] != initial[cost_range.end..] {
                            fail(&mut failures, format!("{label}: bytes other than the purchase cost changed"));
                        }
                        let after = f32::from_bits(u32::from_le_bytes(port[cost_range].try_into().unwrap()));
                        if let Some(expected) = food_model(cost, value, change_type) {
                            modelled += 1;
                            if after.to_bits() != expected.to_bits() {
                                fail(&mut failures, format!("{label}: cost {after} ({:#x}), model {expected} ({:#x})", after.to_bits(), expected.to_bits()));
                            }
                        }
                        if after.to_bits() != cost.to_bits() {
                            changed_costs += 1;
                        }
                        if !(cost * 100.0).is_finite() || (cost * 100.0).abs() >= 2_147_483_648.0 {
                            out_of_range += 1;
                        }
                    }
                }
            }
        }
        expect(&mut failures, &format!("fill={fill:#x} guard intact"), fixture.guard_intact(), true);
    }
    if modelled == 0 || changed_costs == 0 || out_of_range == 0 {
        fail(&mut failures, format!("vacuous run: modelled={modelled} changed={changed_costs} out-of-range={out_of_range}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: probes={probes} modelled={modelled} changed={changed_costs} out_of_range={out_of_range}"));
    finish_test(test_name, failures, failure_log)
}
// --------------------------------------- tank filter changeCharacteristic ----------------------------------------- //

static SELF_CALLS: Mutex<Vec<[u32; 4]>> = Mutex::new(Vec::new());
static FIND_LOG: Mutex<Vec<[u32; 4]>> = Mutex::new(Vec::new());
static FAKE_MAINTS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Stands in for the filter's own `changeCharacteristic` vtable slot: logs `(this, characteristic, value, type)`.
extern "thiscall" fn fake_self_call(this: u32, characteristic: i32, value: i32, change_type: u32) {
    SELF_CALLS.lock().unwrap().push([this, characteristic as u32, value as u32, change_type]);
}

/// `BFWorldMgr::findTypes` stand-in: logs `(world, class tag, category, name)` and hands back the fake maintenance types in a
/// pool buffer the caller returns to the pool.
extern "thiscall" fn fake_find_types(world: u32, out: u32, class: u32, category: u32, name: u32) -> u32 {
    FIND_LOG.lock().unwrap().push([world, class, category, name]);
    let maints = FAKE_MAINTS.lock().unwrap().clone();
    // Like the real `findTypes`, always initialise the out-vector: vanilla's caller leaves it uninitialised.
    for word in 0..3 {
        save_to_memory::<u32>(out + 4 * word, 0);
    }
    if !maints.is_empty() {
        let buffer = pool_buffer(4 * maints.len() as u32);
        for (index, maint) in maints.iter().enumerate() {
            save_to_memory::<u32>(buffer + 4 * index as u32, *maint);
        }
        let end = buffer + 4 * maints.len() as u32;
        save_to_memory::<u32>(out, buffer);
        save_to_memory::<u32>(out + 4, end);
        save_to_memory::<u32>(out + 8, end);
    }
    out
}

struct FakeWorld {
    words: FakeObject<class::ZtWorldMgr>,
    _vtable: Box<[u32; 0x20]>,
}

impl FakeWorld {
    fn new() -> Self {
        let mut vtable = Box::new([0u32; 0x20]);
        vtable[WORLD_VTABLE_FIND_TYPES as usize / 4] = (fake_find_types as extern "thiscall" fn(u32, u32, u32, u32, u32) -> u32) as *const () as usize as u32;
        let mut words = FakeObject::<class::ZtWorldMgr>::new();
        words[0] = vtable.as_ptr() as u32;
        Self { words, _vtable: vtable }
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

/// A maintenance-type stand-in: `passes` is its `isCastClass` answer, the dirty word is seeded with `dirty`.
fn fake_maint(vtable: u32, passes: bool, dirty: u16) -> Box<[u32]> {
    let block = vec![0xdddd_dddd_u32; MAINT_WORDS].into_boxed_slice();
    let address = block.as_ptr() as u32;
    save_to_memory::<u32>(address, vtable);
    save_to_memory::<u32>(address + FAKE_MAINT_FLAG, passes as u32);
    save_to_memory::<u16>(address + DIRTY_FLAGS, dirty);
    block
}

/// A filter receiver whose vtable is the class's own with the `changeCharacteristic` slot (`+0x4c`) replaced by a recording stub.
fn filter_with_scripted_slot(decay_time: i32) -> ReceiverFixture {
    let fixture = ReceiverFixture::new(Class::TankFilter, 0x1111_1111);
    let real_vtable: u32 = get_from_memory(fixture.address());
    let mut vtable: Vec<u32> = (0..42u32).map(|slot| get_from_memory::<u32>(real_vtable + slot * 4)).collect();
    vtable[0x4c / 4] = (fake_self_call as extern "thiscall" fn(u32, i32, i32, u32)) as *const () as usize as u32;
    save_to_memory::<u32>(fixture.address(), leak_words(vtable));
    save_to_memory::<i32>(fixture.address() + DECAY_TIME, decay_time);
    fixture
}

#[derive(Debug, PartialEq)]
struct FilterOutcome {
    filter: Vec<u8>,
    dirty: Vec<u16>,
    self_calls: Vec<[u32; 4]>,
    find_calls: Vec<[u32; 4]>,
    refresh: (u8, u32),
    pool: Vec<u32>,
}

fn run_filter_pole(real_pole: bool, fixture: &ReceiverFixture, world: &FakeWorld, maints: &[(u32, u16)], characteristic: i32, value: i32, change_type: u32) -> FilterOutcome {
    let this = fixture.address();
    restore_staffinfo_refresh_state((0, 0));
    SELF_CALLS.lock().unwrap().clear();
    FIND_LOG.lock().unwrap().clear();
    let pool_before = pool_lengths();
    with_world(world.address(), || {
        if real_pole {
            tank_filter_real::change_characteristic(this, characteristic, value, change_type);
        } else {
            unsafe { zttankfiltertype::CHANGE_CHARACTERISTIC.hooked()(this as *const u32, characteristic, value, change_type) };
        }
    });
    let pool_after = pool_lengths();
    FilterOutcome {
        filter: read_image(this, Class::TankFilter.extent()),
        dirty: maints.iter().map(|&(maint, _)| get_from_memory::<u16>(maint + DIRTY_FLAGS)).collect(),
        self_calls: std::mem::take(&mut *SELF_CALLS.lock().unwrap()),
        find_calls: std::mem::take(&mut *FIND_LOG.lock().unwrap()),
        refresh: staffinfo_refresh_state(),
        pool: pool_after.iter().zip(&pool_before).map(|(after, before)| after.wrapping_sub(*before)).collect(),
    }
}

/// `ZTSCENERYSUBTYPES_TANK_FILTER_CHANGE_CHARACTERISTIC`
pub(crate) fn run_ztscenerysubtypes_tank_filter_change_characteristic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_TANK_FILTER_CHANGE_CHARACTERISTIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let saved_refresh = staffinfo_refresh_state();
    let maint_tag = unit_type_class_tag(TypeClass::Maint);
    let maint_vtable = {
        let mut vtable = vec![0u32; 0x20];
        vtable[VTABLE_IS_CAST_CLASS as usize / 4] = thiscall_address_1(fake_cast_by_flag);
        leak_words(vtable)
    };

    let world = FakeWorld::new();
    let (mut probes, mut marked, mut refreshes) = (0u32, 0u32, 0u32);
    for dirty_seed in [0x0000u16, 0xfffb, 0xab00, 0x0004] {
        let blocks = [fake_maint(maint_vtable, true, dirty_seed), fake_maint(maint_vtable, false, dirty_seed), fake_maint(maint_vtable, true, dirty_seed), fake_maint(maint_vtable, true, 0x1234)];
        let addresses: Vec<u32> = blocks.iter().map(|block| block.as_ptr() as u32).collect();
        // Passing, failing, null and repeated entries, as the vector can hold.
        let listed = vec![addresses[0], addresses[1], 0, addresses[2], addresses[0], addresses[3]];
        let seeds = [dirty_seed, dirty_seed, dirty_seed, 0x1234u16];
        let maints: Vec<(u32, u16)> = addresses.iter().copied().zip(seeds).collect();
        for list in [listed, Vec::new()] {
            *FAKE_MAINTS.lock().unwrap() = list.clone();
            for decay_time in [200, 1, -3, 0] {
                for characteristic in [-1, 0, 1, 7, i32::MAX] {
                    for (value, change_type) in [(0, 0), (7, 1), (-50, 2), (i32::MAX, 3)] {
                        let label = format!("dirty={dirty_seed:#x} listed={} decay={decay_time} characteristic={characteristic} value={value} type={change_type}", list.len());
                        let fixture = filter_with_scripted_slot(decay_time);
                        let this = fixture.address();
                        let initial_filter = read_image(this, Class::TankFilter.extent());
                        let reset = || {
                            for &(maint, seed) in &maints {
                                save_to_memory::<u16>(maint + DIRTY_FLAGS, seed);
                            }
                        };

                        let mut expected_dirty: Vec<u16> = seeds.to_vec();
                        if characteristic == 0 {
                            for (index, &(maint, _)) in maints.iter().enumerate() {
                                if list.contains(&maint) && get_from_memory::<u32>(maint + FAKE_MAINT_FLAG) & 0xff == 1 {
                                    expected_dirty[index] |= 4;
                                    marked += 1;
                                }
                            }
                        }
                        let expected_self_calls: Vec<[u32; 4]> = if characteristic == 0 && decay_time != 0 { vec![[this, decay_time as u32, value as u32, change_type]] } else { Vec::new() };
                        let expected_find_calls: Vec<[u32; 4]> = if characteristic == 0 { vec![[world.address(), maint_tag, 0, 0]] } else { Vec::new() };

                        // With a zero decay time vanilla recurses without end through the real slot; the stub here would end the
                        // recursion after one call, so only the port runs for that case.
                        reset();
                        let real = (decay_time != 0).then(|| run_filter_pole(true, &fixture, &world, &maints, characteristic, value, change_type));
                        reset();
                        let port = run_filter_pole(false, &fixture, &world, &maints, characteristic, value, change_type);

                        if let Some(real) = &real {
                            if real != &port {
                                fail(&mut failures, format!("{label}: port outcome {port:x?} differs from real {real:x?}"));
                            }
                        }
                        if port.filter != initial_filter {
                            fail(&mut failures, format!("{label}: the filter type's bytes changed"));
                        }
                        if port.dirty != expected_dirty {
                            fail(&mut failures, format!("{label}: dirty words {:x?}, expected {expected_dirty:x?}", port.dirty));
                        }
                        if port.self_calls != expected_self_calls {
                            fail(&mut failures, format!("{label}: self calls {:x?}, expected {expected_self_calls:x?}", port.self_calls));
                        }
                        if port.find_calls != expected_find_calls {
                            fail(&mut failures, format!("{label}: findTypes calls {:x?}, expected {expected_find_calls:x?}", port.find_calls));
                        }
                        let refreshed = port.refresh.0 == 1 || port.refresh.1 == 1000;
                        if refreshed != (characteristic == 0) || (characteristic != 0 && port.refresh != (0, 0)) {
                            fail(&mut failures, format!("{label}: staff-info refresh state {:?}, expected refreshed={}", port.refresh, characteristic == 0));
                        }
                        if port.pool.iter().any(|&delta| delta != 0) {
                            fail(&mut failures, format!("{label}: pool freelists changed by {:?}", port.pool));
                        }
                        if characteristic == 0 {
                            refreshes += 1;
                        }
                        probes += 1;
                    }
                }
            }
        }
        reset_dirty(&maints);
        drop(blocks);
    }
    FAKE_MAINTS.lock().unwrap().clear();
    restore_staffinfo_refresh_state(saved_refresh);
    if marked == 0 || refreshes == 0 {
        fail(&mut failures, format!("vacuous run: marked={marked} refreshes={refreshes}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: probes={probes} marked={marked} refreshes={refreshes}"));
    finish_test(test_name, failures, failure_log)
}
fn reset_dirty(maints: &[(u32, u16)]) {
    for &(maint, seed) in maints {
        save_to_memory::<u16>(maint + DIRTY_FLAGS, seed);
    }
}

// ---------------------------------------------- live zoo: all three ---------------------------------------------- //

fn live_types_where(is_class: impl Fn(u32) -> bool) -> Vec<u32> {
    live_types().into_iter().filter(|&entity_type| is_class(entity_type)).collect()
}

/// `ZTSCENERYSUBTYPES_BEHAVIOUR_LIVE`: every live rubble type against every live entity, every live food type's cost and the
/// live filter type against the live world manager's maintenance types, each real against the port with every touched word put
/// back after each call.
pub(crate) fn run_ztscenerysubtypes_behaviour_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_BEHAVIOUR_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let class_of = |class: Class| move |entity_type: u32| get_from_memory::<u32>(entity_type) == base + class.vtable_rva();

    let rubble_types = live_types_where(class_of(Class::Rubble));
    let food_types = live_types_where(class_of(Class::Food));
    let filter_types = live_types_where(class_of(Class::TankFilter));
    if rubble_types.is_empty() || food_types.is_empty() || filter_types.is_empty() {
        fail(&mut failures, format!("vacuous run: rubble={} food={} filter={}", rubble_types.len(), food_types.len(), filter_types.len()));
    }

    let world: u32 = get_from_memory(module_address(WORLD_MGR_RVA));
    let (begin, end): (u32, u32) = (get_from_memory(world + WORLD_ENTITY_BEGIN), get_from_memory(world + WORLD_ENTITY_END));
    let entities: Vec<u32> = (begin..end).step_by(4).map(get_from_memory::<u32>).collect();
    let (mut walk_probes, mut walk_trues, mut walk_falses) = (0u32, 0u32, 0u32);
    for &rubble in &rubble_types {
        for &entity in entities.iter().chain([&0u32]) {
            let (real, port) = rubble_is_walkable_by_poles(rubble, entity);
            if real != port {
                fail(&mut failures, format!("rubble {rubble:#x} entity {entity:#x}: port {port}, real {real}"));
            }
            walk_probes += 1;
            if port == 1 {
                walk_trues += 1;
            } else {
                walk_falses += 1;
            }
        }
    }
    if walk_falses == 0 {
        fail(&mut failures, format!("vacuous rubble run: true={walk_trues} false={walk_falses}"));
    }

    // Second pass: no live animal type rampages, so give each one a start chance to reach the animal branch with live entities.
    let animal_tag = animal_class_tag();
    let mut animal_types: Vec<u32> = Vec::new();
    for &entity in &entities {
        let entity_type: u32 = if entity == 0 { 0 } else { get_from_memory(entity + ENTITY_TYPE_OFFSET) };
        if entity_type != 0 && !animal_types.contains(&entity_type) {
            let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
            let answer = unsafe { is_cast_class(entity_type, animal_tag) };
            if answer & 0xff != 0 {
                animal_types.push(entity_type);
            }
        }
    }
    let saved_chances: Vec<i32> = animal_types.iter().map(|&animal| get_from_memory::<i32>(animal + RAMPAGE_CHANCE)).collect();
    for &chance in &[100, 0, -1] {
        for &animal in &animal_types {
            save_to_memory::<i32>(animal + RAMPAGE_CHANCE, chance);
        }
        let mut pass_trues = 0u32;
        for &rubble in &rubble_types {
            for &entity in &entities {
                let (real, port) = rubble_is_walkable_by_poles(rubble, entity);
                if real != port {
                    fail(&mut failures, format!("rubble {rubble:#x} entity {entity:#x} rampage chance {chance}: port {port}, real {real}"));
                }
                walk_probes += 1;
                pass_trues += port;
            }
        }
        if (chance > 0) != (pass_trues > 0) {
            fail(&mut failures, format!("rampage chance {chance}: {pass_trues} live pairs walkable"));
        }
        walk_trues += pass_trues;
    }
    for (&animal, &chance) in animal_types.iter().zip(&saved_chances) {
        save_to_memory::<i32>(animal + RAMPAGE_CHANCE, chance);
    }
    if walk_trues == 0 || animal_types.is_empty() {
        fail(&mut failures, format!("vacuous rubble run: true={walk_trues} animal types={}", animal_types.len()));
    }

    let mut food_probes = 0u32;
    for &food in &food_types {
        let initial = read_image(food, Class::Food.extent());
        for characteristic in [0, 1] {
            for (value, change_type) in [(0, 0), (150, 0), (-50, 0), (7, 1), (-10, 2), (25, 2), (5, 3)] {
                food_real::change_characteristic(food, characteristic, value, change_type);
                let real = read_image(food, Class::Food.extent());
                write_image(food, &initial);
                unsafe { ztfoodtype::CHANGE_CHARACTERISTIC.hooked()(food as *const u32, characteristic, value, change_type) };
                let port = read_image(food, Class::Food.extent());
                write_image(food, &initial);
                if let Some(at) = first_difference(&port, &real) {
                    fail(&mut failures, format!("food {food:#x} characteristic={characteristic} value={value} type={change_type}: port differs from real first at +{at:#x}"));
                }
                food_probes += 1;
            }
        }
    }

    let maint_tag = unit_type_class_tag(TypeClass::Maint);
    let maint_types: Vec<u32> = live_types_where(|entity_type| {
        let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_IS_CAST_CLASS) };
        let answer = unsafe { is_cast_class(entity_type, maint_tag) };
        answer & 0xff != 0
    });
    if maint_types.is_empty() {
        fail(&mut failures, "vacuous run: no live maintenance type".to_string());
    }
    let saved_refresh = staffinfo_refresh_state();
    let mut filter_probes = 0u32;
    for &filter in &filter_types {
        let initial_filter = read_image(filter, Class::TankFilter.extent());
        let initial_dirty: Vec<u16> = maint_types.iter().map(|&maint| get_from_memory::<u16>(maint + DIRTY_FLAGS)).collect();
        for dirty in [0u16, 0xfffb] {
            for characteristic in [0, 1] {
                let mut outcomes: Vec<(Vec<u16>, (u8, u32))> = Vec::new();
                for real_pole in [true, false] {
                    for &maint in &maint_types {
                        save_to_memory::<u16>(maint + DIRTY_FLAGS, dirty);
                    }
                    restore_staffinfo_refresh_state((0, 0));
                    if real_pole {
                        tank_filter_real::change_characteristic(filter, characteristic, 5, 1);
                    } else {
                        unsafe { zttankfiltertype::CHANGE_CHARACTERISTIC.hooked()(filter as *const u32, characteristic, 5, 1) };
                    }
                    outcomes.push((maint_types.iter().map(|&maint| get_from_memory::<u16>(maint + DIRTY_FLAGS)).collect(), staffinfo_refresh_state()));
                    if read_image(filter, Class::TankFilter.extent()) != initial_filter {
                        fail(&mut failures, format!("filter {filter:#x}: the type's bytes changed"));
                    }
                }
                if outcomes[0] != outcomes[1] {
                    fail(&mut failures, format!("filter {filter:#x} dirty={dirty:#x} characteristic={characteristic}: port {:x?}, real {:x?}", outcomes[1], outcomes[0]));
                }
                if characteristic == 0 && outcomes[1].0.iter().any(|&word| word & 4 == 0) {
                    fail(&mut failures, format!("filter {filter:#x}: a live maintenance type was not marked"));
                }
                filter_probes += 1;
            }
        }
        for (&maint, &word) in maint_types.iter().zip(&initial_dirty) {
            save_to_memory::<u16>(maint + DIRTY_FLAGS, word);
        }
    }
    restore_staffinfo_refresh_state(saved_refresh);

    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: rubble types={} entities={} walk probes={walk_probes} food types={} food probes={food_probes} filter types={} maint types={} filter probes={filter_probes}",
            rubble_types.len(),
            entities.len(),
            food_types.len(),
            filter_types.len(),
            maint_types.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}
// ---------------------------------------------- createEntity factories ---------------------------------------------- //

const VTABLE_CREATE_ENTITY: u32 = 0x5c;
/// An entity's vtable slot `+0x18`: the deleting destructor, taking the delete flag.
const ENTITY_VTABLE_DELETING_DESTRUCTOR: u32 = 0x18;
const SIZE_PROBE_ATTEMPTS: u32 = 3;

impl Class {
    /// The instance class this type class builds: its vtable and size.
    fn instance(self) -> (u32, u32) {
        match self {
            Class::Fence => (VTABLE_ZTFENCE, ZTFENCE_SIZE as u32),
            Class::Path => (VTABLE_ZTPATH, ZTPATH_SIZE as u32),
            Class::Food => (VTABLE_ZTFOOD, ZTFOOD_SIZE as u32),
            Class::TankWall => (VTABLE_ZTTANKWALL, ZTTANKWALL_SIZE as u32),
            Class::TankFilter => (VTABLE_ZTTANKFILTER, ZTTANKFILTER_SIZE as u32),
            Class::Rubble => (VTABLE_ZTRUBBLE, ZTRUBBLE_SIZE as u32),
            Class::Animal => unreachable!("the animal type is not under test"),
        }
    }

    /// The address of the class's own `createEntity`, which its vtable slot `+0x5c` must hold.
    fn create_entity_address(self) -> u32 {
        match self {
            Class::Fence => ztfencetype::CREATE_ENTITY.address,
            Class::Path => ztpathtype::CREATE_ENTITY.address,
            Class::Food => ztfoodtype::CREATE_ENTITY.address,
            Class::TankWall => zttankwalltype::CREATE_ENTITY.address,
            Class::TankFilter => zttankfiltertype::CREATE_ENTITY.address,
            Class::Rubble => ztrubbletype::CREATE_ENTITY.address,
            Class::Animal => unreachable!("the animal type is not under test"),
        }
    }

    /// Vanilla's body, run through the detour's trampoline.
    fn real_create_entity(self, entity_type: u32) -> u32 {
        match self {
            Class::Fence => fence_real::create_entity(entity_type),
            Class::Path => path_real::create_entity(entity_type),
            Class::Food => food_real::create_entity(entity_type),
            Class::TankWall => tank_wall_real::create_entity(entity_type),
            Class::TankFilter => tank_filter_real::create_entity(entity_type),
            Class::Rubble => rubble_real::create_entity(entity_type),
            Class::Animal => unreachable!("the animal type is not under test"),
        }
    }

    /// The address as vanilla callers reach it, which runs the detour.
    fn hooked_create_entity(self, entity_type: u32) -> u32 {
        let this = entity_type as *const u32;
        unsafe {
            match self {
                Class::Fence => ztfencetype::CREATE_ENTITY.hooked()(this) as u32,
                Class::Path => ztpathtype::CREATE_ENTITY.hooked()(this) as u32,
                Class::Food => ztfoodtype::CREATE_ENTITY.hooked()(this) as u32,
                Class::TankWall => zttankwalltype::CREATE_ENTITY.hooked()(this) as u32,
                Class::TankFilter => zttankfiltertype::CREATE_ENTITY.hooked()(this) as u32,
                Class::Rubble => ztrubbletype::CREATE_ENTITY.hooked()(this) as u32,
                Class::Animal => unreachable!("the animal type is not under test"),
            }
        }
    }

    /// The Rust function, called directly.
    fn direct_create_entity(self, entity_type: u32) -> u32 {
        unsafe {
            match self {
                Class::Fence => fence_create_entity(entity_type),
                Class::Path => path_create_entity(entity_type),
                Class::Food => food_create_entity(entity_type),
                Class::TankWall => tank_wall_create_entity(entity_type),
                Class::TankFilter => tank_filter_create_entity(entity_type),
                Class::Rubble => rubble_create_entity(entity_type),
                Class::Animal => unreachable!("the animal type is not under test"),
            }
        }
    }
}

/// The type's own factory, called the way vanilla callers do: through vtable slot `+0x5c`.
fn vtable_create_entity(entity_type: u32) -> u32 {
    let create_entity: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_CREATE_ENTITY) };
    unsafe { create_entity(entity_type) }
}

/// Frees an entity the way vanilla does: its deleting destructor with the delete flag set.
fn destroy_entity(entity: u32) {
    let destroy: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity, ENTITY_VTABLE_DELETING_DESTRUCTOR) };
    unsafe { destroy(entity, 1) };
}

/// Runs `make` and answers the entity with the size of the first allocation it made. Another thread allocating in the same
/// window can take the size slot, so a mismatch is retried before it is believed.
fn build_entity(size: u32, make: &dyn Fn() -> u32) -> (u32, u32) {
    let mut result = (0, 0);
    for _ in 0..SIZE_PROBE_ATTEMPTS {
        alloc_poison::take_first_size();
        let entity = make();
        result = (entity, alloc_poison::take_first_size());
        if entity == 0 || result.1 == size {
            break;
        }
        destroy_entity(entity);
    }
    result
}

/// Every pole of the class's factory on `entity_type`, over poisoned allocations: two real entities (a word that differs
/// between them is a heap pointer or a clock reading and is skipped), then the hooked address, the Rust function and the
/// type's own vtable slot, each of which must match the real words everywhere else. Returns the number of words compared.
fn check_create_entity(failures: &mut Vec<String>, label: &str, class: Class, entity_type: u32) -> u32 {
    let (instance_vtable, size) = class.instance();
    let vtable: u32 = get_from_memory(entity_type);
    expect(failures, &format!("{label}: createEntity slot"), get_from_memory::<u32>(vtable + VTABLE_CREATE_ENTITY), class.create_entity_address());

    alloc_poison::set_poison(true);
    let poles: Vec<(&str, (u32, u32))> = vec![
        ("real", build_entity(size, &|| class.real_create_entity(entity_type))),
        ("second real", build_entity(size, &|| class.real_create_entity(entity_type))),
        ("hooked", build_entity(size, &|| class.hooked_create_entity(entity_type))),
        ("direct", build_entity(size, &|| class.direct_create_entity(entity_type))),
        ("vtable slot", build_entity(size, &|| vtable_create_entity(entity_type))),
    ];
    alloc_poison::set_poison(false);

    let mut compared = 0;
    let (real_first, real_second) = (poles[0].1 .0, poles[1].1 .0);
    if poles.iter().any(|(_, (entity, _))| *entity == 0) {
        fail(failures, format!("{label}: an entity was not created ({poles:x?})"));
    } else {
        let mut seen = std::collections::HashSet::new();
        for (pole, (entity, allocated)) in &poles {
            expect(failures, &format!("{label}: {pole} allocation size"), *allocated, size);
            expect(failures, &format!("{label}: {pole} entity type"), get_from_memory::<u32>(entity + ENTITY_TYPE), entity_type);
            expect(failures, &format!("{label}: {pole} vtable"), get_from_memory::<u32>(*entity), instance_vtable);
            expect(failures, &format!("{label}: {pole} entity is new"), seen.insert(*entity), true);
        }
        for offset in (0..size).step_by(4) {
            if get_from_memory::<u32>(real_first + offset) != get_from_memory::<u32>(real_second + offset) {
                continue;
            }
            for (pole, (entity, _)) in &poles[2..] {
                let (expected, actual): (u32, u32) = (get_from_memory(real_first + offset), get_from_memory(entity + offset));
                if expected != actual {
                    fail(failures, format!("{label}: {pole} word +{offset:#x} real={expected:#x} {pole}={actual:#x}"));
                }
            }
            compared += 1;
        }
    }
    for (_, (entity, _)) in poles {
        if entity != 0 {
            destroy_entity(entity);
        }
    }
    compared
}

/// `ZTSCENERYSUBTYPES_CREATE_ENTITY_LIVE`
pub(crate) fn run_ztscenerysubtypes_create_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_CREATE_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    let base = get_module_base("zoo.exe") as u32;
    let types = live_types();

    let (mut entities, mut words) = (0u32, 0u32);
    let mut per_class = [0u32; TESTED.len()];
    for (index, class) in TESTED.iter().enumerate() {
        let matching: Vec<u32> = types.iter().copied().filter(|&entity_type| get_from_memory::<u32>(entity_type) == base + class.vtable_rva()).collect();
        if matching.is_empty() {
            fail(&mut failures, format!("vacuous run: no live {class:?} type"));
            continue;
        }
        let step = (matching.len() / 8).max(1);
        for &entity_type in matching.iter().step_by(step) {
            words += check_create_entity(&mut failures, &format!("{class:?} type {entity_type:#x}"), *class, entity_type);
            per_class[index] += 1;
            entities += 5;
        }
    }
    if entities == 0 || words == 0 {
        fail(&mut failures, format!("vacuous run: entities={entities} words={words}"));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: fence types={} path types={} food types={} tank wall types={} tank filter types={} rubble types={} entities={entities} words compared={words}",
            per_class[0], per_class[1], per_class[2], per_class[3], per_class[4], per_class[5]
        ),
    );
    finish_test(test_name, failures, failure_log)
}

fn pool_delta(before: &[u32], after: &[u32]) -> Vec<i64> {
    before.iter().zip(after).map(|(b, a)| *a as i64 - *b as i64).collect()
}

struct RawTypeFixture {
    words: Box<[u32]>,
    extent: u32,
}

impl RawTypeFixture {
    fn new(extent: u32, fill: u8) -> Self {
        let extent_words = extent as usize / 4;
        let mut words = vec![u32::from_ne_bytes([fill; 4]); extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        Self { words: words.into_boxed_slice(), extent }
    }

    fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn guard_intact(&self) -> bool {
        self.words[self.extent as usize / 4..].iter().all(|&w| w == GUARD_WORD)
    }
}

/// The class's constructor through its address, so the detour runs.
fn construct_hooked(class: Class, this: u32, type_name: u32, subtype: u32, path: u32) -> u32 {
    let this = this as *const u32;
    let (type_name, subtype, path) = (type_name as *const u32, subtype as *const i32, path as *const u8);
    unsafe {
        (match class {
            Class::Fence => ztfencetype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::Path => ztpathtype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::Food => ztfoodtype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::Rubble => ztrubbletype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::TankFilter => zttankfiltertype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::TankWall => zttankwalltype::CONSTRUCTOR.hooked()(this, type_name, subtype, path),
            Class::Animal => unreachable!("the animal type is only a receiver"),
        }) as u32
    }
}

/// Which destructor entry a teardown goes through: the body, or the scalar deleting form with its flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Body,
    Deleting(u8),
}

/// The class's destructor entry as vanilla has it. Call it under `with_vanilla_destructors`.
fn destroy_vanilla(class: Class, entry: Entry, this: u32) -> u32 {
    let this = this as *const u32;
    unsafe {
        (match (class, entry) {
            (Class::Fence, Entry::Body) => ztfencetype::DESTRUCTOR_0.vanilla()(this),
            (Class::Fence, Entry::Deleting(flags)) => ztfencetype::DESTRUCTOR_1.vanilla()(this, flags),
            (Class::Path, Entry::Body) => ztpathtype::DESTRUCTOR_0.vanilla()(this),
            (Class::Path, Entry::Deleting(flags)) => ztpathtype::DESTRUCTOR_1.vanilla()(this, flags),
            (Class::Food, Entry::Body) => ztfoodtype::DESTRUCTOR_1.vanilla()(this),
            (Class::Food, Entry::Deleting(flags)) => ztfoodtype::DESTRUCTOR_0.vanilla()(this, flags),
            (Class::Rubble, Entry::Body) => ztrubbletype::DESTRUCTOR_1.vanilla()(this),
            (Class::Rubble, Entry::Deleting(flags)) => ztrubbletype::DESTRUCTOR_0.vanilla()(this, flags),
            (Class::TankFilter, Entry::Body) => zttankfiltertype::DESTRUCTOR_1.vanilla()(this),
            (Class::TankFilter, Entry::Deleting(flags)) => zttankfiltertype::DESTRUCTOR_0.vanilla()(this, flags),
            (Class::TankWall, Entry::Body) => zttankwalltype::DESTRUCTOR_0.vanilla()(this),
            (Class::TankWall, Entry::Deleting(flags)) => zttankwalltype::DESTRUCTOR_1.vanilla()(this, flags),
            (Class::Animal, _) => unreachable!("the animal type is only a receiver"),
        }) as u32
    }
}

/// The class's destructor entry through its address, so the detour runs.
fn destroy_port(class: Class, entry: Entry, this: u32) -> u32 {
    let this = this as *const u32;
    unsafe {
        (match (class, entry) {
            (Class::Fence, Entry::Body) => ztfencetype::DESTRUCTOR_0.hooked()(this),
            (Class::Fence, Entry::Deleting(flags)) => ztfencetype::DESTRUCTOR_1.hooked()(this, flags),
            (Class::Path, Entry::Body) => ztpathtype::DESTRUCTOR_0.hooked()(this),
            (Class::Path, Entry::Deleting(flags)) => ztpathtype::DESTRUCTOR_1.hooked()(this, flags),
            (Class::Food, Entry::Body) => ztfoodtype::DESTRUCTOR_1.hooked()(this),
            (Class::Food, Entry::Deleting(flags)) => ztfoodtype::DESTRUCTOR_0.hooked()(this, flags),
            (Class::Rubble, Entry::Body) => ztrubbletype::DESTRUCTOR_1.hooked()(this),
            (Class::Rubble, Entry::Deleting(flags)) => ztrubbletype::DESTRUCTOR_0.hooked()(this, flags),
            (Class::TankFilter, Entry::Body) => zttankfiltertype::DESTRUCTOR_1.hooked()(this),
            (Class::TankFilter, Entry::Deleting(flags)) => zttankfiltertype::DESTRUCTOR_0.hooked()(this, flags),
            (Class::TankWall, Entry::Body) => zttankwalltype::DESTRUCTOR_0.hooked()(this),
            (Class::TankWall, Entry::Deleting(flags)) => zttankwalltype::DESTRUCTOR_1.hooked()(this, flags),
            (Class::Animal, _) => unreachable!("the animal type is only a receiver"),
        }) as u32
    }
}

/// `ZTSCENERYSUBTYPES_CONSTRUCTORS`: compares real vanilla vs port for all six scenery subtype constructors
/// (`ZTFenceType`, `ZTPathType`, `ZTFoodType`, `ZTRubbleType`, `ZTTankFilterType`, `ZTTankWallType`) over 3 fills x 4 name cases,
/// verifying byte-level layout, heap members, pool freelist deltas, and clean teardown via each class's vanilla destructor.
pub(crate) fn run_ztscenerysubtypes_constructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_CONSTRUCTORS";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let byte_fills: [u8; 3] = [0x00, 0xff, 0xa5];
    let classes = [Class::Fence, Class::Path, Class::Food, Class::Rubble, Class::TankFilter, Class::TankWall];
    let mut runs = 0u32;

    for class in classes {
        let extent = class.extent();
        let expected_vtable = base + class.vtable_rva();
        let skipped_words: &[u32] = match class {
            Class::Path => &[0x16c],
            Class::TankFilter => &[0x184, 0x188, 0x18c, 0x190, 0x194, 0x198],
            Class::TankWall => &[0x1a4, 0x1a8, 0x1ac, 0x1b0, 0x1b4, 0x1b8],
            _ => &[],
        };
        let port_zeroed_bytes: std::ops::Range<u32> = match class {
            Class::Path | Class::Food => 0x168..0x16c,
            _ => 0..0,
        };
        let padding_bytes: std::ops::Range<u32> = match class {
            Class::Fence | Class::TankWall => 0x19a..0x19c,
            Class::Path => 0x175..0x178,
            _ => 0..0,
        };

        for (type_name, subtype) in NAME_CASES {
            let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
            let path = c_string("");
            for fill in byte_fills {
                warm_pool();
                let label = format!("{class:?} type={type_name:?} sub={subtype:?} fill={fill:#x}");
                let (real_buf, port_buf) = (RawTypeFixture::new(extent, fill), RawTypeFixture::new(extent, fill));
                let (real_this, port_this) = (real_buf.address(), port_buf.address());
                let (t_arg, s_arg, p_arg) = (type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);

                let before = pool_lengths();
                let real_ret = with_vanilla_constructors(|| unsafe {
                    let this = real_this as *const u32;
                    let (t, sub, path) = (t_arg as *const u32, s_arg as *const i32, p_arg as *const u8);
                    match class {
                        Class::Fence => ztfencetype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::Path => ztpathtype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::Food => ztfoodtype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::Rubble => ztrubbletype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::TankFilter => zttankfiltertype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::TankWall => zttankwalltype::CONSTRUCTOR.vanilla()(this, t, sub, path),
                        Class::Animal => unreachable!(),
                    }
                }) as u32;
                let after_real = pool_lengths();
                let port_ret = construct_hooked(class, port_this, t_arg, s_arg, p_arg);
                let after_port = pool_lengths();

                expect(&mut failures, &format!("{label}: real ret"), real_ret, real_this);
                expect(&mut failures, &format!("{label}: port ret"), port_ret, port_this);
                expect(&mut failures, &format!("{label}: vtable"), word(port_this), expected_vtable);
                expect(&mut failures, &format!("{label}: vtable matches real"), word(port_this), word(real_this));
                expect(&mut failures, &format!("{label}: type name"), object_bytes(port_this + 0x98), type_name.as_bytes().to_vec());
                expect(&mut failures, &format!("{label}: subtype"), object_bytes(port_this + 0xa4), subtype.as_bytes().to_vec());
                expect(&mut failures, &format!("{label}: ctor pool delta"), pool_delta(&after_real, &after_port), pool_delta(&before, &after_real));
                expect(&mut failures, &format!("{label}: real guard"), real_buf.guard_intact(), true);
                expect(&mut failures, &format!("{label}: port guard"), port_buf.guard_intact(), true);

                if class == Class::Fence {
                    expect(&mut failures, &format!("{label}: fence +0x128"), get_from_memory::<u8>(port_this + 0x128), 0);
                }

                for offset in 0x168u32..extent {
                    if skipped_words.contains(&(offset / 4 * 4)) {
                        continue;
                    }
                    let real_byte = get_from_memory::<u8>(real_this + offset);
                    let port_byte = get_from_memory::<u8>(port_this + offset);
                    if port_zeroed_bytes.contains(&offset) {
                        expect(&mut failures, &format!("{label}: real +{offset:#x} unwritten"), real_byte, fill);
                        expect(&mut failures, &format!("{label}: port +{offset:#x} zeroed"), port_byte, 0);
                    } else if padding_bytes.contains(&offset) {
                        expect(&mut failures, &format!("{label}: real pad +{offset:#x}"), real_byte, fill);
                        expect(&mut failures, &format!("{label}: port pad +{offset:#x}"), port_byte, fill);
                    } else if real_byte != port_byte {
                        fail(&mut failures, format!("{label}: byte +{offset:#x} real={real_byte:#x} port={port_byte:#x}"));
                    }
                }

                if class == Class::Path {
                    for (pole, this) in [("real", real_this), ("port", port_this)] {
                        let head = word(this + 0x16c);
                        expect(
                            &mut failures,
                            &format!("{label}: {pole} path shape map head"),
                            (head != 0, get_from_memory::<u8>(head), word(head + 4), word(head + 8) == head, word(head + 12) == head),
                            (true, 0, 0, true, true),
                        );
                    }
                }
                if class == Class::TankWall {
                    for (pole, this) in [("real", real_this), ("port", port_this)] {
                        expect(&mut failures, &format!("{label}: {pole} string +0x1a4"), string_state(this + 0x1a4), (Vec::new(), 8, true));
                        expect(&mut failures, &format!("{label}: {pole} string +0x1b0"), string_state(this + 0x1b0), (Vec::new(), 8, true));
                    }
                }
                if class == Class::TankFilter {
                    for (pole, this) in [("real", real_this), ("port", port_this)] {
                        expect(&mut failures, &format!("{label}: {pole} sound +0x184"), string_state(this + 0x184), (Vec::new(), 8, true));
                        expect(&mut failures, &format!("{label}: {pole} sound +0x190"), string_state(this + 0x190), (Vec::new(), 8, true));
                    }
                }

                // Teardown through each class's vanilla deleting destructor (flags = 0).
                let destroy = |this: u32| with_vanilla_destructors(|| destroy_vanilla(class, Entry::Deleting(0), this));
                let before_d = pool_lengths();
                destroy(real_this);
                let after_real_d = pool_lengths();
                destroy(port_this);
                let after_port_d = pool_lengths();
                expect(&mut failures, &format!("{label}: dtor pool delta"), pool_delta(&after_real_d, &after_port_d), pool_delta(&before_d, &after_real_d));
                runs += 1;
            }
        }
    }

    if runs != 72 {
        fail(&mut failures, format!("expected 72 runs, got {runs}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYSUBTYPES_FENCE_GET_ANIM_ROOT`: compares real vanilla vs port and vtable `+0x28` for `ZTFenceType::getAnimRoot`
/// (`0x5b3a44`, inherited by `ZTTankWallType`) over every live fence and tank-wall type.
pub(crate) fn run_ztscenerysubtypes_fence_get_anim_root_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_FENCE_GET_ANIM_ROOT";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let fence_vt = base + Class::Fence.vtable_rva();
    let wall_vt = base + Class::TankWall.vtable_rva();
    let types = live_types();

    let (mut fences, mut walls) = (0u32, 0u32);
    for entity_type in types {
        let vt = word(entity_type);
        if vt != fence_vt && vt != wall_vt {
            continue;
        }
        let kind = if vt == fence_vt { fences += 1; "fence" } else { walls += 1; "tank_wall" };
        let label = format!("{kind} {entity_type:#x}");
        let (mut real_out, mut port_out, mut vtable_out) = ([0u32; 3], [0u32; 3], [0u32; 3]);
        let (real_ptr, port_ptr, vtable_ptr) = (real_out.as_mut_ptr() as u32, port_out.as_mut_ptr() as u32, vtable_out.as_mut_ptr() as u32);

        let real_ret = fence_real::get_anim_root(entity_type, real_ptr);
        let port_ret = unsafe { ztfencetype::GET_ANIM_ROOT.hooked()(entity_type as *const u32, port_ptr as *const std::ffi::c_void) } as u32;
        let vtable_fn: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, 0x28) };
        let vtable_ret = unsafe { vtable_fn(entity_type, vtable_ptr) };

        expect(&mut failures, &format!("{label}: real ret"), real_ret, real_ptr);
        expect(&mut failures, &format!("{label}: port ret"), port_ret, port_ptr);
        expect(&mut failures, &format!("{label}: vtable ret"), vtable_ret, vtable_ptr);
        expect(&mut failures, &format!("{label}: port string"), string_state(port_ptr), string_state(real_ptr));
        expect(&mut failures, &format!("{label}: vtable string"), string_state(vtable_ptr), string_state(real_ptr));

        unsafe {
            BASIC_STRING_0.vanilla()(real_ptr as *const std::ffi::c_void);
            BASIC_STRING_0.vanilla()(port_ptr as *const std::ffi::c_void);
            BASIC_STRING_0.vanilla()(vtable_ptr as *const std::ffi::c_void);
        }
    }

    if fences == 0 || walls == 0 {
        fail(&mut failures, format!("vacuous run: fences={fences} walls={walls}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: fences={fences} walls={walls}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYSUBTYPES_FENCE_SOUNDS`: compares real vanilla vs port for `ZTFenceType::getOpenSound` (`0x4269b5`) and
/// `ZTFenceType::getCloseSound` (`0x4268b7`) over copied live fence and tank-wall types (both null-sound fences and
/// sound-bearing gates), checking first-use `SNDSound` creation, validity, and second-call cache hit.
pub(crate) fn run_ztscenerysubtypes_fence_sounds_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_FENCE_SOUNDS";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let fence_vt = base + Class::Fence.vtable_rva();
    let wall_vt = base + Class::TankWall.vtable_rva();
    let snd_vtable = base + 0x0023_0bc0;
    let types = live_types();

    let (mut tested, mut with_open, mut with_close, mut without_sound) = (0u32, 0u32, 0u32, 0u32);
    for entity_type in types {
        let vt = word(entity_type);
        if vt != fence_vt && vt != wall_vt {
            continue;
        }
        tested += 1;
        let words = size_of::<ZTFenceType>() / 4;
        let mut real_buf = vec![0u32; words];
        let mut port_buf = vec![0u32; words];
        for i in 0..words {
            let w = word(entity_type + (i as u32) * 4);
            real_buf[i] = w;
            port_buf[i] = w;
        }
        // Clear cached SNDSound* slots (+0x19c, +0x1a0) so both poles run first-use construction.
        real_buf[0x19c / 4] = 0;
        real_buf[0x1a0 / 4] = 0;
        port_buf[0x19c / 4] = 0;
        port_buf[0x1a0 / 4] = 0;

        let real_ptr = real_buf.as_mut_ptr() as u32;
        let port_ptr = port_buf.as_mut_ptr() as u32;

        for (slot_name, cached_off, is_open) in [("open", 0x19cu32, true), ("close", 0x1a0u32, false)] {
            let label = format!("type={entity_type:#x} {slot_name}");
            let (real_first, port_first) = if is_open {
                (
                    fence_real::get_open_sound(real_ptr) as u32,
                    unsafe { ztfencetype::GET_OPEN_SOUND.hooked()(port_ptr as *const std::ffi::c_void) } as u32,
                )
            } else {
                (
                    fence_real::get_close_sound(real_ptr) as u32,
                    unsafe { ztfencetype::GET_CLOSE_SOUND.hooked()(port_ptr as *const std::ffi::c_void) } as u32,
                )
            };

            expect(&mut failures, &format!("{label}: non-null match"), port_first != 0, real_first != 0);
            expect(&mut failures, &format!("{label}: real cached slot"), word(real_ptr + cached_off), real_first);
            expect(&mut failures, &format!("{label}: port cached slot"), word(port_ptr + cached_off), port_first);

            if real_first != 0 && port_first != 0 {
                if is_open {
                    with_open += 1;
                } else {
                    with_close += 1;
                }
                expect(&mut failures, &format!("{label}: real SNDSound vtable"), word(real_first), snd_vtable);
                expect(&mut failures, &format!("{label}: port SNDSound vtable"), word(port_first), snd_vtable);
                let real_valid_fn: unsafe extern "thiscall" fn(u32) -> u8 = unsafe { virtual_method(real_first, 0x14) };
                let port_valid_fn: unsafe extern "thiscall" fn(u32) -> u8 = unsafe { virtual_method(port_first, 0x14) };
                expect(&mut failures, &format!("{label}: valid()"), unsafe { port_valid_fn(port_first) != 0 }, unsafe { real_valid_fn(real_first) != 0 });
            } else if real_first == 0 && port_first == 0 {
                without_sound += 1;
            }

            // Second call must hit the cache and return the exact same pointer.
            let (real_second, port_second) = if is_open {
                (
                    fence_real::get_open_sound(real_ptr) as u32,
                    unsafe { ztfencetype::GET_OPEN_SOUND.hooked()(port_ptr as *const std::ffi::c_void) } as u32,
                )
            } else {
                (
                    fence_real::get_close_sound(real_ptr) as u32,
                    unsafe { ztfencetype::GET_CLOSE_SOUND.hooked()(port_ptr as *const std::ffi::c_void) } as u32,
                )
            };
            expect(&mut failures, &format!("{label}: real cache hit"), real_second, real_first);
            expect(&mut failures, &format!("{label}: port cache hit"), port_second, port_first);

            // Clean up any vanilla-allocated SNDSound objects via their own deleting destructor.
            for snd in [real_first, port_first] {
                if snd != 0 {
                    let delete_snd: unsafe extern "thiscall" fn(u32, u32) = unsafe { virtual_method(snd, 0) };
                    unsafe { delete_snd(snd, 1) };
                }
            }
        }
    }

    if tested == 0 || with_open == 0 || with_close == 0 || without_sound == 0 {
        fail(
            &mut failures,
            format!("vacuous run: tested={tested} with_open={with_open} with_close={with_close} without_sound={without_sound}"),
        );
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: tested={tested} with_open={with_open} with_close={with_close} without_sound={without_sound}"),
    );
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------- //
// Destructors
// ---------------------------------------------------------------------------------------------- //

/// Sound and scenery settings for every subtype loader; each reads the sections it knows.
const SUBTYPE_CONFIG: &str = "\
    [Characteristics/Integers]\r\n\
    cPurchaseCost = 275\r\n\
    cUsedThought = 1001\r\n\
    cUsedThought = 1002\r\n\
    [Characteristics/Strings]\r\n\
    cInfoImageName = an_info_image_name_longer_than_eight\r\n\
    [EstheticBonus]\r\n\
    v = 9400\r\n\
    v = 5\r\n\
    [FilterSounds]\r\n\
    cHealthySound = a_healthy_filter_sound_name_longer_than_eight\r\n\
    cDecayedSound = decayed\r\n\
    [PortalSounds]\r\n\
    cPortalOpenSound = a_portal_open_sound_name_longer_than_eight\r\n\
    cPortalCloseSound = close\r\n";

/// Where a loader expects a type's animations config.
const TYPE_CONFIG_FILE: u32 = 0x80;
const PATH_SHAPES: u32 = 0x16c;
const FENCE_SOUND_OBJECTS: [u32; 2] = [0x19c, 0x1a0];
const ENTITY_TYPE_VTABLE_RVA: u32 = 0x0022_e28c;

/// The offsets of the strings the class owns.
fn owned_strings(class: Class) -> &'static [u32] {
    match class {
        Class::TankFilter => &[0x184, 0x190],
        Class::TankWall => &[0x1a4, 0x1b0],
        _ => &[],
    }
}

/// Runs the class's `loadCharacteristics_noargs` over its own copy of [`SUBTYPE_CONFIG`], as `loadTypeMembers` does.
fn load_subtype(class: Class, this: u32, config: &SyntheticConfig) -> bool {
    let Some(words) = config.parse_into_fresh_config() else {
        return false;
    };
    for (index, value) in words.into_iter().enumerate() {
        save_to_memory(this + TYPE_CONFIG_FILE + index as u32 * 4, value);
    }
    let pointer = this as *const u32;
    unsafe {
        match class {
            Class::Fence => ztfencetype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const std::ffi::c_void),
            Class::Food => ztfoodtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const std::ffi::c_void),
            Class::Path => ztpathtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(pointer),
            Class::Rubble => ztrubbletype::LOAD_CHARACTERISTICS_NOARGS.hooked()(pointer),
            Class::TankFilter => zttankfiltertype::LOAD_CHARACTERISTICS_NOARGS.hooked()(pointer),
            Class::TankWall => zttankwalltype::LOAD_CHARACTERISTICS_NOARGS.hooked()(pointer) != 0,
            Class::Animal => unreachable!("the animal type is only a receiver"),
        };
    }
    true
}

/// Gives the constructed type at `this` its own members, on top of the scenery ones. Returns the releases of sound objects
/// its destructor must make, in order.
fn populate_subtype(class: Class, this: u32, members: Members, sounds: &[OwnedImage; 2]) -> Vec<(u32, u32)> {
    let mut releases = Vec::new();
    if matches!(members, Members::Empty | Members::Loaded) {
        return releases;
    }
    let large = members == Members::Large;
    if matches!(class, Class::Fence | Class::TankWall) {
        // Small members leave the open sound unset, so that slot is seen both ways.
        for (slot, sound) in FENCE_SOUND_OBJECTS.into_iter().zip(sounds).skip(usize::from(!large)) {
            save_to_memory(this + slot, sound.address());
            releases.push((sound.address(), 1));
        }
    }
    if class == Class::Path {
        for key in 0..if large { 11 } else { 2 } {
            rb_int_map_insert(this + PATH_SHAPES, key, key as u32);
        }
    }
    for (index, &string) in owned_strings(class).iter().enumerate() {
        crate::vanilla_string::free_buffer(this + string);
        set_vector(this + string, if large { 200 } else { 16 } + 8 * index as u32);
    }
    releases
}

/// `ZTSCENERYSUBTYPES_DTORS`: both destructor entries of the six classes, real vanilla against the port, over types with
/// empty, small and large members and over types the class's loader filled from a synthetic config. The pool freelist
/// change, the released objects and the words of the destroyed type must match.
pub(crate) fn run_ztscenerysubtypes_dtors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYSUBTYPES_DTORS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    take_image_releases();

    let image = OwnedImage::new();
    let sounds = [OwnedImage::new(), OwnedImage::new()];
    let (type_name, subtype) = NAME_CASES[NAME_CASES.len() - 1];
    let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
    let path = c_string("");
    let entity_type_vtable = module_address(ENTITY_TYPE_VTABLE_RVA);

    let (mut runs, mut freeing_runs, mut compared_words, mut sound_releases) = (0u32, 0u32, 0u32, 0u32);
    for class in TESTED {
        let extent = class.extent();
        for entry in [Entry::Body, Entry::Deleting(0), Entry::Deleting(1)] {
            for members in [Members::Empty, Members::Small, Members::Large, Members::Loaded] {
                let label = format!("{class:?} {entry:?} {members:?}");
                // One type is alive at a time: loaded types of one config share counted data, which only the last frees.
                let mut run_pole = |pole: &str, destroy: fn(Class, Entry, u32) -> u32| {
                    let owned = (entry != Entry::Deleting(1)).then(|| RawTypeFixture::new(extent, 0xa5));
                    let address = match &owned {
                        Some(fixture) => fixture.address(),
                        None => unsafe { OPERATOR_NEW.original()(extent) as u32 },
                    };
                    construct_hooked(class, address, type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);
                    populate_type(Kind::Scenery, address, members, image.address());
                    let mut releases = populate_subtype(class, address, members, &sounds);
                    sound_releases += releases.len() as u32;
                    if members != Members::Empty {
                        releases.push((image.address(), 1));
                    }
                    if members == Members::Loaded {
                        let config = SyntheticConfig::with_extension("ucs", SUBTYPE_CONFIG);
                        expect(&mut failures, &format!("{label}: {pole} config parsed"), load_subtype(class, address, &config), true);
                        for &string in owned_strings(class) {
                            expect(&mut failures, &format!("{label}: {pole} string +{string:#x} loaded"), word(address + string) != word(address + string + 4), true);
                        }
                    }
                    let words = || (0..extent).step_by(4).map(|offset| word(address + offset)).collect::<Vec<_>>();
                    let built = words();
                    let before = pool_lengths();
                    let returned = destroy(class, entry, address);
                    let freed = pool_delta(&before, &pool_lengths());
                    expect(&mut failures, &format!("{label}: {pole} releases"), take_image_releases(), releases);
                    // `Deleting(1)` leaves nothing to read.
                    let after = if entry == Entry::Deleting(1) { Vec::new() } else { words() };
                    Teardown { address, returned, freed, built, after }
                };
                let real = run_pole("real", |class, entry, this| with_vanilla_destructors(|| destroy_vanilla(class, entry, this)));
                let port = run_pole("port", destroy_port);

                freeing_runs += real.freed.iter().any(|&change| change != 0) as u32;
                expect(&mut failures, &format!("{label}: pool freelist change"), port.freed, real.freed);
                // Vanilla's bodies leave whatever their last helper left in `EAX`.
                if entry != Entry::Body {
                    expect(&mut failures, &format!("{label}: real returns this"), real.returned, real.address);
                }
                expect(&mut failures, &format!("{label}: port returns this"), port.returned, port.address);
                runs += 1;
                if entry == Entry::Deleting(1) {
                    continue;
                }

                expect(&mut failures, &format!("{label}: vtable left behind"), port.after[0], entity_type_vtable);
                for index in 0..real.after.len() {
                    // Words that differ between the two builds are pointers: only whether they changed is comparable.
                    let matches = if real.built[index] == port.built[index] {
                        real.after[index] == port.after[index]
                    } else {
                        (real.after[index] == real.built[index]) == (port.after[index] == port.built[index])
                    };
                    if !matches {
                        fail(&mut failures, format!("{label}: word +{:#x} real={:#x} port={:#x}", index * 4, real.after[index], port.after[index]));
                    }
                    compared_words += 1;
                }
            }
        }
    }
    if freeing_runs == 0 || compared_words == 0 || sound_releases == 0 {
        fail(&mut failures, format!("vacuous run: runs={runs} freeing={freeing_runs} words={compared_words} sounds={sound_releases}"));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: runs={runs} freeing runs={freeing_runs} words compared={compared_words} sound releases={sound_releases}"),
    );
    finish_test(test_name, failures, failure_log)
}
