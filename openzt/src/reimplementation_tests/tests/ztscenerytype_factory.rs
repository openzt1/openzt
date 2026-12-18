//! Live tests for the construction half of `ztscenerytype.rs`: the two type constructors, the two `createEntity` factories
//! and `SlotType`'s constructor and destructor. The "real" pole is the pre-detour vanilla body
//! (`ztscenerytype::live_support::*_real`), the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTSCENERYTYPE_CONSTRUCTORS`: both constructors over three fill patterns and several name shapes. Bytes the vanilla
//!   constructor writes must match exactly (heap pointers are compared by shape); bytes it leaves as the allocation held them
//!   must be zero in the port. The pool freelists the constructor draws from and the destructor returns to must change the
//!   same way for both poles.
//! - `ZTSCENERYTYPE_SLOT_TYPE_CTOR`: `SlotType`'s constructor, with the same written/unwritten rule.
//! - `ZTSCENERYTYPE_SLOT_TYPE_DTOR`: the destructor over slot records whose vectors hold pool blocks of every size class
//!   (including blocks over `0x80` bytes and null vectors); the pool freelist change must match.
//! - `ZTSCENERYTYPE_LIVE_CREATE_ENTITY` (live zoo): `createEntity` of live scenery and building types, against two real
//!   entities (which tell the words that legitimately differ between calls apart).

use openzt_detour::generated::{
    ztbuilding::DESTRUCTOR_1 as ZTBUILDING_DESTRUCTOR_1,
    ztbuildingtype::{CONSTRUCTOR as BUILDING_CONSTRUCTOR, CREATE_ENTITY as BUILDING_CREATE_ENTITY, DESTRUCTOR as BUILDING_TYPE_DESTRUCTOR},
    ztbuildingtype_slottype::{SLOT_TYPE_0, SLOT_TYPE_1},
    ztscenery::DESTRUCTOR_0 as ZTSCENERY_DESTRUCTOR_0,
    ztscenerytype::{CONSTRUCTOR as SCENERY_CONSTRUCTOR, CREATE_ENTITY as SCENERY_CREATE_ENTITY, DESTRUCTOR_1 as SCENERY_TYPE_DESTRUCTOR},
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{c_string, string_state, word, NAME_CASES};
use super::ztanimaltype::{expect, fail};
use crate::bfentity::ENTITY_TYPE;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztbuilding::BUILDING_SIZE;
use crate::ztscenery::ZTSCENERY_SIZE;
use crate::ztscenerytype::live_support::{building_real, scenery_real, slot_type_real};

const SCENERY_VTABLE_RVA: u32 = 0x0023_03f4;
const BUILDING_VTABLE_RVA: u32 = 0x0023_07e4;
const SCENERY_EXTENT: u32 = 0x168;
const BUILDING_EXTENT: u32 = 0x254;
const BASE_EXTENT: u32 = 0x100;
const INFO_IMAGE_NAME: u32 = 0x148;
const ESTHETIC_BONUS: u32 = 0x154;
const UPGRADES: u32 = 0x168;
const BUILDING_STRING_OFFSETS: [u32; 3] = [0x1d0, 0x1dc, 0x1f0];
const SLOT_EXTENT: u32 = 0x88;
const SLOT_CAPACITY: u32 = 0x30;
const SLOT_ENTRANCES: u32 = 0x0c;
const SLOT_USER_TYPE_IDS: u32 = 0x18;
const SLOT_DRAW_POSITIONS: u32 = 0x4c;
const SLOT_DRAW_ORDERS: u32 = 0x58;
const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;
const FILLS: [u8; 3] = [0x00, 0xff, 0xa5];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Scenery,
    Building,
}

impl Kind {
    fn extent(self) -> u32 {
        match self {
            Kind::Scenery => SCENERY_EXTENT,
            Kind::Building => BUILDING_EXTENT,
        }
    }

    fn vtable(self) -> u32 {
        get_module_base("zoo.exe") as u32
            + match self {
                Kind::Scenery => SCENERY_VTABLE_RVA,
                Kind::Building => BUILDING_VTABLE_RVA,
            }
    }
}

/// A block of Rust memory every byte of which is `fill`, with guard words past `extent`. Vanilla never frees it: the strings,
/// trees and list nodes inside belong to vanilla's allocator and the destructor under test returns them.
struct RawFixture {
    words: Box<[u32]>,
    extent: u32,
}

impl RawFixture {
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
        self.words[self.extent as usize / 4..].iter().all(|&word| word == GUARD_WORD)
    }

    fn bytes(&self) -> Vec<u8> {
        (0..self.extent).map(|offset| get_from_memory::<u8>(self.address() + offset)).collect()
    }
}

