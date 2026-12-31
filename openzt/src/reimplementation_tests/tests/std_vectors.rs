//! Compares the `std::vector<T>` operations in `openzt/src/std_vectors.rs` against vanilla. As in the `std_containers`
//! tests, each scenario runs three poles from the same restored allocator state: vanilla's own body through
//! `.vanilla()`, the Rust function called directly, and the address through `.hooked()` (the detour glue). A pole's
//! log holds the vector's words, its elements and the freelists it used.
//!
//! A buffer above 128 bytes comes from `operator new`, which need not hand every pole the same block, so its address is
//! left out of the logs.
//!
//! - `STD_VECTORS_DETOURS_ENABLED`: every detour is installed.
//! - `STD_VECTORS_FIXTURE`: every buffer release, both scalar deleting destructors, the reserving and copy
//!   constructors, the reallocating insert, erase, the `GXMixerLink` copies and destructor, the `BFEvent`
//!   allocate-and-copy, and the constructors with an empty freelist (the refill path). Also the word store, the
//!   in-capacity and reallocating `insert(position, n, value)` of bytes and words, the draw-record copy and `push_back`,
//!   the building slot copy constructor and insert, and the habitat cell and cell column `resize`s.
//! - `STD_VECTORS_LIVE`: copies the live entities' mixer link, event and byte vectors, the live habitats' word vectors,
//!   the live buildings' slot vectors, the live tank walls' draw records, the live habitat cell grid and its columns and
//!   live megatiles and the live building types' colour lists, then edits and destroys the copies.
//!
//! Both also run the `vector<bool>` and `vector<ZTMegatile>` cases of [`super::std_vectors_megatile`].

use std::ffi::c_void;
use std::io::Write;

use openzt_detour::generated::{
    gxmixerlink::COPY_0X40DDD5,
    msvc_std::STORE4,
    msvc_std_vector_pod::{ERASE, INSERT_N},
    msvc_std_vector_slottype::{INSERT_N as SLOT_TYPE_INSERT_N, RESIZE as SLOT_TYPE_RESIZE},
    msvc_std_vector_t_4::{DESTROY_FLAG_0X4F255F, VECTOR_T_4},
    msvc_std_vector_t_12::VECTOR_N_0X4162F6,
    msvc_std_vector_t_20::FREE_BUFFER_0X40DCE2,
    msvc_std_vector_t_28::VECTOR_T_28,
    msvc_std_vector_ztbuilding_slot::INSERT_N as SLOT_INSERT_N,
    msvc_std_vectorbfevent::ALLOCATE_AND_COPY,
    msvc_std_vectorgxmixerlink::{CONSTRUCT_0X612956, COPY_CTOR_0X4A047E, DESTRUCTOR_0X411C0F, FREE_BUFFER_0X402970},
    msvc_std_vectorgxrgb::SCALAR_DELETING_DESTRUCTOR_0X4F25A5,
    msvc_std_vectorint::{BUY, BUY_40190A, INSERT_N as INT_INSERT_N, OPERATOR_ASSIGN_0X4D3CAB as WORD_VECTOR_ASSIGN, VECTORINT_0},
    msvc_std_vectoruchar::INSERT_N as BYTE_INSERT_FILL,
    msvc_std_vectoruint::INSERT_N_0 as WORD_INSERT_FILL,
    msvc_std_vectorvectorzthabitatcell::RESIZE_0X58E7DA,
    msvc_std_vectorzthabitatcell::{FREE_BUFFER_0X58E81A, RESIZE_0X4C85DA},
    msvc_std_vectorzttankwalldrawrecord::{FREE_BUFFER, PUSH_BACK},
    standalone::{COPY4_MEMMOVE, OPERATOR_DELETE, OPERATOR_NEW},
    ztbuilding_slot::{SLOT_0, SLOT_1},
    ztstaff::ADD_INVALID_TILE,
    zttankwalldrawrecord::COPY,
};
use tracing::error;

use super::std_containers::{base, compare_poles, compare_poles_sizes, head_address, prime, Allocator, Pole, Rng, ARENA_CURRENT_RVA, ARENA_END_RVA};
use super::std_vectors_megatile;
use super::ztbuildingtype_config::live_buildings;
use crate::globals::globals;
use crate::reimplementation_tests::fake_object::{class, FakeObject};
use crate::reimplementation_tests::harness::{finish_test, with_ports_off, write_success_line};
use crate::std_vectors::{
    self, live_support, RESIZE_0X4C1D0C, BYTE3_COLUMN_SIZE, BYTE3_INSERT_N, BYTE3_SIZE, RESIZE_0X4C200C, CELL_COLUMN_SIZE, CELL_SIZE, EVENT_SIZE, RESIZE_0X4C16BB, INT3_SIZE, MIXER_LINK_SIZE, RECORD_SIZE, SLOT_SIZE,
    SLOT_TYPE_SIZE, INSERT_N_1, RESIZE_0X4BB471, WORD_SIZE,
};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_pool;
use crate::ztbuilding::building_offsets;
use crate::ztmegatilemgr::entity_type_matches;
use crate::ztstaff::{live_support::real as staff_real, staff_offsets, ZTStaff};
use crate::ztscenerysubtypes::TANK_WALL_TAG_RVA;
use crate::ztscenerytype::BUILDING_TAG_RVA;

const POOLED_LIMIT: u32 = vanilla_pool::SMALL_BLOCK_LIMIT;
const ENTITY_MIXER: u32 = 0x74;
const ENTITY_EVENTS: u32 = 0x4;
/// The mixer's two link vectors.
const MIXER_LINK_VECTORS: [u32; 2] = [0x0, 0xc];
const HABITAT_WORD_VECTORS: [u32; 3] = [0x60, 0x6c, 0x78];
/// A loaded animation's last-use time and reference count.
const ANIM_STAMP: usize = 0x1c;
const ANIM_REFCOUNT: usize = 0x20;

/// The size class a buffer of `bytes` uses; an empty or large buffer uses none, so any class stands in.
fn class_of(bytes: u32) -> u32 {
    if bytes == 0 || bytes > POOLED_LIMIT {
        WORD_SIZE
    } else {
        bytes
    }
}

fn allocate(bytes: u32) -> u32 {
    match bytes {
        0 => 0,
        bytes if bytes > POOLED_LIMIT => unsafe { OPERATOR_NEW.original()(bytes) as u32 },
        bytes => vanilla_pool::allocate_small(bytes),
    }
}

/// A vector object in test memory.
struct Header(Box<[u32; 3]>);

impl Header {
    fn new(begin: u32, end: u32, capacity: u32) -> Self {
        Header(Box::new([begin, end, capacity]))
    }

    fn address(&mut self) -> u32 {
        self.0.as_mut_ptr() as u32
    }

    fn words(&mut self) -> [u32; 3] {
        get_from_memory(self.address())
    }

    /// The begin address when it is a pooled block, then the size and capacity in bytes.
    fn shape(&mut self) -> Vec<u32> {
        let [begin, end, capacity] = self.words();
        let bytes = capacity.wrapping_sub(begin);
        let address = if begin == 0 || bytes <= POOLED_LIMIT { begin } else { 1 };
        vec![address, end.wrapping_sub(begin), bytes]
    }

    fn elements(&mut self) -> Vec<u32> {
        let [begin, end, _] = self.words();
        (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
    }

    fn release(&mut self) {
        let [begin, _, capacity] = self.words();
        vanilla_pool::free(begin, capacity.wrapping_sub(begin));
    }
}

#[derive(Clone, Copy, Debug)]
enum Release {
    Free20,
    Free4,
    Free12,
    Free16,
    Free28,
    Free40,
    Destroy3,
    Destroy4,
}

impl Release {
    const ALL: [Release; 8] =
        [Release::Free4, Release::Free12, Release::Free16, Release::Free20, Release::Free28, Release::Free40, Release::Destroy3, Release::Destroy4];

    fn element_size(self) -> u32 {
        match self {
            Release::Destroy3 => 3,
            Release::Free4 | Release::Destroy4 => 4,
            Release::Free12 => 12,
            Release::Free16 => 16,
            Release::Free20 => std_vectors::ELEMENT_20_SIZE,
            Release::Free28 => 28,
            Release::Free40 => 40,
        }
    }

    /// Releases the buffer of the vector at `vector`; `flags` only reaches the two deleting destructors. Returns the
    /// deleting destructors' result.
    fn run(self, pole: Pole, vector: u32, flags: u8) -> u32 {
        let this = vector as *const u32;
        let element_size = self.element_size();
        match self {
            Release::Free4 | Release::Free12 | Release::Free20 | Release::Free28 => {
                let function = match self {
                    Release::Free4 => VECTOR_T_4,
                    Release::Free20 => FREE_BUFFER_0X40DCE2,
                    Release::Free12 => FREE_BUFFER_0X402970,
                    _ => VECTOR_T_28,
                };
                match pole {
                    Pole::Vanilla => unsafe { function.vanilla()(this) },
                    Pole::Port => std_vectors::free_buffer(vector, element_size),
                    Pole::Hooked => unsafe { function.hooked()(this) },
                }
                0
            }
            Release::Free40 => {
                match pole {
                    Pole::Vanilla => unsafe { FREE_BUFFER_0X58E81A.vanilla()(vector as *const c_void) },
                    Pole::Port => std_vectors::free_buffer(vector, element_size),
                    Pole::Hooked => unsafe { FREE_BUFFER_0X58E81A.hooked()(vector as *const c_void) },
                }
                0
            }
            Release::Free16 => {
                let begin: u32 = get_from_memory(vector);
                let capacity = (get_from_memory::<u32>(vector + 8).wrapping_sub(begin) / element_size) as i32;
                match pole {
                    Pole::Vanilla => unsafe { FREE_BUFFER.vanilla()(begin as *const u32, capacity) },
                    Pole::Port => std_vectors::free_records_16(begin, capacity),
                    Pole::Hooked => unsafe { FREE_BUFFER.hooked()(begin as *const u32, capacity) },
                }
                0
            }
            Release::Destroy3 | Release::Destroy4 => {
                let function = match self {
                    Release::Destroy3 => SCALAR_DELETING_DESTRUCTOR_0X4F25A5,
                    _ => DESTROY_FLAG_0X4F255F,
                };
                match pole {
                    Pole::Vanilla => unsafe { function.vanilla()(this, flags) as u32 },
                    Pole::Port => std_vectors::destroy(vector, element_size, flags),
                    Pole::Hooked => unsafe { function.hooked()(this, flags) as u32 },
                }
            }
        }
    }
}

fn check_releases(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for release in Release::ALL {
        for capacity in [1u32, 2, 3, 5, 8, 11, 40] {
            let bytes = capacity * release.element_size();
            let size = class_of(bytes);
            prime(size);
            compare_poles(failures, &format!("{release:?} capacity {capacity}"), size, |pole| {
                let begin = allocate(bytes);
                let mut header = Header::new(begin, begin, begin + bytes);
                let address = header.address();
                let returned = release.run(pole, address, 0);
                let words = header.words();
                let returned_ok = matches!(release, Release::Destroy3 | Release::Destroy4) && returned == address;
                vec![Allocator::dump(size), vec![words[0] - begin, words[1] - begin, words[2] - begin, returned_ok as u32]]
            });
            cases += 1;
        }
        compare_poles(failures, &format!("{release:?} null buffer"), WORD_SIZE, |pole| {
            let mut header = Header::new(0, 0, 0);
            let address = header.address();
            release.run(pole, address, 0);
            vec![Allocator::dump(WORD_SIZE), header.words().to_vec()]
        });
        cases += 1;
    }
    for release in [Release::Destroy3, Release::Destroy4] {
        let bytes = 2 * release.element_size();
        prime(bytes);
        compare_poles(failures, &format!("{release:?} deleting"), bytes, |pole| {
            let begin = allocate(bytes);
            let object = unsafe { OPERATOR_NEW.original()(12) } as u32;
            save_to_memory(object, [begin, begin, begin + bytes]);
            let returned = release.run(pole, object, 1);
            vec![Allocator::dump(bytes), vec![(returned == object) as u32]]
        });
        cases += 1;
    }
    // `ZTBuilding::Slot`'s deleting destructor: a slot-sized object holding the draw-user vector.
    for capacity in [0u32, 1, 3, 40] {
        for flags in [0u8, 1] {
            let bytes = capacity.max(1) * WORD_SIZE;
            let size = class_of(bytes);
            prime(size);
            compare_poles(failures, &format!("slot destructor capacity {capacity} flags {flags}"), size, |pole| {
                let begin = if capacity == 0 { 0 } else { allocate(bytes) };
                let slot = unsafe { OPERATOR_NEW.original()(SLOT_SIZE) } as u32;
                let mut words = [0u32; (SLOT_SIZE / 4) as usize];
                words[6] = begin;
                words[7] = begin;
                words[8] = if begin == 0 { 0 } else { begin + bytes };
                save_to_memory(slot, words);
                let returned = match pole {
                    Pole::Vanilla => unsafe { SLOT_1.vanilla()(slot as *const u32, flags) as u32 },
                    Pole::Port => crate::ztbuilding::live_support::destroy_slot(slot, flags),
                    Pole::Hooked => unsafe { SLOT_1.hooked()(slot as *const u32, flags) as u32 },
                };
                if flags & 1 == 0 {
                    unsafe { OPERATOR_DELETE.hooked()(slot) };
                }
                vec![Allocator::dump(size), vec![(returned == slot) as u32]]
            });
            cases += 1;
        }
    }
    cases
}

fn reserve(pole: Pole, vector: u32, count: u32, element_size: u32) -> u32 {
    let allocator = 0u32;
    match (pole, element_size) {
        (Pole::Port, _) => {
            std_vectors::reserve_empty(vector, count, element_size);
            vector
        }
        (Pole::Vanilla, WORD_SIZE) => unsafe { BUY.vanilla()(vector as *const i32, count as i32, allocator) as u32 },
        (Pole::Hooked, WORD_SIZE) => unsafe { BUY.hooked()(vector as *const i32, count as i32, allocator) as u32 },
        (Pole::Vanilla, _) => unsafe { VECTOR_N_0X4162F6.vanilla()(vector as *const u32, count as i32, &allocator as *const u32 as *const c_void) as u32 },
        (Pole::Hooked, _) => unsafe { VECTOR_N_0X4162F6.hooked()(vector as *const u32, count as i32, &allocator as *const u32 as *const c_void) as u32 },
    }
}

/// The other 4-byte copy constructor, `0x0040190a`.
fn word_copy_40190a(pole: Pole, vector: u32, source: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { BUY_40190A.vanilla()(vector as *const i32, source as *const i32) as u32 },
        Pole::Port => {
            std_vectors::word_copy_construct(vector, source);
            vector
        }
        Pole::Hooked => unsafe { BUY_40190A.hooked()(vector as *const i32, source as *const i32) as u32 },
    }
}

