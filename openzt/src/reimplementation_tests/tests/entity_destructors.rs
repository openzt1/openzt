//! Live real-vs-port comparison of the entity destructors, from `BFEntity` down to the `ZTUnit` subclasses. Needs the
//! live zoo.
//!
//! Each pole gets its own fixture, built the same way. The two must return the same number of blocks to every pool
//! freelist, hand `operator_delete` the same owned pointers in the same order, and leave the same words changed in the
//! object. Both fixtures are built, and the vanilla pole destroyed, with every entity lifecycle detour off.

use openzt_detour::generated::{
    bfentity::{CONSTRUCTOR as ENTITY_CONSTRUCTOR, DESTRUCTOR_1 as ENTITY_DELETING},
    poolalloc::ALLOCATE as POOLALLOC_ALLOCATE,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztanimal::{DESTRUCTOR_0 as ANIMAL_BODY, DESTRUCTOR_1 as ANIMAL_DELETING},
    ztguest::{DESTRUCTOR_0 as GUEST_BODY, DESTRUCTOR_1 as GUEST_DELETING},
    ztguide::{DESTRUCTOR as GUIDE_DELETING, DESTRUCTOR_BODY_0X58956D as GUIDE_BODY},
    zthelicopter::{DESTRUCTOR_0 as HELICOPTER_BODY, DESTRUCTOR_1 as HELICOPTER_DELETING},
    ztmaint::{DESTRUCTOR as MAINT_DELETING, DESTRUCTOR_BODY_0X50200F as MAINT_BODY},
    ztscenery::DESTRUCTOR_1 as SCENERY_DELETING,
    ztunit::DESTRUCTOR_1 as UNIT_DELETING,
};

use super::{
    bfscenariomgr::{freelist_growth, freelist_lengths},
    load_equivalence::strict_pointer,
    real_unit::{build_kind, live_animal_types, live_type_of_kind, Kind},
};
use crate::{
    reimplementation_tests::{delete_recorder, harness::finish_test},
    util::{get_from_memory, save_to_memory},
    vanilla_list, vanilla_pool,
    ztstaff::ZTStaff,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Entity,
    Scenery,
    Unit,
    Animal,
    Guest,
    Guide,
    Maint,
    Helicopter,
}

impl Class {
    const ALL: [Class; 8] = [Class::Entity, Class::Scenery, Class::Unit, Class::Animal, Class::Guest, Class::Guide, Class::Maint, Class::Helicopter];

    /// The bytes of the object compared before and after.
    fn size(self) -> u32 {
        match self {
            Class::Entity => 0x154,
            Class::Scenery => 0x158,
            Class::Unit => 0x260,
            Class::Animal => 0x3b8,
            Class::Guest => 0x348,
            Class::Guide => 0x2a4,
            Class::Maint => 0x2c4,
            Class::Helicopter => 0x2ac,
        }
    }

    /// The non-deleting body is ported here for the classes below `ZTUnit`; the base bodies have their own tests.
    fn forms(self) -> &'static [Form] {
        match self {
            Class::Entity | Class::Scenery | Class::Unit => &[Form::Deleting(0), Form::Deleting(1)],
            _ => &[Form::Body, Form::Deleting(0), Form::Deleting(1)],
        }
    }

    fn live_type(self) -> Option<u32> {
        match self {
            Class::Entity | Class::Scenery => live_type_of_kind(Kind::Scenery),
            Class::Unit | Class::Animal => live_animal_types(1).first().copied(),
            Class::Guest => crate::ztguest::live_support::find_guest_type(),
            Class::Guide => crate::ztguide::live_support::find_guide_type(),
            Class::Maint => crate::ztmaint::live_support::find_maint_type(),
            Class::Helicopter => crate::zthelicopter::live_support::find_helicopter_type(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    Body,
    Deleting(u8),
}

/// How full the fixture's containers are: as constructed, holding blocks the pool takes back, or holding blocks too big
/// for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fill {
    Constructed,
    Small,
    Big,
}

fn zeroed(size: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(size) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, 0, size as usize) };
    memory
}

