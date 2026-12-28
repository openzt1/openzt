//! Live tests for the lifecycle half of `ztscenerytype.rs`: the two type constructors and destructors, the two
//! `createEntity` factories, `SlotType`'s constructor and destructor and the embedded `GXImage`'s destructor. The "real"
//! pole is the pre-detour vanilla body, the "port" pole runs the address through `.hooked()`.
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
//! - `ZTSCENERYTYPE_GXIMAGE_DTOR`: `~GXImage` with and without an owned object, whose deleting destructor is a recorder.
//! - `ZTSCENERYTYPE_DTORS`: every destructor entry of both types over types with empty, small and large members, and over
//!   types the loaders filled from a synthetic config. The pool freelist change, the released image object and the words
//!   of the destroyed type must match.

use std::sync::Mutex;

use openzt_detour::generated::{
    gximage::GXIMAGE_0X501098,
    ztbuilding::DESTRUCTOR_1 as ZTBUILDING_DESTRUCTOR_1,
    ztbuildingtype::{
        LOAD_CHARACTERISTICS_NOARGS as BUILDING_LOAD, CONSTRUCTOR as BUILDING_CONSTRUCTOR, CREATE_ENTITY as BUILDING_CREATE_ENTITY, DESTRUCTOR as BUILDING_TYPE_DESTRUCTOR,
        DESTRUCTOR_BODY_0X504860 as BUILDING_TYPE_DESTRUCTOR_BODY,
    },
    ztbuildingtype_slottype::{SLOT_TYPE_0, SLOT_TYPE_1},
    ztscenery::DESTRUCTOR_0 as ZTSCENERY_DESTRUCTOR_0,
    ztscenerytype::{
        CONSTRUCTOR as SCENERY_CONSTRUCTOR, CREATE_ENTITY as SCENERY_CREATE_ENTITY, DESTRUCTOR_0 as SCENERY_TYPE_DELETING_DESTRUCTOR,
        DESTRUCTOR_1 as SCENERY_TYPE_DESTRUCTOR, LOAD_CHARACTERISTICS_NOARGS as SCENERY_LOAD,
    },
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};

use super::bfentity::{pool_buffer, pool_lengths, warm_pool};
use super::bfentitytype_lifecycle::{c_string, string_state, word, NAME_CASES};
use super::ztanimaltype::{expect, fail};
use crate::bfentity::ENTITY_TYPE;
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::alloc_poison;
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker};
use crate::reimplementation_tests::synthetic_config::SyntheticConfig;
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_list::{self, UPGRADE_NODE_SIZE};
use crate::vanilla_rbtree::rb_int_map_insert;
use crate::vanilla_string::{object_bytes, VanillaString};
use crate::ztbuilding::BUILDING_SIZE;
use crate::ztscenery::ZTSCENERY_SIZE;
use crate::ztscenerytype::live_support::{building_real, scenery_real, slot_type_real, with_vanilla_destructors};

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
const GX_IMAGE: u32 = 0x160;
const GX_IMAGE_BASE_VTABLE_RVA: u32 = 0x0023_5830;
const ENTITY_TYPE_VTABLE_RVA: u32 = 0x0022_e28c;
const USED_THOUGHTS: u32 = 0x13c;
const BUILDING_SLOTS: u32 = 0x1ac;
const BUILDING_WORD_VECTORS: [u32; 3] = [0x200, 0x20c, 0x224];
const BUILDING_PALETTES: u32 = 0x218;
const BUILDING_BYTE_VECTOR: u32 = 0x230;
const TYPE_CONFIG_FILE: u32 = 0x80;
const GUARD_WORD: u32 = 0xc0de_c0de;
const GUARD_WORDS: usize = 16;
const FILLS: [u8; 3] = [0x00, 0xff, 0xa5];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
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

/// Which destructor entry a teardown goes through: the body, or the scalar deleting form with its flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Body,
    Deleting(u8),
}

