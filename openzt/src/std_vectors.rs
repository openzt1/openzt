//! The MSVC `std::vector<T>` operations vanilla shares across its classes, ported so ported code and vanilla's own
//! callers share one Rust implementation. A vector is its `begin`, `end` and capacity-end words.
//!
//! - buffer release by element size: `vector<T>` of 3 bytes `0x004f25a5`, 4 bytes `0x004012e8` / `0x004f255f`, 12 bytes
//!   `0x00402970`, 16 bytes `0x0041218b` (takes the buffer and its capacity), 28 bytes `0x0041debf`, 40 bytes `0x0058e81a`
//! - 4-byte elements: copy constructor `0x0040b160`, constructors reserving `n` elements `0x00405270` (4 bytes) and
//!   `0x004162f6` (12 bytes), the reallocating `insert(position, n, value)` `0x004052d7` / `0x00402119`, `erase` `0x00401f6e`
//! - `vector<GXMixerLink>` (12 bytes): element copy `0x0040ddd5`, copy constructor `0x004a047e`, placement copy
//!   `0x00612956`, destructor `0x00411c0f`, the reallocating insert `0x0040e6c1` and the assignment `GXMixer` inlines
//!   (its allocate-and-copy `0x0040e5cc`, `copy` `0x004016d4` / `0x00410bb7`, uninitialised copy `0x0040e1a6`, element
//!   assignment `0x00401718` and element destructors `0x00404f42` / `0x00422b05`)
//! - `vector<BFEvent>` (28 bytes): allocate-and-copy `0x00602c8b`
//! - a 20-byte element with a buffer of its own: destructor `0x00500eb1`, vector buffer release `0x0040dce2`
//! - `insert(position, n, value)` filling spare capacity or reallocating: 1-byte `0x004128c5`, 4-byte `0x0040e344` /
//!   `0x004bbea9`
//! - `resize(n, value)` of `vector<int>` `0x004bb471`, `vector<uchar>` `0x004c200c` (its byte copy `0x00404c2d` is
//!   inlined) and `vector<int[3]>` `0x004c16bb`
//! - `vector<vector<int>>` (12 bytes): `resize` `0x004bb4cd`, with its reallocating insert `0x004bf704`, the element
//!   assignment `0x004d3cab` and the fill, construct and copy helpers `0x0058f31f`, `0x005fe710`, `0x005fe7ab` and
//!   `0x005fe8f2` inlined here
//! - `vector` of 3-byte elements: the reallocating `insert(position, n, value)` `0x004c1ed6`
//! - `vector<vector<byte[3]>>` (12 bytes), a building type's colour lists: `resize` `0x004c1d0c`, with its reallocating
//!   insert `0x0045f3bc`, the column copy constructors `0x0045f7b3` / `0x00614864`, the reserving constructor
//!   `0x004c1e8e`, the column release `0x0058f4d4` / `0x00476710`, the uninitialised fill and copy loops `0x0058f457` /
//!   `0x00615095`, `copy_backward` `0x00614918`, the element copy `0x00614b22` and the column assignment `0x00614b3b`
//! - `vector<ZTTankWallDrawRecord>` (16 bytes): element copy `0x0044ad3b`, `push_back` `0x0044af96`
//! - `vector<BFTerrainImage::ImageWithOffset>` (12 bytes): `erase` `0x004aee25`, `push_back` `0x004af7af` and its
//!   reallocating insert `0x0043244f` (with its outlined fill loop `0x005c98ba`). Only `setAuxImage`'s own calls are
//!   ported, so these have no detour
//! - `vector<ZTBuilding::Slot>` (36 bytes): element copy constructor `0x00451fb3`, reallocating insert `0x004513c7`
//! - `vector<ZTHabitatCell>` (40 bytes): `resize` `0x004c85da`, with its reallocating insert `0x004c8c76` and placement
//!   copy `0x0060559c`
//! - `vector<vector<ZTHabitatCell>>` (12 bytes), the habitat grid: `resize` `0x0058e7da`, with its reallocating insert
//!   `0x004c8d9b`, the column copy constructor `0x004c8e92`, the reserving constructor `0x00604d54`, the column release
//!   `0x00504aec` / `0x0057e4c8` and the uninitialised copy and fill loops `0x00605abc` / `0x006059d3`
//! - the 4-byte copy constructor `0x0040190a`, placement copy `0x004010b6` and range copy `0x00404a04`
//! - `vector<bool>` (`{start word, start bit, finish word, finish bit, end word}`): `insert(position, n, value)`
//!   `0x004c5e75` / `0x004c5bec`, `erase` `0x0060c7f5`, `begin` `0x004c5acf` and the iterator's `operator+=` `0x004a9711`
//! - `vector<ZTMegatile>` (20 bytes, a `map<int,float>` at `+0x4`): element destructor `0x0047cda7`, `copy`
//!   `0x0047cdfe`, uninitialised copy `0x00609688`, range destroy `0x0047ce5b`, and the outer
//!   `vector<vector<ZTMegatile>>::erase` `0x0047cea0`
//! - `vector<ZTMegatile>`: `insert(position, n, value)` `0x004c8489`, its reallocating half `0x004c8962`, the element
//!   copy constructor `0x004c8a5a` and assignment `0x00608d26`
//! - `vector<int>`: a second copy constructor `0x004ab1ae`
//! - `vector<string>` (12 bytes): the reallocating `insert(position, n, value)` `0x00406de7`
//! - `vector<AmbientAnim>` (20 bytes, two words and a string): placement copy `0x004fce16` and the reallocating
//!   `insert(position, n, value)` `0x004fca44`. The element copy constructor `0x004fcbad` is inlined
//! - `vector<vector<ZTMegatile>>` (12 bytes), the megatile grid: `insert(position, n, value)` `0x0058e9a0`, its
//!   reallocating half `0x004c8b0e`, the column copy constructor `0x004c8c05`, assignment `0x00609331`, reserving
//!   constructor `0x00609158`, the element copy `0x00609562` and the map destructor `0x0047de0c`. The empty-tree reset
//!   `0x00404a30`, the tree minimum and maximum `0x00608f7a` / `0x00608f8f` and the node allocation `0x00608fa4` are
//!   inlined, and the identity constructor `0x0052a3a9` is dropped.
//! - that map's `clear` `0x0041e7f6`, copy constructor `0x004dd33a`, assignment `0x00608e51`, subtree erase `0x0041e7bd`
//!   and subtree copy `0x00604f2d` ([`crate::vanilla_rbtree`]). Its node allocation at `0x00404b2d` and head release at
//!   `0x00401e9d` are inlined.
//!
//! The fill, refill and copy loops at `0x005bce5e`, `0x005f470c`, `0x005b27ea`, `0x005b27f8` and `0x005d8b9f` are pieces
//! of the functions above and are inlined here. Both habitat-cell `resize`s only insert at the end, so the branches that
//! move elements behind the insert position never run. The functions only those branches reach stay in vanilla: the cell
//! assignment `0x00604af2`, the column assignment `0x0060538c`, the column copy loops `0x006055b4` / `0x006058e8` and
//! the column placement copy `0x006052ce`.
//!
//! The `vector<bool>` iterator helpers at `0x00403150`, `0x004c5a6f`, `0x004c5aab`, `0x004c5ae0`, `0x004c5b32`,
//! `0x004c5b70`, `0x0060c85d`, `0x0060c8b2` and `0x0060c900` and the node copy at `0x004f9283` are not detoured:
//! vanilla keeps its own copies.
//!
//! Several addresses serve every element type of one size, so a detour here changes every vanilla class that uses
//! them. Buffers always come from and return to vanilla's own allocator ([`crate::vanilla_pool`]).

use std::{
    ffi::c_void,
    mem::{offset_of, size_of},
};

