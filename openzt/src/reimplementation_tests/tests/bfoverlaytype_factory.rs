//! Live tests for the `createEntity` factories of `bfoverlaytype.rs`. The "real" pole is the pre-detour vanilla body
//! (`bfoverlaytype::live_support::*_real`), the "port" poles run the address through `.hooked()`, call the Rust function and
//! go through the type's vtable slot `+0x5c`.
//!
//! - `BFOVERLAYTYPE_CREATE_ENTITY`: both factories over overlay and ambient type fixtures at three fill patterns.
//! - `BFOVERLAYTYPE_LIVE_CREATE_ENTITY` (live zoo): both factories over every live ambient type.
//!
//! Every entity is built over a poisoned allocation (`0xA5` in every byte `operator_new` hands out), so a word neither
//! constructor writes reads the same in every pole. Two real entities are built first: a word that differs between them
//! (a heap pointer) is skipped, and every other word of the port's entities must equal the real one. The size of the first
//! `operator_new` call is checked against the entity size, and each entity is freed through its deleting destructor, as
//! vanilla does.

use openzt_detour::generated::{
    bfoverlay::DESTRUCTOR_1 as BFOVERLAY_DESTRUCTOR_1,
    bfoverlaytype::CREATE_ENTITY as OVERLAY_CREATE_ENTITY,
    ztambient::DESTRUCTOR_1 as ZTAMBIENT_DESTRUCTOR_1,
    ztambienttype::CREATE_ENTITY as AMBIENT_CREATE_ENTITY,
};

use super::bfoverlaytype::{Receiver, ReceiverFixture, AMBIENT_VTABLE_RVA};
use super::ztanimaltype::{expect, fail};
use super::ztscenerytype::{live_types, FILLS};
use crate::bfentity::ENTITY_TYPE;
use crate::bfoverlay::{BFOVERLAY_SIZE, VTABLE_BFOVERLAY};
use crate::bfoverlaytype::live_support::{ambient_real, overlay_real};
use crate::bfoverlaytype::{ambient_create_entity, overlay_create_entity};
use crate::globals::get_module_base;
use crate::reimplementation_tests::alloc_poison;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, virtual_method};
use crate::ztambient::{VTABLE_ZTAMBIENT, ZTAMBIENT_SIZE};

const VTABLE_CREATE_ENTITY: u32 = 0x5c;
const OVERLAY_CREATE_ENTITY_RVA: u32 = 0x0022_4270;
const AMBIENT_CREATE_ENTITY_RVA: u32 = 0x000f_c358;
const AMBIENTS: u32 = 0x15c;
const SIZE_PROBE_ATTEMPTS: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Factory {
    Overlay,
    Ambient,
}

impl Factory {
    fn size(self) -> u32 {
        match self {
            Factory::Overlay => BFOVERLAY_SIZE as u32,
            Factory::Ambient => ZTAMBIENT_SIZE as u32,
        }
    }

    fn vtable(self) -> u32 {
        match self {
            Factory::Overlay => VTABLE_BFOVERLAY,
            Factory::Ambient => VTABLE_ZTAMBIENT,
        }
    }

    fn slot_rva(self) -> u32 {
        match self {
            Factory::Overlay => OVERLAY_CREATE_ENTITY_RVA,
            Factory::Ambient => AMBIENT_CREATE_ENTITY_RVA,
        }
    }

    fn real(self, entity_type: u32) -> u32 {
        match self {
            Factory::Overlay => overlay_real::create_entity(entity_type),
            Factory::Ambient => ambient_real::create_entity(entity_type),
        }
    }

    fn hooked(self, entity_type: u32) -> u32 {
        let this = entity_type as *const u32;
        unsafe {
            match self {
                Factory::Overlay => OVERLAY_CREATE_ENTITY.hooked()(this) as u32,
                Factory::Ambient => AMBIENT_CREATE_ENTITY.hooked()(this) as u32,
            }
        }
    }

    fn direct(self, entity_type: u32) -> u32 {
        unsafe {
            match self {
                Factory::Overlay => overlay_create_entity(entity_type),
                Factory::Ambient => ambient_create_entity(entity_type),
            }
        }
    }

    /// The factory the type's own vtable names, called the way vanilla callers do.
    fn through_vtable(self, entity_type: u32) -> u32 {
        let create_entity: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, VTABLE_CREATE_ENTITY) };
        unsafe { create_entity(entity_type) }
    }

    /// The deleting destructor with the delete flag set: how vanilla frees an entity.
    fn destroy(self, entity: u32) {
        unsafe {
            match self {
                Factory::Overlay => BFOVERLAY_DESTRUCTOR_1.hooked()(entity as *const u32, 1),
                Factory::Ambient => ZTAMBIENT_DESTRUCTOR_1.hooked()(entity as *const u32, 1),
            };
        }
    }
}

/// Runs `make` and answers the entity with the size of the first allocation it made. Another thread allocating in the same
/// window can take the size slot, so a mismatch is retried before it is believed.
fn build(factory: Factory, make: &dyn Fn() -> u32) -> (u32, u32) {
    let mut result = (0, 0);
    for _ in 0..SIZE_PROBE_ATTEMPTS {
        alloc_poison::take_first_size();
        let entity = make();
        result = (entity, alloc_poison::take_first_size());
        if entity == 0 || result.1 == factory.size() {
            break;
        }
        factory.destroy(entity);
    }
    result
}

