//! Live tests for the overlay and ambient entity-type classes (`bfoverlaytype.rs`).
//!
//! - `BFOVERLAYTYPE_DETOURS_ENABLED`: `bfoverlaytype::init()` ran from `reimplementation_tests::init()`, and every detour of
//!   both detour modules is enabled.
//! - `BFOVERLAYTYPE_CLASS_SLOTS`: `getClass`, `isClass` and `isCastClass` of both classes over fixtures with the overlay, the
//!   ambient and the animal vtable (the last is a receiver of another class, which reaches the virtual `getClass` miss path),
//!   real vanilla against the port and against the answer worked out from the hierarchy. Each body is run on every receiver.
//! - `BFOVERLAYTYPE_ACCESSORS`: `getNameID` and `getHelpID` over ambient fixtures with a grid of field values, called directly
//!   and through the vtable, and the `getHelpID` body on scenery and building fixtures, where it is the `getNameID` slot.
//! - `BFOVERLAYTYPE_LIVE_TYPES` (live zoo): the class slots on every live type, and the accessors on every live type whose
//!   vtable holds one of the two addresses.
//!
//! The `createEntity` tests are in `bfoverlaytype_factory.rs`.

use std::ffi::c_void;
use std::mem::offset_of;

use openzt_detour::generated::{
    bfoverlaytype::{
        CONSTRUCTOR as OVERLAY_CONSTRUCTOR, DESTRUCTOR_0 as OVERLAY_DESTRUCTOR_0, DESTRUCTOR_1 as OVERLAY_DESTRUCTOR_1,
        GET_CLASS as OVERLAY_GET_CLASS, IS_CAST_CLASS as OVERLAY_IS_CAST_CLASS, IS_CLASS as OVERLAY_IS_CLASS,
    },
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::OPERATOR_NEW,
    ztambienttype::{
        CONSTRUCTOR as AMBIENT_CONSTRUCTOR, DESTRUCTOR_0 as AMBIENT_DESTRUCTOR_0, DESTRUCTOR_1 as AMBIENT_DESTRUCTOR_1,
        GET_CLASS as AMBIENT_GET_CLASS, GET_HELP_ID, GET_NAME_ID, IS_CAST_CLASS as AMBIENT_IS_CAST_CLASS, IS_CLASS as AMBIENT_IS_CLASS,
        LOAD_CHARACTERISTICS_NOARGS as AMBIENT_LOAD_CHARACTERISTICS_NOARGS,
    },
};

use crate::bfentitytype::ZTAmbientType;
use crate::bfoverlaytype::live_support::{ambient_real, detour_status, initialised, overlay_real};
use crate::bfoverlaytype::{ambient_class_tag, overlay_class_tag};
use crate::globals::get_module_base;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory, virtual_method};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztanimaltype::class_tag as animal_class_tag;

use super::bfentity::{pool_lengths, warm_pool};
use super::bfentitytype_config::{class_fixture_vtable, clone_type_words, compare_states, decode_state, take_get_class_calls, Seeds};
use super::bfentitytype_lifecycle::{c_string, string_state, word, NAME_CASES};
use super::bfunittype::string_object;
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype::{live_types, shares, Kind, TypeFixture, FILLS};

const OVERLAY_VTABLE_RVA: u32 = 0x0022_e58c;
pub(super) const AMBIENT_VTABLE_RVA: u32 = 0x0022_e1e8;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const AMBIENT_EXTENT: u32 = 0x120;
const OVERLAY_EXTENT: u32 = 0x100;
/// The animal receiver only has its vtable read, so a small zeroed extent is enough.
const ANIMAL_EXTENT: u32 = 0x40;
const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;

const VTABLE_GET_HELP_ID: u32 = 0x08;
const VTABLE_GET_CLASS: u32 = 0x14;
const VTABLE_GET_NAME_ID: u32 = 0x20;
const GET_NAME_ID_RVA: u32 = 0x1897;
const GET_HELP_ID_RVA: u32 = 0x1faa;

const NAME_ID: u32 = offset_of!(ZTAmbientType, name_id) as u32;
const HELP_ID: u32 = offset_of!(ZTAmbientType, help_id) as u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Receiver {
    Overlay,
    Ambient,
    Animal,
}