fn word_copy(pole: Pole, vector: u32, source: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { VECTORINT_0.vanilla()(vector as *const i32, source as *const i32) as u32 },
        Pole::Port => {
            std_vectors::word_copy_construct(vector, source);
            vector
        }
        Pole::Hooked => unsafe { VECTORINT_0.hooked()(vector as *const i32, source as *const i32) as u32 },
    }
}

fn check_constructors(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for count in [0u32, 1, 2, 3, 7, 10, 11, 32, 33, 100] {
        for element_size in [WORD_SIZE, 12] {
            let size = class_of(count * element_size);
            prime(size);
            compare_poles(failures, &format!("reserve {count} x {element_size}"), size, |pole| {
                let mut header = Header::new(0x1111_1111, 0x2222_2222, 0x3333_3333);
                let address = header.address();
                let returned = reserve(pole, address, count, element_size);
                let log = vec![header.shape(), Allocator::dump(size), vec![(returned == address) as u32]];
                header.release();
                log
            });
            cases += 1;
        }
        let size = class_of(count * WORD_SIZE);
        prime(size);
        for (label, copy) in [("copy", word_copy as fn(Pole, u32, u32) -> u32), ("copy at 0x40190a", word_copy_40190a)] {
            compare_poles(failures, &format!("{label} {count} words"), size, |pole| {
                let source_words: Vec<u32> = (0..count).map(|index| 0x1000 + index).collect();
                let begin = source_words.as_ptr() as u32;
                let mut source = Header::new(begin, begin + count * WORD_SIZE, begin + count * WORD_SIZE);
                let mut header = Header::new(0x1111_1111, 0x2222_2222, 0x3333_3333);
                let address = header.address();
                let returned = copy(pole, address, source.address());
                let log = vec![header.shape(), header.elements(), Allocator::dump(size), vec![(returned == address) as u32]];
                header.release();
                log
            });
            cases += 1;
        }
    }
    cases
}

/// `int_entry` picks which of the two identical insert functions the pole calls.
fn insert_n(pole: Pole, int_entry: bool, vector: u32, position: u32, value: u32, count: u32) {
    let (position_pointer, value_pointer) = (position as *const u32, value as *const u32);
    match (pole, int_entry) {
        (Pole::Port, _) => std_vectors::word_insert_n(vector, position, value, count),
        (Pole::Vanilla, false) => unsafe { INSERT_N.vanilla()(vector as *const c_void, position_pointer, value_pointer, count) },
        (Pole::Hooked, false) => unsafe { INSERT_N.hooked()(vector as *const c_void, position_pointer, value_pointer, count) },
        (Pole::Vanilla, true) => unsafe { INT_INSERT_N.vanilla()(vector as *const i32, position_pointer, value_pointer, count) },
        (Pole::Hooked, true) => unsafe { INT_INSERT_N.hooked()(vector as *const i32, position_pointer, value_pointer, count) },
    }
}

fn check_insert(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 2, 3, 4, 7, 8, 16, 32, 40] {
        for count in [0u32, 1, 2, 5] {
            if length == 0 && count == 0 {
                continue;
            }
            let old = class_of(length * WORD_SIZE);
            let new = class_of((length + length.max(count)) * WORD_SIZE);
            prime(old);
            prime(new);
            for index in [0, length / 2, length] {
                for (int_entry, aliased) in [(false, false), (true, false), (false, true)] {
                    if aliased && length == 0 {
                        continue;
                    }
                    compare_poles_sizes(failures, &format!("insert {count} into {length} at {index} int={int_entry} aliased={aliased}"), &[old, new], |pole| {
                        let begin = allocate(length * WORD_SIZE);
                        for element in 0..length {
                            save_to_memory(begin + element * WORD_SIZE, 0x100 + element);
                        }
                        let end = begin + length * WORD_SIZE;
                        let mut header = Header::new(begin, end, end);
                        let value = Box::new(0xabcd_0000u32 + count);
                        let value_address = if aliased { end - WORD_SIZE } else { &*value as *const u32 as u32 };
                        insert_n(pole, int_entry, header.address(), begin + index * WORD_SIZE, value_address, count);
                        let log = vec![header.shape(), header.elements(), Allocator::dump(old), Allocator::dump(new)];
                        header.release();
                        log
                    });
                    cases += 1;
                }
            }
        }
    }
    cases
}

fn check_erase(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in 0..=6u32 {
        for first in 0..=length {
            for last in first..=length {
                compare_poles(failures, &format!("erase {first}..{last} of {length}"), WORD_SIZE, |pole| {
                    let mut words: [u32; 8] = std::array::from_fn(|index| 0x200 + index as u32);
                    let begin = words.as_mut_ptr() as u32;
                    let mut header = Header::new(begin, begin + length * WORD_SIZE, begin + 8 * WORD_SIZE);
                    let (vector, from, to) = (header.address(), begin + first * WORD_SIZE, begin + last * WORD_SIZE);
                    match pole {
                        Pole::Vanilla => unsafe { ERASE.vanilla()(vector as *const c_void, from as *const u32, to as i32) },
                        Pole::Port => std_vectors::word_erase(vector, from, to),
                        Pole::Hooked => unsafe { ERASE.hooked()(vector as *const c_void, from as *const u32, to as i32) },
                    }
                    let header_words = header.words();
                    let after: [u32; 8] = get_from_memory(begin);
                    vec![vec![header_words[0] - begin, header_words[1] - begin, header_words[2] - begin], after.to_vec()]
                });
                cases += 1;
            }
        }
    }
    cases
}

fn copy_link(pole: Pole, destination: u32, source: u32) {
    match pole {
        Pole::Vanilla => unsafe { COPY_0X40DDD5.vanilla()(destination as *const c_void, source as *const u32) },
        Pole::Port => std_vectors::mixer_link_copy(destination, source),
        Pole::Hooked => unsafe { COPY_0X40DDD5.hooked()(destination as *const c_void, source as *const u32) },
    }
}

fn copy_links(pole: Pole, vector: u32, source: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { COPY_CTOR_0X4A047E.vanilla()(vector as *const u32, source as *const i32) as u32 },
        Pole::Port => {
            std_vectors::mixer_links_copy_construct(vector, source);
            vector
        }
        Pole::Hooked => unsafe { COPY_CTOR_0X4A047E.hooked()(vector as *const u32, source as *const i32) as u32 },
    }
}

fn place_links(pole: Pole, destination: u32, source: u32) {
    match pole {
        Pole::Vanilla => unsafe { CONSTRUCT_0X612956.vanilla()(destination as *const u32, source as *const i32) },
        Pole::Port => {
            if destination != 0 {
                std_vectors::mixer_links_copy_construct(destination, source);
            }
        }
        Pole::Hooked => unsafe { CONSTRUCT_0X612956.hooked()(destination as *const u32, source as *const i32) },
    }
}

fn destroy_links(pole: Pole, vector: u32) {
    match pole {
        Pole::Vanilla => unsafe { DESTRUCTOR_0X411C0F.vanilla()(vector as *const u32) },
        Pole::Port => std_vectors::mixer_links_destroy(vector),
        Pole::Hooked => unsafe { DESTRUCTOR_0X411C0F.hooked()(vector as *const u32) },
    }
}

/// The animation, sound and flag byte of every link; the three bytes after the flag are padding.
fn link_fields(header: &mut Header) -> Vec<u32> {
    let [begin, end, _] = header.words();
    (begin..end).step_by(MIXER_LINK_SIZE as usize).flat_map(|link| [get_from_memory(link), get_from_memory(link + 4), get_from_memory::<u8>(link + 8) as u32]).collect()
}

fn check_mixer_links(failures: &mut Vec<String>) -> usize {
    // Stand-ins for loaded animations: only the stamp and reference count words are touched.
    let mut animations: Vec<FakeObject<class::BfEntity>> = (0..3).map(|_| FakeObject::new()).collect();
    let addresses: Vec<u32> = animations.iter().map(|animation| animation.addr()).collect();
    let reset = || {
        for &animation in &addresses {
            save_to_memory(animation + ANIM_STAMP as u32, 0u32);
            save_to_memory(animation + ANIM_REFCOUNT as u32, 5u32);
        }
    };
    let counts = || -> Vec<u32> {
        addresses.iter().flat_map(|&animation| [get_from_memory(animation + ANIM_STAMP as u32), get_from_memory(animation + ANIM_REFCOUNT as u32)]).collect()
    };
    let mut cases = 0;

    for flag_word in [0xcdcd_cd00u32, 0xcdcd_cd01, 0x1234_56ff] {
        compare_poles(failures, &format!("link copy {flag_word:#x}"), WORD_SIZE, |pole| {
            reset();
            let source = Box::new([addresses[0], 0x1234, flag_word]);
            let mut destination = Header::new(0xeeee_eeee, 0xeeee_eeee, 0xeeee_eeee);
            copy_link(pole, destination.address(), source.as_ptr() as u32);
            vec![destination.words().to_vec(), counts()]
        });
        cases += 1;
    }
    // Vanilla reads through the null animation pointer, so only the port's two poles take a link without one.
    for pole in [Pole::Port, Pole::Hooked] {
        let source = Box::new([0u32, 0x1234, 0xcdcd_cd07]);
        let mut destination = Header::new(0xeeee_eeee, 0xeeee_eeee, 0xeeee_eeee);
        copy_link(pole, destination.address(), source.as_ptr() as u32);
        if destination.words() != [0, 0x1234, 0xeeee_ee07] {
            failures.push(format!("link copy without an animation ({pole:?}): {:x?}", destination.words()));
        }
        cases += 1;
    }

    for length in [0u32, 1, 2, 3, 5, 10, 11, 12] {
        let size = class_of(length * MIXER_LINK_SIZE);
        prime(size);
        let links: Vec<u32> = (0..length).flat_map(|index| [addresses[index as usize % 3], 1000 + index, 0xcdcd_cd00 | index]).collect();
        let begin = links.as_ptr() as u32;
        let end = begin + length * MIXER_LINK_SIZE;
        compare_poles(failures, &format!("copy and destroy {length} links"), size, |pole| {
            reset();
            let mut source = Header::new(begin, end, end);
            let mut header = Header::new(0x1111_1111, 0x2222_2222, 0x3333_3333);
            let address = header.address();
            let returned = copy_links(pole, address, source.address());
            let mut log = vec![header.shape(), link_fields(&mut header), counts(), Allocator::dump(size), vec![(returned == address) as u32]];
            destroy_links(pole, address);
            log.push(counts());
            log.push(Allocator::dump(size));
            log
        });
        compare_poles(failures, &format!("place {length} links"), size, |pole| {
            reset();
            let mut source = Header::new(begin, end, end);
            let mut header = Header::new(0x1111_1111, 0x2222_2222, 0x3333_3333);
            let address = header.address();
            place_links(pole, address, source.address());
            let log = vec![header.shape(), link_fields(&mut header), counts(), Allocator::dump(size)];
            std_vectors::mixer_links_destroy(address);
            log
        });
        cases += 2;
    }
    compare_poles(failures, "place links at null", WORD_SIZE, |pole| {
        reset();
        let mut source = Header::new(0, 0, 0);
        place_links(pole, 0, source.address());
        vec![counts()]
    });
    let bytes = 3 * MIXER_LINK_SIZE;
    prime(bytes);
    compare_poles(failures, "destroy a link without an animation", bytes, |pole| {
        reset();
        let begin = allocate(bytes);
        for (index, animation) in [addresses[0], 0, addresses[1]].into_iter().enumerate() {
            save_to_memory(begin + index as u32 * MIXER_LINK_SIZE, animation);
        }
        let mut header = Header::new(begin, begin + bytes, begin + bytes);
        destroy_links(pole, header.address());
        vec![counts(), Allocator::dump(bytes)]
    });
    animations.iter_mut().for_each(FakeObject::reset);
    cases + 2
}