/// Every pole of `factory` on `entity_type` (the vtable slot only when the type's own slot is that factory), over poisoned
/// allocations. Returns the number of words compared and destroys
/// every entity.
fn check_factory(failures: &mut Vec<String>, label: &str, factory: Factory, entity_type: u32) -> u32 {
    alloc_poison::set_poison(true);
    let mut poles: Vec<(&str, (u32, u32))> = vec![
        ("real", build(factory, &|| factory.real(entity_type))),
        ("second real", build(factory, &|| factory.real(entity_type))),
        ("hooked", build(factory, &|| factory.hooked(entity_type))),
        ("direct", build(factory, &|| factory.direct(entity_type))),
    ];
    // An ambient type's own slot is the ambient factory, so it is the overlay body's pole only for an overlay type.
    let slot: u32 = get_from_memory(get_from_memory::<u32>(entity_type) + VTABLE_CREATE_ENTITY);
    if slot == get_module_base("zoo.exe") as u32 + factory.slot_rva() {
        poles.push(("vtable slot", build(factory, &|| factory.through_vtable(entity_type))));
    }
    alloc_poison::set_poison(false);

    let mut compared = 0;
    let (real_first, real_second) = (poles[0].1 .0, poles[1].1 .0);
    if poles.iter().any(|(_, (entity, _))| *entity == 0) {
        fail(failures, format!("{label}: an entity was not created ({poles:x?})"));
    } else {
        let mut seen = std::collections::HashSet::new();
        for (pole, (entity, size)) in &poles {
            expect(failures, &format!("{label}: {pole} allocation size"), *size, factory.size());
            expect(failures, &format!("{label}: {pole} entity type"), get_from_memory::<u32>(entity + ENTITY_TYPE), entity_type);
            expect(failures, &format!("{label}: {pole} vtable"), get_from_memory::<u32>(*entity), factory.vtable());
            if factory == Factory::Ambient {
                expect(failures, &format!("{label}: {pole} Ambients"), get_from_memory::<u32>(entity + AMBIENTS), 0);
            }
            expect(failures, &format!("{label}: {pole} entity is new"), seen.insert(*entity), true);
        }
        for offset in (0..factory.size()).step_by(4) {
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
            factory.destroy(entity);
        }
    }
    compared
}

/// Slot `+0x5c` of the type's vtable is the factory of the expected class.
fn check_slot(failures: &mut Vec<String>, label: &str, factory: Factory, entity_type: u32) {
    let slot: u32 = get_from_memory(get_from_memory::<u32>(entity_type) + VTABLE_CREATE_ENTITY);
    expect(failures, &format!("{label}: createEntity slot"), slot, get_module_base("zoo.exe") as u32 + factory.slot_rva());
}

/// `BFOVERLAYTYPE_CREATE_ENTITY`
pub(crate) fn run_bfoverlaytype_create_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_CREATE_ENTITY";
    let mut failures: Vec<String> = Vec::new();
    let (mut entities, mut words) = (0u32, 0u32);
    for fill in FILLS {
        for (receiver, factory) in [(Receiver::Overlay, Factory::Overlay), (Receiver::Ambient, Factory::Ambient)] {
            let fixture = ReceiverFixture::new(receiver, fill);
            let label = format!("{factory:?} fixture fill={fill:#x}");
            check_slot(&mut failures, &label, factory, fixture.address());
            words += check_factory(&mut failures, &label, factory, fixture.address());
            expect(&mut failures, &format!("{label}: guard intact"), fixture.guard_intact(), true);
            entities += 5;
        }
    }
    if entities == 0 || words == 0 {
        fail(&mut failures, format!("vacuous run: entities={entities} words={words}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: entities={entities} words compared={words}"));
    finish_test(test_name, failures, failure_log)
}

/// `BFOVERLAYTYPE_LIVE_CREATE_ENTITY`
pub(crate) fn run_bfoverlaytype_live_create_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOVERLAYTYPE_LIVE_CREATE_ENTITY";
    let mut failures: Vec<String> = Vec::new();
    let ambient_vtable = get_module_base("zoo.exe") as u32 + AMBIENT_VTABLE_RVA;
    let ambient_types: Vec<u32> = live_types().into_iter().filter(|&entity_type| get_from_memory::<u32>(entity_type) == ambient_vtable).collect();
    let (mut entities, mut words) = (0u32, 0u32);
    for &entity_type in &ambient_types {
        let label = format!("ambient type {entity_type:#x}");
        check_slot(&mut failures, &label, Factory::Ambient, entity_type);
        words += check_factory(&mut failures, &label, Factory::Ambient, entity_type);
        // The overlay body only stores the type, so an ambient type is a valid argument for it too.
        words += check_factory(&mut failures, &format!("{label} as overlay"), Factory::Overlay, entity_type);
        entities += 9;
    }
    if ambient_types.is_empty() || words == 0 {
        fail(&mut failures, format!("vacuous run: ambient types={} words={words}", ambient_types.len()));
    }
    write_battery_marker(
        failure_log,
        &format!("{test_name} coverage: ambient types={} entities={entities} words compared={words}", ambient_types.len()),
    );
    finish_test(test_name, failures, failure_log)
}
