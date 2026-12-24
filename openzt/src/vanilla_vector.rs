//! Vanilla MSVC `std::vector` layout compatibility.
//!
//! Models the 3-word (`begin`, `end`, `cap_end`) layout used by MSVC's `std::vector`
//! across FFI and RVO boundaries.

use crate::util::{get_from_memory, save_to_memory};
use openzt_detour::generated::poolalloc::{ALLOCATE as POOLALLOC_ALLOCATE, DEALLOCATE_N_4 as POOLALLOC_DEALLOCATE_N_4};

/// Appends one 4-byte `value` to the vanilla `std::vector<T*>`-shaped `{begin, end, cap_end}` header at
/// `vector_ptr`, reproducing vanilla's growth: when full, `PoolAlloc::allocate` a buffer of double the
/// element count (one element for an empty vector), copy the old elements across, store `value`, hand the old
/// buffer to `free_old_buffer(begin, byte_capacity)` and rewrite all three header words. The old buffer's
/// teardown differs between vanilla call sites (manual freelist split, `PoolAlloc::deallocate`,
/// `PoolAlloc::deallocate_n_4`), so the caller supplies it; it runs even for an empty vector (`begin == 0`).
///
/// Works on a raw header address, never a `&mut`, because the header lives inside live game structs that
/// vanilla can re-enter. Only valid for headers whose buffer vanilla's `PoolAlloc` produced (cross-allocator rule).
pub fn push_word(vector_ptr: u32, value: u32, free_old_buffer: impl FnOnce(u32, u32)) {
    push_words(vector_ptr, [value], free_old_buffer);
}

/// [`push_word`] for an 8-byte element (two words), the shape of vanilla's `vector<pair<int, T*>>` growth
/// (`cls_0x43f6a9::meth_0x43f6a9`, `0x0043f6a9`): same doubling, same `PoolAlloc` buffer, same
/// caller-supplied teardown of the old buffer.
pub fn push_pair(vector_ptr: u32, first: u32, second: u32, free_old_buffer: impl FnOnce(u32, u32)) {
    push_words(vector_ptr, [first, second], free_old_buffer);
}

/// [`push_word`] for an `N`-word element: the growth every vanilla `vector<T>` push over a pool buffer shares. When
/// full, a buffer of double the element count (one element for an empty vector) comes from `PoolAlloc::allocate`, the
/// old elements are copied, the new one is stored after them, the old buffer goes to `free_old_buffer(begin,
/// byte_capacity)` (called even for an empty vector, where `begin` is `0`) and the three header words are rewritten.
/// A null buffer from the allocator leaves every store skipped, as vanilla's unchecked code would fault there.
pub fn push_words<const N: usize>(vector_ptr: u32, words: [u32; N], free_old_buffer: impl FnOnce(u32, u32)) {
    let element_bytes = (N * 4) as u32;
    let begin = get_from_memory::<u32>(vector_ptr);
    let end = get_from_memory::<u32>(vector_ptr + 4);
    let cap_end = get_from_memory::<u32>(vector_ptr + 8);

    if end == cap_end {
        let old_len = (end - begin) / element_bytes;
        let new_cap = if old_len == 0 { 1 } else { old_len * 2 };
        let new_buf = unsafe { POOLALLOC_ALLOCATE.original()(new_cap * element_bytes) } as u32;

        if new_buf != 0 {
            for word in 0..old_len * N as u32 {
                save_to_memory(new_buf + word * 4, get_from_memory::<u32>(begin + word * 4));
            }
            for (index, word) in words.iter().enumerate() {
                save_to_memory(new_buf + old_len * element_bytes + index as u32 * 4, *word);
            }
        }
        free_old_buffer(begin, cap_end - begin);

        save_to_memory(vector_ptr, new_buf);
        save_to_memory(vector_ptr + 4, new_buf + (old_len + 1) * element_bytes);
        save_to_memory(vector_ptr + 8, new_buf + new_cap * element_bytes);
    } else {
        for (index, word) in words.iter().enumerate() {
            save_to_memory(end + index as u32 * 4, *word);
        }
        save_to_memory(vector_ptr + 4, end + element_bytes);
    }
}

/// Gives the `{begin, end, cap_end}` header at `dest` a fresh `PoolAlloc` buffer holding exactly `words`, as a vector
/// copy constructor does. The header's old words are overwritten, not freed. A null buffer from the allocator leaves
/// the header alone.
pub fn construct_words(dest: u32, words: &[u32]) {
    let bytes = words.len() as u32 * 4;
    let buffer = unsafe { POOLALLOC_ALLOCATE.original()(bytes) } as u32;
    if buffer == 0 {
        return;
    }
    for (index, word) in words.iter().enumerate() {
        save_to_memory(buffer + index as u32 * 4, *word);
    }
    save_to_memory(dest, [buffer, buffer + bytes, buffer + bytes]);
}