/// Gives the `{begin, end, capacity}` vector at `vector` a zeroed buffer of `bytes`, releasing what it held.
fn set_buffer(vector: u32, bytes: u32) -> u32 {
    let old: u32 = get_from_memory(vector);
    vanilla_pool::free(old, get_from_memory::<u32>(vector + 8).wrapping_sub(old));
    let buffer = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
    unsafe { std::ptr::write_bytes(buffer as *mut u8, 0, bytes as usize) };
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, buffer);
    save_to_memory(vector + 8, buffer + bytes);
    buffer
}

/// A fixture and the pointers it owns that `operator_delete` may be handed.
struct Fixture {
    entity: u32,
    owned: Vec<u32>,
}

fn build(class: Class, ty: u32, fill: Fill) -> Fixture {
    let entity = match class {
        Class::Entity => {
            let memory = zeroed(class.size());
            unsafe { ENTITY_CONSTRUCTOR.vanilla()(memory as *const u32, ty) };
            memory
        }
        Class::Scenery => build_kind(Kind::Scenery, ty),
        Class::Unit => crate::ztunit::live_support::build_standalone_unit(ty).0,
        Class::Animal => build_kind(Kind::Animal, ty),
        Class::Guest => build_kind(Kind::Guest, ty),
        Class::Guide => build_kind(Kind::Guide, ty),
        Class::Maint => build_kind(Kind::Maint, ty),
        Class::Helicopter => crate::zthelicopter::live_support::build_standalone_helicopter(ty).0,
    };
    let mut owned = vec![entity];
    if fill == Fill::Constructed {
        return Fixture { entity, owned };
    }
    let big = fill == Fill::Big;
    if matches!(class, Class::Guide | Class::Maint | Class::Helicopter) {
        let habitats: Vec<u32> = (0..3).map(|_| zeroed(0x40)).collect();
        super::ztstaff::populate(ZTStaff(entity), &habitats);
    }
    match class {
        Class::Animal => {
            // Faces (8 bytes each) and the two name strings.
            for (offset, bytes) in [(0x260, if big { 0x100 } else { 0x18 }), (0x26c, if big { 0x90 } else { 0x10 }), (0x278, if big { 0xa0 } else { 0x20 })] {
                owned.push(set_buffer(entity + offset, bytes));
            }
            let escape_record = zeroed(0x20);
            save_to_memory(entity + crate::ztanimal::animal_offsets::ESCAPE_RECORD, escape_record);
            owned.push(escape_record);
        }
        Class::Guest => {
            use crate::ztguest::guest_offsets;
            for (offset, bytes) in [
                (guest_offsets::VISITED_SITES, if big { 0xc0 } else { 0x24 }),
                (guest_offsets::ITEMS, if big { 0xa0 } else { 0x10 }),
                (guest_offsets::SAVED_IDS, if big { 0x90 } else { 0x8 }),
                (guest_offsets::RETURN_BUILDING_STRING, if big { 0x88 } else { 0x20 }),
            ] {
                owned.push(set_buffer(entity + offset, bytes));
            }
        }
        Class::Guide => {
            let followers: u32 = get_from_memory(entity + crate::ztguide::FOLLOWERS_OFFSET);
            for id in 0..if big { 20 } else { 3 } {
                vanilla_list::push_back(followers, id);
            }
        }
        Class::Maint => {
            if big {
                crate::std_vectors::bool_resize(entity + 0x2a8, 0x800, false);
                owned.push(get_from_memory(entity + 0x2a8));
            }
        }
        _ => {}
    }
    Fixture { entity, owned }
}