fn copy_events(pole: Pole, count: u32, first: u32, last: u32) -> u32 {
    let (from, to) = (first as *const u32, last as *const u32);
    match pole {
        Pole::Vanilla => unsafe { ALLOCATE_AND_COPY.vanilla()(count, from, to) as u32 },
        Pole::Port => std_vectors::events_allocate_and_copy(count, first, last),
        Pole::Hooked => unsafe { ALLOCATE_AND_COPY.hooked()(count, from, to) as u32 },
    }
}

/// The copied words of a buffer of `capacity` events holding the `copied` first ones of `[first, last)`.
fn events_log(pole: Pole, capacity: u32, first: u32, last: u32) -> Vec<Vec<u32>> {
    let bytes = capacity * EVENT_SIZE;
    let size = class_of(bytes);
    let buffer = copy_events(pole, capacity, first, last);
    let address = if bytes <= POOLED_LIMIT { buffer } else { 1 };
    let words = (0..(last - first) / 4).map(|index| get_from_memory::<u32>(buffer + index * 4)).collect();
    let log = vec![vec![address], words, Allocator::dump(size)];
    vanilla_pool::free(buffer, bytes);
    log
}

fn check_events(failures: &mut Vec<String>) -> usize {
    let mut rng = Rng(0x5eed_1234);
    let mut cases = 0;
    for capacity in 0..=6u32 {
        let size = class_of(capacity * EVENT_SIZE);
        prime(size);
        for copied in 0..=capacity {
            let events: Vec<u32> = (0..copied * EVENT_SIZE / 4).map(|_| rng.next()).collect();
            let first = events.as_ptr() as u32;
            let last = first + copied * EVENT_SIZE;
            compare_poles(failures, &format!("copy {copied} events into {capacity}"), size, |pole| events_log(pole, capacity, first, last));
            cases += 1;
        }
    }
    cases
}

/// The constructors with their size class's freelist emptied, so every pole takes vanilla's refill path.
fn check_refill(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for (label, size) in [("reserve words", 10 * WORD_SIZE), ("reserve positions", 3 * 12), ("events", 2 * EVENT_SIZE), ("insert", 6 * WORD_SIZE)] {
        let remaining = get_from_memory::<u32>(base() + ARENA_END_RVA).wrapping_sub(get_from_memory::<u32>(base() + ARENA_CURRENT_RVA));
        if remaining < 0x1000 {
            // A refill that needs a new chunk calls `operator new`, so two poles would not carve the same block.
            failures.push(format!("refill {label} skipped: only {remaining:#x} arena bytes left"));
            continue;
        }
        prime(size);
        let old = 3 * WORD_SIZE;
        prime(old);
        compare_poles_sizes(failures, &format!("refill {label}"), &[size, old], |pole| {
            let mut header = Header::new(0, 0, 0);
            match label {
                "reserve words" => {
                    save_to_memory(head_address(size), 0u32);
                    reserve(pole, header.address(), 10, WORD_SIZE);
                }
                "reserve positions" => {
                    save_to_memory(head_address(size), 0u32);
                    reserve(pole, header.address(), 3, 12);
                }
                "events" => {
                    save_to_memory(head_address(size), 0u32);
                    let buffer = copy_events(pole, 2, 0, 0);
                    header = Header::new(buffer, buffer, buffer + size);
                }
                _ => {
                    let begin = allocate(old);
                    save_to_memory(begin, [1u32, 2, 3]);
                    header = Header::new(begin, begin + old, begin + old);
                    save_to_memory(head_address(size), 0u32);
                    let value = Box::new(9u32);
                    insert_n(pole, false, header.address(), begin, &*value as *const u32 as u32, 1);
                }
            }
            let log = vec![header.shape(), Allocator::dump(size)];
            header.release();
            log
        });
        cases += 1;
    }
    cases
}

/// A vector over a fresh buffer of `capacity` elements, the first `length` of them holding a byte pattern from `seed`.
fn patterned(element_size: u32, length: u32, capacity: u32, seed: u32) -> Header {
    let begin = allocate(capacity * element_size);
    for offset in 0..length * element_size {
        save_to_memory(begin + offset, (seed + offset * 7) as u8);
    }
    Header::new(begin, begin + length * element_size, begin + capacity * element_size)
}

/// The bytes of a vector's elements.
fn bytes_of(header: &mut Header) -> Vec<u32> {
    let [begin, end, _] = header.words();
    (begin..end).map(|address| get_from_memory::<u8>(address) as u32).collect()
}

fn check_store(failures: &mut Vec<String>) -> usize {
    for (label, to_null) in [("store a word", false), ("store to null", true)] {
        compare_poles(failures, label, WORD_SIZE, |pole| {
            let source = Box::new(0x1234_5678u32);
            let mut destination = Box::new([0xeeee_eeeeu32; 2]);
            let to = if to_null { 0 } else { destination.as_mut_ptr() as u32 };
            let from = &*source as *const u32;
            match pole {
                Pole::Vanilla => unsafe { STORE4.vanilla()(to as *const u32, from) },
                Pole::Port => std_vectors::word_construct(to, from as u32),
                Pole::Hooked => unsafe { STORE4.hooked()(to as *const u32, from) },
            }
            vec![destination.to_vec()]
        });
    }
    2
}

fn fill_insert(pole: Pole, element_size: u32, vector: u32, position: u32, value: u32, count: u32) {
    let (position_pointer, count_word, value_pointer) = (position as *const u32, count as *const u32, value as *const u32);
    match (pole, element_size) {
        (Pole::Port, 1) => std_vectors::byte_insert_fill(vector, position, value, count),
        (Pole::Port, _) => std_vectors::word_insert_fill(vector, position, value, count),
        (Pole::Vanilla, 1) => unsafe { BYTE_INSERT_FILL.vanilla()(vector as *const u8, position_pointer, count_word, value_pointer) },
        (Pole::Hooked, 1) => unsafe { BYTE_INSERT_FILL.hooked()(vector as *const u8, position_pointer, count_word, value_pointer) },
        (Pole::Vanilla, _) => unsafe { WORD_INSERT_FILL.vanilla()(vector as *const u32, position_pointer, count_word, value_pointer) },
        (Pole::Hooked, _) => unsafe { WORD_INSERT_FILL.hooked()(vector as *const u32, position_pointer, count_word, value_pointer) },
    }
}