use openzt_detour::generated::{
    bfconfigfile::UNRESOLVED_CTOR_0X4D3CAB as WORD_VECTOR_ASSIGN,
    cls_0x40dce2::FREE_BUFFER_0X40DCE2 as FREE_20,
    gxmixer::SET_BASE_1 as MIXER_LINKS_INSERT_N,
    gxmixerlink::COPY_0X40DDD5 as MIXER_LINK_COPY,
    msvc_std::{COPY_UINT_0X404A04 as WORDS_COPY, COPY_ZTMEGATILE as MEGATILES_COPY, STORE4 as STORE_WORD},
    msvc_std_mapint_float::{CLEAR_0 as MAP_CLEAR, COPY as MAP_COPY, ERASE as MAP_ERASE, MAPIF_COPY_DD33A as MAP_COPY_CTOR},
    msvc_std_vector_bool::{ERASE as BOOL_ERASE, INSERT_N as BOOL_INSERT_N},
    msvc_std_vector_bool_iterator::OPERATOR_PLUS_EQUAL as BIT_ITERATOR_ADD,
    msvc_std_vectorvectorztmegatile::{ERASE_0X47CEA0 as MEGATILE_COLUMNS_ERASE, INSERT_N_0X58E9A0 as MEGATILE_COLUMNS_INSERT_N},
    msvc_std_vector_pod::{ERASE as WORD_ERASE, INIT as VECTOR_POD_INIT_GEN, INSERT_N as WORD_INSERT_N},
    msvc_std_vector_t_12::VECTOR_N_0X4162F6 as RESERVE_12,
    msvc_std_vector_t_28::VECTOR_T_28 as FREE_28,
    msvc_std_vector_t_4::{DESTROY_FLAG_0X4F255F as DESTROY_4, VECTOR_T_4 as FREE_4},
    msvc_std_vectorambientanim::{CONSTRUCT_ELEMENT as AMBIENT_CONSTRUCT, INSERT_N as AMBIENT_INSERT_N},
    msvc_std_vectorbasic_string::{DESTRUCTOR_0X402466 as STRINGS_DESTROY, INSERT_0X406DE7 as STRINGS_INSERT_N},
    msvc_std_vectorbfevent::ALLOCATE_AND_COPY as EVENTS_COPY,
    msvc_std_vectorgxmixerlink::{
        CONSTRUCT_0X612956 as MIXER_LINKS_CONSTRUCT, COPY_CTOR_0X4A047E as MIXER_LINKS_COPY, DESTRUCTOR_0X411C0F as MIXER_LINKS_DESTROY,
        FREE_BUFFER_0X402970 as FREE_12, PUSH_BACK_0X40DFE1 as MIXER_LINKS_PUSH_BACK,
    },
    msvc_std_vectorgxrgb::SCALAR_DELETING_DESTRUCTOR_0X4F25A5 as DESTROY_3,
    msvc_std_vector_slottype::{INSERT_N as SLOT_TYPE_INSERT_N, RESIZE as SLOT_TYPE_RESIZE},
    msvc_std_vector_ztbuilding_slot::INSERT_N as SLOT_INSERT_N,
    msvc_std_vectorint::{
        BUY as RESERVE_4, BUY_40190A as WORD_COPY_CTOR_40190A, INSERT_N as INT_INSERT_N, VECTORINT_0 as WORD_COPY_CTOR,
        VECTORINT_1 as WORD_COPY_CTOR_4AB1AE,
    },
    msvc_std_vectoruchar::INSERT_N as BYTE_INSERT_FILL,
    msvc_std_vectoruint::INSERT_N as WORD_INSERT_FILL,
    msvc_std_vectorzthabitatcell::{FREE_BUFFER_0X58E81A as FREE_40, RESIZE_0X4C85DA as CELLS_RESIZE},
    msvc_std_vectorvectorzthabitatcell::RESIZE_0X58E7DA as CELL_COLUMNS_RESIZE,
    msvc_std_vectorztmegatile::INSERT_N_0X4C8489 as MEGATILE_INSERT_N,
    msvc_std_vectorzttankwalldrawrecord::{FREE_BUFFER as FREE_16, PUSH_BACK as RECORD_PUSH_BACK},
    standalone::{COPY4_MEMMOVE, ELEM20_DESTROY_FLAG_0X500EB1, OPERATOR_DELETE, OPERATOR_NEW},
    vectorztbuildingtype_slottype::FREE_BUFFER_0X5049B7 as FREE_SLOT_TYPES,
    ztbuilding_slot::SLOT_0 as SLOT_COPY_CTOR,
    ztbuildingtype::SLOT_TYPE_SCALAR_DELETING_DESTRUCTOR_0X5049F6 as SLOT_TYPE_DELETING_DESTROY,
    ztmegatile::DESTRUCTOR as MEGATILE_DESTRUCT,
    zttankwalldrawrecord::COPY as RECORD_COPY,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_erase_subtree, rb_map_copy_subtree, rb_map_copy_tree, rb_tree_clear, MAP_NODE_SIZE},
    vanilla_string,
    ztbuilding::ZTBuildingSlot,
};

/// `vector<byte[3]>::_Insert_n(this, position, value, count)`, which only ever reallocates. No `generated.rs` entry.
pub(crate) const BYTE3_INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u8, *const u8, u32)> = FunctionDef::new(0x004c_1ed6);
/// The second instantiation of `vector<uint>::insert(position, n, value)`. No `generated.rs` entry.
pub(crate) const WORD_INSERT_N_4BBEA9: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, u32, *const u32)> = FunctionDef::new(0x004b_bea9);
/// `vector<int>::resize(n, value)`. No `generated.rs` entry.
pub(crate) const WORD_RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32)> = FunctionDef::new(0x004b_b471);
/// `vector<uchar>::resize(n, value)`. No `generated.rs` entry.
pub(crate) const BYTE_RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u8)> = FunctionDef::new(0x004c_200c);
/// `vector<int[3]>::resize(n, value)`. No `generated.rs` entry.
pub(crate) const INT3_RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32)> = FunctionDef::new(0x004c_16bb);
/// `vector<vector<byte[3]>>::resize(n, value)`. No `generated.rs` entry.
pub(crate) const BYTE3_COLUMNS_RESIZE: FunctionDef<unsafe extern "thiscall" fn(*const u32, u32, *const u32)> = FunctionDef::new(0x004c_1d0c);
/// `vector<bool>::begin(out)`. It answers `out` in `EAX`, which both vanilla callers dereference and the `void`
/// `generated.rs` entry does not say.
pub(crate) const BOOL_BEGIN_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32) -> *mut u32> = FunctionDef::new(0x004c_5acf);
/// `msvc_std::copy4_unchecked(first, last, destination)` (`0x00404a81`). It answers the destination end in `EAX`,
/// which callers store and the `void` `generated.rs` entry does not say.
pub(crate) const COPY4_UNCHECKED: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *mut u32) -> *mut u32> =
    FunctionDef::new(0x0040_4a81);

pub(crate) const BYTE3_SIZE: u32 = 3;
/// A `vector` of 3-byte elements as an element of another vector.
pub(crate) const BYTE3_COLUMN_SIZE: u32 = 0xc;
pub(crate) const WORD_SIZE: u32 = 4;
pub(crate) const INT3_SIZE: u32 = 0xc;
pub(crate) const MIXER_LINK_SIZE: u32 = 0xc;
/// An element with a buffer of its own ([`destroy_element_20`]).
pub(crate) const ELEMENT_20_SIZE: u32 = 0x14;
pub(crate) const RECORD_SIZE: u32 = 0x10;
pub(crate) const STRING_SIZE: u32 = 0xc;
/// An ambient animation entry: two words, then its name string at `+0x8`.
pub(crate) const AMBIENT_SIZE: u32 = 0x14;
const AMBIENT_NAME: u32 = 0x8;
pub(crate) const EVENT_SIZE: u32 = 0x1c;
pub(crate) const SLOT_SIZE: u32 = size_of::<ZTBuildingSlot>() as u32;
/// `ZTBuildingType::SlotType` (`0x88` bytes): position, `entrances`, `user_type_ids`, exit/flags, `draw_positions` and
/// four `vector<int>`s.
pub(crate) const SLOT_TYPE_SIZE: u32 = 0x88;
pub(crate) const CELL_SIZE: u32 = 0x28;
/// A `vector<ZTHabitatCell>` as a column of the habitat grid.
pub(crate) const CELL_COLUMN_SIZE: u32 = 0xc;
pub(crate) const MEGATILE_SIZE: u32 = 0x14;
/// A `vector<ZTMegatile>` as an element of the megatile grid.
pub(crate) const MEGATILE_COLUMN_SIZE: u32 = 0xc;
/// A megatile's `map<int,float>` (`{head*, size, comparator}`) and its stink total.
pub(crate) const MEGATILE_MAP: u32 = 0x4;
pub(crate) const MEGATILE_STINK: u32 = 0x10;
const SLOT_DRAW_USERS: u32 = offset_of!(ZTBuildingSlot, draw_users) as u32;
const _: () = assert!(SLOT_SIZE == 0x24);
const _: () = assert!(MEGATILE_COLUMN_SIZE <= MEGATILE_SIZE);
const _: () = assert!(BYTE3_COLUMN_SIZE <= MEGATILE_SIZE);

/// The two vtables a copied `BFEvent` gets, at `+0x0` and `+0x4`.
const EVENT_VTABLE_RVA: u32 = 0x0063_556c - 0x40_0000;
const EVENT_BASE_VTABLE_RVA: u32 = 0x0063_5568 - 0x40_0000;
/// `DAT_00638044`: the object whose `+0x20` word a copied mixer link stamps into its mixer.
const MIXER_CLOCK_RVA: u32 = 0x0063_8044 - 0x40_0000;

pub(crate) fn allocate(size: u32) -> u32 {
    match size {
        0 => 0,
        size if size > vanilla_pool::SMALL_BLOCK_LIMIT => unsafe { OPERATOR_NEW.original()(size) as u32 },
        size => vanilla_pool::allocate_small(size),
    }
}

/// Releases the buffer of the vector at `vector`, sized as whole elements of `element_size`. The vector's words are left
/// as they are.
pub(crate) fn free_buffer(vector: u32, element_size: u32) {
    let begin: u32 = get_from_memory(vector);
    if begin == 0 {
        return;
    }
    let capacity = get_from_memory::<u32>(vector + 8).wrapping_sub(begin) as i32 / element_size as i32;
    vanilla_pool::free(begin, (capacity as u32).wrapping_mul(element_size));
}

/// The destructor of a 20-byte element (`0x00500eb1`), which owns the buffer at `+0x8` (capacity end at `+0x10`):
/// releases the buffer, and the element too when bit 0 of `flags` is set. Returns `element`.
pub(crate) fn destroy_element_20(element: u32, flags: u8) -> u32 {
    let begin: u32 = get_from_memory(element + 0x8);
    if begin != 0 {
        vanilla_pool::free(begin, get_from_memory::<u32>(element + 0x10).wrapping_sub(begin));
    }
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(element) };
    }
    element
}

/// Releases a buffer of `capacity` 16-byte elements.
pub(crate) fn free_records_16(begin: u32, capacity: i32) {
    vanilla_pool::free(begin, (capacity as u32) << 4);
}

/// The scalar deleting destructor: releases the buffer, and the vector object too when bit 0 of `flags` is set.
pub(crate) fn destroy(vector: u32, element_size: u32, flags: u8) -> u32 {
    free_buffer(vector, element_size);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(vector) };
    }
    vector
}