/// Runs one destructor of `class` on `this`, returning what it returns.
fn destroy(class: Class, form: Form, this: u32, port: bool) -> u32 {
    macro_rules! body {
        ($def:ident) => {
            unsafe { (if port { $def.hooked() } else { $def.vanilla() })(this as _) as u32 }
        };
    }
    macro_rules! deleting {
        ($def:ident, $flags:expr) => {
            unsafe { (if port { $def.hooked() } else { $def.vanilla() })(this as _, $flags) as u32 }
        };
    }
    match (class, form) {
        (Class::Animal, Form::Body) => body!(ANIMAL_BODY),
        (Class::Guest, Form::Body) => body!(GUEST_BODY),
        (Class::Guide, Form::Body) => body!(GUIDE_BODY),
        (Class::Maint, Form::Body) => body!(MAINT_BODY),
        (Class::Helicopter, Form::Body) => body!(HELICOPTER_BODY),
        (Class::Entity, Form::Deleting(flags)) => deleting!(ENTITY_DELETING, flags),
        (Class::Scenery, Form::Deleting(flags)) => deleting!(SCENERY_DELETING, flags),
        (Class::Unit, Form::Deleting(flags)) => deleting!(UNIT_DELETING, flags),
        (Class::Animal, Form::Deleting(flags)) => deleting!(ANIMAL_DELETING, flags),
        (Class::Guest, Form::Deleting(flags)) => deleting!(GUEST_DELETING, flags),
        (Class::Guide, Form::Deleting(flags)) => deleting!(GUIDE_DELETING, flags),
        (Class::Maint, Form::Deleting(flags)) => deleting!(MAINT_DELETING, flags),
        (Class::Helicopter, Form::Deleting(flags)) => deleting!(HELICOPTER_DELETING, flags),
        (Class::Entity | Class::Scenery | Class::Unit, Form::Body) => unreachable!("base bodies are not listed"),
    }
}

/// Runs `body` with every entity constructor and destructor detour off, so vanilla's whole chain runs.
fn with_vanilla_chain<R>(body: impl FnOnce() -> R) -> R {
    crate::bfentity::live_support::real::with_vanilla_lifecycle(|| {
        crate::bfunit::live_support::real_lifecycle::with_vanilla_lifecycle(|| {
            crate::ztunit::live_support::real::with_vanilla_lifecycle(|| {
                crate::ztstaff::live_support::real::with_vanilla_lifecycle(|| {
                    crate::ztscenery::test_real::with_vanilla_lifecycle(|| {
                        crate::ztanimal::live_support::real::with_vanilla_lifecycle(|| {
                            crate::ztguest::live_support::real::with_vanilla_lifecycle(|| {
                                crate::ztguide::live_support::real::with_vanilla_lifecycle(|| {
                                    crate::ztmaint::live_support::real::with_vanilla_lifecycle(|| crate::zthelicopter::live_support::real::with_vanilla_lifecycle(body))
                                })
                            })
                        })
                    })
                })
            })
        })
    })
}

#[derive(Debug)]
struct Outcome {
    growth: Vec<i64>,
    /// Each `operator_delete` argument as an index into the fixture's owned pointers, `None` for one it does not name.
    deleted: Vec<Option<usize>>,
    /// `(offset, new value)` of every word of the object the destructor changed; empty once the object is freed.
    changes: Vec<(u32, u32)>,
    returned_this: bool,
}