impl Receiver {
    fn vtable_rva(self) -> u32 {
        match self {
            Receiver::Overlay => OVERLAY_VTABLE_RVA,
            Receiver::Ambient => AMBIENT_VTABLE_RVA,
            Receiver::Animal => ANIMAL_VTABLE_RVA,
        }
    }

    fn extent(self) -> u32 {
        match self {
            Receiver::Overlay => OVERLAY_EXTENT,
            Receiver::Ambient => AMBIENT_EXTENT,
            Receiver::Animal => ANIMAL_EXTENT,
        }
    }

    /// The tag object the receiver's own virtual `getClass` answers.
    fn tag(self) -> u32 {
        match self {
            Receiver::Overlay => overlay_class_tag(),
            Receiver::Ambient => ambient_class_tag(),
            Receiver::Animal => animal_class_tag(),
        }
    }
}

/// A receiver over Rust-owned memory: its vtable, every other word of its extent set to `fill`, guard words past the extent,
/// and no constructor run.
pub(super) struct ReceiverFixture {
    receiver: Receiver,
    words: Box<[u32]>,
}

impl ReceiverFixture {
    pub(super) fn new(receiver: Receiver, fill: u32) -> Self {
        let extent_words = receiver.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        words[0] = get_module_base("zoo.exe") as u32 + receiver.vtable_rva();
        Self { receiver, words: words.into_boxed_slice() }
    }

    pub(super) fn address(&self) -> u32 {
        self.words.as_ptr() as u32
    }

    fn set_word(&mut self, offset: u32, value: u32) {
        save_to_memory(self.address() + offset, value);
    }

    pub(super) fn guard_intact(&self) -> bool {
        self.words[self.receiver.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }
}

fn virtual_get_class(this: u32) -> u32 {
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_CLASS) };
    unsafe { get_class(this) }
}