/// Constructs the vector at `vector` empty, over a new buffer for `count` elements.
pub(crate) fn reserve_empty(vector: u32, count: u32, element_size: u32) {
    save_to_memory(vector, 0u32);
    save_to_memory(vector + 4, 0u32);
    save_to_memory(vector + 8, 0u32);
    let bytes = count.wrapping_mul(element_size);
    let buffer = allocate(bytes);
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, buffer);
    save_to_memory(vector + 8, buffer.wrapping_add(bytes));
}

/// One element type: its size, its copy constructor (which ignores a null destination) and what the vector does to an
/// element before releasing the buffer that holds it.
struct Element {
    size: u32,
    construct: fn(u32, u32),
    destroy: Option<fn(u32)>,
}

const BYTE: Element = Element { size: 1, construct: byte_construct, destroy: None };
const BYTE3: Element = Element { size: BYTE3_SIZE, construct: byte3_construct, destroy: None };
const WORD: Element = Element { size: WORD_SIZE, construct: word_construct, destroy: None };
const INT3: Element = Element { size: INT3_SIZE, construct: int3_construct, destroy: None };
const RECORD: Element = Element { size: RECORD_SIZE, construct: record_construct, destroy: None };
const SLOT: Element = Element { size: SLOT_SIZE, construct: slot_construct, destroy: Some(slot_destroy) };
const SLOT_TYPE: Element = Element { size: SLOT_TYPE_SIZE, construct: slot_type_construct, destroy: Some(slot_type_destroy) };
const CELL: Element = Element { size: CELL_SIZE, construct: cell_construct, destroy: None };
const STRING: Element = Element { size: STRING_SIZE, construct: string_construct, destroy: Some(vanilla_string::free_buffer) };
const AMBIENT: Element = Element { size: AMBIENT_SIZE, construct: ambient_construct, destroy: Some(ambient_destroy) };
const CELL_COLUMN: Element = Element { size: CELL_COLUMN_SIZE, construct: cell_column_construct, destroy: Some(cell_column_destroy) };
const MEGATILE: Element = Element { size: MEGATILE_SIZE, construct: megatile_construct, destroy: Some(megatile_destroy) };
const MEGATILE_COLUMN: Element = Element { size: MEGATILE_COLUMN_SIZE, construct: megatile_column_construct, destroy: Some(megatile_column_destroy) };
const BYTE3_COLUMN: Element = Element { size: BYTE3_COLUMN_SIZE, construct: byte3_column_construct, destroy: Some(byte3_column_destroy) };

fn byte_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<u8>(source));
    }
}

fn byte3_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<[u8; 3]>(source));
    }
}

/// Copies the word at `source` unless `destination` is null.
pub(crate) fn word_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<u32>(source));
    }
}

fn int3_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<[u32; 3]>(source));
    }
}

/// `ZTTankWallDrawRecord`'s copy: its four words, one at a time.
pub(crate) fn record_copy(destination: u32, source: u32) {
    for offset in (0..RECORD_SIZE).step_by(4) {
        save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
    }
}

fn record_construct(destination: u32, source: u32) {
    if destination != 0 {
        record_copy(destination, source);
    }
}

fn string_construct(destination: u32, source: u32) {
    if destination != 0 {
        vanilla_string::construct_copy(destination, source);
    }
}

/// Copies an ambient animation entry unless `destination` is null.
pub(crate) fn ambient_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<u32>(source));
        save_to_memory(destination + 4, get_from_memory::<u32>(source + 4));
        vanilla_string::construct_copy(destination + AMBIENT_NAME, source + AMBIENT_NAME);
    }
}

fn ambient_destroy(entry: u32) {
    vanilla_string::free_buffer(entry + AMBIENT_NAME);
}

/// `insert(position, count, *value)` into a full `vector<string>`.
pub(crate) fn strings_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&STRING, vector, position, value, count);
}

/// `vector<string>::~vector()` (`0x00402466`): frees every element's string buffer, then releases the vector buffer.
pub(crate) fn strings_destroy(vector: u32) {
    let mut elem: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    while elem != end {
        vanilla_string::free_buffer(elem);
        elem = elem.wrapping_add(STRING_SIZE);
    }
    free_buffer(vector, STRING_SIZE);
}

/// `insert(position, count, *value)` into a full `vector<AmbientAnim>`.
pub(crate) fn ambient_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&AMBIENT, vector, position, value, count);
}

/// The `ZTBuilding::Slot` copy constructor. The three bytes after the flag are padding and are not copied.
pub(crate) fn slot_copy_construct(destination: u32, source: u32) {
    for offset in [0x0, 0x4, 0x8] {
        save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
    }
    save_to_memory(destination + 0xc, get_from_memory::<u8>(source + 0xc));
    for offset in [0x10, 0x14] {
        save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
    }
    word_copy_construct(destination + SLOT_DRAW_USERS, source + SLOT_DRAW_USERS);
}

fn slot_construct(destination: u32, source: u32) {
    if destination != 0 {
        slot_copy_construct(destination, source);
    }
}

fn slot_destroy(slot: u32) {
    free_buffer(slot + SLOT_DRAW_USERS, WORD_SIZE);
}

/// Copy constructor of `ZTBuildingType::SlotType` (`0x88` bytes, `0x0045f0b7`). Leaves the two padding bytes at
/// `+0x4a..+0x4c` untouched.
pub(crate) fn slot_type_copy_construct(destination: u32, source: u32) {
    for offset in [0x0, 0x4, 0x8] {
        save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
    }
    column_construct(&INT3, destination + 0x0c, source + 0x0c);
    word_copy_construct(destination + 0x18, source + 0x18);
    for offset in (0x24..0x44).step_by(4) {
        save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
    }
    for offset in 0x44..0x4a {
        save_to_memory(destination + offset, get_from_memory::<u8>(source + offset));
    }
    column_construct(&INT3, destination + 0x4c, source + 0x4c);
    for offset in [0x58, 0x64, 0x70, 0x7c] {
        word_copy_construct(destination + offset, source + offset);
    }
}

fn slot_type_construct(destination: u32, source: u32) {
    if destination != 0 {
        slot_type_copy_construct(destination, source);
    }
}

/// Releases all seven child vector buffers of a `ZTBuildingType::SlotType` in vanilla's reverse-member destruction order.
pub(crate) fn slot_type_destroy(slot_type: u32) {
    for offset in [0x7c, 0x70, 0x64, 0x58] {
        free_buffer(slot_type + offset, WORD_SIZE);
    }
    free_buffer(slot_type + 0x4c, INT3_SIZE);
    free_buffer(slot_type + 0x18, WORD_SIZE);
    free_buffer(slot_type + 0x0c, INT3_SIZE);
}

/// Scalar deleting destructor of `ZTBuildingType::SlotType` (`0x005049f6`): destroys the seven child vectors and frees
/// `slot_type` via `operator delete` when bit 0 of `flags` is set. Returns `slot_type`.
pub(crate) fn slot_type_deleting_destroy(slot_type: u32, flags: u8) -> u32 {
    slot_type_destroy(slot_type);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(slot_type) };
    }
    slot_type
}

/// `insert(position, count, *value)` into a full `vector<ZTBuildingType::SlotType>` (`0x0045efc6`).
pub(crate) fn slot_type_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&SLOT_TYPE, vector, position, value, count);
}

/// Copies the ten words of a `ZTHabitatCell` unless `destination` is null.
pub(crate) fn cell_construct(destination: u32, source: u32) {
    if destination != 0 {
        for offset in (0..CELL_SIZE).step_by(4) {
            save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
        }
    }
}

/// `std::copy` over 4-byte elements: assigns `[first, last)` from `destination` on, front first. Returns the end of the
/// copies.
pub(crate) fn copy_words(first: u32, last: u32, destination: u32) -> u32 {
    let count = (last.wrapping_sub(first) as i32 >> 2).max(0) as u32;
    for index in 0..count {
        save_to_memory(destination + index * 4, get_from_memory::<u32>(first + index * 4));
    }
    destination.wrapping_add(count * 4)
}

/// `copy4_memmove(first, last, destination)` (`0x00409ca6`): `memmove` over 4-byte elements, handling overlapping
/// ranges. Returns the end of the copies (`destination + count * 4`).
pub(crate) fn copy_words_memmove(first: u32, last: u32, destination: u32) -> u32 {
    let count = last.wrapping_sub(first) as i32 >> 2;
    let bytes = count.wrapping_shl(2);
    if bytes > 0 {
        unsafe { std::ptr::copy(first as *const u8, destination as *mut u8, bytes as usize) };
    }
    destination.wrapping_add(bytes as u32)
}

/// Copy-constructs `[from, end)` at `to`. Returns the end of the copies.
fn copy_range(element: &Element, mut to: u32, mut from: u32, end: u32) -> u32 {
    while from != end {
        (element.construct)(to, from);
        to = to.wrapping_add(element.size);
        from = from.wrapping_add(element.size);
    }
    to
}

/// Constructs `count` copies of `*value` from `to` on. Returns the end of the copies.
fn fill(element: &Element, mut to: u32, value: u32, count: u32) -> u32 {
    for _ in 0..count {
        (element.construct)(to, value);
        to = to.wrapping_add(element.size);
    }
    to
}

fn element_count(element: &Element, from: u32, to: u32) -> u32 {
    (to.wrapping_sub(from) as i32 / element.size as i32) as u32
}

/// Moves the vector to a new buffer of `size + max(size, count)` elements, with `count` copies of `*value` before
/// `position`. `value` may be one of the old elements.
fn reallocate_insert(element: &Element, vector: u32, position: u32, value: u32, count: u32) {
    let begin: u32 = get_from_memory(vector);
    let size = element_count(element, begin, get_from_memory(vector + 4));
    let bytes = size.wrapping_add(size.max(count)).wrapping_mul(element.size);
    let buffer = allocate(bytes);
    let mut cursor = copy_range(element, buffer, begin, position);
    cursor = fill(element, cursor, value, count);
    cursor = copy_range(element, cursor, position, get_from_memory(vector + 4));
    if let Some(destroy) = element.destroy {
        let mut old: u32 = get_from_memory(vector);
        while old != get_from_memory::<u32>(vector + 4) {
            destroy(old);
            old = old.wrapping_add(element.size);
        }
    }
    free_buffer(vector, element.size);
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, cursor);
    save_to_memory(vector + 8, buffer.wrapping_add(bytes));
}

