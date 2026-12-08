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

use openzt_detour::generated::{
    ztfencetype, ztfoodtype, ztpathtype, ztrubbletype, zttankfiltertype, zttankwalltype,
};

use crate::bfentitytype::{ZTFenceType, ZTFoodType, ZTPathType, ZTRubbleType, ZTTankFilterType, ZTTankWallType};
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, virtual_method};
use crate::vanilla_string::object_bytes;
use crate::ztanimaltype::class_tag as animal_class_tag;
use crate::ztscenerysubtypes::live_support::{detour_status, fence_real, food_real, initialised, path_real, rubble_real, tank_filter_real, tank_wall_real};
use crate::ztscenerysubtypes::{fence_class_tag, food_class_tag, path_class_tag, rubble_class_tag, tank_filter_class_tag, tank_wall_class_tag};
use crate::ztscenerytype::scenery_class_tag;

use super::bfunittype::string_object;
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype::{live_types, FILLS};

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
    if status.len() != 18 {
        failures.push(format!("expected 18 detours, found {}", status.len()));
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