/// `BFOVERLAYTYPE_DETOURS_ENABLED`
pub(crate) fn run_bfoverlaytype_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_DETOURS_ENABLED";
    let mut failures: Vec<String> = Vec::new();
    if !initialised() {
        failures.push("bfoverlaytype::init() was not called".to_string());
    }
    let status = detour_status();
    if status.len() != 17 {
        failures.push(format!("expected 17 detours, found {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    finish_test(test_name, failures, failure_log)
}
/// Name probes for `isClass`: the three tag texts and near misses of the ambient and overlay tags.
fn name_probes() -> Vec<(String, Vec<u8>, u32)> {
    let ambient = object_bytes(ambient_class_tag());
    let overlay = object_bytes(overlay_class_tag());
    let mut probes: Vec<(String, Vec<u8>)> = vec![
        ("ambient tag text".to_string(), ambient.clone()),
        ("overlay tag text".to_string(), overlay.clone()),
        ("animal tag text".to_string(), object_bytes(animal_class_tag())),
        ("empty".to_string(), Vec::new()),
        ("unrelated".to_string(), b"x".to_vec()),
    ];
    for (label, tag) in [("ambient", ambient), ("overlay", overlay)] {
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

/// Tag objects, copies of their content, null and garbage, for `isCastClass`.
fn cast_probes() -> Vec<(String, u32)> {
    vec![
        ("ambient tag object".to_string(), ambient_class_tag()),
        ("overlay tag object".to_string(), overlay_class_tag()),
        ("animal tag object".to_string(), animal_class_tag()),
        ("copy of ambient tag".to_string(), string_object(&object_bytes(ambient_class_tag()))),
        ("copy of overlay tag".to_string(), string_object(&object_bytes(overlay_class_tag()))),
        ("null".to_string(), 0),
        ("garbage".to_string(), 0x1234_5678),
    ]
}

/// Compares both classes' three class-tag slots on the receiver at `this`, whose own virtual `getClass` answers
/// `receiver_tag`, between real vanilla and the port, and against the answer the hierarchy gives. Returns the number of true and
/// false answers.
fn probe_class_slots(failures: &mut Vec<String>, label: &str, receiver_tag: u32, this: u32, names: &[(String, Vec<u8>, u32)], casts: &[(String, u32)]) -> (u32, u32) {
    let (mut trues, mut falses) = (0u32, 0u32);
    let pointer = this as *const u32;
    let (overlay_tag, ambient_tag) = (overlay_class_tag(), ambient_class_tag());

    expect(failures, &format!("{label} overlay getClass real"), overlay_real::get_class(this), overlay_tag);
    expect(failures, &format!("{label} overlay getClass port"), unsafe { OVERLAY_GET_CLASS.hooked()(pointer) } as u32, overlay_tag);
    expect(failures, &format!("{label} ambient getClass real"), ambient_real::get_class(this), ambient_tag);
    expect(failures, &format!("{label} ambient getClass port"), unsafe { AMBIENT_GET_CLASS.hooked()(pointer) } as u32, ambient_tag);

    // The tag objects each body accepts: its own, the overlay one for the ambient body, and what the receiver's own getClass says.
    let overlay_body = [overlay_tag, receiver_tag];
    let ambient_body = [ambient_tag, overlay_tag, receiver_tag];
    let texts = |tags: &[u32]| -> Vec<Vec<u8>> { tags.iter().map(|&tag| object_bytes(tag)).collect() };
    let (overlay_texts, ambient_texts) = (texts(&overlay_body), texts(&ambient_body));

    for (name_label, text, object) in names {
        for (body, real_answer, port_answer, accepted) in [
            (
                "overlay",
                overlay_real::is_class(this, *object),
                unsafe { OVERLAY_IS_CLASS.hooked()(pointer, *object as *const i8) },
                overlay_texts.contains(text),
            ),
            (
                "ambient",
                ambient_real::is_class(this, *object),
                unsafe { AMBIENT_IS_CLASS.hooked()(pointer, *object as *const i8) },
                ambient_texts.contains(text),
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
                "overlay",
                overlay_real::is_cast_class(this, *candidate),
                unsafe { OVERLAY_IS_CAST_CLASS.hooked()(pointer, *candidate as *const i8) },
                overlay_body.contains(candidate),
            ),
            (
                "ambient",
                ambient_real::is_cast_class(this, *candidate),
                unsafe { AMBIENT_IS_CAST_CLASS.hooked()(pointer, *candidate as *const i8) },
                ambient_body.contains(candidate),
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

/// `BFOVERLAYTYPE_CLASS_SLOTS`
pub(crate) fn run_bfoverlaytype_class_slots_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_CLASS_SLOTS";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let (mut trues, mut falses) = (0u32, 0u32);
    for receiver in [Receiver::Overlay, Receiver::Ambient, Receiver::Animal] {
        for fill in FILLS {
            let fixture = ReceiverFixture::new(receiver, fill);
            let label = format!("{receiver:?} fill={fill:#x}");
            expect(&mut failures, &format!("{label} virtual getClass"), virtual_get_class(fixture.address()), receiver.tag());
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
const VALUES: [u32; 6] = [0, 1, 0x1234_5678, 0xffff_ffff, 0x8000_0000, 0xa5a5_a5a5];

/// `getNameID` and `getHelpID` on the ambient type at `this`, real against port, against the field, and through the vtable.
fn check_ambient_ids(failures: &mut Vec<String>, label: &str, this: u32) {
    let pointer = this as *const u32;
    let (name_id, help_id): (u32, u32) = (get_from_memory(this + NAME_ID), get_from_memory(this + HELP_ID));
    expect(failures, &format!("{label} getNameID real"), ambient_real::get_name_id(this), name_id);
    expect(failures, &format!("{label} getNameID port"), unsafe { GET_NAME_ID.hooked()(pointer) }, name_id);
    expect(failures, &format!("{label} getHelpID real"), ambient_real::get_help_id(this), help_id);
    expect(failures, &format!("{label} getHelpID port"), unsafe { GET_HELP_ID.hooked()(pointer) }, help_id);
    let virtual_name_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_NAME_ID) };
    let virtual_help_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_HELP_ID) };
    expect(failures, &format!("{label} virtual getNameID"), unsafe { virtual_name_id(this) }, name_id);
    expect(failures, &format!("{label} virtual getHelpID"), unsafe { virtual_help_id(this) }, help_id);
}

/// The `getHelpID` body on a scenery-family type at `this`, where it is the `getNameID` slot reading `+0x104`.
fn check_shared_name_id(failures: &mut Vec<String>, label: &str, this: u32, expected: u32) {
    expect(failures, &format!("{label} shared body real"), ambient_real::get_help_id(this), expected);
    expect(failures, &format!("{label} shared body port"), unsafe { GET_HELP_ID.hooked()(this as *const u32) }, expected);
    let virtual_name_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(this, VTABLE_GET_NAME_ID) };
    expect(failures, &format!("{label} virtual getNameID"), unsafe { virtual_name_id(this) }, expected);
}

/// `BFOVERLAYTYPE_ACCESSORS`
pub(crate) fn run_bfoverlaytype_accessors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_ACCESSORS";
    let mut failures: Vec<String> = Vec::new();
    let mut runs = 0u32;
    for fill in FILLS {
        let mut ambient = ReceiverFixture::new(Receiver::Ambient, fill);
        for (index, &value) in VALUES.iter().enumerate() {
            ambient.set_word(NAME_ID, value);
            ambient.set_word(HELP_ID, VALUES[(index + 2) % VALUES.len()]);
            check_ambient_ids(&mut failures, &format!("ambient fill={fill:#x} value={value:#x}"), ambient.address());
            runs += 1;
        }
        expect(&mut failures, &format!("ambient fill={fill:#x} guard intact"), ambient.guard_intact(), true);

        for kind in [Kind::Scenery, Kind::Building] {
            let mut fixture = TypeFixture::new(kind, fill);
            for &value in &VALUES {
                fixture.set_word(HELP_ID, value);
                check_shared_name_id(&mut failures, &format!("{kind:?} fill={fill:#x} value={value:#x}"), fixture.address(), value);
                runs += 1;
            }
            expect(&mut failures, &format!("{kind:?} fill={fill:#x} guard intact"), fixture.guard_intact(), true);
        }
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}
/// `BFOVERLAYTYPE_LIVE_TYPES`
pub(crate) fn run_bfoverlaytype_live_types_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_LIVE_TYPES";
    let mut failures: Vec<String> = Vec::new();
    let (names, casts) = (name_probes(), cast_probes());
    let base = get_module_base("zoo.exe") as u32;
    let ambient_vtable = base + AMBIENT_VTABLE_RVA;

    let types = live_types();
    let (mut probed, mut ambient_types, mut shared_types) = (0u32, 0u32, 0u32);
    let (mut trues, mut falses) = (0u32, 0u32);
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

        if get_from_memory::<u32>(entity_type) == ambient_vtable {
            expect(&mut failures, &format!("{label} ambient tag"), receiver_tag, ambient_class_tag());
            ambient_types += 1;
        }
        if shares(entity_type, VTABLE_GET_NAME_ID, GET_NAME_ID_RVA) {
            check_ambient_ids(&mut failures, &label, entity_type);
        }
        if shares(entity_type, VTABLE_GET_NAME_ID, GET_HELP_ID_RVA) {
            check_shared_name_id(&mut failures, &label, entity_type, get_from_memory(entity_type + HELP_ID));
            shared_types += 1;
        }
    }

    if probed == 0 || ambient_types == 0 || shared_types == 0 || trues == 0 || falses == 0 {
        fail(
            &mut failures,
            format!("vacuous run: types={probed} ambient types={ambient_types} shared-getNameID types={shared_types} true={trues} false={falses}"),
        );
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: types={probed} ambient={ambient_types} shared getNameID={shared_types} true={trues} false={falses}"),
    );
    finish_test(test_name, failures, failure_log)
}
const AMBIENT_SEED_A: [u32; 8] = [0x1111_1111, 0x2222_2222, 0x3333_3333, 0x4444_4444, 0xa5a5_a501, 0xdead_1140, 0xdead_1180, 0xdead_11c0];
const AMBIENT_SEED_B: [u32; 8] = [0x8888_8888, 0x7777_7777, 0x6666_6666, 0x5555_5555, 0x5a5a_5a00, 0xbeef_1140, 0xbeef_1180, 0xbeef_11c0];

fn clone_ambient_type(live: u32, seeds: Seeds, ambient_words: [u32; 8], config_source: Option<u32>) -> u32 {
    let this = clone_type_words(live, seeds, AMBIENT_EXTENT as usize / 4);
    let live_vtable = get_from_memory::<u32>(live);
    save_to_memory::<u32>(this, class_fixture_vtable(live_vtable));
    match config_source {
        Some(0) => save_to_memory::<u32>(this + 0x84, 0),
        Some(other) => {
            for offset in (0x80..0x90).step_by(4) {
                save_to_memory::<u32>(this + offset, get_from_memory::<u32>(other + offset));
            }
        }
        None => {}
    }
    for (index, &word) in ambient_words.iter().enumerate() {
        save_to_memory::<u32>(this + 0x100 + index as u32 * 4, word);
    }
    this
}

/// `ZTAMBIENTTYPE_LOAD_CHARACTERISTICS_NOARGS_LIVE`: compares vanilla `ZTAmbientType::loadCharacteristics_noargs` against
/// the port across clones of every live ambient type (own config with two seed sets, no config, and a foreign config missing
/// ambient keys).
pub(crate) fn run_ztambienttype_load_characteristics_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTAMBIENTTYPE_LOAD_CHARACTERISTICS_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let ambient_vtable = get_module_base("zoo.exe") as u32 + AMBIENT_VTABLE_RVA;
    let types = live_types();
    let ambients: Vec<u32> = types.iter().copied().filter(|&t| get_from_memory::<u32>(t) == ambient_vtable).collect();
    let foreign = types
        .iter()
        .copied()
        .find(|&t| get_from_memory::<u32>(t) != ambient_vtable && get_from_memory::<u32>(t + 0x84) != 0);

    let (mut runs, mut trues, mut falses) = (0u32, 0u32, 0u32);
    let (mut nonzero_speed, mut nonzero_frequency, mut nonzero_name_id, mut get_class_misses) = (0u32, 0u32, 0u32, 0u32);

    for &live in &ambients {
        let mut cases: Vec<(&str, Seeds, [u32; 8], Option<u32>)> = vec![
            ("own/live", Seeds::Live, AMBIENT_SEED_A, None),
            ("own/flipped", Seeds::Flipped, AMBIENT_SEED_B, None),
            ("no-config", Seeds::Live, AMBIENT_SEED_A, Some(0)),
        ];
        if let Some(other) = foreign {
            cases.push(("foreign-config", Seeds::Flipped, AMBIENT_SEED_A, Some(other)));
        }

        for (case_name, seeds, ambient_words, config_source) in cases {
            let label = format!("ambient {live:#x} {case_name}");
            let real_clone = clone_ambient_type(live, seeds, ambient_words, config_source);
            let port_clone = clone_ambient_type(live, seeds, ambient_words, config_source);

            let _ = take_get_class_calls();
            let real_ret = ambient_real::load_characteristics_noargs(real_clone);
            let real_calls = take_get_class_calls();

            let port_ret = unsafe { AMBIENT_LOAD_CHARACTERISTICS_NOARGS.hooked()(port_clone as *const c_void) };
            let port_calls = take_get_class_calls();

            expect(&mut failures, &format!("{label} return"), port_ret, real_ret);
            expect(&mut failures, &format!("{label} getClass calls"), port_calls, real_calls);
            compare_states(&mut failures, &label, &decode_state(real_clone), &decode_state(port_clone));

            for offset in (0x100..AMBIENT_EXTENT).step_by(4) {
                let real_word = get_from_memory::<u32>(real_clone + offset);
                let port_word = get_from_memory::<u32>(port_clone + offset);
                expect(&mut failures, &format!("{label} +{offset:#x}"), port_word, real_word);
            }
            // Padding bytes 0x111..0x114 and sound_name (0x114..0x120) must be untouched by both poles.
            expect(
                &mut failures,
                &format!("{label} pad_111 untouched"),
                get_from_memory::<u32>(port_clone + 0x110) & 0xffff_ff00,
                ambient_words[4] & 0xffff_ff00,
            );
            for index in 5..8 {
                let offset = 0x100 + index as u32 * 4;
                expect(
                    &mut failures,
                    &format!("{label} sound_name +{offset:#x} untouched"),
                    get_from_memory::<u32>(port_clone + offset),
                    ambient_words[index],
                );
            }

            runs += 1;
            if port_ret != 0 {
                trues += 1;
            } else {
                falses += 1;
            }
            if get_from_memory::<u32>(port_clone + 0x100) != 0 {
                nonzero_name_id += 1;
            }
            if get_from_memory::<u32>(port_clone + 0x108) != 0 {
                nonzero_speed += 1;
            }
            if get_from_memory::<u32>(port_clone + 0x10c) != 0 {
                nonzero_frequency += 1;
            }
            get_class_misses += port_calls;
        }
    }

    if ambients.is_empty() || trues == 0 || falses == 0 || nonzero_name_id == 0 || nonzero_speed == 0 || nonzero_frequency == 0 || get_class_misses == 0 {
        fail(
            &mut failures,
            format!(
                "vacuous run: ambients={} runs={runs} trues={trues} falses={falses} name_id={nonzero_name_id} speed={nonzero_speed} freq={nonzero_frequency} getClass={get_class_misses}",
                ambients.len()
            ),
        );
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: ambients={} runs={runs} trues={trues} falses={falses} name_id={nonzero_name_id} speed={nonzero_speed} freq={nonzero_frequency} getClass={get_class_misses}",
            ambients.len()
        ),
    );
    finish_test(test_name, failures, failure_log)
}

fn pool_delta(before: &[u32], after: &[u32]) -> Vec<i64> {
    before.iter().zip(after).map(|(b, a)| *a as i64 - *b as i64).collect()
}

/// Rust-owned raw byte block filled with `fill`, with guard words past `extent`.
struct RawTypeBlock {
    words: Box<[u32]>,
    extent: u32,
}

impl RawTypeBlock {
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

/// Runs `body` with the overlay and ambient lifecycle detours and `BFEntityType`'s switched off, so that `.vanilla()`
/// runs vanilla's whole chain.
fn with_vanilla<R>(body: impl FnOnce() -> R) -> R {
    use crate::bfentitytype::live_support::real_lifecycle as entity;
    entity::with_vanilla_constructor(|| {
        entity::with_vanilla_destructor(|| overlay_real::with_vanilla_lifecycle(|| ambient_real::with_vanilla_lifecycle(body)))
    })
}

/// `BFOVERLAYTYPE_LIFECYCLE`: compares real vanilla vs port for both constructors and all four destructors
/// (`BFOverlayType` and `ZTAmbientType`, non-deleting and scalar-deleting with flags 0 and 1, plus `~ZTAmbientType`
/// sound-name buffer teardown across null, pool-bucket, and `operator_delete`-sized buffers).
pub(crate) fn run_bfoverlaytype_lifecycle_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_LIFECYCLE";
    let mut failures: Vec<String> = Vec::new();
    let base = get_module_base("zoo.exe") as u32;
    let byte_fills: [u8; 3] = [0x00, 0xff, 0xa5];
    let mut ctor_runs = 0u32;
    let mut dtor_runs = 0u32;

    // 1. Constructors + non-deleting destructors over 3 fills x 4 name cases.
    for is_ambient in [false, true] {
        let (class_name, extent, expected_vtable) = if is_ambient {
            ("ZTAmbientType", AMBIENT_EXTENT, base + AMBIENT_VTABLE_RVA)
        } else {
            ("BFOverlayType", OVERLAY_EXTENT, base + OVERLAY_VTABLE_RVA)
        };
        for (type_name, subtype) in NAME_CASES {
            let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
            let path = c_string("");
            for fill in byte_fills {
                warm_pool();
                let label = format!("{class_name} type={type_name:?} sub={subtype:?} fill={fill:#x}");
                let (real_buf, port_buf) = (RawTypeBlock::new(extent, fill), RawTypeBlock::new(extent, fill));
                let (real_this, port_this) = (real_buf.address(), port_buf.address());
                let (t_arg, s_arg, p_arg) = (type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);

                let before = pool_lengths();
                let real_ret = with_vanilla(|| unsafe {
                    if is_ambient {
                        AMBIENT_CONSTRUCTOR.vanilla()(real_this as *const u32, t_arg as *const u32, s_arg as *const i32, p_arg as *const u8)
                    } else {
                        OVERLAY_CONSTRUCTOR.vanilla()(real_this as *const u32, t_arg as *const u32, s_arg as *const i32, p_arg as *const u8)
                    }
                }) as u32;
                let after_real = pool_lengths();
                let port_ret = unsafe {
                    if is_ambient {
                        AMBIENT_CONSTRUCTOR.hooked()(port_this as *const u32, t_arg as *const u32, s_arg as *const i32, p_arg as *const u8) as u32
                    } else {
                        OVERLAY_CONSTRUCTOR.hooked()(port_this as *const u32, t_arg as *const u32, s_arg as *const i32, p_arg as *const u8) as u32
                    }
                };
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

                if is_ambient {
                    // 0x100..0x111: vanilla leaves as fill; port zeroes all five scalar fields.
                    for offset in 0x100u32..0x111 {
                        expect(&mut failures, &format!("{label}: real +{offset:#x} unwritten"), get_from_memory::<u8>(real_this + offset), fill);
                        expect(&mut failures, &format!("{label}: port +{offset:#x} zeroed"), get_from_memory::<u8>(port_this + offset), 0);
                    }
                    // 0x111..0x114: padding left untouched by both poles.
                    for offset in 0x111u32..0x114 {
                        expect(&mut failures, &format!("{label}: real pad +{offset:#x}"), get_from_memory::<u8>(real_this + offset), fill);
                        expect(&mut failures, &format!("{label}: port pad +{offset:#x}"), get_from_memory::<u8>(port_this + offset), fill);
                    }
                    // 0x114..0x120: 1-byte empty PoolAlloc string.
                    expect(&mut failures, &format!("{label}: real sound_name"), string_state(real_this + 0x114), (Vec::new(), 1, true));
                    expect(&mut failures, &format!("{label}: port sound_name"), string_state(port_this + 0x114), (Vec::new(), 1, true));
                }

                // Non-deleting destructor comparison.
                let before_d = pool_lengths();
                with_vanilla(|| unsafe {
                    if is_ambient {
                        AMBIENT_DESTRUCTOR_0.vanilla()(real_this as *const u32);
                    } else {
                        OVERLAY_DESTRUCTOR_0.vanilla()(real_this as *const u32);
                    }
                });
                let after_real_d = pool_lengths();
                unsafe {
                    if is_ambient {
                        AMBIENT_DESTRUCTOR_0.hooked()(port_this as *const u32);
                    } else {
                        OVERLAY_DESTRUCTOR_0.hooked()(port_this as *const u32);
                    }
                }
                let after_port_d = pool_lengths();
                expect(&mut failures, &format!("{label}: dtor0 pool delta"), pool_delta(&after_real_d, &after_port_d), pool_delta(&before_d, &after_real_d));
                expect(&mut failures, &format!("{label}: real guard post-dtor"), real_buf.guard_intact(), true);
                expect(&mut failures, &format!("{label}: port guard post-dtor"), port_buf.guard_intact(), true);
                ctor_runs += 1;
                dtor_runs += 1;
            }
        }
    }

    // 2. ~ZTAmbientType sound_name buffer paths: null, pool-sized (0x20), and operator_delete-sized (0x100).
    let (t_str, s_str, path) = (VanillaString::new("amb"), VanillaString::new("s"), c_string(""));
    for (case_name, buf_size) in [("null", 0u32), ("pool_0x20", 0x20), ("heap_0x100", 0x100)] {
        warm_pool();
        let (real_buf, port_buf) = (RawTypeBlock::new(AMBIENT_EXTENT, 0xa5), RawTypeBlock::new(AMBIENT_EXTENT, 0xa5));
        let (real_this, port_this) = (real_buf.address(), port_buf.address());
        with_vanilla(|| unsafe { AMBIENT_CONSTRUCTOR.vanilla()(real_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr()) });
        unsafe {
            AMBIENT_CONSTRUCTOR.hooked()(port_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr());
        }
        // Replace the 1-byte sound_name buffer on both poles (leaking the 1-byte original is fine, or return it first).
        for this in [real_this, port_this] {
            let new_begin = match buf_size {
                0 => 0,
                n if n <= 0x80 => unsafe { POOL_ALLOCATE.original()(n) as u32 },
                n => unsafe { OPERATOR_NEW.original()(n) as u32 },
            };
            save_to_memory::<u32>(this + 0x114, new_begin);
            save_to_memory::<u32>(this + 0x118, new_begin);
            save_to_memory::<u32>(this + 0x11c, new_begin.wrapping_add(buf_size));
        }
        let before = pool_lengths();
        with_vanilla(|| unsafe { AMBIENT_DESTRUCTOR_0.vanilla()(real_this as *const u32) });
        let after_real = pool_lengths();
        unsafe { AMBIENT_DESTRUCTOR_0.hooked()(port_this as *const u32) };
        let after_port = pool_lengths();
        expect(&mut failures, &format!("ambient dtor0 {case_name}: pool delta"), pool_delta(&after_real, &after_port), pool_delta(&before, &after_real));
        dtor_runs += 1;
    }

    // 3. Scalar-deleting destructors (DESTRUCTOR_1): flags=0 on Rust memory, flags=1 on operator_new memory.
    for is_ambient in [false, true] {
        let (class_name, extent) = if is_ambient { ("ZTAmbientType", AMBIENT_EXTENT) } else { ("BFOverlayType", OVERLAY_EXTENT) };
        for flags in [0u8, 1u8] {
            warm_pool();
            let label = format!("{class_name} dtor1 flags={flags}");
            let (real_holder, port_holder);
            let (real_this, port_this) = if flags & 1 == 0 {
                real_holder = Some(RawTypeBlock::new(extent, 0xa5));
                port_holder = Some(RawTypeBlock::new(extent, 0xa5));
                (real_holder.as_ref().unwrap().address(), port_holder.as_ref().unwrap().address())
            } else {
                real_holder = None;
                port_holder = None;
                (unsafe { OPERATOR_NEW.original()(extent) } as u32, unsafe { OPERATOR_NEW.original()(extent) } as u32)
            };
            with_vanilla(|| unsafe {
                if is_ambient {
                    AMBIENT_CONSTRUCTOR.vanilla()(real_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr());
                } else {
                    OVERLAY_CONSTRUCTOR.vanilla()(real_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr());
                }
            });
            unsafe {
                if is_ambient {
                    AMBIENT_CONSTRUCTOR.hooked()(port_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr());
                } else {
                    OVERLAY_CONSTRUCTOR.hooked()(port_this as *const u32, t_str.as_ptr(), s_str.as_ptr() as *const i32, path.as_ptr());
                }
            }
            let before = pool_lengths();
            let real_ret = with_vanilla(|| unsafe {
                if is_ambient {
                    AMBIENT_DESTRUCTOR_1.vanilla()(real_this as *const u32, flags) as u32
                } else {
                    OVERLAY_DESTRUCTOR_1.vanilla()(real_this as *const u32, flags) as u32
                }
            });
            let after_real = pool_lengths();
            let port_ret = unsafe {
                if is_ambient {
                    AMBIENT_DESTRUCTOR_1.hooked()(port_this as *const u32, flags) as u32
                } else {
                    OVERLAY_DESTRUCTOR_1.hooked()(port_this as *const u32, flags) as u32
                }
            };
            let after_port = pool_lengths();
            expect(&mut failures, &format!("{label}: real ret"), real_ret, real_this);
            expect(&mut failures, &format!("{label}: port ret"), port_ret, port_this);
            expect(&mut failures, &format!("{label}: pool delta"), pool_delta(&after_real, &after_port), pool_delta(&before, &after_real));
            drop((real_holder, port_holder));
            dtor_runs += 1;
        }
    }

    if ctor_runs == 0 || dtor_runs == 0 {
        fail(&mut failures, format!("vacuous run: ctors={ctor_runs} dtors={dtor_runs}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: ctors={ctor_runs} dtors={dtor_runs}"));
    finish_test(test_name, failures, failure_log)
}
