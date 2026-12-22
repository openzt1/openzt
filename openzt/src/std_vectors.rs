//! The MSVC `std::vector<T>` operations vanilla shares across its classes, ported so ported code and vanilla's own
//! callers share one Rust implementation. A vector is its `begin`, `end` and capacity-end words.
//!
//! - buffer release by element size: `vector<T>` of 3 bytes `0x004f25a5`, 4 bytes `0x004012e8` / `0x004f255f`, 12 bytes
//!   `0x00402970`, 16 bytes `0x0041218b` (takes the buffer and its capacity), 28 bytes `0x0041debf`, 40 bytes `0x0058e81a`
//! - 4-byte elements: copy constructor `0x0040b160`, constructors reserving `n` elements `0x00405270` (4 bytes) and
//!   `0x004162f6` (12 bytes), the reallocating `insert(position, n, value)` `0x004052d7` / `0x00402119`, `erase` `0x00401f6e`
//! - `vector<GXMixerLink>` (12 bytes): element copy `0x0040ddd5`, copy constructor `0x004a047e`, placement copy
//!   `0x00612956`, destructor `0x00411c0f`
//! - `vector<BFEvent>` (28 bytes): allocate-and-copy `0x00602c8b`
//!
//! The fill and refill loops at `0x005bce5e`, `0x005f470c`, `0x005b27ea` and `0x005b27f8` are pieces of the functions
//! above and are inlined here.
//!
//! Several addresses serve every element type of one size, so a detour here changes every vanilla class that uses
//! them. Buffers always come from and return to vanilla's own allocator ([`crate::vanilla_pool`]).

use std::ffi::c_void;

use openzt_detour::generated::{
    gxmixerlink::COPY_0X40DDD5 as MIXER_LINK_COPY,
    msvc_std_vector_pod::{ERASE as WORD_ERASE, INSERT_N as WORD_INSERT_N},
    msvc_std_vector_t_12::VECTOR_N_0X4162F6 as RESERVE_12,
    msvc_std_vector_t_28::VECTOR_T_28 as FREE_28,
    msvc_std_vector_t_4::{DESTROY_FLAG_0X4F255F as DESTROY_4, VECTOR_T_4 as FREE_4},
    msvc_std_vectorbfevent::ALLOCATE_AND_COPY as EVENTS_COPY,
    msvc_std_vectorgxmixerlink::{
        CONSTRUCT_0X612956 as MIXER_LINKS_CONSTRUCT, COPY_CTOR_0X4A047E as MIXER_LINKS_COPY, DESTRUCTOR_0X411C0F as MIXER_LINKS_DESTROY,
        FREE_BUFFER_0X402970 as FREE_12,
    },
    msvc_std_vectorgxrgb::SCALAR_DELETING_DESTRUCTOR_0X4F25A5 as DESTROY_3,
    msvc_std_vectorint::{BUY as RESERVE_4, INSERT_N as INT_INSERT_N, VECTORINT_0 as WORD_COPY_CTOR},
    msvc_std_vectorzthabitatcell::FREE_BUFFER_0X58E81A as FREE_40,
    msvc_std_vectorzttankwalldrawrecord::FREE_BUFFER as FREE_16,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

pub(crate) const WORD_SIZE: u32 = 4;
pub(crate) const MIXER_LINK_SIZE: u32 = 0xc;
pub(crate) const EVENT_SIZE: u32 = 0x1c;

/// The two vtables a copied `BFEvent` gets, at `+0x0` and `+0x4`.
const EVENT_VTABLE_RVA: u32 = 0x0063_556c - 0x40_0000;
const EVENT_BASE_VTABLE_RVA: u32 = 0x0063_5568 - 0x40_0000;
/// `DAT_00638044`: the object whose `+0x20` word a copied mixer link stamps into its mixer.
const MIXER_CLOCK_RVA: u32 = 0x0063_8044 - 0x40_0000;

fn allocate(size: u32) -> u32 {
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

fn copy_words(mut to: u32, mut from: u32, end: u32) -> u32 {
    while from != end {
        if to != 0 {
            save_to_memory(to, get_from_memory::<u32>(from));
        }
        to = to.wrapping_add(WORD_SIZE);
        from = from.wrapping_add(WORD_SIZE);
    }
    to
}

/// The `vector<int>` copy constructor: the buffer holds exactly the source's elements.
pub(crate) fn word_copy_construct(vector: u32, source: u32) {
    let first: u32 = get_from_memory(source);
    let last: u32 = get_from_memory(source + 4);
    reserve_empty(vector, (last.wrapping_sub(first) as i32 >> 2) as u32, WORD_SIZE);
    let buffer: u32 = get_from_memory(vector);
    let end = copy_words(buffer, first, get_from_memory(source + 4));
    save_to_memory(vector + 4, end);
}

/// `insert(position, count, *value)` into a full vector of 4-byte elements: always moves the elements to a new buffer
/// of `size + max(size, count)` elements.
pub(crate) fn word_insert_n(vector: u32, position: u32, value: u32, count: u32) {
    let begin: u32 = get_from_memory(vector);
    let size = (get_from_memory::<u32>(vector + 4).wrapping_sub(begin) as i32 >> 2) as u32;
    let capacity = size.wrapping_add(size.max(count));
    let bytes = capacity.wrapping_mul(WORD_SIZE);
    let buffer = allocate(bytes);
    let mut cursor = copy_words(buffer, begin, position);
    for _ in 0..count {
        if cursor != 0 {
            save_to_memory(cursor, get_from_memory::<u32>(value));
        }
        cursor = cursor.wrapping_add(WORD_SIZE);
    }
    cursor = copy_words(cursor, position, get_from_memory(vector + 4));
    free_buffer(vector, WORD_SIZE);
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, cursor);
    save_to_memory(vector + 8, buffer.wrapping_add(bytes));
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

/// The `vector<GXMixerLink>` destructor: drops every link's reference on its mixer, then releases the buffer.
pub(crate) fn mixer_links_destroy(vector: u32) {
    let mut element: u32 = get_from_memory(vector);
    while element != get_from_memory::<u32>(vector + 4) {
        let mixer: u32 = get_from_memory(element);
        if mixer != 0 {
            save_to_memory(mixer + 0x20, get_from_memory::<u32>(mixer + 0x20).wrapping_sub(1));
        }
        element = element.wrapping_add(MIXER_LINK_SIZE);
    }
    free_buffer(vector, MIXER_LINK_SIZE);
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

#[detour_mod]
mod detours {
    use super::*;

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