/// `insert(position, count, *value)` over plain elements of at most 12 bytes: shifts the tail up within the capacity,
/// else reallocates.
fn insert_fill(element: &Element, vector: u32, position: u32, value: u32, count: u32) {
    if count == 0 {
        return;
    }
    let end: u32 = get_from_memory(vector + 4);
    if element_count(element, end, get_from_memory(vector + 8)) < count {
        reallocate_insert(element, vector, position, value, count);
        return;
    }
    // `value` may be one of the elements about to move.
    let mut held = [0u32; 3];
    let held = held.as_mut_ptr() as u32;
    (element.construct)(held, value);
    let after = element_count(element, position, end);
    let bytes = count.wrapping_mul(element.size);
    if after > count {
        let tail = end.wrapping_sub(bytes);
        copy_range(element, end, tail, end);
        save_to_memory(vector + 4, end.wrapping_add(bytes));
        let (mut from, mut to) = (tail, end);
        while from != position {
            from = from.wrapping_sub(element.size);
            to = to.wrapping_sub(element.size);
            (element.construct)(to, from);
        }
        fill(element, position, held, count);
    } else {
        let moved_to = fill(element, end, held, count - after);
        save_to_memory(vector + 4, moved_to);
        let new_end = copy_range(element, moved_to, position, end);
        save_to_memory(vector + 4, new_end);
        fill(element, position, held, after);
    }
}

/// `vector<byte>::insert(position, count, *value)`.
pub(crate) fn byte_insert_fill(vector: u32, position: u32, value: u32, count: u32) {
    insert_fill(&BYTE, vector, position, value, count);
}

/// `insert(position, count, *value)` over 4-byte elements.
pub(crate) fn word_insert_fill(vector: u32, position: u32, value: u32, count: u32) {
    insert_fill(&WORD, vector, position, value, count);
}

/// `insert(position, count, *value)` into a full vector of 4-byte elements: always moves the elements to a new buffer
/// of `size + max(size, count)` elements.
pub(crate) fn word_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&WORD, vector, position, value, count);
}

/// `resize(count, *value)` over plain elements: a shorter `count` pulls the end back, a longer one appends copies.
fn resize_fill(element: &Element, vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(element, begin, end);
    if count < size {
        save_to_memory(vector + 4, begin.wrapping_add(count.wrapping_mul(element.size)));
    } else {
        insert_fill(element, vector, end, value, count - size);
    }
}

/// `vector<uchar>::resize(count, *value)`.
pub(crate) fn byte_resize(vector: u32, count: u32, value: u32) {
    resize_fill(&BYTE, vector, count, value);
}

/// `resize(count, *value)` over 4-byte elements.
pub(crate) fn word_resize(vector: u32, count: u32, value: u32) {
    resize_fill(&WORD, vector, count, value);
}

/// `vector<int[3]>::resize(count, *value)`.
pub(crate) fn int3_resize(vector: u32, count: u32, value: u32) {
    resize_fill(&INT3, vector, count, value);
}

/// `insert(position, count, *value)` over 3-byte elements: always moves the elements to a new buffer.
pub(crate) fn byte3_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&BYTE3, vector, position, value, count);
}

/// The copy constructor of a `vector` of 3-byte elements.
fn byte3_column_construct(destination: u32, source: u32) {
    column_construct(&BYTE3, destination, source);
}

fn byte3_column_destroy(column: u32) {
    free_buffer(column, BYTE3_SIZE);
}

/// `operator=` of a `vector` of 3-byte elements.
pub(crate) fn byte3_column_assign(vector: u32, source: u32) {
    vector_assign(&BYTE3, byte3_construct, vector, source);
}

/// `vector<vector<byte[3]>>::resize(count, *value)`.
pub(crate) fn byte3_columns_resize(vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(&BYTE3_COLUMN, begin, end);
    if count < size {
        let new_end = begin.wrapping_add(count.wrapping_mul(BYTE3_COLUMN_SIZE));
        destroy_range(&BYTE3_COLUMN, new_end, end);
        save_to_memory(vector + 4, new_end);
        return;
    }
    insert_assign(&BYTE3_COLUMN, byte3_column_assign, vector, end, count - size, value);
}

/// `push_back(*value)`: constructs at the end within the capacity, else reallocates.
fn push_back(element: &Element, vector: u32, value: u32) {
    let end: u32 = get_from_memory(vector + 4);
    if end == get_from_memory(vector + 8) {
        reallocate_insert(element, vector, end, value, 1);
        return;
    }
    (element.construct)(end, value);
    save_to_memory(vector + 4, get_from_memory::<u32>(vector + 4).wrapping_add(element.size));
}

/// `vector<ZTTankWallDrawRecord>::push_back(*value)`.
pub(crate) fn record_push_back(vector: u32, value: u32) {
    push_back(&RECORD, vector, value);
}

/// `push_back(*value)` over 12-byte elements.
pub(crate) fn int3_push_back(vector: u32, value: u32) {
    push_back(&INT3, vector, value);
}

/// `erase(first, last)` over 12-byte elements: moves the tail down to `first` and shortens the vector. Returns `first`.
pub(crate) fn int3_erase(vector: u32, first: u32, last: u32) -> u32 {
    let end = copy_range(&INT3, first, last, get_from_memory(vector + 4));
    save_to_memory(vector + 4, end);
    first
}

/// `insert(position, count, *value)` into a full `vector<ZTBuilding::Slot>`.
pub(crate) fn slot_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    reallocate_insert(&SLOT, vector, position, value, count);
}

/// `vector<ZTBuildingType::SlotType>::resize(count, *value)` (`0x004c166b`).
pub(crate) fn slot_type_resize(vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(&SLOT_TYPE, begin, end);
    if count < size {
        let new_end = begin.wrapping_add(count.wrapping_mul(SLOT_TYPE_SIZE));
        destroy_range(&SLOT_TYPE, new_end, end);
        save_to_memory(vector + 4, new_end);
        return;
    }
    let extra = count - size;
    if extra == 0 {
        return;
    }
    if element_count(&SLOT_TYPE, end, get_from_memory(vector + 8)) < extra {
        reallocate_insert(&SLOT_TYPE, vector, end, value, extra);
        return;
    }
    let mut held = [0u32; (SLOT_TYPE_SIZE / 4) as usize];
    let held = held.as_mut_ptr() as u32;
    slot_type_copy_construct(held, value);
    save_to_memory(vector + 4, fill(&SLOT_TYPE, end, held, extra));
    slot_type_destroy(held);
}

/// `vector<ZTHabitatCell>::resize(count, *value)`.
pub(crate) fn cells_resize(vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(&CELL, begin, end);
    if count < size {
        save_to_memory(vector + 4, begin.wrapping_add(count.wrapping_mul(CELL_SIZE)));
        return;
    }
    let extra = count - size;
    if extra == 0 {
        return;
    }
    if element_count(&CELL, end, get_from_memory(vector + 8)) < extra {
        reallocate_insert(&CELL, vector, end, value, extra);
        return;
    }
    let mut held = [0u32; (CELL_SIZE / 4) as usize];
    let held = held.as_mut_ptr() as u32;
    cell_construct(held, value);
    save_to_memory(vector + 4, fill(&CELL, end, held, extra));
}

/// The copy constructor of a vector of `element`s, unless `destination` is null. The buffer holds exactly the source's
/// elements.
fn column_construct(element: &Element, destination: u32, source: u32) {
    if destination == 0 {
        return;
    }
    let count = element_count(element, get_from_memory(source), get_from_memory(source + 4));
    reserve_empty(destination, count, element.size);
    let end = copy_range(element, get_from_memory(destination), get_from_memory(source), get_from_memory(source + 4));
    save_to_memory(destination + 4, end);
}

/// The `vector<ZTHabitatCell>` copy constructor.
fn cell_column_construct(destination: u32, source: u32) {
    column_construct(&CELL, destination, source);
}

fn cell_column_destroy(column: u32) {
    free_buffer(column, CELL_SIZE);
}

/// `vector<vector<ZTHabitatCell>>::resize(count, *value)`.
pub(crate) fn cell_columns_resize(vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(&CELL_COLUMN, begin, end);
    if count < size {
        let new_end = begin.wrapping_add(count.wrapping_mul(CELL_COLUMN_SIZE));
        destroy_range(&CELL_COLUMN, new_end, end);
        save_to_memory(vector + 4, new_end);
        return;
    }
    let extra = count - size;
    if extra == 0 {
        return;
    }
    if element_count(&CELL_COLUMN, end, get_from_memory(vector + 8)) < extra {
        reallocate_insert(&CELL_COLUMN, vector, end, value, extra);
        return;
    }
    let mut held = [0u32; (CELL_COLUMN_SIZE / 4) as usize];
    let held = held.as_mut_ptr() as u32;
    cell_column_construct(held, value);
    save_to_memory(vector + 4, fill(&CELL_COLUMN, end, held, extra));
    cell_column_destroy(held);
}

/// The `vector<int>` copy constructor: the buffer holds exactly the source's elements.
pub(crate) fn word_copy_construct(vector: u32, source: u32) {
    let first: u32 = get_from_memory(source);
    let last: u32 = get_from_memory(source + 4);
    reserve_empty(vector, (last.wrapping_sub(first) as i32 >> 2) as u32, WORD_SIZE);
    let buffer: u32 = get_from_memory(vector);
    let end = copy_range(&WORD, buffer, first, get_from_memory(source + 4));
    save_to_memory(vector + 4, end);
}