/// Whether [`assign_words`] must replace the destination buffer: the source has more elements than the destination's
/// capacity (both in four-byte elements).
pub fn assign_needs_new_buffer(count: u32, capacity: u32) -> bool {
    count > capacity
}

/// `vector<T4>::operator=` over the four-byte range `[src_begin, src_end)` into the `{begin, end, cap_end}` header at
/// `dest`, the way vanilla's inlined assign does it: a source longer than the destination's capacity gets a fresh
/// `PoolAlloc` buffer and the old one goes back through `deallocate_n_4(begin, capacity in elements)`; otherwise the
/// words are copied in place. `end` always becomes `begin + count * 4`.
///
/// Works on raw addresses, never a `&mut`, for headers inside live game structs. The destination buffer must be one
/// vanilla's `PoolAlloc` produced (or null with capacity zero), and `[src_begin, src_end)` must not overlap it.
pub fn assign_words(dest: u32, src_begin: u32, src_end: u32) {
    let count = (src_end.wrapping_sub(src_begin) as i32 >> 2) as u32;
    let mut begin = get_from_memory::<u32>(dest);
    let cap_end = get_from_memory::<u32>(dest + 8);
    let capacity = (cap_end.wrapping_sub(begin) as i32 >> 2) as u32;

    if assign_needs_new_buffer(count, capacity) {
        let new_buf = unsafe { POOLALLOC_ALLOCATE.original()(count * 4) } as u32;
        if new_buf == 0 {
            return;
        }
        for word in 0..count {
            save_to_memory(new_buf + word * 4, get_from_memory::<u32>(src_begin + word * 4));
        }
        unsafe { POOLALLOC_DEALLOCATE_N_4.original()(begin as *const u32, capacity as i32) };
        begin = new_buf;
        save_to_memory(dest, begin);
        save_to_memory(dest + 8, begin + count * 4);
    } else {
        for word in 0..count {
            save_to_memory(begin + word * 4, get_from_memory::<u32>(src_begin + word * 4));
        }
    }
    save_to_memory(dest + 4, begin + count * 4);
}

/// Removes the `element_size`-byte element at `element_ptr` from the vector header at `vector_ptr`: every later
/// element shifts down one slot and `end` shrinks by `element_size` (vanilla's plain `memmove`-shaped erase; no
/// reallocation, no element destruction - callers tear the element down first). `element_ptr` must lie in
/// `[begin, end)`.
pub fn erase_element(vector_ptr: u32, element_ptr: u32, element_size: u32) {
    let end = get_from_memory::<u32>(vector_ptr + 4);
    let mut dst = element_ptr;
    let mut src = element_ptr + element_size;
    while src != end {
        for word in (0..element_size).step_by(4) {
            save_to_memory(dst + word, get_from_memory::<u32>(src + word));
        }
        dst += element_size;
        src += element_size;
    }
    save_to_memory(vector_ptr + 4, end - element_size);
}

/// Generic 3-pointer vanilla MSVC `std::vector` layout.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VanillaVector<T> {
    pub begin: *mut T,
    pub end: *mut T,
    pub cap_end: *mut T,
}

impl<T> VanillaVector<T> {
    pub fn rvo_target() -> Self {
        VanillaVector {
            begin: std::ptr::null_mut(),
            end: std::ptr::null_mut(),
            cap_end: std::ptr::null_mut(),
        }
    }

    pub fn as_ptr(&mut self) -> *mut u32 {
        self as *mut Self as *mut u32
    }

    pub fn as_slice(&self) -> &[T] {
        if self.begin.is_null() {
            return &[];
        }
        let len = unsafe { self.end.offset_from(self.begin) } as usize;
        unsafe { std::slice::from_raw_parts(self.begin, len) }
    }
}

impl<T> Default for VanillaVector<T> {
    fn default() -> Self {
        Self::rvo_target()
    }
}

/// Specialized type alias for vanilla `std::vector<float>`, matching `zoostatus.rs`.
pub type VanillaFloatVector = VanillaVector<f32>;

/// The 3-word (`begin`, `end`, `cap_end`) vanilla `std::vector`-shaped out-param holding raw memory addresses,
/// used by `ZTHabitat::getEvents` and `listen`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct VanillaEventVector {
    pub begin: u32,
    pub end: u32,
    pub cap_end: u32,
}

impl VanillaEventVector {
    pub fn rvo_target() -> Self {
        VanillaEventVector {
            begin: 0,
            end: 0,
            cap_end: 0,
        }
    }

    pub fn as_ptr(&mut self) -> *mut u32 {
        self as *mut VanillaEventVector as *mut u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assign_replaces_the_buffer_only_when_the_source_is_longer_than_the_capacity() {
        assert!(!assign_needs_new_buffer(0, 0));
        assert!(!assign_needs_new_buffer(3, 3));
        assert!(!assign_needs_new_buffer(2, 3));
        assert!(assign_needs_new_buffer(4, 3));
        assert!(assign_needs_new_buffer(1, 0));
    }
}