fn run(class: Class, form: Form, ty: u32, fill: Fill, port: bool) -> Option<Outcome> {
    // Both poles' fixtures come from vanilla's constructors, so every buffer is one either side's destructor can release.
    let fixture = with_vanilla_chain(|| build(class, ty, fill));
    let words = || (0..class.size() / 4).map(|i| get_from_memory::<u32>(fixture.entity + i * 4)).collect::<Vec<_>>();
    let freed = form == Form::Deleting(1);
    let before = words();
    let lists = freelist_lengths();
    let destroy_it = || delete_recorder::capture(|| destroy(class, form, fixture.entity, port));
    let (returned, deleted) = if port { destroy_it() } else { with_vanilla_chain(destroy_it) }?;
    let growth = freelist_growth(lists, freelist_lengths());
    let changes = if freed {
        Vec::new()
    } else {
        before.iter().zip(words()).enumerate().filter(|(_, (old, new))| **old != *new).map(|(i, (_, new))| (i as u32 * 4, new)).collect()
    };
    if !freed {
        unsafe { OPERATOR_DELETE.original()(fixture.entity) };
    }
    let deleted = deleted.iter().map(|pointer| fixture.owned.iter().position(|owned| owned == pointer)).collect();
    Some(Outcome { growth, deleted, changes, returned_this: returned == fixture.entity })
}

fn differences(form: Form, real: &Outcome, port: &Outcome) -> Vec<String> {
    let mut differences = Vec::new();
    if real.growth != port.growth {
        differences.push(format!("pool growth real={:?} port={:?}", real.growth, port.growth));
    }
    if real.deleted != port.deleted {
        differences.push(format!("operator_delete real={:?} port={:?}", real.deleted, port.deleted));
    }
    let same = |(a, b): (&(u32, u32), &(u32, u32))| a.0 == b.0 && (a.1 == b.1 || (strict_pointer(a.1) && strict_pointer(b.1)));
    if real.changes.len() != port.changes.len() || !real.changes.iter().zip(&port.changes).all(same) {
        differences.push(format!("changed words real={:x?} port={:x?}", real.changes, port.changes));
    }
    // A non-deleting body leaves `EAX` unspecified.
    if form != Form::Body && !(real.returned_this && port.returned_this) {
        differences.push(format!("returned `this` real={} port={}", real.returned_this, port.returned_this));
    }
    differences
}

/// `ENTITY_DTORS`: every entity destructor form this module lists, over constructed, small and large containers.
pub(crate) fn run_entity_dtors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ENTITY_DTORS";
    let mut failures = Vec::new();
    for class in Class::ALL {
        let Some(ty) = class.live_type() else {
            failures.push(format!("{class:?}: the live world holds no type for it"));
            continue;
        };
        let fills: &[Fill] = match class {
            Class::Entity | Class::Scenery | Class::Unit => &[Fill::Constructed],
            _ => &[Fill::Constructed, Fill::Small, Fill::Big],
        };
        for &fill in fills {
            for &form in class.forms() {
                let shadows = || if class == Class::Helicopter { crate::zthelicopter::live_support::shadow_count() } else { 0 };
                let shadows_before = shadows();
                let (Some(real), Some(port)) = (run(class, form, ty, fill, false), run(class, form, ty, fill, true)) else {
                    failures.push("the operator_delete recorder could not be installed".to_string());
                    return finish_test(test_name, failures, failure_log);
                };
                let label = format!("{class:?} {fill:?} {form:?}");
                failures.extend(differences(form, &real, &port).into_iter().map(|d| format!("{label}: {d}")));
                if shadows() != shadows_before {
                    failures.push(format!("{label}: the shadow set went from {shadows_before} to {}", shadows()));
                }
                let frees = real.growth.iter().sum::<i64>() + real.deleted.len() as i64;
                if frees <= 0 {
                    failures.push(format!("{label}: vanilla freed nothing, so the fixture did not exercise it"));
                }
                // Every owned block of a `Big` fixture is past the pool's limit, the object itself only when flagged.
                let owned_deletes = real.deleted.iter().filter(|index| index.is_some_and(|i| i != 0)).count();
                if fill == Fill::Big && matches!(class, Class::Animal | Class::Guest | Class::Maint) && owned_deletes == 0 {
                    failures.push(format!("{label}: no owned block reached operator_delete ({:?})", real.deleted));
                }
                if failures.len() > 30 {
                    return finish_test(test_name, failures, failure_log);
                }
            }
        }
    }
    finish_test(test_name, failures, failure_log)
}