/// The word offsets of a type that hold heap pointers, compared by shape instead of value.
fn pointer_words(kind: Kind) -> Vec<u32> {
    let mut words = vec![INFO_IMAGE_NAME, INFO_IMAGE_NAME + 4, INFO_IMAGE_NAME + 8, ESTHETIC_BONUS];
    if kind == Kind::Building {
        words.push(UPGRADES);
        for string in BUILDING_STRING_OFFSETS {
            words.extend([string, string + 4, string + 8]);
        }
    }
    words
}

/// Checks the heap-backed members of a constructed type: the info-image string, the esthetic-bonus category head and, for a
/// building, the upgrade list head and the three name strings.
fn check_heap_members(failures: &mut Vec<String>, label: &str, kind: Kind, pole: &str, this: u32) {
    expect(failures, &format!("{label}: {pole} info image name"), string_state(this + INFO_IMAGE_NAME), (Vec::new(), 8, true));
    let head = word(this + ESTHETIC_BONUS);
    expect(
        failures,
        &format!("{label}: {pole} category shape"),
        (word(this + ESTHETIC_BONUS + 4), word(head + 4), word(head + 8) == head, word(head + 12) == head, get_from_memory::<u8>(head)),
        (0, 0, true, true, 0),
    );
    if kind == Kind::Building {
        let list_head = word(this + UPGRADES);
        expect(
            failures,
            &format!("{label}: {pole} upgrade list is an empty circle"),
            (list_head != 0, word(list_head) == list_head, word(list_head + 4) == list_head),
            (true, true, true),
        );
        for string in BUILDING_STRING_OFFSETS {
            expect(failures, &format!("{label}: {pole} string +{string:#x}"), string_state(this + string), (Vec::new(), 8, true));
        }
    }
}

/// Runs the vanilla destructor over a constructed type: `~ZTSceneryType` (`0x501080`), or `~ZTBuildingType`'s deleting body
/// with bit 0 clear so the Rust-owned fixture is not freed.
fn destroy_type(kind: Kind, this: u32) {
    unsafe {
        match kind {
            Kind::Scenery => {
                SCENERY_TYPE_DESTRUCTOR.original()(this as *const u32);
            }
            Kind::Building => {
                BUILDING_TYPE_DESTRUCTOR.original()(this as *const u32, 0);
            }
        }
    }
}

fn delta(before: &[u32], after: &[u32]) -> Vec<i64> {
    before.iter().zip(after).map(|(b, a)| *a as i64 - *b as i64).collect()
}

/// Compares the bytes `real_bytes`/`port_bytes` (one buffer per fill) over `range`, skipping `skipped` word offsets: a byte
/// vanilla wrote (it differs from the fill under some fill) must match, a byte it left alone must be zero in the port.
/// Returns `(written, unwritten)` counts.
fn compare_written_bytes(
    failures: &mut Vec<String>,
    label: &str,
    real_bytes: &[Vec<u8>],
    port_bytes: &[Vec<u8>],
    range: std::ops::Range<u32>,
    skipped: &[u32],
) -> (u32, u32) {
    let (mut written, mut unwritten) = (0, 0);
    for offset in range {
        if skipped.contains(&(offset / 4 * 4)) {
            continue;
        }
        let is_unwritten = (0..3).all(|fill| real_bytes[fill][offset as usize] == FILLS[fill]);
        for fill in 0..3 {
            let (real_byte, port_byte) = (real_bytes[fill][offset as usize], port_bytes[fill][offset as usize]);
            if is_unwritten {
                if port_byte != 0 {
                    fail(failures, format!("{label} fill={:#x}: byte +{offset:#x} vanilla leaves unwritten, port holds {port_byte:#x}", FILLS[fill]));
                }
            } else if real_byte != port_byte {
                fail(failures, format!("{label} fill={:#x}: byte +{offset:#x} real={real_byte:#x} port={port_byte:#x}", FILLS[fill]));
            }
        }
        if is_unwritten {
            unwritten += 1;
        } else {
            written += 1;
        }
    }
    (written, unwritten)
}