/// Runs vanilla's whole destructor chain over a type. Returns the entry's result.
fn destroy_vanilla(kind: Kind, entry: Entry, this: u32) -> u32 {
    let this = this as *const u32;
    with_vanilla_destructors(|| unsafe {
        match (kind, entry) {
            (Kind::Scenery, Entry::Body) => SCENERY_TYPE_DESTRUCTOR.vanilla()(this) as u32,
            (Kind::Scenery, Entry::Deleting(flags)) => SCENERY_TYPE_DELETING_DESTRUCTOR.vanilla()(this, flags) as u32,
            (Kind::Building, Entry::Body) => BUILDING_TYPE_DESTRUCTOR_BODY.vanilla()(this) as u32,
            (Kind::Building, Entry::Deleting(flags)) => BUILDING_TYPE_DESTRUCTOR.vanilla()(this, flags) as u32,
        }
    })
}

fn destroy_port(kind: Kind, entry: Entry, this: u32) -> u32 {
    let this = this as *const u32;
    unsafe {
        match (kind, entry) {
            (Kind::Scenery, Entry::Body) => SCENERY_TYPE_DESTRUCTOR.hooked()(this) as u32,
            (Kind::Scenery, Entry::Deleting(flags)) => SCENERY_TYPE_DELETING_DESTRUCTOR.hooked()(this, flags) as u32,
            (Kind::Building, Entry::Body) => BUILDING_TYPE_DESTRUCTOR_BODY.hooked()(this) as u32,
            (Kind::Building, Entry::Deleting(flags)) => BUILDING_TYPE_DESTRUCTOR.hooked()(this, flags) as u32,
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
                destroy_vanilla(kind, Entry::Body, real_this);
                let after_destroy_real = pool_lengths();
                destroy_vanilla(kind, Entry::Body, port_this);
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

pub(super) fn set_vector(slot: u32, bytes: u32) {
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
            alloc_poison::set_poison(true);
            for (pole, make) in [("real", &make_real as &dyn Fn() -> u32), ("port", &make_port), ("direct", &make_direct)] {
                let (entity, allocated) = alloc_poison::make_with_first_size(size, make, |entity| destroy_entity(kind, entity));
                expect(&mut failures, &format!("{label}: {pole} allocation size"), allocated, size);
                if entity != 0 {
                    destroy_entity(kind, entity);
                }
            }
            alloc_poison::set_poison(false);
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

/// `(object, flags)` of every call the recording deleting destructor received.
static IMAGE_RELEASES: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

unsafe extern "thiscall" fn record_image_release(this: u32, flags: u32) -> u32 {
    IMAGE_RELEASES.lock().unwrap().push((this, flags));
    this
}

pub(super) fn take_image_releases() -> Vec<(u32, u32)> {
    std::mem::take(&mut *IMAGE_RELEASES.lock().unwrap())
}

/// An object a `GXImage` can own: its vtable's slot `0` records the release and frees nothing.
pub(super) struct OwnedImage {
    object: Box<u32>,
    _vtable: Box<u32>,
}

impl OwnedImage {
    pub(super) fn new() -> Self {
        let vtable = Box::new(record_image_release as *const () as u32);
        let object = Box::new(&*vtable as *const u32 as u32);
        Self { object, _vtable: vtable }
    }

    pub(super) fn address(&self) -> u32 {
        &*self.object as *const u32 as u32
    }
}

/// `ZTSCENERYTYPE_GXIMAGE_DTOR`
pub(crate) fn run_ztscenerytype_gximage_dtor_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_GXIMAGE_DTOR";
    let mut failures: Vec<String> = Vec::new();
    let image = OwnedImage::new();
    let base_vtable = get_module_base("zoo.exe") as u32 + GX_IMAGE_BASE_VTABLE_RVA;
    take_image_releases();

    for owned in [0, image.address()] {
        let label = format!("owned={owned:#x}");
        let mut real = Box::new([0xa5a5_a5a5u32, owned, GUARD_WORD]);
        let mut port = real.clone();
        with_vanilla_destructors(|| unsafe { GXIMAGE_0X501098.vanilla()(real.as_mut_ptr()) });
        let real_releases = take_image_releases();
        let returned = unsafe { GXIMAGE_0X501098.hooked()(port.as_mut_ptr()) };
        let port_releases = take_image_releases();
        let words = |fixture: &[u32; 3]| [0, 4, 8].map(|offset| get_from_memory::<u32>(fixture.as_ptr() as u32 + offset));
        let expected_releases = if owned == 0 { Vec::new() } else { vec![(owned, 1)] };
        expect(&mut failures, &format!("{label}: real releases"), real_releases, expected_releases.clone());
        expect(&mut failures, &format!("{label}: port releases"), port_releases, expected_releases);
        expect(&mut failures, &format!("{label}: words"), words(&port), words(&real));
        expect(&mut failures, &format!("{label}: port words"), words(&port), [base_vtable, 0, GUARD_WORD]);
        expect(&mut failures, &format!("{label}: port returns this"), returned, port.as_ptr());
    }
    finish_test(test_name, failures, failure_log)
}

const SCENERY_CONFIG: &str = "\
    [Characteristics/Integers]\r\n\
    cPurchaseCost = 275\r\n\
    cFootprintX = 2\r\n\
    cFootprintY = 2\r\n\
    cUsedThought = 1001\r\n\
    cUsedThought = 1002\r\n\
    cUsedThought = 1003\r\n\
    [Characteristics/Strings]\r\n\
    cInfoImageName = an_info_image_name_longer_than_eight\r\n\
    [EstheticBonus]\r\n\
    v = 9400\r\n\
    v = 5\r\n\
    v = 9600\r\n\
    v = 7\r\n";

const BUILDING_CONFIG: &str = "\
    [Characteristics/Integers]\r\n\
    cPurchaseCost = 450\r\n\
    cCapacity = 6\r\n\
    cUsedThought = 1001\r\n\
    [UseSound]\r\n\
    name = a_use_sound_name_longer_than_eight\r\n\
    loops = 1\r\n\
    attenuation = -100\r\n\
    [Sells]\r\n\
    burger = 1\r\n\
    soda = 1\r\n\
    [Removes]\r\n\
    hunger = 1\r\n\
    thirst = 1\r\n\
    [slots]\r\n\
    name = slot_one\r\n\
    name = slot_two\r\n\
    [slot_one]\r\n\
    id = 100\r\n\
    id = 101\r\n\
    slotpos = 16\r\n\
    slotpos = 32\r\n\
    exitpos = 8\r\n\
    exitpos = 12\r\n\
    capacity = 2\r\n\
    [slot_two]\r\n\
    slotpos = 0\r\n\
    slotpos = 0\r\n\
    entrpos = 4\r\n\
    entrpos = 8\r\n\
    exitpos = 4\r\n\
    exitpos = 4\r\n\
    cHasDrawSlots = draw_sec\r\n\
    [draw_sec]\r\n\
    p = 1\r\n\
    p = 2\r\n\
    p = 3\r\n\
    order = ord0\r\n\
    [ord0]\r\n\
    o = 0\r\n\
    o = 1\r\n";

/// Gives the constructed type at `this` its own copy of `config`, then runs the class's loader over it, as
/// `loadTypeMembers` does.
fn load_type(kind: Kind, this: u32, config: &SyntheticConfig) -> bool {
    let Some(words) = config.parse_into_fresh_config() else {
        return false;
    };
    for (index, value) in words.into_iter().enumerate() {
        save_to_memory(this + TYPE_CONFIG_FILE + index as u32 * 4, value);
    }
    unsafe {
        match kind {
            Kind::Scenery => SCENERY_LOAD.hooked()(this as *const std::ffi::c_void),
            Kind::Building => BUILDING_LOAD.hooked()(this as *const u32),
        };
    }
    true
}

/// How full a type's members are when it is destroyed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Members {
    /// As the constructor leaves them.
    Empty,
    /// Buffers in the pool's size classes.
    Small,
    /// Some buffers over the pool's `0x80`-byte limit.
    Large,
    /// As the loaders leave them.
    Loaded,
}

/// Gives the constructed type at `this` the members `members` asks for, over vanilla's allocator.
pub(super) fn populate_type(kind: Kind, this: u32, members: Members, image: u32) {
    if members == Members::Empty {
        return;
    }
    save_to_memory(this + GX_IMAGE + 4, image);
    if members == Members::Loaded {
        return;
    }
    let large = members == Members::Large;
    set_vector(this + USED_THOUGHTS, if large { 160 } else { 16 });
    crate::vanilla_string::free_buffer(this + INFO_IMAGE_NAME);
    set_vector(this + INFO_IMAGE_NAME, if large { 200 } else { 24 });
    for key in 0..if large { 9 } else { 2 } {
        rb_int_map_insert(this + ESTHETIC_BONUS, key, key as u32);
    }
    if kind == Kind::Scenery {
        return;
    }

    set_vector(this + BUILDING_BYTE_VECTOR, if large { 240 } else { 16 });
    for (index, vector) in BUILDING_WORD_VECTORS.into_iter().enumerate() {
        set_vector(this + vector, 8 * (index as u32 + 1) + if large { 160 } else { 0 });
    }

    let palette_bytes: &[u32] = if large { &[12, 0, 24, 6, 192, 0, 3, 12, 12, 12, 12, 12] } else { &[12, 0, 6] };
    set_vector(this + BUILDING_PALETTES, palette_bytes.len() as u32 * 12);
    let palettes: u32 = get_from_memory(this + BUILDING_PALETTES);
    for (index, &bytes) in palette_bytes.iter().enumerate() {
        set_vector(palettes + index as u32 * 12, bytes);
    }

    for (index, string) in BUILDING_STRING_OFFSETS.into_iter().enumerate() {
        crate::vanilla_string::free_buffer(this + string);
        set_vector(this + string, 16 * (index as u32 + 1));
    }

    let slot_count = if large { 3 } else { 1 };
    set_vector(this + BUILDING_SLOTS, slot_count * SLOT_EXTENT);
    let slots: u32 = get_from_memory(this + BUILDING_SLOTS);
    for index in 0..slot_count {
        let slot = slots + index * SLOT_EXTENT;
        for offset in (0..SLOT_EXTENT).step_by(4) {
            save_to_memory(slot + offset, 0u32);
        }
        populate_slot(slot, &SlotShape { orders: [8, 0, 24, 32], draw_positions: 36, user_type_ids: 12, entrances: 24 });
    }

    let head: u32 = get_from_memory(this + UPGRADES);
    for index in 0..if large { 4 } else { 1 } {
        let name_bytes = 8 + 24 * index;
        let name = pool_buffer(name_bytes);
        let mut value = [0u32; 8];
        value[..3].copy_from_slice(&[name, name, name + name_bytes]);
        vanilla_list::insert_before(UPGRADE_NODE_SIZE, head, value.as_ptr() as u32, value.len() as u32);
    }
}

/// A type built by the constructor and filled by [`populate_type`], in vanilla's allocator when the entry under test
/// frees it and in a [`RawFixture`] otherwise.
struct TypeFixture {
    address: u32,
    _owned: Option<RawFixture>,
}

fn build_type(kind: Kind, entry: Entry, members: Members, image: u32, names: (&VanillaString, &VanillaString, &[u8])) -> TypeFixture {
    let (address, owned) = if entry == Entry::Deleting(1) {
        (unsafe { OPERATOR_NEW.original()(kind.extent()) } as u32, None)
    } else {
        let fixture = RawFixture::new(kind.extent(), 0xa5);
        (fixture.address(), Some(fixture))
    };
    let (type_name, subtype, path) = names;
    let (this, type_arg, subtype_arg) = (address as *const u32, type_name.as_ptr() as *const u32, subtype.as_ptr() as *const i32);
    unsafe {
        match kind {
            Kind::Scenery => SCENERY_CONSTRUCTOR.hooked()(this, type_arg, subtype_arg, path.as_ptr()),
            Kind::Building => BUILDING_CONSTRUCTOR.hooked()(this, type_arg, subtype_arg, path.as_ptr()),
        }
    };
    populate_type(kind, address, members, image);
    TypeFixture { address, _owned: owned }
}

/// What destroying one fixture did.
pub(super) struct Teardown {
    pub(super) address: u32,
    pub(super) returned: u32,
    pub(super) freed: Vec<i64>,
    pub(super) built: Vec<u32>,
    pub(super) after: Vec<u32>,
}

/// `ZTSCENERYTYPE_DTORS`
pub(crate) fn run_ztscenerytype_dtors_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTSCENERYTYPE_DTORS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();
    take_image_releases();

    let image = OwnedImage::new();
    let (type_name, subtype) = NAME_CASES[NAME_CASES.len() - 1];
    let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
    let path = c_string("");
    let names = (&type_string, &subtype_string, path.as_slice());
    let entity_type_vtable = get_module_base("zoo.exe") as u32 + ENTITY_TYPE_VTABLE_RVA;

    let (mut runs, mut freeing_runs, mut compared_words) = (0u32, 0u32, 0u32);
    for kind in [Kind::Scenery, Kind::Building] {
        for entry in [Entry::Body, Entry::Deleting(0), Entry::Deleting(1)] {
            for members in [Members::Empty, Members::Small, Members::Large, Members::Loaded] {
                let label = format!("{kind:?} {entry:?} {members:?}");
                let releases = if members == Members::Empty { Vec::new() } else { vec![(image.address(), 1)] };
                // One type is alive at a time: loaded types of one config share counted data, which only the last frees.
                let mut run_pole = |pole: &str, destroy: fn(Kind, Entry, u32) -> u32| {
                    let fixture = build_type(kind, entry, members, image.address(), names);
                    let address = fixture.address;
                    if members == Members::Loaded {
                        let (extension, text) = if kind == Kind::Building { ("ucb", BUILDING_CONFIG) } else { ("ucs", SCENERY_CONFIG) };
                        let config = SyntheticConfig::with_extension(extension, text);
                        expect(&mut failures, &format!("{label}: {pole} config parsed"), load_type(kind, address, &config), true);
                        let filled = |vector: u32| word(address + vector) != word(address + vector + 4);
                        expect(&mut failures, &format!("{label}: {pole} thoughts loaded"), filled(USED_THOUGHTS), true);
                        if kind == Kind::Building {
                            expect(&mut failures, &format!("{label}: {pole} slots loaded"), filled(BUILDING_SLOTS), true);
                        }
                    }
                    let words = || (0..kind.extent()).step_by(4).map(|offset| word(address + offset)).collect::<Vec<_>>();
                    let built = words();
                    let before = pool_lengths();
                    let returned = destroy(kind, entry, address);
                    let freed = delta(&before, &pool_lengths());
                    expect(&mut failures, &format!("{label}: {pole} releases"), take_image_releases(), releases.clone());
                    // `Deleting(1)` leaves nothing to read.
                    let after = if entry == Entry::Deleting(1) { Vec::new() } else { words() };
                    Teardown { address, returned, freed, built, after }
                };
                let real = run_pole("real", destroy_vanilla);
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
    if freeing_runs == 0 || compared_words == 0 {
        fail(&mut failures, format!("vacuous run: runs={runs} freeing={freeing_runs} words={compared_words}"));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs} freeing runs={freeing_runs} words compared={compared_words}"));
    finish_test(test_name, failures, failure_log)
}