/// `erase(first, last)` over 4-byte elements: moves the tail down to `first` and shortens the vector.
pub(crate) fn word_erase(vector: u32, first: u32, last: u32) {
    let tail = get_from_memory::<u32>(vector + 4).wrapping_sub(last) as i32 >> 2;
    let mut new_end = first;
    for _ in 0..tail {
        save_to_memory(new_end, get_from_memory::<u32>(last.wrapping_add(new_end.wrapping_sub(first))));
        new_end = new_end.wrapping_add(WORD_SIZE);
    }
    save_to_memory(vector + 4, new_end);
}

/// Copies the `GXMixerLink` at `source` over `destination`: takes a reference on its mixer and stamps the mixer's
/// last-used time. Bytes `+0x9..+0xc` are padding and are not copied. A link with no mixer only has its words copied.
pub(crate) fn mixer_link_copy(destination: u32, source: u32) {
    let mixer: u32 = get_from_memory(source);
    save_to_memory(destination, mixer);
    save_to_memory(destination + 8, get_from_memory::<u8>(source + 8));
    save_to_memory(destination + 4, get_from_memory::<u32>(source + 4));
    if mixer == 0 {
        return;
    }
    save_to_memory(mixer + 0x20, get_from_memory::<u32>(mixer + 0x20).wrapping_add(1));
    let clock: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + MIXER_CLOCK_RVA);
    save_to_memory(mixer + 0x1c, get_from_memory::<u32>(clock + 0x20));
}

/// The `vector<GXMixerLink>` copy constructor.
pub(crate) fn mixer_links_copy_construct(vector: u32, source: u32) {
    let first: u32 = get_from_memory(source);
    let last: u32 = get_from_memory(source + 4);
    reserve_empty(vector, (last.wrapping_sub(first) as i32 / MIXER_LINK_SIZE as i32) as u32, MIXER_LINK_SIZE);
    let mut cursor: u32 = get_from_memory(vector);
    let mut element = first;
    while element != get_from_memory::<u32>(source + 4) {
        if cursor != 0 {
            mixer_link_copy(cursor, element);
        }
        cursor = cursor.wrapping_add(MIXER_LINK_SIZE);
        element = element.wrapping_add(MIXER_LINK_SIZE);
    }
    save_to_memory(vector + 4, cursor);
}

/// `GXMixerLink::~GXMixerLink`: drops the link's reference on its mixer.
pub(crate) fn mixer_link_release(link: u32) {
    let mixer: u32 = get_from_memory(link);
    if mixer != 0 {
        save_to_memory(mixer + 0x20, get_from_memory::<u32>(mixer + 0x20).wrapping_sub(1));
    }
}

/// `GXMixerLink::operator=`.
fn mixer_link_assign(destination: u32, source: u32) {
    if destination != source {
        mixer_link_release(destination);
        mixer_link_copy(destination, source);
    }
}

/// Copy-constructs the links of `[first, last)` from `destination` on, skipping a null destination. Returns the end.
fn mixer_links_uninitialized_copy(first: u32, last: u32, mut destination: u32) -> u32 {
    let mut element = first;
    while element != last {
        if destination != 0 {
            mixer_link_copy(destination, element);
        }
        destination = destination.wrapping_add(MIXER_LINK_SIZE);
        element = element.wrapping_add(MIXER_LINK_SIZE);
    }
    destination
}

fn mixer_links_release(first: u32, last: u32) {
    let mut element = first;
    while element != last {
        mixer_link_release(element);
        element = element.wrapping_add(MIXER_LINK_SIZE);
    }
}

/// Whole links between two pointers, as vanilla's signed division.
fn link_count(first: u32, last: u32) -> u32 {
    (last.wrapping_sub(first) as i32 / MIXER_LINK_SIZE as i32) as u32
}

/// The `vector<GXMixerLink>` destructor: drops every link's reference on its mixer, then releases the buffer.
pub(crate) fn mixer_links_destroy(vector: u32) {
    mixer_links_release(get_from_memory(vector), get_from_memory(vector + 4));
    free_buffer(vector, MIXER_LINK_SIZE);
}

/// `vector<GXMixerLink>::operator=`, as `GXMixer::setBase` and `setPlaying` inline it.
pub(crate) fn mixer_links_assign(vector: u32, source: u32) {
    let [first, last]: [u32; 2] = get_from_memory(source);
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(vector);
    let count = link_count(first, last);
    if count > link_count(begin, capacity_end) {
        let bytes = count.wrapping_mul(MIXER_LINK_SIZE);
        let buffer = allocate(bytes);
        mixer_links_uninitialized_copy(first, last, buffer);
        mixer_links_destroy(vector);
        save_to_memory(vector, buffer);
        save_to_memory(vector + 8, buffer.wrapping_add(bytes));
    } else {
        let size = link_count(begin, end);
        for index in 0..size.min(count) {
            mixer_link_assign(begin + index * MIXER_LINK_SIZE, first + index * MIXER_LINK_SIZE);
        }
        if size < count {
            mixer_links_uninitialized_copy(first + size * MIXER_LINK_SIZE, last, end);
        } else {
            mixer_links_release(begin + count * MIXER_LINK_SIZE, end);
        }
    }
    let begin: u32 = get_from_memory(vector);
    save_to_memory(vector + 4, begin.wrapping_add(count.wrapping_mul(MIXER_LINK_SIZE)));
}

/// `vector<GXMixerLink>::push_back(link)` (`0x0040dfe1`): copies `link` into spare capacity if available, or grows
/// the vector via [`mixer_links_insert_n`].
pub(crate) fn mixer_links_push_back(vector: u32, link: u32) {
    let end: u32 = get_from_memory(vector + 4);
    let capacity_end: u32 = get_from_memory(vector + 8);
    if end != capacity_end {
        if end != 0 {
            mixer_link_copy(end, link);
        }
        save_to_memory(vector + 4, end.wrapping_add(MIXER_LINK_SIZE));
    } else {
        mixer_links_insert_n(vector, end, link, 1);
    }
}

/// The reallocating `vector<GXMixerLink>::insert(position, count, value)` (`0x0040e6c1`): callers fill spare capacity
/// themselves, so this always moves to a buffer for `size + max(size, count)` links.
pub(crate) fn mixer_links_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    let [begin, end]: [u32; 2] = get_from_memory(vector);
    let size = link_count(begin, end);
    let bytes = size.wrapping_add(size.max(count)).wrapping_mul(MIXER_LINK_SIZE);
    let buffer = allocate(bytes);
    let mut cursor = mixer_links_uninitialized_copy(begin, position, buffer);
    for _ in 0..count {
        if cursor != 0 {
            mixer_link_copy(cursor, value);
        }
        cursor = cursor.wrapping_add(MIXER_LINK_SIZE);
    }
    cursor = mixer_links_uninitialized_copy(position, end, cursor);
    mixer_links_destroy(vector);
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, cursor);
    save_to_memory(vector + 8, buffer.wrapping_add(bytes));
}

/// Allocates room for `count` `BFEvent`s and copy-constructs `[first, last)` into it. Returns the buffer.
pub(crate) fn events_allocate_and_copy(count: u32, first: u32, last: u32) -> u32 {
    let buffer = allocate(count.wrapping_mul(EVENT_SIZE));
    let base = get_module_base("zoo.exe") as u32;
    let mut destination = buffer;
    let mut source = first;
    while source != last {
        if destination != 0 {
            for offset in [0x8, 0xc, 0x10] {
                save_to_memory(destination + offset, get_from_memory::<u32>(source + offset));
            }
            for offset in [0x14, 0x16, 0x18] {
                save_to_memory(destination + offset, get_from_memory::<u16>(source + offset));
            }
            for offset in [0x1a, 0x1b] {
                save_to_memory(destination + offset, get_from_memory::<u8>(source + offset));
            }
            save_to_memory(destination + 4, base + EVENT_BASE_VTABLE_RVA);
            save_to_memory(destination, base + EVENT_VTABLE_RVA);
        }
        destination = destination.wrapping_add(EVENT_SIZE);
        source = source.wrapping_add(EVENT_SIZE);
    }
    buffer
}

/// A `vector<bool>` iterator: a word address and a bit number within that word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BitIterator {
    pub(crate) word: u32,
    pub(crate) bit: u32,
}

impl BitIterator {
    pub(crate) fn read(address: u32) -> Self {
        BitIterator { word: get_from_memory(address), bit: get_from_memory(address + 4) }
    }

    pub(crate) fn write(self, address: u32) {
        save_to_memory(address, self.word);
        save_to_memory(address + 4, self.bit);
    }

    /// `operator+` / `operator+=`.
    pub(crate) fn offset(self, count: i32) -> Self {
        let total = (self.bit as i32).wrapping_add(count);
        let mut word = self.word.wrapping_add(((total / 32) * 4) as u32);
        let mut bit = total % 32;
        if bit < 0 {
            bit += 32;
            word = word.wrapping_sub(4);
        }
        BitIterator { word, bit: bit as u32 }
    }

    fn distance_to(self, end: Self) -> i32 {
        ((end.word.wrapping_sub(self.word) as i32 >> 2) << 5).wrapping_sub(self.bit as i32).wrapping_add(end.bit as i32)
    }

    fn get(self) -> bool {
        get_from_memory::<u32>(self.word) & 1u32.wrapping_shl(self.bit) != 0
    }

    fn set(self, value: bool) {
        let mask = 1u32.wrapping_shl(self.bit);
        let word: u32 = get_from_memory(self.word);
        save_to_memory(self.word, if value { word | mask } else { word & !mask });
    }