fn check_fill_insert(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for element_size in [1u32, WORD_SIZE] {
        for length in [0u32, 1, 3, 4, 9, 33, 130] {
            for spare in [0u32, 2, 5] {
                for count in [0u32, 1, 2, 5] {
                    let old = class_of((length + spare) * element_size);
                    let new = class_of((length + length.max(count)) * element_size);
                    prime(old);
                    prime(new);
                    let mut indices = vec![0, length / 2, length.saturating_sub(1), length];
                    indices.dedup();
                    for index in indices {
                        for aliased in [false, true] {
                            if aliased && length == 0 {
                                continue;
                            }
                            compare_poles_sizes(failures, &format!("fill {count} x {element_size} into {length}+{spare} at {index} aliased={aliased}"), &[old, new], |pole| {
                                let mut header = patterned(element_size, length, length + spare, 0x21);
                                let [begin, end, _] = header.words();
                                let value = Box::new(0xa1b2_c3d4u32);
                                let value_address = if aliased { end - element_size } else { &*value as *const u32 as u32 };
                                fill_insert(pole, element_size, header.address(), begin + index * element_size, value_address, count);
                                let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
                                header.release();
                                log
                            });
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    cases
}

/// `vector<uint>::insert(position, n, value)`'s second instantiation and `vector<int>::resize`.
fn check_word_resize(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 3, 4, 9, 33] {
        for spare in [0u32, 2, 5] {
            for wanted in [0, 1, length.saturating_sub(1), length, length + 1, length + 2, length + spare, length + spare + 1, length * 2 + 3] {
                let old = class_of((length + spare) * WORD_SIZE);
                let new = class_of((length + length.max(wanted.saturating_sub(length))) * WORD_SIZE);
                prime(old);
                prime(new);
                compare_poles_sizes(failures, &format!("resize {length}+{spare} to {wanted}"), &[old, new], |pole| {
                    let mut header = patterned(WORD_SIZE, length, length + spare, 0x47);
                    let value = Box::new(0x5566_7788u32);
                    let (this, value_pointer) = (header.address() as *const u32, &*value as *const u32);
                    match pole {
                        Pole::Vanilla => unsafe { RESIZE_0X4BB471.vanilla()(this.cast(), wanted as *const i32, value_pointer.cast()) },
                        Pole::Port => std_vectors::word_resize(this as u32, wanted, value_pointer as u32),
                        Pole::Hooked => unsafe { RESIZE_0X4BB471.hooked()(this.cast(), wanted as *const i32, value_pointer.cast()) },
                    }
                    let log = vec![header.shape(), header.elements(), Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    log
                });
                cases += 1;

                let count = wanted.min(5);
                let new = class_of((length + length.max(count)) * WORD_SIZE);
                prime(new);
                let index = wanted.min(length);
                compare_poles_sizes(failures, &format!("insert {count} words into {length}+{spare} at {index}"), &[old, new], |pole| {
                    let mut header = patterned(WORD_SIZE, length, length + spare, 0x53);
                    let begin = header.words()[0];
                    let value = Box::new(0x0bad_cafeu32);
                    let (this, position, value_pointer) = (header.address() as *const u32, (begin + index * WORD_SIZE) as *const u32, &*value as *const u32);
                    match pole {
                        Pole::Vanilla => unsafe { INSERT_N_1.vanilla()(this, position, count, value_pointer) },
                        Pole::Port => std_vectors::word_insert_fill(this as u32, position as u32, value_pointer as u32, count),
                        Pole::Hooked => unsafe { INSERT_N_1.hooked()(this, position, count, value_pointer) },
                    }
                    let log = vec![header.shape(), header.elements(), Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    log
                });
                cases += 1;
            }
        }
    }
    cases
}

/// `vector<uchar>::resize` and `vector<int[3]>::resize`, across the 128-byte pool limit.
fn check_small_resize(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for size in [1u32, INT3_SIZE] {
        for length in [0u32, 1, 3, 4, 9, 11, 33, 130] {
            for spare in [0u32, 2, 5] {
                for wanted in [0, 1, length.saturating_sub(1), length, length + 1, length + 2, length + spare, length + spare + 1, length * 2 + 3] {
                    let old = class_of((length + spare) * size);
                    let new = class_of((length + length.max(wanted.saturating_sub(length))) * size);
                    prime(old);
                    prime(new);
                    compare_poles_sizes(failures, &format!("resize {length}+{spare} elements of {size} to {wanted}"), &[old, new], |pole| {
                        let mut header = patterned(size, length, length + spare, 0x39);
                        let value = Box::new([0x1122_3344u32, 0x5566_7788, 0x99aa_bbcc]);
                        let (this, words, bytes) = (header.address() as *const u32, value.as_ptr(), value.as_ptr() as *const u8);
                        match (pole, size == 1) {
                            (Pole::Vanilla, true) => unsafe { RESIZE_0X4C200C.vanilla()(this.cast(), wanted as *const u32, bytes) },
                            (Pole::Vanilla, false) => unsafe { RESIZE_0X4C16BB.vanilla()(this.cast(), wanted, words) },
                            (Pole::Port, true) => std_vectors::byte_resize(this as u32, wanted, bytes as u32),
                            (Pole::Port, false) => std_vectors::int3_resize(this as u32, wanted, words as u32),
                            (Pole::Hooked, true) => unsafe { RESIZE_0X4C200C.hooked()(this.cast(), wanted as *const u32, bytes) },
                            (Pole::Hooked, false) => unsafe { RESIZE_0X4C16BB.hooked()(this.cast(), wanted, words) },
                        }
                        let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
                        header.release();
                        log
                    });
                    cases += 1;
                }
            }
        }
    }
    cases
}

/// The reallocating `insert(position, n, value)` of 3-byte elements, across the 128-byte pool limit.
fn check_byte3_insert(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 2, 5, 10, 21, 42, 43, 50] {
        for count in [0u32, 1, 2, 5] {
            let old = class_of(length * BYTE3_SIZE);
            let new = class_of((length + length.max(count)) * BYTE3_SIZE);
            prime(old);
            prime(new);
            let mut indices = vec![0, length / 2, length];
            indices.dedup();
            for index in indices {
                compare_poles_sizes(failures, &format!("insert {count} triples into {length} at {index}"), &[old, new], |pole| {
                    let mut header = patterned(BYTE3_SIZE, length, length, 0x61);
                    let begin = header.words()[0];
                    let value = Box::new([0xa1u8, 0xb2, 0xc3]);
                    let (this, position, value_pointer) = (header.address() as *const u32, (begin + index * BYTE3_SIZE) as *const u8, value.as_ptr());
                    match pole {
                        Pole::Vanilla => unsafe { BYTE3_INSERT_N.vanilla()(this.cast(), position as *const u16, value_pointer.cast(), count as *const u32) },
                        Pole::Port => std_vectors::byte3_insert_n(this as u32, position as u32, value_pointer as u32, count),
                        Pole::Hooked => unsafe { BYTE3_INSERT_N.hooked()(this.cast(), position as *const u16, value_pointer.cast(), count as *const u32) },
                    }
                    let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    log
                });
                cases += 1;
            }
        }
    }
    cases
}

/// `vector<byte[3]>`'s assignment. It is not detoured: nothing but the detoured `resize` reaches it, and only from
/// branches an appending resize never takes.
use openzt_detour::generated::msvc_std_vectoruchar3::OPERATOR_0X614B3B;

fn check_byte3_assign(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 2, 5, 21, 43] {
        for spare in [0u32, 2, 5] {
            for wanted in [0, 1, length.saturating_sub(1), length, length + 1, length + spare, length + spare + 1, 50] {
                let old = class_of((length + spare) * BYTE3_SIZE);
                let new = class_of(wanted * BYTE3_SIZE);
                prime(old);
                prime(new);
                compare_poles_sizes(failures, &format!("assign {wanted} triples over {length}+{spare}"), &[old, new], |pole| {
                    let mut header = patterned(BYTE3_SIZE, length, length + spare, 0x21);
                    let mut source = patterned(BYTE3_SIZE, wanted, wanted, 0x83);
                    let (this, from) = (header.address() as *const u32, source.address() as *const u32);
                    let returned_this = match pole {
                        Pole::Vanilla => unsafe { OPERATOR_0X614B3B.vanilla()(this.cast(), from.cast()) == this.cast() },
                        Pole::Port => {
                            std_vectors::byte3_column_assign(this as u32, from as u32);
                            true
                        }
                        Pole::Hooked => unsafe { OPERATOR_0X614B3B.hooked()(this.cast(), from.cast()) == this.cast() },
                    };
                    let log = vec![header.shape(), bytes_of(&mut header), vec![returned_this as u32], Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    source.release();
                    log
                });
                cases += 1;
            }
        }
    }
    let size = class_of(3 * BYTE3_SIZE);
    prime(size);
    compare_poles(failures, "assign a triple vector to itself", size, |pole| {
        let mut header = patterned(BYTE3_SIZE, 3, 3, 0x29);
        let this = header.address() as *const u32;
        match pole {
            Pole::Vanilla => unsafe {
                OPERATOR_0X614B3B.vanilla()(this.cast(), this.cast());
            },
            Pole::Port => std_vectors::byte3_column_assign(this as u32, this as u32),
            Pole::Hooked => unsafe {
                OPERATOR_0X614B3B.hooked()(this.cast(), this.cast());
            },
        }
        let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(size)];
        header.release();
        log
    });
    cases + 1
}

fn resize_byte3_columns(pole: Pole, vector: u32, count: u32, value: u32) {
    match pole {
        Pole::Vanilla => unsafe { RESIZE_0X4C1D0C.vanilla()(vector as *const u8, count, value as *const i32) },
        Pole::Port => std_vectors::byte3_columns_resize(vector, count, value),
        Pole::Hooked => unsafe { RESIZE_0X4C1D0C.hooked()(vector as *const u8, count, value as *const i32) },
    }
}

/// `vector<vector<byte[3]>>::resize`, with columns and grids on both sides of the 128-byte pool limit.
fn check_byte3_columns(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let column_sizes = [1u32, 2, 3].map(|triples| triples * BYTE3_SIZE);
    column_sizes.iter().for_each(|&size| prime(size));
    for length in [0u32, 1, 2, 3, 11] {
        for spare in [0u32, 1, 3] {
            for count in [0, 1, length.saturating_sub(1), length, length + 1, length + spare, length + spare + 1, length + spare + 2] {
                let old = class_of((length + spare) * BYTE3_COLUMN_SIZE);
                let new = class_of((length + length.max(count.saturating_sub(length))) * BYTE3_COLUMN_SIZE);
                prime(old);
                prime(new);
                let sizes = [old, new, column_sizes[0], column_sizes[1], column_sizes[2]];
                // `None` passes one of the grid's own columns as the value.
                for value_triples in [Some(0u32), Some(1), Some(3), Some(43), None] {
                    if value_triples.is_none() && length == 0 {
                        continue;
                    }
                    compare_poles_sizes(failures, &format!("resize {length}+{spare} triple columns to {count} with {value_triples:?}"), &sizes, |pole| {
                        let columns = (0..length).map(|index| patterned(BYTE3_SIZE, (index + 1) % 3, (index + 1) % 3 + index % 2, 0x51 + index)).collect();
                        let mut grid = grid_of(columns, length + spare);
                        let mut value = value_triples.map(|triples| patterned(BYTE3_SIZE, triples, triples, 0x61));
                        let value_address = match value.as_mut() {
                            Some(value) => value.address(),
                            None => grid.words()[0],
                        };
                        resize_byte3_columns(pole, grid.address(), count, value_address);
                        let mut log = grid_log(&mut grid);
                        log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                        release_grid(&mut grid, BYTE3_SIZE);
                        if let Some(value) = value.as_mut() {
                            std_vectors::free_buffer(value.address(), BYTE3_SIZE);
                        }
                        log
                    });
                    cases += 1;
                }
            }
        }
    }
    cases
}

/// Resizes a copy of each live building type's colour lists. Returns how many types had any.
fn check_live_color_lists(failures: &mut Vec<String>) -> usize {
    const COLOR_UI_INFO: u32 = 0x218;
    let mut copied = 0;
    for building_type in live_buildings() {
        let [first_column, end_column]: [u32; 2] = get_from_memory(building_type.address + COLOR_UI_INFO);
        let columns: Vec<u32> = (first_column..end_column).step_by(BYTE3_COLUMN_SIZE as usize).collect();
        let length = columns.len() as u32;
        if length == 0 || copied >= 20 {
            continue;
        }
        let mut sizes: Vec<u32> = columns
            .iter()
            .map(|&column| {
                let [begin, end]: [u32; 2] = get_from_memory(column);
                class_of(end - begin)
            })
            .collect();
        sizes.extend([class_of(length * BYTE3_COLUMN_SIZE), class_of(length * 2 * BYTE3_COLUMN_SIZE)]);
        sizes.sort_unstable();
        sizes.dedup();
        sizes.iter().for_each(|&size| prime(size));
        compare_poles_sizes(failures, &format!("resize a copy of the colour lists of {:#x}", building_type.address), &sizes, |pole| {
            let mut copy = grid_of(columns.iter().map(|&column| clone_of(column)).collect(), length);
            let address = copy.address();
            let mut log = Vec::new();
            // Grow past the capacity, truncate, then grow back within it.
            for count in [length + 2, length - 1, length + 1] {
                resize_byte3_columns(pole, address, count, columns[0]);
                log.extend(grid_log(&mut copy));
            }
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            release_grid(&mut copy, BYTE3_SIZE);
            log
        });
        copied += 1;
    }
    copied
}

/// `ZTStaff::addInvalidTile`, which only touches the vector at `+0x27c`, so `this` is placed that far below a header.
fn check_invalid_tile(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 2, 3, 4, 7, 8, 16, 32, 40] {
        for spare in [0u32, 1] {
            let old = class_of((length + spare) * WORD_SIZE);
            let new = class_of(length.max(1) * 2 * WORD_SIZE);
            prime(old);
            prime(new);
            compare_poles_sizes(failures, &format!("add an invalid tile to {length}+{spare}"), &[old, new], |pole| {
                let mut header = patterned(WORD_SIZE, length, length + spare, 0x71);
                let staff = header.address().wrapping_sub(staff_offsets::SKIP_TILES_BEGIN);
                let tile = 0x00ab_cdefu32;
                let answer = match pole {
                    Pole::Vanilla => staff_real::add_invalid_tile(staff, tile) & 0xff != 0,
                    Pole::Port => ZTStaff(staff).add_invalid_tile(tile),
                    Pole::Hooked => unsafe { ADD_INVALID_TILE.hooked()(staff as *const u32, tile as *const u32) & 0xff != 0 },
                };
                let log = vec![header.shape(), header.elements(), vec![answer as u32], Allocator::dump(old), Allocator::dump(new)];
                header.release();
                log
            });
            cases += 1;
        }
    }
    cases
}

fn push_record(pole: Pole, vector: u32, value: u32) {
    match pole {
        Pole::Vanilla => unsafe { PUSH_BACK.vanilla()(vector as *const u32, value as *const u32) },
        Pole::Port => std_vectors::record_push_back(vector, value),
        Pole::Hooked => unsafe { PUSH_BACK.hooked()(vector as *const u32, value as *const u32) },
    }
}

fn check_records(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    compare_poles(failures, "copy a draw record", WORD_SIZE, |pole| {
        let source = Box::new([1u32, 2, 3, 4]);
        let mut destination = Box::new([0xeeee_eeeeu32; 5]);
        let to = destination.as_mut_ptr() as u32;
        let from = source.as_ptr();
        let returned = match pole {
            Pole::Vanilla => unsafe { COPY.vanilla()(to as *const u32, from) as u32 },
            Pole::Port => {
                std_vectors::record_copy(to, from as u32);
                to
            }
            Pole::Hooked => unsafe { COPY.hooked()(to as *const u32, from) as u32 },
        };
        vec![destination.to_vec(), vec![(returned == to) as u32]]
    });
    cases += 1;

    for length in [0u32, 1, 2, 4, 7, 8, 9] {
        for spare in [0u32, 1] {
            let old = class_of((length + spare) * RECORD_SIZE);
            let new = class_of((length + length.max(1)) * RECORD_SIZE);
            prime(old);
            prime(new);
            for aliased in [false, true] {
                if aliased && length == 0 {
                    continue;
                }
                compare_poles_sizes(failures, &format!("push a record on {length}+{spare} aliased={aliased}"), &[old, new], |pole| {
                    let mut header = patterned(RECORD_SIZE, length, length + spare, 0x31);
                    let value = Box::new([0x10u32, 0x20, 0x30, 0x40]);
                    let value_address = if aliased { header.words()[0] } else { value.as_ptr() as u32 };
                    push_record(pole, header.address(), value_address);
                    let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    log
                });
                cases += 1;
            }
        }
    }
    cases
}

const SLOT_USERS: u32 = 0x18;

/// Writes a slot at `slot` whose draw-user vector holds `users` entries.
fn write_slot(slot: u32, seed: u32, users: u32) {
    let buffer = allocate(users * WORD_SIZE);
    for index in 0..users {
        save_to_memory(buffer + index * WORD_SIZE, seed * 16 + index);
    }
    let end = buffer + users * WORD_SIZE;
    save_to_memory(slot, [seed, seed + 1, users, 0xabab_ab01, seed + 2, seed + 3, buffer, end, end]);
}

/// Everything the slot copy constructor writes: the words around the flag, the flag byte and the draw users.
fn slot_fields(slot: u32) -> Vec<u32> {
    let words: [u32; 9] = get_from_memory(slot);
    let [begin, end, capacity] = [words[6], words[7], words[8]];
    let mut fields = vec![words[0], words[1], words[2], words[3] & 0xff, words[4], words[5]];
    fields.extend([begin, end.wrapping_sub(begin), capacity.wrapping_sub(begin)]);
    fields.extend((begin..end).step_by(4).map(get_from_memory::<u32>));
    fields
}

fn slots_log(header: &mut Header) -> Vec<Vec<u32>> {
    let [begin, end, _] = header.words();
    (begin..end).step_by(SLOT_SIZE as usize).map(slot_fields).collect()
}

fn release_slot_users(slot: u32) {
    std_vectors::free_buffer(slot + SLOT_USERS, WORD_SIZE);
}

fn release_slots(header: &mut Header) {
    let [begin, end, _] = header.words();
    for slot in (begin..end).step_by(SLOT_SIZE as usize) {
        release_slot_users(slot);
    }
    header.release();
}

fn copy_slot(pole: Pole, destination: u32, source: u32) -> u32 {
    match pole {
        Pole::Vanilla => unsafe { SLOT_0.vanilla()(destination as *const u32, source as *const u32) as u32 },
        Pole::Port => {
            std_vectors::slot_copy_construct(destination, source);
            destination
        }
        Pole::Hooked => unsafe { SLOT_0.hooked()(destination as *const u32, source as *const u32) as u32 },
    }
}

fn insert_slots(pole: Pole, vector: u32, position: u32, value: u32, count: u32) {
    let (position_pointer, value_pointer) = (position as *const u32, value as *const u32);
    match pole {
        Pole::Vanilla => unsafe { SLOT_INSERT_N.vanilla()(vector as *const u32, position_pointer, value_pointer, count) },
        Pole::Port => std_vectors::slot_insert_n(vector, position, value, count),
        Pole::Hooked => unsafe { SLOT_INSERT_N.hooked()(vector as *const u32, position_pointer, value_pointer, count) },
    }
}

fn check_slots(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let user_sizes = [WORD_SIZE, 2 * WORD_SIZE, 3 * WORD_SIZE];
    user_sizes.iter().for_each(|&size| prime(size));
    for users in [0u32, 1, 2, 3, 40] {
        let size = class_of(users * WORD_SIZE);
        prime(size);
        compare_poles(failures, &format!("copy a slot with {users} users"), size, |pole| {
            let mut source = Box::new([0u32; 9]);
            write_slot(source.as_mut_ptr() as u32, 5, users);
            let mut destination = Box::new([0xeeee_eeeeu32; 9]);
            let to = destination.as_mut_ptr() as u32;
            let returned = copy_slot(pole, to, source.as_ptr() as u32);
            let mut fields = slot_fields(to);
            // A buffer above 128 bytes comes from `operator new`.
            if users * WORD_SIZE > POOLED_LIMIT {
                fields[6] = 0;
            }
            let log = vec![fields, vec![destination[3] >> 8, (returned == to) as u32], Allocator::dump(size)];
            release_slot_users(to);
            release_slot_users(source.as_ptr() as u32);
            log
        });
        cases += 1;
    }
    for length in [0u32, 1, 2, 3, 4] {
        for count in [0u32, 1, 3] {
            if length == 0 && count == 0 {
                continue;
            }
            let old = class_of(length * SLOT_SIZE);
            let new = class_of((length + length.max(count)) * SLOT_SIZE);
            prime(old);
            prime(new);
            let mut indices = vec![0, length / 2, length];
            indices.dedup();
            for index in indices {
                let sizes = [old, new, user_sizes[0], user_sizes[1], user_sizes[2]];
                compare_poles_sizes(failures, &format!("insert {count} slots into {length} at {index}"), &sizes, |pole| {
                    let begin = allocate(length * SLOT_SIZE);
                    for slot in 0..length {
                        write_slot(begin + slot * SLOT_SIZE, 100 + slot, slot % 4);
                    }
                    let end = begin + length * SLOT_SIZE;
                    let mut header = Header::new(begin, end, end);
                    let mut value = Box::new([0u32; 9]);
                    write_slot(value.as_mut_ptr() as u32, 7, 2);
                    insert_slots(pole, header.address(), begin + index * SLOT_SIZE, value.as_ptr() as u32, count);
                    let mut log = vec![header.shape()];
                    log.extend(slots_log(&mut header));
                    log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                    release_slots(&mut header);
                    release_slot_users(value.as_ptr() as u32);
                    log
                });
                cases += 1;
            }
        }
    }
    cases
}

fn resize_cells(pole: Pole, vector: u32, count: u32, value: u32) {
    match pole {
        Pole::Vanilla => unsafe { RESIZE_0X4C85DA.vanilla()(vector as *const u32, count, value as *const u32) },
        Pole::Port => std_vectors::cells_resize(vector, count, value),
        Pole::Hooked => unsafe { RESIZE_0X4C85DA.hooked()(vector as *const u32, count, value as *const u32) },
    }
}

fn check_cells(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    for length in [0u32, 1, 2, 3, 5] {
        for spare in [0u32, 1, 3] {
            for count in 0..=length + spare + 2 {
                let old = class_of((length + spare) * CELL_SIZE);
                let new = class_of((length + length.max(count.saturating_sub(length))) * CELL_SIZE);
                prime(old);
                prime(new);
                compare_poles_sizes(failures, &format!("resize {length}+{spare} cells to {count}"), &[old, new], |pole| {
                    let mut header = patterned(CELL_SIZE, length, length + spare, 0x41);
                    let value: Box<[u32; 10]> = Box::new(std::array::from_fn(|word| 0xc0de_0000 + word as u32));
                    resize_cells(pole, header.address(), count, value.as_ptr() as u32);
                    let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
                    header.release();
                    log
                });
                cases += 1;
            }
        }
    }
    cases
}

fn resize_columns(pole: Pole, vector: u32, count: u32, value: u32) {
    match pole {
        Pole::Vanilla => unsafe { RESIZE_0X58E7DA.vanilla()(vector as *const u32, count, value as *const c_void) },
        Pole::Port => std_vectors::cell_columns_resize(vector, count, value),
        Pole::Hooked => unsafe { RESIZE_0X58E7DA.hooked()(vector as *const u32, count, value as *const c_void) },
    }
}

/// A grid of `columns` with room for `capacity`, taking over each column's buffer.
fn grid_of(columns: Vec<Header>, capacity: u32) -> Header {
    let begin = allocate(capacity * CELL_COLUMN_SIZE);
    let length = columns.len() as u32;
    for (index, mut column) in columns.into_iter().enumerate() {
        save_to_memory(begin + index as u32 * CELL_COLUMN_SIZE, column.words());
    }
    Header::new(begin, begin + length * CELL_COLUMN_SIZE, begin + capacity * CELL_COLUMN_SIZE)
}

/// The grid's shape, then every column's shape and cell bytes.
fn grid_log(grid: &mut Header) -> Vec<Vec<u32>> {
    let [begin, end, _] = grid.words();
    let mut log = vec![grid.shape()];
    for column in (begin..end).step_by(CELL_COLUMN_SIZE as usize) {
        let [first, last, capacity]: [u32; 3] = get_from_memory(column);
        let mut header = Header::new(first, last, capacity);
        log.push(header.shape());
        log.push(bytes_of(&mut header));
    }
    log
}

fn release_grid(grid: &mut Header, element_size: u32) {
    let [begin, end, _] = grid.words();
    for column in (begin..end).step_by(CELL_COLUMN_SIZE as usize) {
        std_vectors::free_buffer(column, element_size);
    }
    grid.release();
}

fn check_cell_columns(failures: &mut Vec<String>) -> usize {
    let mut cases = 0;
    let cell_sizes = [1u32, 2, 3].map(|cells| cells * CELL_SIZE);
    cell_sizes.iter().for_each(|&size| prime(size));
    for length in [0u32, 1, 2, 3] {
        for spare in [0u32, 1, 3] {
            for count in 0..=length + spare + 2 {
                let old = class_of((length + spare) * CELL_COLUMN_SIZE);
                let new = class_of((length + length.max(count.saturating_sub(length))) * CELL_COLUMN_SIZE);
                prime(old);
                prime(new);
                let sizes = [old, new, cell_sizes[0], cell_sizes[1], cell_sizes[2]];
                // `None` passes one of the grid's own columns as the value.
                for value_cells in [Some(0u32), Some(1), Some(3), Some(4), None] {
                    if value_cells.is_none() && length == 0 {
                        continue;
                    }
                    compare_poles_sizes(failures, &format!("resize {length}+{spare} columns to {count} with {value_cells:?} cells"), &sizes, |pole| {
                        let columns = (0..length).map(|index| patterned(CELL_SIZE, (index + 1) % 3, (index + 1) % 3 + index % 2, 0x51 + index)).collect();
                        let mut grid = grid_of(columns, length + spare);
                        let mut value = value_cells.map(|cells| patterned(CELL_SIZE, cells, cells, 0x61));
                        let value_address = match value.as_mut() {
                            Some(value) => value.address(),
                            None => grid.words()[0],
                        };
                        resize_columns(pole, grid.address(), count, value_address);
                        let mut log = grid_log(&mut grid);
                        log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
                        release_grid(&mut grid, CELL_SIZE);
                        if let Some(value) = value.as_mut() {
                            std_vectors::free_buffer(value.address(), CELL_SIZE);
                        }
                        log
                    });
                    cases += 1;
                }
            }
        }
    }
    cases
}

/// Resizes a copy of the first columns of the live habitat cell grid. Returns how many columns it copied.
fn check_live_grid(failures: &mut Vec<String>, grid: u32) -> usize {
    let [first_column, end_column]: [u32; 2] = get_from_memory(grid);
    let columns: Vec<u32> = (first_column..end_column).step_by(CELL_COLUMN_SIZE as usize).take(3).collect();
    let length = columns.len() as u32;
    if length < 2 {
        return 0;
    }
    let sizes = [class_of(length * CELL_COLUMN_SIZE), class_of(length * 2 * CELL_COLUMN_SIZE)];
    sizes.iter().for_each(|&size| prime(size));
    compare_poles_sizes(failures, &format!("resize a copy of the cell grid at {grid:#x}"), &sizes, |pole| {
        let mut copy = grid_of(columns.iter().map(|&column| clone_of(column)).collect(), length);
        let address = copy.address();
        let mut log = Vec::new();
        // Grow past the capacity, truncate, then grow back within it.
        for (count, value) in [(length + 2, columns[0]), (length - 1, columns[1]), (length + 1, columns[1])] {
            resize_columns(pole, address, count, value);
            log.extend(grid_log(&mut copy));
        }
        log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
        release_grid(&mut copy, CELL_SIZE);
        log
    });
    columns.len()
}

/// A copy of the elements of the vector at `source`, with no spare capacity.
fn clone_of(source: u32) -> Header {
    let [begin, end]: [u32; 2] = get_from_memory(source);
    let bytes = end - begin;
    let buffer = allocate(bytes);
    for offset in 0..bytes {
        save_to_memory(buffer + offset, get_from_memory::<u8>(begin + offset));
    }
    Header::new(buffer, buffer + bytes, buffer + bytes)
}

fn live_entity_addresses() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0).collect()
}

/// Returns how many live byte, slot, draw record, cell and cell column vectors were copied and edited.
fn check_live_elements(failures: &mut Vec<String>) -> [usize; 5] {
    const ENTITY_BYTES: u32 = 0xfc;
    const WALL_RECORDS: u32 = 0x458;
    const MGR_CELL_GRID: u32 = 0x28;
    let entities = live_entity_addresses();
    let mut copied = [0usize; 5];

    for &entity in &entities {
        let source = entity + ENTITY_BYTES;
        let [begin, end]: [u32; 2] = get_from_memory(source);
        let bytes = end.wrapping_sub(begin);
        if copied[0] >= 40 || bytes == 0 || bytes > 0x40 {
            continue;
        }
        let (old, new) = (class_of(bytes), class_of(bytes + bytes.max(3)));
        prime(old);
        prime(new);
        compare_poles_sizes(failures, &format!("insert into the bytes at {source:#x}"), &[old, new], |pole| {
            let mut header = clone_of(source);
            let address = header.address();
            let [copy_begin, _, _] = header.words();
            fill_insert(pole, 1, address, copy_begin + bytes / 2, copy_begin, 3);
            let log = vec![header.shape(), bytes_of(&mut header), Allocator::dump(old), Allocator::dump(new)];
            header.release();
            log
        });
        copied[0] += 1;
    }

    for &building in entities.iter().filter(|&&entity| unsafe { entity_type_matches(entity, BUILDING_TAG_RVA) }) {
        let source = building + building_offsets::SLOTS;
        let [begin, end]: [u32; 2] = get_from_memory(source);
        let count = end.wrapping_sub(begin) / SLOT_SIZE;
        if copied[1] >= 20 || count == 0 || count > 8 {
            continue;
        }
        let user_bytes = |slot: u32| {
            let [from, to]: [u32; 2] = get_from_memory(slot + SLOT_USERS);
            to - from
        };
        let mut sizes: Vec<u32> = (begin..end).step_by(SLOT_SIZE as usize).map(|slot| class_of(user_bytes(slot))).collect();
        sizes.extend([class_of(count * SLOT_SIZE), class_of(count * 2 * SLOT_SIZE)]);
        sizes.sort_unstable();
        sizes.dedup();
        sizes.iter().for_each(|&size| prime(size));
        compare_poles_sizes(failures, &format!("copy and insert the slots of {building:#x}"), &sizes, |pole| {
            let buffer = allocate(count * SLOT_SIZE);
            for index in 0..count {
                copy_slot(pole, buffer + index * SLOT_SIZE, begin + index * SLOT_SIZE);
            }
            let full = buffer + count * SLOT_SIZE;
            let mut header = Header::new(buffer, full, full);
            insert_slots(pole, header.address(), buffer + count / 2 * SLOT_SIZE, begin, 1);
            let mut log = vec![header.shape()];
            log.extend(slots_log(&mut header));
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            release_slots(&mut header);
            log
        });
        copied[1] += 1;
    }

    for &wall in entities.iter().filter(|&&entity| unsafe { entity_type_matches(entity, TANK_WALL_TAG_RVA) }) {
        let [begin, end]: [u32; 2] = get_from_memory(wall + WALL_RECORDS);
        let count = end.wrapping_sub(begin) / RECORD_SIZE;
        if copied[2] >= 20 || count == 0 || count > 32 {
            continue;
        }
        let mut sizes: Vec<u32> = [1u32, 2, 4, 8, 16, 32, 64].iter().map(|&capacity| class_of(capacity * RECORD_SIZE)).collect();
        sizes.dedup();
        sizes.iter().for_each(|&size| prime(size));
        compare_poles_sizes(failures, &format!("push the draw records of {wall:#x}"), &sizes, |pole| {
            let mut header = Header::new(0, 0, 0);
            let address = header.address();
            for record in (begin..end).step_by(RECORD_SIZE as usize) {
                push_record(pole, address, record);
            }
            let mut log = vec![header.shape(), bytes_of(&mut header)];
            log.extend(sizes.iter().map(|&size| Allocator::dump(size)));
            header.release();
            log
        });
        copied[2] += 1;
    }

    let grid = globals().zthabitatmgr() as *const _ as u32 + MGR_CELL_GRID;
    let [first_column, end_column]: [u32; 2] = get_from_memory(grid);
    for column in (first_column..end_column).step_by(12).take(8) {
        let [begin, end]: [u32; 2] = get_from_memory(column);
        let length = end.wrapping_sub(begin) / CELL_SIZE;
        if length < 2 {
            continue;
        }
        compare_poles(failures, &format!("resize a copy of the cell column at {column:#x}"), WORD_SIZE, |pole| {
            let mut header = clone_of(column);
            let address = header.address();
            let mut log = Vec::new();
            // Grow past the capacity, truncate, then grow back within it.
            for (count, value) in [(length + 2, begin), (length - 1, begin), (length + 1, begin + CELL_SIZE)] {
                resize_cells(pole, address, count, value);
                log.push(header.shape());
                log.push(bytes_of(&mut header));
            }
            header.release();
            log
        });
        copied[3] += 1;
    }
    copied[4] = check_live_grid(failures, grid);
    copied
}

pub(crate) fn run_std_vectors_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_VECTORS_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

pub(crate) fn run_std_vectors_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_VECTORS_FIXTURE";
    let mut failures: Vec<String> = Vec::new();

    let cases = [
        check_releases(&mut failures),
        check_constructors(&mut failures),
        check_insert(&mut failures),
        check_erase(&mut failures),
        check_mixer_links(&mut failures),
        check_events(&mut failures),
        check_refill(&mut failures),
        check_store(&mut failures),
        check_fill_insert(&mut failures),
        check_word_resize(&mut failures),
        check_small_resize(&mut failures),
        check_byte3_insert(&mut failures),
        check_byte3_assign(&mut failures),
        check_byte3_columns(&mut failures),
        check_invalid_tile(&mut failures),
        check_records(&mut failures),
        check_slots(&mut failures),
        check_cells(&mut failures),
        check_cell_columns(&mut failures),
    ];
    let megatile_cases = std_vectors_megatile::check_fixtures(&mut failures);
    if cases.contains(&0) || megatile_cases.contains(&0) {
        failures.push(format!("a fixture group ran no cases: {cases:?} {megatile_cases:?}"));
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_std_vectors_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "STD_VECTORS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();

    let (mut link_vectors, mut event_vectors) = (Vec::new(), Vec::new());
    let mut slot = world.entity_array_start();
    while slot != world.entity_array_end() {
        let entity: u32 = get_from_memory(slot);
        slot += 4;
        if entity == 0 {
            continue;
        }
        for offset in MIXER_LINK_VECTORS {
            let vector = entity + ENTITY_MIXER + offset;
            let [begin, end]: [u32; 2] = get_from_memory(vector);
            if begin != end && link_vectors.len() < 150 {
                link_vectors.push(vector);
            }
        }
        // The queues are empty between ticks, so it is the reserved records that get copied.
        let [begin, _, capacity]: [u32; 3] = get_from_memory(entity + ENTITY_EVENTS);
        if capacity.wrapping_sub(begin) >= EVENT_SIZE && event_vectors.len() < 150 {
            event_vectors.push(entity + ENTITY_EVENTS);
        }
    }

    let mut links_copied = 0usize;
    for &source in &link_vectors {
        let [begin, end]: [u32; 2] = get_from_memory(source);
        let size = class_of(end - begin);
        prime(size);
        let animations: Vec<u32> = (begin..end).step_by(MIXER_LINK_SIZE as usize).map(get_from_memory::<u32>).filter(|&animation| animation != 0).collect();
        // Vanilla's copy reads through a null animation pointer.
        if animations.len() as u32 != (end - begin) / MIXER_LINK_SIZE {
            continue;
        }
        let counts = || -> Vec<u32> {
            animations.iter().flat_map(|&animation| [get_from_memory(animation + ANIM_STAMP as u32), get_from_memory(animation + ANIM_REFCOUNT as u32)]).collect()
        };
        let stamps: Vec<u32> = animations.iter().map(|&animation| get_from_memory(animation + ANIM_STAMP as u32)).collect();
        compare_poles(&mut failures, &format!("copy links at {source:#x}"), size, |pole| {
            let mut header = Header::new(0, 0, 0);
            let address = header.address();
            copy_links(pole, address, source);
            let mut log = vec![header.shape(), link_fields(&mut header), counts()];
            destroy_links(pole, address);
            log.push(counts());
            log.push(Allocator::dump(size));
            log
        });
        for (&animation, &stamp) in animations.iter().zip(&stamps) {
            save_to_memory(animation + ANIM_STAMP as u32, stamp);
        }
        links_copied += 1;
    }

    let mut events_copied = 0usize;
    for &source in &event_vectors {
        let [first, _, capacity]: [u32; 3] = get_from_memory(source);
        let count = ((capacity - first) / EVENT_SIZE).min(4);
        let last = first + count * EVENT_SIZE;
        prime(class_of(count * EVENT_SIZE));
        compare_poles(&mut failures, &format!("copy events at {source:#x}"), class_of(count * EVENT_SIZE), |pole| events_log(pole, count, first, last));
        events_copied += 1;
    }

    let exhibits = globals().zthabitatmgr().exhibit_array();
    let mut words_copied = 0usize;
    for index in 0..exhibits.len().min(40) {
        let habitat = exhibits.get_ptr(index);
        for offset in HABITAT_WORD_VECTORS {
            let source = habitat + offset;
            let [begin, end]: [u32; 2] = get_from_memory(source);
            let bytes = end - begin;
            if bytes == 0 || bytes > 0x1000 {
                continue;
            }
            let (old, new) = (class_of(bytes), class_of(bytes * 2));
            prime(old);
            prime(new);
            compare_poles_sizes(&mut failures, &format!("copy, insert and erase words at {source:#x}"), &[old, new], |pole| {
                let mut header = Header::new(0, 0, 0);
                let address = header.address();
                word_copy(pole, address, source);
                let mut log = vec![header.shape(), header.elements()];
                let value = Box::new(0xfeed_f00du32);
                let copied: u32 = get_from_memory(address);
                insert_n(pole, false, address, copied + bytes / WORD_SIZE / 2 * WORD_SIZE, &*value as *const u32 as u32, 1);
                log.push(header.shape());
                log.push(header.elements());
                let [grown, grown_end, _] = header.words();
                match pole {
                    Pole::Vanilla => unsafe { ERASE.vanilla()(address as *const c_void, grown as *const u32, (grown + WORD_SIZE) as i32) },
                    Pole::Port => std_vectors::word_erase(address, grown, grown + WORD_SIZE),
                    Pole::Hooked => unsafe { ERASE.hooked()(address as *const c_void, grown as *const u32, (grown + WORD_SIZE) as i32) },
                }
                log.push(vec![grown_end - header.words()[1]]);
                log.push(header.elements());
                Release::Free4.run(pole, address, 0);
                log.push(Allocator::dump(old));
                log.push(Allocator::dump(new));
                log
            });
            words_copied += 1;
        }
    }

    let [bytes_copied, slots_copied, records_copied, columns_copied, grid_columns_copied] = check_live_elements(&mut failures);
    let category_maps_copied = std_vectors_megatile::check_live(&mut failures);
    let megatiles_inserted = std_vectors_megatile::check_live_inserts(&mut failures);
    let megatile_columns_inserted = std_vectors_megatile::check_live_column_inserts(&mut failures);
    for (label, copied) in [
        ("megatile category map", category_maps_copied),
        ("megatile", megatiles_inserted),
        ("megatile grid column", megatile_columns_inserted),
        ("mixer link", links_copied),
        ("event", events_copied),
        ("habitat word", words_copied),
        ("entity byte", bytes_copied),
        ("building slot", slots_copied),
        ("tank wall draw record", records_copied),
        ("habitat cell", columns_copied),
        ("habitat cell column", grid_columns_copied),
        ("building colour list", check_live_color_lists(&mut failures)),
    ] {
        if copied == 0 {
            failures.push(format!("the live zoo has no {label} vector to copy"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `STD_VECTORS_COPY4_UNCHECKED_LIVE`: compares `msvc_std::copy4_unchecked` (`0x00404a81`) across `.vanilla()`, the
/// Rust port (`std_vectors::copy_words`) and `.hooked()`, checking empty, reversed, single, multi-word and overlapping
/// forward-shift ranges plus the returned destination-end pointer.
pub(crate) fn run_std_vectors_copy4_unchecked_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let cases: [(&str, usize, usize, usize); 6] = [
        ("empty", 2, 2, 0),
        ("reversed", 5, 2, 1),
        ("one", 1, 2, 6),
        ("seven", 0, 7, 1),
        ("overlap_left", 3, 8, 1),
        ("same_place", 2, 6, 2),
    ];

    for (label, first_idx, last_idx, dst_idx) in cases {
        let run_pole = |pole: Pole| -> (usize, Vec<u32>) {
            let mut buf: Vec<u32> = (0..12u32).map(|i| 0x1000_0000 + i * 0x111).collect();
            let base = buf.as_mut_ptr() as u32;
            let first = base + first_idx as u32 * 4;
            let last = base + last_idx as u32 * 4;
            let dst = base + dst_idx as u32 * 4;
            let ret = match pole {
                Pole::Vanilla => unsafe { std_vectors::COPY4_UNCHECKED.vanilla()(first as i32, last as i32, dst as *const u32) as u32 },
                Pole::Port => std_vectors::copy_words(first, last, dst),
                Pole::Hooked => unsafe { std_vectors::COPY4_UNCHECKED.hooked()(first as i32, last as i32, dst as *const u32) as u32 },
            };
            let ret_offset = ret.wrapping_sub(base) as usize;
            (ret_offset, buf)
        };
        let van = run_pole(Pole::Vanilla);
        let port = run_pole(Pole::Port);
        let hooked = run_pole(Pole::Hooked);
        if port != van {
            failures.push(format!("{label}: port {port:?} != vanilla {van:?}"));
        }
        if hooked != van {
            failures.push(format!("{label}: hooked {hooked:?} != vanilla {van:?}"));
        }
    }

    finish_test("STD_VECTORS_COPY4_UNCHECKED_LIVE", failures, failure_log)
}

/// `STD_VECTORS_COPY4_MEMMOVE_LIVE`: compares `standalone::COPY4_MEMMOVE` (`0x00409ca6`) across `.vanilla()`,
/// `std_vectors::copy_words_memmove` and `.hooked()`, including left- and right-overlapping ranges.
pub(crate) fn run_std_vectors_copy4_memmove_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let cases: [(&str, usize, usize, usize); 7] = [
        ("empty", 3, 3, 1),
        ("one", 1, 2, 7),
        ("seven", 0, 7, 4),
        ("overlap_left", 4, 9, 2),
        ("overlap_right", 2, 7, 4),
        ("same_place", 3, 8, 3),
        ("disjoint_end", 0, 4, 8),
    ];

    for (label, first_idx, last_idx, dst_idx) in cases {
        let run_pole = |pole: Pole| -> (usize, Vec<u32>) {
            let mut buf: Vec<u32> = (0..12u32).map(|i| 0x2000_0000 + i * 0x135).collect();
            let base = buf.as_mut_ptr() as u32;
            let first = base + first_idx as u32 * 4;
            let last = base + last_idx as u32 * 4;
            let dst = base + dst_idx as u32 * 4;
            let ret = match pole {
                Pole::Vanilla => unsafe { COPY4_MEMMOVE.vanilla()(first as *const u32, last as i32, dst as *const u32) as u32 },
                Pole::Port => std_vectors::copy_words_memmove(first, last, dst),
                Pole::Hooked => unsafe { COPY4_MEMMOVE.hooked()(first as *const u32, last as i32, dst as *const u32) as u32 },
            };
            (ret.wrapping_sub(base) as usize, buf)
        };
        let van = run_pole(Pole::Vanilla);
        let port = run_pole(Pole::Port);
        let hooked = run_pole(Pole::Hooked);
        if port != van {
            failures.push(format!("{label}: port {port:?} != vanilla {van:?}"));
        }
        if hooked != van {
            failures.push(format!("{label}: hooked {hooked:?} != vanilla {van:?}"));
        }
    }

    finish_test("STD_VECTORS_COPY4_MEMMOVE_LIVE", failures, failure_log)
}

/// `STD_VECTORS_WORD_ASSIGN_LIVE`: compares `vector<int>::operator=` (`0x004d3cab`) across `.vanilla()`,
/// `std_vectors::word_column_assign` and `.hooked()`, covering self-assign, shrink, grow-in-capacity, and
/// reallocating (both pooled and heap-sized) paths.
pub(crate) fn run_std_vectors_word_assign_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let cases: [(&str, u32, u32, u32, bool); 9] = [
        ("self_assign", 3, 4, 3, true),
        ("shrink_in_cap", 5, 6, 2, false),
        ("equal_in_cap", 4, 6, 4, false),
        ("grow_in_cap", 2, 6, 5, false),
        ("empty_src", 3, 4, 0, false),
        ("empty_dst_small", 0, 0, 3, false),
        ("realloc_pooled", 2, 2, 5, false),
        ("realloc_to_heap", 2, 3, 40, false),
        ("realloc_from_heap", 35, 35, 50, false),
    ];

    let build_vec = |len: u32, cap: u32, seed: u32| -> Header {
        let begin = allocate(cap * WORD_SIZE);
        for i in 0..len {
            save_to_memory(begin + i * WORD_SIZE, seed + i * 17);
        }
        Header::new(begin, begin + len * WORD_SIZE, begin + cap * WORD_SIZE)
    };

    for (label, dst_len, dst_cap, src_len, is_self) in cases {
        let sizes = [
            class_of(dst_cap * WORD_SIZE),
            class_of(src_len * WORD_SIZE),
        ];
        sizes.iter().for_each(|&s| prime(s));
        compare_poles_sizes(&mut failures, label, &sizes, |pole| {
            let mut dst = build_vec(dst_len, dst_cap, 0x100);
            let mut src = if is_self { Header::new(0, 0, 0) } else { build_vec(src_len, src_len, 0x500) };
            let src_addr = if is_self { dst.address() } else { src.address() };
            let ret = match pole {
                Pole::Vanilla => unsafe { WORD_VECTOR_ASSIGN.vanilla()(dst.address() as *const i32, src_addr as *const i32) as u32 },
                Pole::Port => {
                    std_vectors::word_column_assign(dst.address(), src_addr);
                    dst.address()
                }
                Pole::Hooked => unsafe {
                    WORD_VECTOR_ASSIGN.hooked()(dst.address() as *const i32, src_addr as *const i32) as u32
                },
            };
            let [begin, end, cap_end] = dst.words();
            let len = end.wrapping_sub(begin) / WORD_SIZE;
            let cap = cap_end.wrapping_sub(begin) / WORD_SIZE;
            let elems: Vec<u32> = (0..len).map(|i| get_from_memory(begin + i * WORD_SIZE)).collect();
            let mut log = vec![vec![(ret == dst.address()) as u32, len, cap], elems];
            for &s in &sizes {
                if s <= POOLED_LIMIT {
                    log.push(Allocator::dump(s));
                }
            }
            dst.release();
            if !is_self {
                src.release();
            }
            log
        });
    }

    finish_test("STD_VECTORS_WORD_ASSIGN_LIVE", failures, failure_log)
}

fn write_slot_type(address: u32, seed: u32, entrances_n: u32, users_n: u32, draw_n: u32, extra_lens: [u32; 4]) {
    // +0x00..+0x0c: position (3 words)
    for i in 0..3u32 {
        save_to_memory(address + i * 4, seed.wrapping_mul(10) + i);
    }
    // +0x0c..+0x18: entrances (vector<BFPos>, 12 bytes)
    let ent_begin = allocate(entrances_n * INT3_SIZE);
    for i in 0..(entrances_n * 3) {
        save_to_memory(ent_begin + i * 4, seed.wrapping_mul(100) + i);
    }
    save_to_memory(address + 0x0c, ent_begin);
    save_to_memory(address + 0x10, ent_begin + entrances_n * INT3_SIZE);
    save_to_memory(address + 0x14, ent_begin + entrances_n * INT3_SIZE);
    // +0x18..+0x24: user_type_ids (vector<uint>, 4 bytes)
    let usr_begin = allocate(users_n * WORD_SIZE);
    for i in 0..users_n {
        save_to_memory(usr_begin + i * 4, seed.wrapping_mul(200) + i);
    }
    save_to_memory(address + 0x18, usr_begin);
    save_to_memory(address + 0x1c, usr_begin + users_n * WORD_SIZE);
    save_to_memory(address + 0x20, usr_begin + users_n * WORD_SIZE);
    // +0x24..+0x44: 8 scalar words
    for i in 0..8u32 {
        save_to_memory(address + 0x24 + i * 4, seed.wrapping_mul(300) + i);
    }
    // +0x44..+0x4a: 6 bool flags
    for i in 0..6u32 {
        save_to_memory(address + 0x44 + i, ((seed + i) & 1) as u8);
    }
    // +0x4c..+0x58: draw_positions (vector<BFPos>, 12 bytes)
    let drw_begin = allocate(draw_n * INT3_SIZE);
    for i in 0..(draw_n * 3) {
        save_to_memory(drw_begin + i * 4, seed.wrapping_mul(400) + i);
    }
    save_to_memory(address + 0x4c, drw_begin);
    save_to_memory(address + 0x50, drw_begin + draw_n * INT3_SIZE);
    save_to_memory(address + 0x54, drw_begin + draw_n * INT3_SIZE);
    // +0x58..+0x88: 4 vector<int>s
    for (k, &len) in extra_lens.iter().enumerate() {
        let off = 0x58 + (k as u32) * 0x0c;
        let b = allocate(len * WORD_SIZE);
        for i in 0..len {
            save_to_memory(b + i * 4, seed.wrapping_mul(500 + k as u32) + i);
        }
        save_to_memory(address + off, b);
        save_to_memory(address + off + 4, b + len * WORD_SIZE);
        save_to_memory(address + off + 8, b + len * WORD_SIZE);
    }
}

fn slot_type_snapshot(address: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for off in [0x0, 0x4, 0x8] {
        out.push(get_from_memory::<u32>(address + off));
    }
    // entrances (12-byte elements)
    let ent_b: u32 = get_from_memory(address + 0x0c);
    let ent_e: u32 = get_from_memory(address + 0x10);
    let ent_c: u32 = get_from_memory(address + 0x14);
    let ent_n = ent_e.wrapping_sub(ent_b) / INT3_SIZE;
    out.push(ent_n);
    out.push(ent_c.wrapping_sub(ent_b) / INT3_SIZE);
    for i in 0..(ent_n * 3) {
        out.push(get_from_memory(ent_b + i * 4));
    }
    // user_type_ids (4-byte elements)
    let usr_b: u32 = get_from_memory(address + 0x18);
    let usr_e: u32 = get_from_memory(address + 0x1c);
    let usr_c: u32 = get_from_memory(address + 0x20);
    let usr_n = usr_e.wrapping_sub(usr_b) / WORD_SIZE;
    out.push(usr_n);
    out.push(usr_c.wrapping_sub(usr_b) / WORD_SIZE);
    for i in 0..usr_n {
        out.push(get_from_memory(usr_b + i * 4));
    }
    // 8 scalar words + 6 bool flags (ignoring +0x4a..+0x4c padding)
    for off in (0x24..0x44).step_by(4) {
        out.push(get_from_memory::<u32>(address + off));
    }
    for off in 0x44..0x4a {
        out.push(get_from_memory::<u8>(address + off) as u32);
    }
    // draw_positions (12-byte elements)
    let drw_b: u32 = get_from_memory(address + 0x4c);
    let drw_e: u32 = get_from_memory(address + 0x50);
    let drw_c: u32 = get_from_memory(address + 0x54);
    let drw_n = drw_e.wrapping_sub(drw_b) / INT3_SIZE;
    out.push(drw_n);
    out.push(drw_c.wrapping_sub(drw_b) / INT3_SIZE);
    for i in 0..(drw_n * 3) {
        out.push(get_from_memory(drw_b + i * 4));
    }
    // 4 vector<int>s
    for off in [0x58u32, 0x64, 0x70, 0x7c] {
        let b: u32 = get_from_memory(address + off);
        let e: u32 = get_from_memory(address + off + 4);
        let c: u32 = get_from_memory(address + off + 8);
        let n = e.wrapping_sub(b) / WORD_SIZE;
        out.push(n);
        out.push(c.wrapping_sub(b) / WORD_SIZE);
        for i in 0..n {
            out.push(get_from_memory(b + i * 4));
        }
    }
    out
}

fn release_slot_types(header: &mut Header) {
    let [begin, end, _] = header.words();
    let mut cursor = begin;
    while cursor != end {
        std_vectors::slot_type_destroy(cursor);
        cursor = cursor.wrapping_add(SLOT_TYPE_SIZE);
    }
    header.release();
}

/// `STD_VECTORS_SLOT_TYPE_INSERT_N_LIVE`: compares `msvc_std::vector_slottype::insert_n` (`0x0045efc6`, including
/// `ZTBuildingType::SlotType` copy constructor `0x0045f0b7`) across `.vanilla()`, `std_vectors::slot_type_insert_n`
/// and `.hooked()`.
pub(crate) fn run_std_vectors_slot_type_insert_n_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let child_sizes = [
        class_of(WORD_SIZE),
        class_of(2 * WORD_SIZE),
        class_of(3 * WORD_SIZE),
        class_of(INT3_SIZE),
        class_of(2 * INT3_SIZE),
    ];
    child_sizes.iter().for_each(|&s| prime(s));

    for length in [0u32, 1, 2] {
        for count in [0u32, 1, 2] {
            if length == 0 && count == 0 {
                continue;
            }
            let mut indices = vec![0, length / 2, length];
            indices.dedup();
            for index in indices {
                for alias_elem in [false, true] {
                    if alias_elem && length == 0 {
                        continue;
                    }
                    let label = format!("insert {count} slot_types into {length} at {index} (alias={alias_elem})");
                    compare_poles_sizes(&mut failures, &label, &child_sizes, |pole| {
                        let begin = allocate(length * SLOT_TYPE_SIZE);
                        for i in 0..length {
                            write_slot_type(
                                begin + i * SLOT_TYPE_SIZE,
                                10 + i,
                                (i + 1) % 3,
                                (i + 2) % 4,
                                i % 3,
                                [i % 3, (i + 1) % 3, (i + 2) % 3, 0],
                            );
                        }
                        let end = begin + length * SLOT_TYPE_SIZE;
                        let mut header = Header::new(begin, end, end);
                        let mut value_buf = Box::new([0u32; (SLOT_TYPE_SIZE / 4) as usize]);
                        let value_ptr = if alias_elem {
                            begin + (length - 1) * SLOT_TYPE_SIZE
                        } else {
                            write_slot_type(value_buf.as_mut_ptr() as u32, 77, 2, 3, 1, [1, 0, 2, 3]);
                            value_buf.as_mut_ptr() as u32
                        };
                        let position = begin + index * SLOT_TYPE_SIZE;
                        match pole {
                            Pole::Vanilla => with_ports_off(&["std_vectors"], || unsafe {
                                SLOT_TYPE_INSERT_N.vanilla()(
                                    header.address() as *const u32,
                                    position as *const u32,
                                    value_ptr as *const u32,
                                    count,
                                );
                            }),
                            Pole::Port => std_vectors::slot_type_insert_n(header.address(), position, value_ptr, count),
                            Pole::Hooked => unsafe {
                                SLOT_TYPE_INSERT_N.hooked()(
                                    header.address() as *const u32,
                                    position as *const u32,
                                    value_ptr as *const u32,
                                    count,
                                );
                            },
                        }
                        let [new_begin, new_end, new_cap] = header.words();
                        let new_len = new_end.wrapping_sub(new_begin) / SLOT_TYPE_SIZE;
                        let cap_elems = new_cap.wrapping_sub(new_begin) / SLOT_TYPE_SIZE;
                        let mut log = vec![vec![new_len, cap_elems]];
                        for i in 0..new_len {
                            log.push(slot_type_snapshot(new_begin + i * SLOT_TYPE_SIZE));
                        }
                        for &s in &child_sizes {
                            log.push(Allocator::dump(s));
                        }
                        if !alias_elem {
                            std_vectors::slot_type_destroy(value_buf.as_mut_ptr() as u32);
                        }
                        release_slot_types(&mut header);
                        log
                    });
                }
            }
        }
    }

    finish_test("STD_VECTORS_SLOT_TYPE_INSERT_N_LIVE", failures, failure_log)
}

/// `STD_VECTORS_SLOT_TYPE_RESIZE_LIVE`: compares `msvc_std::vector_slottype::resize` (`0x004c166b`, covering the six
/// `0x00614*` private helpers) across `.vanilla()` (with `std_vectors` callees disabled), `std_vectors::slot_type_resize`,
/// and `.hooked()`.
pub(crate) fn run_std_vectors_slot_type_resize_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let child_sizes = [
        class_of(WORD_SIZE),
        class_of(2 * WORD_SIZE),
        class_of(3 * WORD_SIZE),
        class_of(INT3_SIZE),
        class_of(2 * INT3_SIZE),
    ];
    child_sizes.iter().for_each(|&s| prime(s));

    // (initial_len, initial_cap, new_len, alias_elem)
    let cases: &[(u32, u32, u32, bool)] = &[
        (0, 0, 0, false),
        (0, 0, 2, false),
        (2, 2, 2, false),
        (3, 3, 1, false),
        (2, 3, 0, false),
        (1, 3, 3, false),
        (1, 3, 3, true),
        (1, 1, 3, false),
        (1, 1, 3, true),
    ];

    for &(init_len, init_cap, new_len, alias_elem) in cases {
        let label = format!("resize slot_type {init_len}/{init_cap} -> {new_len} (alias={alias_elem})");
        compare_poles_sizes(&mut failures, &label, &child_sizes, |pole| {
            let begin = allocate(init_cap * SLOT_TYPE_SIZE);
            for i in 0..init_len {
                write_slot_type(
                    begin + i * SLOT_TYPE_SIZE,
                    20 + i,
                    (i + 1) % 3,
                    (i + 2) % 4,
                    i % 3,
                    [i % 3, (i + 1) % 3, (i + 2) % 3, 0],
                );
            }
            let end = begin + init_len * SLOT_TYPE_SIZE;
            let cap_end = begin + init_cap * SLOT_TYPE_SIZE;
            let mut header = Header::new(begin, end, cap_end);
            let mut value_buf = Box::new([0u32; (SLOT_TYPE_SIZE / 4) as usize]);
            let value_ptr = if alias_elem {
                begin + (init_len - 1) * SLOT_TYPE_SIZE
            } else {
                write_slot_type(value_buf.as_mut_ptr() as u32, 91, 2, 3, 1, [1, 0, 2, 3]);
                value_buf.as_mut_ptr() as u32
            };
            match pole {
                Pole::Vanilla => with_ports_off(&["std_vectors"], || unsafe {
                    SLOT_TYPE_RESIZE.vanilla()(header.address() as *const u32, new_len, value_ptr as *const u32);
                }),
                Pole::Port => std_vectors::slot_type_resize(header.address(), new_len, value_ptr),
                Pole::Hooked => unsafe {
                    SLOT_TYPE_RESIZE.hooked()(header.address() as *const u32, new_len, value_ptr as *const u32);
                },
            }
            let [new_begin, new_end, new_cap] = header.words();
            let got_len = new_end.wrapping_sub(new_begin) / SLOT_TYPE_SIZE;
            let cap_elems = new_cap.wrapping_sub(new_begin) / SLOT_TYPE_SIZE;
            let mut log = vec![vec![got_len, cap_elems]];
            for i in 0..got_len {
                log.push(slot_type_snapshot(new_begin + i * SLOT_TYPE_SIZE));
            }
            for &s in &child_sizes {
                log.push(Allocator::dump(s));
            }
            if !alias_elem {
                std_vectors::slot_type_destroy(value_buf.as_mut_ptr() as u32);
            }
            release_slot_types(&mut header);
            log
        });
    }

    finish_test("STD_VECTORS_SLOT_TYPE_RESIZE_LIVE", failures, failure_log)
}

/// `STD_VECTORS_POD_INIT_LIVE`: compares `.vanilla()`, `std_vectors::vector_pod_init`, and `.hooked()` on
/// `msvc_std::vector_pod<>::init` (`0x00401070`), checking both the zeroed `{begin, end, capacity}` words and the
/// returned `this` pointer in `EAX`.
pub(crate) fn run_std_vectors_pod_init_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    for &(seed0, seed1, seed2, alloc_arg) in &[
        (0x1111_2222u32, 0x3333_4444u32, 0x5555_6666u32, 0u32),
        (0xffff_ffffu32, 0xdead_beefu32, 0x0000_0001u32, 0x1234_5678u32),
        (0u32, 0u32, 0u32, 1u32),
    ] {
        let label = format!("vector_pod::init({seed0:#x}, {seed1:#x}, {seed2:#x}, {alloc_arg:#x})");
        compare_poles(&mut failures, &label, WORD_SIZE, |pole| {
            let mut header = Header::new(seed0, seed1, seed2);
            let addr = header.address();
            let ret = match pole {
                Pole::Vanilla => unsafe { std_vectors::VECTOR_POD_INIT.vanilla()(addr as *const c_void, alloc_arg) as u32 },
                Pole::Port => {
                    std_vectors::vector_pod_init(addr);
                    addr
                }
                Pole::Hooked => unsafe { std_vectors::VECTOR_POD_INIT.hooked()(addr as *const c_void, alloc_arg) as u32 },
            };
            vec![vec![u32::from(ret == addr), header.words()[0], header.words()[1], header.words()[2]]]
        });
    }
    finish_test("STD_VECTORS_POD_INIT_LIVE", failures, failure_log)
}

/// `STD_VECTORS_STAGE26_LIVE`: compares `vector<string>::~vector` (`0x00402466`), `vector<GXMixerLink>::push_back`
/// (`0x0040dfe1`), `vector<ZTBuildingType::SlotType>::free_buffer` (`0x005049b7`), and
/// `ZTBuildingType::SlotType::scalar_deleting_destructor` (`0x005049f6`) across `.vanilla()`, the Rust port, and
/// `.hooked()`.
pub(crate) fn run_std_vectors_stage26_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{
        msvc_std_vectorbasic_string::DESTRUCTOR_0X402466 as STRINGS_DESTROY,
        msvc_std_vectorgxmixerlink::PUSH_BACK_0X40DFE1 as MIXER_LINKS_PUSH_BACK,
        standalone::OPERATOR_NEW,
        vectorztbuildingtype_slottype::FREE_BUFFER_0X5049B7 as FREE_SLOT_TYPES,
        ztbuildingtype::SLOT_TYPE_SCALAR_DELETING_DESTRUCTOR_0X5049F6 as SLOT_TYPE_DELETING_DESTROY,
    };
    use crate::reimplementation_tests::harness::with_ports_off;
    use crate::std_vectors::STRING_SIZE;

    let mut failures = Vec::new();

    // 1. vector<string>::~vector (0x00402466)
    let str_sizes = [class_of(8), class_of(16), class_of(STRING_SIZE), class_of(3 * STRING_SIZE)];
    str_sizes.iter().for_each(|&s| prime(s));
    let long_str = vec![b'z'; 160];
    let str_cases: [(&str, u32, &[&[u8]]); 4] = [
        ("strings_dtor_null", 0, &[]),
        ("strings_dtor_empty_cap2", 2, &[]),
        ("strings_dtor_one", 1, &[b"hello"]),
        ("strings_dtor_three_mixed", 3, &[b"", b"short_name", long_str.as_slice()]),
    ];
    for &(label, cap, elems) in &str_cases {
        compare_poles_sizes(&mut failures, label, &str_sizes, |pole| {
            let begin = allocate(cap * STRING_SIZE);
            for (i, &bytes) in elems.iter().enumerate() {
                let first = bytes.as_ptr() as u32;
                crate::vanilla_string::construct_range(
                    begin + (i as u32) * STRING_SIZE,
                    first,
                    first.wrapping_add(bytes.len() as u32),
                );
            }
            let end = begin + (elems.len() as u32) * STRING_SIZE;
            let cap_end = begin + cap * STRING_SIZE;
            let mut header = Header::new(begin, end, cap_end);
            match pole {
                Pole::Vanilla => with_ports_off(&["std_containers", "std_vectors"], || unsafe {
                    STRINGS_DESTROY.vanilla()(header.address() as *const u32);
                }),
                Pole::Port => std_vectors::strings_destroy(header.address()),
                Pole::Hooked => unsafe { STRINGS_DESTROY.hooked()(header.address() as *const u32) },
            }
            str_sizes.iter().map(|&s| Allocator::dump(s)).collect()
        });
    }

    // 2. vector<GXMixerLink>::push_back (0x0040dfe1): empty->1, spare capacity, and doubling reallocations.
    let link_sizes = [class_of(MIXER_LINK_SIZE), class_of(2 * MIXER_LINK_SIZE), class_of(4 * MIXER_LINK_SIZE)];
    link_sizes.iter().for_each(|&s| prime(s));
    for &(label, init_len, init_cap) in &[
        ("links_push_empty", 0u32, 0u32),
        ("links_push_spare", 1, 3),
        ("links_push_grow_1_to_2", 1, 1),
        ("links_push_grow_2_to_4", 2, 2),
        ("links_push_grow_4_to_8", 4, 4),
    ] {
        compare_poles_sizes(&mut failures, label, &link_sizes, |pole| {
            let mut fake_mixers = [Box::new([0u32; 10]), Box::new([0u32; 10])];
            fake_mixers[0][8] = 10; // +0x20 refcount
            fake_mixers[1][8] = 20;
            let m0 = fake_mixers[0].as_mut_ptr() as u32;
            let m1 = fake_mixers[1].as_mut_ptr() as u32;
            let begin = allocate(init_cap * MIXER_LINK_SIZE);
            for i in 0..init_len {
                let link_src = [m0, 100 + i, 1u32];
                std_vectors::mixer_link_copy(begin + i * MIXER_LINK_SIZE, link_src.as_ptr() as u32);
            }
            let mut header = Header::new(begin, begin + init_len * MIXER_LINK_SIZE, begin + init_cap * MIXER_LINK_SIZE);
            let new_link = [m1, 777u32, 1u32];
            match pole {
                Pole::Vanilla => with_ports_off(&["std_vectors"], || unsafe {
                    MIXER_LINKS_PUSH_BACK.vanilla()(header.address() as *const u32, new_link.as_ptr() as *const i32);
                }),
                Pole::Port => std_vectors::mixer_links_push_back(header.address(), new_link.as_ptr() as u32),
                Pole::Hooked => unsafe {
                    MIXER_LINKS_PUSH_BACK.hooked()(header.address() as *const u32, new_link.as_ptr() as *const i32);
                },
            }
            let [nb, ne, nc] = header.words();
            let got_len = ne.wrapping_sub(nb) / MIXER_LINK_SIZE;
            let got_cap = nc.wrapping_sub(nb) / MIXER_LINK_SIZE;
            let mut elems = Vec::new();
            for i in 0..got_len {
                let p = nb + i * MIXER_LINK_SIZE;
                let ptr: u32 = get_from_memory(p);
                let which = if ptr == m0 { 1 } else if ptr == m1 { 2 } else { 0 };
                elems.push(which);
                elems.push(get_from_memory::<u32>(p + 4));
                elems.push(u32::from(get_from_memory::<u8>(p + 8)));
            }
            let refs = vec![fake_mixers[0][8], fake_mixers[1][8], fake_mixers[0][7], fake_mixers[1][7]];
            std_vectors::mixer_links_destroy(header.address());
            let mut log = vec![vec![got_len, got_cap], elems, refs];
            for &s in &link_sizes {
                log.push(Allocator::dump(s));
            }
            log
        });
    }

    // 3. vector<ZTBuildingType::SlotType>::free_buffer (0x005049b7)
    for cap in [0u32, 1, 3] {
        let observed = std::cell::RefCell::new(Vec::new());
        compare_poles(&mut failures, &format!("free_slot_types cap={cap}"), WORD_SIZE, |pole| {
            let begin = allocate(cap * SLOT_TYPE_SIZE);
            let mut header = Header::new(begin, begin, begin + cap * SLOT_TYPE_SIZE);
            let captured = crate::reimplementation_tests::delete_recorder::capture(|| match pole {
                Pole::Vanilla => unsafe { FREE_SLOT_TYPES.vanilla()(header.address() as *const u32) },
                Pole::Port => std_vectors::free_buffer(header.address(), SLOT_TYPE_SIZE),
                Pole::Hooked => unsafe { FREE_SLOT_TYPES.hooked()(header.address() as *const u32) },
            });
            let (installed, freed_buf, delete_count) = match captured {
                Some(((), deleted)) => (true, begin != 0 && deleted.contains(&begin), deleted.len() as u32),
                None => (false, false, u32::MAX),
            };
            observed.borrow_mut().push((pole, installed, freed_buf, delete_count));
            vec![vec![u32::from(header.words()[0] == begin), u32::from(installed), u32::from(freed_buf), delete_count]]
        });
        let expect_free = cap > 0;
        for (pole, installed, freed_buf, delete_count) in observed.into_inner() {
            if !installed {
                failures.push(format!("free_slot_types cap={cap} ({pole:?}): operator_delete recorder could not be installed"));
            } else if freed_buf != expect_free || delete_count != u32::from(expect_free) {
                failures.push(format!(
                    "free_slot_types cap={cap} ({pole:?}): expected freed_buf={expect_free} count={}, got freed_buf={freed_buf} count={delete_count}",
                    u32::from(expect_free)
                ));
            }
        }
    }

    // 4. ZTBuildingType::SlotType scalar deleting destructor (0x005049f6)
    let child_sizes = [
        class_of(WORD_SIZE),
        class_of(2 * WORD_SIZE),
        class_of(3 * WORD_SIZE),
        class_of(INT3_SIZE),
        class_of(2 * INT3_SIZE),
    ];
    child_sizes.iter().for_each(|&s| prime(s));
    for flags in [0u8, 1u8] {
        for populated in [false, true] {
            let label = format!("slot_type_deleting_dtor flags={flags} populated={populated}");
            let observed = std::cell::RefCell::new(Vec::new());
            compare_poles_sizes(&mut failures, &label, &child_sizes, |pole| {
                let mut boxed = if flags == 0 { Some(Box::new([0u32; (SLOT_TYPE_SIZE / 4) as usize])) } else { None };
                let addr = if let Some(b) = boxed.as_mut() {
                    b.as_mut_ptr() as u32
                } else {
                    let p = unsafe { OPERATOR_NEW.original()(SLOT_TYPE_SIZE) } as u32;
                    unsafe { std::ptr::write_bytes(p as *mut u8, 0, SLOT_TYPE_SIZE as usize) };
                    p
                };
                if populated {
                    write_slot_type(addr, 42, 2, 3, 1, [1, 2, 0, 3]);
                }
                let captured = crate::reimplementation_tests::delete_recorder::capture(|| match pole {
                    Pole::Vanilla => with_ports_off(&["std_vectors"], || unsafe {
                        SLOT_TYPE_DELETING_DESTROY.vanilla()(addr as *const u32, flags)
                    }),
                    Pole::Port => std_vectors::slot_type_deleting_destroy(addr, flags),
                    Pole::Hooked => unsafe { SLOT_TYPE_DELETING_DESTROY.hooked()(addr as *const u32, flags) },
                });
                let (ret, installed, freed_self, delete_count) = match captured {
                    Some((ret, deleted)) => (ret, true, deleted.contains(&addr), deleted.len() as u32),
                    None => (0, false, false, u32::MAX),
                };
                observed.borrow_mut().push((pole, installed, freed_self, delete_count));
                let mut log = vec![vec![u32::from(ret == addr), u32::from(installed), u32::from(freed_self), delete_count]];
                for &s in &child_sizes {
                    log.push(Allocator::dump(s));
                }
                log
            });
            let expect_free = flags & 1 != 0;
            for (pole, installed, freed_self, delete_count) in observed.into_inner() {
                if !installed {
                    failures.push(format!("{label} ({pole:?}): operator_delete recorder could not be installed"));
                } else if freed_self != expect_free {
                    failures.push(format!("{label} ({pole:?}): expected freed_self={expect_free}, got {freed_self} (deletes={delete_count})"));
                }
            }
        }
    }

    finish_test("STD_VECTORS_STAGE26_LIVE", failures, failure_log)
}