/// `ZTSCENERYTYPE_CONSTRUCTORS`
pub(crate) fn run_ztscenerytype_constructors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_CONSTRUCTORS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let (mut runs, mut written_bytes, mut unwritten_bytes) = (0u32, 0u32, 0u32);
    for kind in [Kind::Scenery, Kind::Building] {
        let extent = kind.extent();
        let skipped = pointer_words(kind);
        for (type_name, subtype) in NAME_CASES {
            let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
            let path = c_string("");
            let label = format!("{kind:?} type={type_name:?} subtype={subtype:?}");

            let mut real_bytes: Vec<Vec<u8>> = Vec::new();
            let mut port_bytes: Vec<Vec<u8>> = Vec::new();
            for fill in FILLS {
                let label = format!("{label} fill={fill:#x}");
                let (real_fixture, port_fixture) = (RawFixture::new(extent, fill), RawFixture::new(extent, fill));
                let (real_this, port_this) = (real_fixture.address(), port_fixture.address());
                let (type_arg, subtype_arg, path_arg) = (type_string.as_ptr() as u32, subtype_string.as_ptr() as u32, path.as_ptr() as u32);

                let before = pool_lengths();
                let real_return = match kind {
                    Kind::Scenery => scenery_real::constructor(real_this, type_arg, subtype_arg, path_arg),
                    Kind::Building => building_real::constructor(real_this, type_arg, subtype_arg, path_arg),
                };
                let after_real = pool_lengths();
                let port_return = unsafe {
                    match kind {
                        Kind::Scenery => SCENERY_CONSTRUCTOR.hooked()(port_this as *const u32, type_arg as *const u32, subtype_arg as *const i32, path_arg as *const u8),
                        Kind::Building => BUILDING_CONSTRUCTOR.hooked()(port_this as *const u32, type_arg as *const u32, subtype_arg as *const i32, path_arg as *const u8),
                    }
                } as u32;
                let after_port = pool_lengths();

                expect(&mut failures, &format!("{label}: real returns this"), real_return, real_this);
                expect(&mut failures, &format!("{label}: port returns this"), port_return, port_this);
                expect(&mut failures, &format!("{label}: vtable"), word(port_this), word(real_this));
                expect(&mut failures, &format!("{label}: vtable is the class's own"), word(port_this), kind.vtable());
                expect(&mut failures, &format!("{label}: type name"), object_bytes(port_this + 0x98), type_name.as_bytes().to_vec());
                expect(&mut failures, &format!("{label}: subtype name"), object_bytes(port_this + 0xa4), subtype.as_bytes().to_vec());
                expect(&mut failures, &format!("{label}: pool freelists the constructor drew from"), delta(&after_real, &after_port), delta(&before, &after_real));
                check_heap_members(&mut failures, &label, kind, "real", real_this);
                check_heap_members(&mut failures, &label, kind, "port", port_this);
                expect(&mut failures, &format!("{label}: real guard intact"), real_fixture.guard_intact(), true);
                expect(&mut failures, &format!("{label}: port guard intact"), port_fixture.guard_intact(), true);

                real_bytes.push(real_fixture.bytes());
                port_bytes.push(port_fixture.bytes());

                let before_destroy = pool_lengths();
                destroy_type(kind, real_this);
                let after_destroy_real = pool_lengths();
                destroy_type(kind, port_this);
                let after_destroy_port = pool_lengths();
                expect(
                    &mut failures,
                    &format!("{label}: pool freelist change of the destructor"),
                    delta(&after_destroy_real, &after_destroy_port),
                    delta(&before_destroy, &after_destroy_real),
                );
                runs += 1;
            }

            let (written, unwritten) = compare_written_bytes(&mut failures, &label, &real_bytes, &port_bytes, BASE_EXTENT..extent, &skipped);
            written_bytes += written;
            unwritten_bytes += unwritten;
        }
    }
    if runs == 0 || written_bytes == 0 || unwritten_bytes == 0 {
        fail(&mut failures, format!("vacuous run: runs={runs} written={written_bytes} unwritten={unwritten_bytes}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} written bytes compared={written_bytes} unwritten bytes checked={unwritten_bytes}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTSCENERYTYPE_SLOT_TYPE_CTOR`
pub(crate) fn run_ztscenerytype_slot_type_ctor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_SLOT_TYPE_CTOR";
    let mut failures: Vec<String> = Vec::new();

    let mut real_bytes: Vec<Vec<u8>> = Vec::new();
    let mut port_bytes: Vec<Vec<u8>> = Vec::new();
    for fill in FILLS {
        let label = format!("fill={fill:#x}");
        let (real_fixture, port_fixture) = (RawFixture::new(SLOT_EXTENT, fill), RawFixture::new(SLOT_EXTENT, fill));
        let (real_this, port_this) = (real_fixture.address(), port_fixture.address());
        let real_return = slot_type_real::constructor(real_this);
        let port_return = unsafe { SLOT_TYPE_0.hooked()(port_this as *const u32) } as u32;
        expect(&mut failures, &format!("{label}: real returns this"), real_return, real_this);
        expect(&mut failures, &format!("{label}: port returns this"), port_return, port_this);
        expect(&mut failures, &format!("{label}: capacity"), word(port_this + SLOT_CAPACITY), 1000);
        expect(&mut failures, &format!("{label}: real guard intact"), real_fixture.guard_intact(), true);
        expect(&mut failures, &format!("{label}: port guard intact"), port_fixture.guard_intact(), true);
        real_bytes.push(real_fixture.bytes());
        port_bytes.push(port_fixture.bytes());
    }
    let (written, unwritten) = compare_written_bytes(&mut failures, "slot", &real_bytes, &port_bytes, 0..SLOT_EXTENT, &[]);
    if written == 0 || unwritten == 0 {
        fail(&mut failures, format!("vacuous run: written={written} unwritten={unwritten}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: written bytes compared={written} unwritten bytes checked={unwritten}"));
    finish_test(test_name, failures, failure_log)
}

/// One slot record's vector buffers, in bytes (`0` for a null vector).
struct SlotShape {
    orders: [u32; 4],
    draw_positions: u32,
    user_type_ids: u32,
    entrances: u32,
}

fn set_vector(slot: u32, bytes: u32) {
    if bytes == 0 {
        for index in 0..3 {
            save_to_memory(slot + index * 4, 0u32);
        }
        return;
    }
    let block = pool_buffer(bytes);
    for offset in (0..bytes).step_by(4) {
        save_to_memory(block + offset, 0x1111_1111u32);
    }
    save_to_memory(slot, block);
    save_to_memory(slot + 4, block + bytes);
    save_to_memory(slot + 8, block + bytes);
}

fn populate_slot(this: u32, shape: &SlotShape) {
    for (index, bytes) in shape.orders.iter().enumerate() {
        set_vector(this + SLOT_DRAW_ORDERS + index as u32 * 12, *bytes);
    }
    set_vector(this + SLOT_DRAW_POSITIONS, shape.draw_positions);
    set_vector(this + SLOT_USER_TYPE_IDS, shape.user_type_ids);
    set_vector(this + SLOT_ENTRANCES, shape.entrances);
}

/// `ZTSCENERYTYPE_SLOT_TYPE_DTOR`
pub(crate) fn run_ztscenerytype_slot_type_dtor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_SLOT_TYPE_DTOR";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let shapes = [
        SlotShape { orders: [0; 4], draw_positions: 0, user_type_ids: 0, entrances: 0 },
        SlotShape { orders: [8, 16, 24, 32], draw_positions: 36, user_type_ids: 12, entrances: 24 },
        SlotShape { orders: [0, 4, 0, 40], draw_positions: 0, user_type_ids: 4, entrances: 0 },
        SlotShape { orders: [160, 0, 8, 0], draw_positions: 12 * 20, user_type_ids: 4 * 40, entrances: 12 * 12 },
        SlotShape { orders: [4; 4], draw_positions: 12, user_type_ids: 0, entrances: 12 },
    ];
    let mut non_trivial = 0u32;
    for (index, shape) in shapes.iter().enumerate() {
        let label = format!("shape {index}");
        let (real_fixture, port_fixture) = (RawFixture::new(SLOT_EXTENT, 0), RawFixture::new(SLOT_EXTENT, 0));
        populate_slot(real_fixture.address(), shape);
        populate_slot(port_fixture.address(), shape);

        let before = pool_lengths();
        slot_type_real::destructor(real_fixture.address());
        let after_real = pool_lengths();
        unsafe { SLOT_TYPE_1.hooked()(port_fixture.address() as *const u32) };
        let after_port = pool_lengths();
        let (real_delta, port_delta) = (delta(&before, &after_real), delta(&after_real, &after_port));
        if real_delta.iter().any(|&change| change != 0) {
            non_trivial += 1;
        }
        expect(&mut failures, &format!("{label}: pool freelist change of the destructor"), port_delta, real_delta);
        expect(&mut failures, &format!("{label}: real guard intact"), real_fixture.guard_intact(), true);
        expect(&mut failures, &format!("{label}: port guard intact"), port_fixture.guard_intact(), true);
    }
    if non_trivial == 0 {
        fail(&mut failures, "vacuous run: no destructor changed a freelist".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: shapes={} freeing shapes={non_trivial}", shapes.len()));
    finish_test(test_name, failures, failure_log)
}

fn live_types() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_type_array_start..world.entity_type_array_end).step_by(4).map(word).filter(|&entity_type| entity_type != 0).collect()
}

/// Up to `count` entries of `types`, spread over the whole list.
fn spread(types: &[u32], count: usize) -> Vec<u32> {
    let step = (types.len() / count).max(1);
    types.iter().copied().step_by(step).take(count).collect()
}

/// Calls `make` with a block of `size` bytes just freed to the heap and filled with a poison pattern, so an entity built over
/// the block holds the pattern wherever the constructor writes nothing. Answers `0` when `make` fails and the entity when it
/// landed on the poisoned block; a few attempts are made before accepting one that did not (which then compares noisily).
fn create_over_poison(kind: Kind, size: u32, make: &dyn Fn() -> u32) -> u32 {
    for _ in 0..4 {
        let block = unsafe { OPERATOR_NEW.original()(size) } as u32;
        for offset in (0..size).step_by(4) {
            save_to_memory(block + offset, 0xa5a5_a5a5u32);
        }
        unsafe { OPERATOR_DELETE.original()(block) };
        let entity = make();
        if entity == block || entity == 0 {
            return entity;
        }
        destroy_entity(kind, entity);
    }
    make()
}

fn destroy_entity(kind: Kind, entity: u32) {
    unsafe {
        match kind {
            Kind::Scenery => {
                ZTSCENERY_DESTRUCTOR_0.hooked()(entity as *const u32);
                OPERATOR_DELETE.original()(entity);
            }
            Kind::Building => {
                ZTBUILDING_DESTRUCTOR_1.hooked()(entity as *const u32, 1);
            }
        }
    }
}

/// `ZTSCENERYTYPE_LIVE_CREATE_ENTITY`
pub(crate) fn run_ztscenerytype_live_create_entity_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_LIVE_CREATE_ENTITY";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_types();
    let (mut compared_words, mut entities) = (0u32, 0u32);
    for kind in [Kind::Scenery, Kind::Building] {
        let matching: Vec<u32> = types.iter().copied().filter(|&entity_type| get_from_memory::<u32>(entity_type) == kind.vtable()).collect();
        if matching.is_empty() {
            fail(&mut failures, format!("vacuous run: no live {kind:?} types"));
        }
        let size = match kind {
            Kind::Scenery => ZTSCENERY_SIZE as u32,
            Kind::Building => BUILDING_SIZE,
        };
        for entity_type in spread(&matching, 4) {
            let label = format!("{kind:?} type {entity_type:#x}");
            let make_real = || match kind {
                Kind::Scenery => scenery_real::create_entity(entity_type),
                Kind::Building => building_real::create_entity(entity_type),
            };
            let make_port = || unsafe {
                match kind {
                    Kind::Scenery => SCENERY_CREATE_ENTITY.hooked()(entity_type as *const u32),
                    Kind::Building => BUILDING_CREATE_ENTITY.hooked()(entity_type as *const u32),
                }
            } as u32;
            let make_direct = || unsafe {
                match kind {
                    Kind::Scenery => crate::ztscenerytype::scenery_create_entity(entity_type),
                    Kind::Building => crate::ztscenerytype::building_create_entity(entity_type),
                }
            };
            let poisoned = |make: &dyn Fn() -> u32| create_over_poison(kind, size, make);
            let (real_first, real_second, port, direct) = (poisoned(&make_real), poisoned(&make_real), poisoned(&make_port), poisoned(&make_direct));
            if [real_first, real_second, port, direct].contains(&0) {
                fail(&mut failures, format!("{label}: an entity was not created (real={real_first:#x} {real_second:#x} port={port:#x} direct={direct:#x})"));
                continue;
            }
            for (pole, entity) in [("real", real_first), ("second real", real_second), ("port", port), ("direct", direct)] {
                expect(&mut failures, &format!("{label}: {pole} entity type"), word(entity + ENTITY_TYPE), entity_type);
                expect(&mut failures, &format!("{label}: {pole} vtable"), word(entity), word(real_first));
            }
            for offset in (0..size).step_by(4) {
                if word(real_first + offset) != word(real_second + offset) {
                    continue;
                }
                for (pole, entity) in [("port", port), ("direct", direct)] {
                    if word(entity + offset) != word(real_first + offset) {
                        fail(&mut failures, format!("{label}: {pole} word +{offset:#x} real={:#x} {pole}={:#x}", word(real_first + offset), word(entity + offset)));
                    }
                }
                compared_words += 1;
            }
            entities += 1;
            for entity in [real_first, real_second, port, direct] {
                destroy_entity(kind, entity);
            }
        }
    }
    if entities == 0 || compared_words == 0 {
        fail(&mut failures, format!("vacuous run: entities={entities} words={compared_words}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: entity sets={entities} words compared={compared_words}"));
    finish_test(test_name, failures, failure_log)
}