    fn next(self) -> Self {
        if self.bit == 31 {
            BitIterator { word: self.word.wrapping_add(4), bit: 0 }
        } else {
            BitIterator { word: self.word, bit: self.bit + 1 }
        }
    }

    fn previous(self) -> Self {
        if self.bit == 0 {
            BitIterator { word: self.word.wrapping_sub(4), bit: 31 }
        } else {
            BitIterator { word: self.word, bit: self.bit - 1 }
        }
    }
}

/// `copy(first, last, out)`. Returns the end of the copies.
fn bits_copy(mut first: BitIterator, last: BitIterator, mut out: BitIterator) -> BitIterator {
    for _ in 0..first.distance_to(last).max(0) {
        out.set(first.get());
        first = first.next();
        out = out.next();
    }
    out
}

/// `copy_backward(first, last, out_end)`.
fn bits_copy_backward(first: BitIterator, mut last: BitIterator, mut out_end: BitIterator) {
    for _ in 0..first.distance_to(last).max(0) {
        last = last.previous();
        out_end = out_end.previous();
        out_end.set(last.get());
    }
}

fn bits_fill_n(mut out: BitIterator, count: u32, value: bool) {
    for _ in 0..count {
        out.set(value);
        out = out.next();
    }
}

/// `vector<bool>::insert(position, count, value)`. A vector with too little room moves to a new buffer of
/// `size + max(size, count)` bits.
pub(crate) fn bool_insert_n(vector: u32, position: BitIterator, count: u32, value: bool) {
    if count == 0 {
        return;
    }
    let start = BitIterator::read(vector);
    let finish = BitIterator::read(vector + 8);
    let end_word: u32 = get_from_memory(vector + 0x10);
    let size = start.distance_to(finish) as u32;
    let capacity = start.distance_to(BitIterator { word: end_word, bit: 0 }) as u32;
    if capacity.wrapping_sub(size) >= count {
        bits_copy_backward(position, finish, finish.offset(count as i32));
        bits_fill_n(position, count, value);
        finish.offset(count as i32).write(vector + 8);
        return;
    }
    let words = size.wrapping_add(size.max(count)).wrapping_add(31) >> 5;
    let buffer = allocate(words * WORD_SIZE);
    let inserted = bits_copy(start, position, BitIterator { word: buffer, bit: 0 });
    bits_fill_n(inserted, count, value);
    bits_copy(position, finish, inserted.offset(count as i32)).write(vector + 8);
    vanilla_pool::free(start.word, (end_word.wrapping_sub(start.word) >> 2) << 2);
    BitIterator { word: buffer, bit: 0 }.write(vector);
    save_to_memory(vector + 0x10, buffer.wrapping_add(words * WORD_SIZE));
}

/// `vector<bool>::erase(first, last)`: the bits from `last` on move down to `first`, and the finish follows them.
pub(crate) fn bool_erase(vector: u32, first: BitIterator, last: BitIterator) {
    let finish = BitIterator::read(vector + 8);
    bits_copy(last, finish, first).write(vector + 8);
}

/// `vector<bool>::resize(count, value)`, which vanilla inlines into `ZTMaint` and `ZTMaintType`.
pub(crate) fn bool_resize(vector: u32, count: u32, value: bool) {
    let start = BitIterator::read(vector);
    let finish = BitIterator::read(vector + 8);
    let size = start.distance_to(finish) as u32;
    if size <= count {
        bool_insert_n(vector, finish, count - size, value);
    } else {
        bool_erase(vector, start.offset(count as i32), finish);
    }
}

/// `map<int,float>`'s copy constructor.
pub(crate) fn map_copy_construct(map: u32, source: u32) {
    let head = vanilla_pool::allocate_small(MAP_NODE_SIZE);
    save_to_memory(map, head);
    save_to_memory(map + 4, 0u32);
    save_to_memory(map + 8, get_from_memory::<u8>(source + 8));
    save_to_memory(head, 0u8);
    rb_map_copy_tree(map, source, MAP_NODE_SIZE);
    save_to_memory(map + 4, get_from_memory::<u32>(source + 4));
}

/// `map<int,float>`'s assignment.
fn map_assign(map: u32, source: u32) {
    if map == source {
        return;
    }
    rb_tree_clear(map, MAP_NODE_SIZE);
    save_to_memory(map + 4, 0u32);
    save_to_memory(map + 8, get_from_memory::<u8>(source + 8));
    if rb_map_copy_tree(map, source, MAP_NODE_SIZE) {
        save_to_memory(map + 4, get_from_memory::<u32>(source + 4));
    }
}

/// `ZTMegatile`'s copy constructor, unless `destination` is null.
fn megatile_construct(destination: u32, source: u32) {
    if destination != 0 {
        save_to_memory(destination, get_from_memory::<u32>(source));
        map_copy_construct(destination + MEGATILE_MAP, source + MEGATILE_MAP);
        save_to_memory(destination + MEGATILE_STINK, get_from_memory::<u32>(source + MEGATILE_STINK));
    }
}

/// `ZTMegatile`'s assignment.
fn megatile_assign(destination: u32, source: u32) {
    map_assign(destination + MEGATILE_MAP, source + MEGATILE_MAP);
    save_to_memory(destination, get_from_memory::<u32>(source));
    save_to_memory(destination + MEGATILE_STINK, get_from_memory::<u32>(source + MEGATILE_STINK));
}

/// `~ZTMegatile`: empties the category map and returns its head node, leaving the head pointer in place.
fn megatile_destroy(megatile: u32) {
    let map = megatile + MEGATILE_MAP;
    rb_tree_clear(map, MAP_NODE_SIZE);
    vanilla_pool::free(get_from_memory(map), MAP_NODE_SIZE);
}

/// `ZTMegatile`'s destructor, releasing the object too when bit 0 of `flags` is set.
pub(crate) fn megatile_destruct(megatile: u32, flags: u8) -> u32 {
    megatile_destroy(megatile);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(megatile) };
    }
    megatile
}

fn destroy_range(element: &Element, mut from: u32, end: u32) {
    if let Some(destroy) = element.destroy {
        while from != end {
            destroy(from);
            from = from.wrapping_add(element.size);
        }
    }
}

/// `copy(first, last, destination)` by assignment over live elements. Returns the end of the copies.
fn copy_assign(element: &Element, assign: fn(u32, u32), mut first: u32, last: u32, mut destination: u32) -> u32 {
    for _ in 0..(last.wrapping_sub(first) as i32 / element.size as i32).max(0) {
        assign(destination, first);
        first = first.wrapping_add(element.size);
        destination = destination.wrapping_add(element.size);
    }
    destination
}

/// [`copy_assign`] over megatiles.
pub(crate) fn megatiles_copy(first: u32, last: u32, destination: u32) -> u32 {
    copy_assign(&MEGATILE, megatile_assign, first, last, destination)
}

/// `insert(position, count, *value)` over elements that own memory: unlike [`insert_fill`], elements that already exist
/// are assigned over rather than constructed over. `element` is no larger than [`MEGATILE_SIZE`].
fn insert_assign(element: &Element, assign: fn(u32, u32), vector: u32, position: u32, count: u32, value: u32) {
    if count == 0 {
        return;
    }
    let end: u32 = get_from_memory(vector + 4);
    if element_count(element, end, get_from_memory(vector + 8)) < count {
        reallocate_insert(element, vector, position, value, count);
        return;
    }
    // `value` may be one of the elements about to move.
    let mut held = [0u32; (MEGATILE_SIZE / 4) as usize];
    let held = held.as_mut_ptr() as u32;
    (element.construct)(held, value);
    let after = element_count(element, position, end);
    let bytes = count.wrapping_mul(element.size);
    let new_end = end.wrapping_add(bytes);
    let assigned_end = if after > count {
        let tail = end.wrapping_sub(bytes);
        copy_range(element, end, tail, end);
        save_to_memory(vector + 4, new_end);
        let (mut from, mut to) = (tail, end);
        while from != position {
            from = from.wrapping_sub(element.size);
            to = to.wrapping_sub(element.size);
            assign(to, from);
        }
        position.wrapping_add(bytes)
    } else {
        let moved_to = fill(element, end, held, count - after);
        save_to_memory(vector + 4, moved_to);
        copy_range(element, moved_to, position, end);
        save_to_memory(vector + 4, new_end);
        end
    };
    let mut current = position;
    while current != assigned_end {
        assign(current, held);
        current = current.wrapping_add(element.size);
    }
    if let Some(destroy) = element.destroy {
        destroy(held);
    }
}

/// `vector<ZTMegatile>::insert(position, count, *value)`.
pub(crate) fn megatile_insert_n(vector: u32, position: u32, count: u32, value: u32) {
    insert_assign(&MEGATILE, megatile_assign, vector, position, count, value);
}

fn word_column_construct(destination: u32, source: u32) {
    if destination != 0 {
        word_copy_construct(destination, source);
    }
}

fn word_column_destroy(column: u32) {
    free_buffer(column, WORD_SIZE);
}

pub(crate) fn word_column_assign(vector: u32, source: u32) {
    vector_assign(&WORD, word_construct, vector, source);
}

const WORD_COLUMN: Element = Element { size: 12, construct: word_column_construct, destroy: Some(word_column_destroy) };

/// `vector<vector<int>>::resize(count, *value)` (`0x004bb4cd`).
pub(crate) fn word_columns_resize(vector: u32, count: u32, value: u32) {
    let begin: u32 = get_from_memory(vector);
    let end: u32 = get_from_memory(vector + 4);
    let size = element_count(&WORD_COLUMN, begin, end);
    if count < size {
        let new_end = begin.wrapping_add(count.wrapping_mul(WORD_COLUMN.size));
        destroy_range(&WORD_COLUMN, new_end, end);
        save_to_memory(vector + 4, new_end);
    } else {
        insert_assign(&WORD_COLUMN, word_column_assign, vector, end, count - size, value);
    }
}

/// `vector<vector<ZTMegatile>>::insert(position, count, *value)`.
pub(crate) fn megatile_columns_insert_n(vector: u32, position: u32, count: u32, value: u32) {
    insert_assign(&MEGATILE_COLUMN, megatiles_assign, vector, position, count, value);
}

/// The `vector<ZTMegatile>` copy constructor.
fn megatile_column_construct(destination: u32, source: u32) {
    column_construct(&MEGATILE, destination, source);
}

fn megatile_column_destroy(column: u32) {
    destroy_range(&MEGATILE, get_from_memory(column), get_from_memory(column + 4));
    free_buffer(column, MEGATILE_SIZE);
}

/// `vector<T>::operator=`: assigns over the elements it already holds, or moves to a new buffer of exactly the source's
/// size when the capacity is too small.
fn vector_assign(element: &Element, assign: fn(u32, u32), vector: u32, source: u32) {
    if vector == source {
        return;
    }
    let first: u32 = get_from_memory(source);
    let last: u32 = get_from_memory(source + 4);
    let count = element_count(element, first, last);
    let begin: u32 = get_from_memory(vector);
    if count > element_count(element, begin, get_from_memory(vector + 8)) {
        let buffer = allocate(count.wrapping_mul(element.size));
        copy_range(element, buffer, first, last);
        destroy_range(element, begin, get_from_memory(vector + 4));
        free_buffer(vector, element.size);
        save_to_memory(vector, buffer);
        save_to_memory(vector + 8, buffer.wrapping_add(count.wrapping_mul(element.size)));
    } else {
        let end: u32 = get_from_memory(vector + 4);
        let size = element_count(element, begin, end);
        if size >= count {
            let new_end = copy_assign(element, assign, first, last, begin);
            destroy_range(element, new_end, end);
        } else {
            let middle = first.wrapping_add(size.wrapping_mul(element.size));
            copy_assign(element, assign, first, middle, begin);
            copy_range(element, end, middle, last);
        }
    }
    save_to_memory(vector + 4, get_from_memory::<u32>(vector).wrapping_add(count.wrapping_mul(element.size)));
}

/// `vector<ZTMegatile>::operator=`.
fn megatiles_assign(vector: u32, source: u32) {
    vector_assign(&MEGATILE, megatile_assign, vector, source);
}

/// `vector<vector<ZTMegatile>>::erase(first, last)`: assigns the columns behind `last` down to `first`, then destroys
/// the columns left over. Returns `first`.
pub(crate) fn megatile_columns_erase(vector: u32, first: u32, last: u32) -> u32 {
    let moved = (get_from_memory::<u32>(vector + 4).wrapping_sub(last) as i32 / MEGATILE_COLUMN_SIZE as i32).max(0);
    let mut new_end = first;
    for _ in 0..moved {
        megatiles_assign(new_end, new_end.wrapping_add(last.wrapping_sub(first)));
        new_end = new_end.wrapping_add(MEGATILE_COLUMN_SIZE);
    }
    let end: u32 = get_from_memory(vector + 4);
    let mut column = new_end;
    while column != end {
        megatile_column_destroy(column);
        column = column.wrapping_add(MEGATILE_COLUMN_SIZE);
    }
    save_to_memory(vector + 4, new_end);
    first
}

/// `msvc_std::vector_pod<>::init` (`0x00401070`): zeroes `{begin, end, capacity}` and returns `this` in `EAX`
/// (`generated.rs` declares `void`; retyped in Ghidra to `void *`).
pub(crate) const VECTOR_POD_INIT: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> *const c_void> =
    FunctionDef::new(VECTOR_POD_INIT_GEN.address);

/// `msvc_std::vector_pod<>::init` (`0x00401070`): zeroes `{begin, end, capacity}`.
pub(crate) fn vector_pod_init(vector: u32) {
    save_to_memory(vector, 0u32);
    save_to_memory(vector + 4, 0u32);
    save_to_memory(vector + 8, 0u32);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(VECTOR_POD_INIT)]
    unsafe extern "thiscall" fn vector_pod_init_detour(this: *const c_void, _alloc: u32) -> *const c_void {
        vector_pod_init(this as u32);
        this
    }

    #[detour(BOOL_INSERT_N)]
    unsafe extern "thiscall" fn bool_insert_n_detour(this: *const bool, word: *const u32, bit: u32, count: u32, value: u32) {
        bool_insert_n(this as u32, BitIterator { word: word as u32, bit }, count, value as u8 != 0);
    }

    #[detour(BOOL_ERASE)]
    unsafe extern "thiscall" fn bool_erase_detour(this: *const bool, out: *const u32, first_word: *const u32, first_bit: u32, last_word: *const u32, last_bit: u32) {
        let first = BitIterator { word: first_word as u32, bit: first_bit };
        bool_erase(this as u32, first, BitIterator { word: last_word as u32, bit: last_bit });
        first.write(out as u32);
    }

    #[detour(BOOL_BEGIN_WITH_RESULT)]
    unsafe extern "thiscall" fn bool_begin_detour(this: *const u32, out: *mut u32) -> *mut u32 {
        BitIterator::read(this as u32).write(out as u32);
        out
    }

    #[detour(BIT_ITERATOR_ADD)]
    unsafe extern "thiscall" fn bit_iterator_add_detour(this: *const bool, count: i32) {
        BitIterator::read(this as u32).offset(count).write(this as u32);
    }

    #[detour(MEGATILE_DESTRUCT)]
    unsafe extern "thiscall" fn megatile_destruct_detour(this: *const u32, flags: u8) -> u32 {
        megatile_destruct(this as u32, flags)
    }

    #[detour(MEGATILES_COPY)]
    unsafe extern "cdecl" fn megatiles_copy_detour(first: *const c_void, last: *const c_void, destination: *const c_void) -> *const c_void {
        megatiles_copy(first as u32, last as u32, destination as u32) as *const c_void
    }

    #[detour(MEGATILE_COLUMNS_ERASE)]
    unsafe extern "thiscall" fn megatile_columns_erase_detour(this: *const u32, first: *const c_void, last: *const c_void) -> *const c_void {
        megatile_columns_erase(this as u32, first as u32, last as u32) as *const c_void
    }

    #[detour(MEGATILE_COLUMNS_INSERT_N)]
    unsafe extern "thiscall" fn megatile_columns_insert_n_detour(this: *const u32, position: *const c_void, count: u32, value: *const c_void) {
        megatile_columns_insert_n(this as u32, position as u32, count, value as u32);
    }

    #[detour(MAP_ERASE)]
    unsafe extern "thiscall" fn map_erase_detour(_this: *const c_void, node: u32) {
        rb_erase_subtree(node, MAP_NODE_SIZE);
    }

    #[detour(MAP_COPY)]
    unsafe extern "thiscall" fn map_copy_detour(_this: *const c_void, source: u32, parent: u32) -> *const u32 {
        rb_map_copy_subtree(source, parent, MAP_NODE_SIZE) as *const u32
    }

    #[detour(MAP_CLEAR)]
    unsafe extern "thiscall" fn map_clear_detour(this: *const c_void) {
        rb_tree_clear(this as u32, MAP_NODE_SIZE);
    }

    #[detour(MAP_COPY_CTOR)]
    unsafe extern "thiscall" fn map_copy_ctor_detour(this: *const c_void, source: *const i32) -> *const u32 {
        map_copy_construct(this as u32, source as u32);
        this as *const u32
    }

    #[detour(MEGATILE_INSERT_N)]
    unsafe extern "thiscall" fn megatile_insert_n_detour(this: *const u32, position: *const c_void, count: u32, value: *const c_void) {
        megatile_insert_n(this as u32, position as u32, count, value as u32);
    }

    #[detour(FREE_16)]
    unsafe extern "stdcall" fn free_16_detour(begin: *const u32, capacity: i32) {
        free_records_16(begin as u32, capacity);
    }

    #[detour(FREE_4)]
    unsafe extern "thiscall" fn free_4_detour(this: *const u32) {
        free_buffer(this as u32, WORD_SIZE);
    }

    #[detour(FREE_12)]
    unsafe extern "thiscall" fn free_12_detour(this: *const u32) {
        free_buffer(this as u32, 0xc);
    }

    #[detour(FREE_28)]
    unsafe extern "thiscall" fn free_28_detour(this: *const u32) {
        free_buffer(this as u32, EVENT_SIZE);
    }

    #[detour(FREE_20)]
    unsafe extern "thiscall" fn free_20_detour(this: *const u32) {
        free_buffer(this as u32, ELEMENT_20_SIZE);
    }

    #[detour(FREE_40)]
    unsafe extern "fastcall" fn free_40_detour(this: *const c_void) {
        free_buffer(this as u32, 0x28);
    }

    #[detour(DESTROY_4)]
    unsafe extern "thiscall" fn destroy_4_detour(this: *const u32, flags: u8) -> *const c_void {
        destroy(this as u32, WORD_SIZE, flags) as *const c_void
    }

    #[detour(DESTROY_3)]
    unsafe extern "thiscall" fn destroy_3_detour(this: *const u32, flags: u8) -> *const c_void {
        destroy(this as u32, 3, flags) as *const c_void
    }

    #[detour(WORD_COPY_CTOR)]
    unsafe extern "thiscall" fn word_copy_ctor_detour(this: *const i32, source: *const i32) -> *const u32 {
        word_copy_construct(this as u32, source as u32);
        this as *const u32
    }

    #[detour(RESERVE_4)]
    unsafe extern "thiscall" fn reserve_4_detour(this: *const i32, count: i32, _allocator: u32) -> *const u32 {
        reserve_empty(this as u32, count as u32, WORD_SIZE);
        this as *const u32
    }

    #[detour(RESERVE_12)]
    unsafe extern "thiscall" fn reserve_12_detour(this: *const u32, count: i32, _allocator: *const c_void) -> *const u32 {
        reserve_empty(this as u32, count as u32, 0xc);
        this
    }

    #[detour(WORD_INSERT_N)]
    unsafe extern "thiscall" fn word_insert_n_detour(this: *const c_void, position: *const u32, value: *const u32, count: u32) {
        word_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(INT_INSERT_N)]
    unsafe extern "thiscall" fn int_insert_n_detour(this: *const i32, position: *const u32, value: *const u32, count: u32) {
        word_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(WORD_ERASE)]
    unsafe extern "thiscall" fn word_erase_detour(this: *const c_void, first: *const u32, last: i32) {
        word_erase(this as u32, first as u32, last as u32);
    }

    #[detour(MIXER_LINK_COPY)]
    unsafe extern "thiscall" fn mixer_link_copy_detour(this: *const c_void, source: *const u32) {
        mixer_link_copy(this as u32, source as u32);
    }

    #[detour(MIXER_LINKS_COPY)]
    unsafe extern "thiscall" fn mixer_links_copy_detour(this: *const u32, source: *const i32) -> *const u32 {
        mixer_links_copy_construct(this as u32, source as u32);
        this
    }

    /// The count arrives in a pointer-typed argument.
    #[detour(MIXER_LINKS_INSERT_N)]
    unsafe extern "thiscall" fn mixer_links_insert_n_detour(this: *const u32, position: *const i32, value: *const i32, count: *const i32) {
        mixer_links_insert_n(this as u32, position as u32, value as u32, count as u32);
    }

    #[detour(MIXER_LINKS_CONSTRUCT)]
    unsafe extern "cdecl" fn mixer_links_construct_detour(destination: *const u32, source: *const i32) {
        if !destination.is_null() {
            mixer_links_copy_construct(destination as u32, source as u32);
        }
    }

    #[detour(MIXER_LINKS_DESTROY)]
    unsafe extern "thiscall" fn mixer_links_destroy_detour(this: *const u32) {
        mixer_links_destroy(this as u32);
    }

    #[detour(MIXER_LINKS_PUSH_BACK)]
    unsafe extern "thiscall" fn mixer_links_push_back_detour(this: *const u32, link: *const i32) {
        mixer_links_push_back(this as u32, link as u32);
    }

    #[detour(WORDS_COPY)]
    unsafe extern "cdecl" fn words_copy_detour(first: *const u32, last: *const u32, destination: *const u32) -> *const u32 {
        copy_words(first as u32, last as u32, destination as u32) as *const u32
    }

    #[detour(COPY4_UNCHECKED)]
    unsafe extern "cdecl" fn copy4_unchecked_detour(first: *const u32, last: *const u32, destination: *mut u32) -> *mut u32 {
        copy_words(first as u32, last as u32, destination as u32) as *mut u32
    }

    #[detour(COPY4_MEMMOVE)]
    unsafe extern "cdecl" fn copy4_memmove_detour(first: *const u32, last: i32, destination: *const u32) -> *const u32 {
        copy_words_memmove(first as u32, last as u32, destination as u32) as *const u32
    }

    #[detour(WORD_VECTOR_ASSIGN)]
    unsafe extern "thiscall" fn word_vector_assign_detour(this: *const u32, source: *const i32) -> *const u32 {
        word_column_assign(this as u32, source as u32);
        this
    }

    #[detour(STORE_WORD)]
    unsafe extern "cdecl" fn store_word_detour(destination: *const u32, source: *const u32) {
        word_construct(destination as u32, source as u32);
    }

    #[detour(WORD_COPY_CTOR_40190A)]
    unsafe extern "thiscall" fn word_copy_ctor_40190a_detour(this: *const i32, source: *const i32) -> *const u32 {
        word_copy_construct(this as u32, source as u32);
        this as *const u32
    }

    #[detour(BYTE_INSERT_FILL)]
    unsafe extern "thiscall" fn byte_insert_fill_detour(this: *const u8, position: *const u32, count: *const u32, value: *const u32) {
        byte_insert_fill(this as u32, position as u32, value as u32, count as u32);
    }

    #[detour(WORD_INSERT_FILL)]
    unsafe extern "thiscall" fn word_insert_fill_detour(this: *const u32, position: *const u32, count: *const u32, value: *const u32) {
        word_insert_fill(this as u32, position as u32, value as u32, count as u32);
    }

    #[detour(BYTE3_INSERT_N)]
    unsafe extern "thiscall" fn byte3_insert_n_detour(this: *const u32, position: *const u8, value: *const u8, count: u32) {
        byte3_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(BYTE_RESIZE)]
    unsafe extern "thiscall" fn byte_resize_detour(this: *const u32, count: u32, value: *const u8) {
        byte_resize(this as u32, count, value as u32);
    }

    #[detour(INT3_RESIZE)]
    unsafe extern "thiscall" fn int3_resize_detour(this: *const u32, count: u32, value: *const u32) {
        int3_resize(this as u32, count, value as u32);
    }

    #[detour(WORD_INSERT_N_4BBEA9)]
    unsafe extern "thiscall" fn word_insert_n_4bbea9_detour(this: *const u32, position: *const u32, count: u32, value: *const u32) {
        word_insert_fill(this as u32, position as u32, value as u32, count);
    }

    #[detour(WORD_RESIZE)]
    unsafe extern "thiscall" fn word_resize_detour(this: *const u32, count: u32, value: *const u32) {
        word_resize(this as u32, count, value as u32);
    }

    #[detour(RECORD_COPY)]
    unsafe extern "thiscall" fn record_copy_detour(this: *const u32, source: *const u32) -> *const u32 {
        record_copy(this as u32, source as u32);
        this
    }

    #[detour(ELEM20_DESTROY_FLAG_0X500EB1)]
    unsafe extern "thiscall" fn element_20_destroy_detour(this: *const c_void, flags: u8) -> u32 {
        destroy_element_20(this as u32, flags)
    }

    #[detour(RECORD_PUSH_BACK)]
    unsafe extern "thiscall" fn record_push_back_detour(this: *const u32, value: *const u32) {
        record_push_back(this as u32, value as u32);
    }

    #[detour(SLOT_COPY_CTOR)]
    unsafe extern "thiscall" fn slot_copy_ctor_detour(this: *const u32, source: *const u32) -> *const u32 {
        slot_copy_construct(this as u32, source as u32);
        this
    }

    #[detour(SLOT_INSERT_N)]
    unsafe extern "thiscall" fn slot_insert_n_detour(this: *const u32, position: *const u32, value: *const u32, count: u32) {
        slot_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(SLOT_TYPE_INSERT_N)]
    unsafe extern "thiscall" fn slot_type_insert_n_detour(this: *const u32, position: *const u32, value: *const u32, count: u32) {
        slot_type_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(SLOT_TYPE_RESIZE)]
    unsafe extern "thiscall" fn slot_type_resize_detour(this: *const u32, count: u32, value: *const u32) {
        slot_type_resize(this as u32, count, value as u32);
    }

    #[detour(CELLS_RESIZE)]
    unsafe extern "thiscall" fn cells_resize_detour(this: *const u32, count: u32, value: *const u32) {
        cells_resize(this as u32, count, value as u32);
    }

    #[detour(CELL_COLUMNS_RESIZE)]
    unsafe extern "thiscall" fn cell_columns_resize_detour(this: *const u32, count: u32, value: *const c_void) {
        cell_columns_resize(this as u32, count, value as u32);
    }

    #[detour(BYTE3_COLUMNS_RESIZE)]
    unsafe extern "thiscall" fn byte3_columns_resize_detour(this: *const u32, count: u32, value: *const u32) {
        byte3_columns_resize(this as u32, count, value as u32);
    }

    #[detour(WORD_COPY_CTOR_4AB1AE)]
    unsafe extern "thiscall" fn word_copy_ctor_4ab1ae_detour(this: *const i32, source: *const i32) -> *const u32 {
        word_copy_construct(this as u32, source as u32);
        this as *const u32
    }

    #[detour(STRINGS_INSERT_N)]
    unsafe extern "thiscall" fn strings_insert_n_detour(this: *const u32, position: *const u32, value: *const u32, count: u32) {
        strings_insert_n(this as u32, position as u32, value as u32, count);
    }

    #[detour(STRINGS_DESTROY)]
    unsafe extern "thiscall" fn strings_destroy_detour(this: *const u32) {
        strings_destroy(this as u32);
    }

    #[detour(FREE_SLOT_TYPES)]
    unsafe extern "thiscall" fn free_slot_types_detour(this: *const u32) {
        free_buffer(this as u32, SLOT_TYPE_SIZE);
    }

    #[detour(SLOT_TYPE_DELETING_DESTROY)]
    unsafe extern "thiscall" fn slot_type_deleting_destroy_detour(this: *const u32, flags: u8) -> u32 {
        slot_type_deleting_destroy(this as u32, flags)
    }

    #[detour(AMBIENT_CONSTRUCT)]
    unsafe extern "cdecl" fn ambient_construct_detour(destination: *const u32, source: *const u32) {
        ambient_construct(destination as u32, source as u32);
    }

    /// The count arrives in a pointer-typed argument.
    #[detour(AMBIENT_INSERT_N)]
    unsafe extern "thiscall" fn ambient_insert_n_detour(this: *const u32, position: *const u32, value: *const u32, count: *const u32) -> *const u32 {
        ambient_insert_n(this as u32, position as u32, value as u32, count as u32);
        this
    }

    #[detour(EVENTS_COPY)]
    unsafe extern "stdcall" fn events_copy_detour(count: u32, first: *const u32, last: *const u32) -> *const u32 {
        events_allocate_and_copy(count, first as u32, last as u32) as *const u32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise std vector detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
