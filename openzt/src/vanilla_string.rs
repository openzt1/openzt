//! The MSVC `std::string` of this build: `{char* begin; char* end; char* cap_end}`, 12 bytes, no small-string
//! buffer, with a NUL at `end` that the length does not count.
//!
//! The functions over a string object at an address are vanilla's construction, assignment, append and erase
//! operations, detoured in [`crate::std_containers`]. [`VanillaString`] is a temporary one owned by Rust.
//! Buffers always come from and return to vanilla's allocator ([`crate::vanilla_pool`]).

use openzt_detour::generated::standalone::EXIT_APPLICATION_GRACEFULLY;

use crate::{
    std_vectors,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
};

/// What vanilla's string and vector growth paths do on a length error: its runtime's `abort`.
fn length_error() -> ! {
    unsafe { EXIT_APPLICATION_GRACEFULLY.original()() };
    std::process::abort()
}

/// `memmove(to, from, length)`.
fn move_bytes(from: u32, to: u32, length: u32) {
    if length != 0 {
        unsafe { std::ptr::copy(from as *const u8, to as *mut u8, length as usize) };
    }
}

/// Gives the unconstructed string at `string` an empty buffer of `size` bytes, without writing a terminator
/// (`0x00401d2d`). A `size` of zero is a length error.
pub(crate) fn construct_buffer(string: u32, size: u32) {
    if size == 0 {
        length_error();
    }
    let buffer = std_vectors::allocate(size);
    save_to_memory(string, buffer);
    save_to_memory(string + 4, buffer);
    save_to_memory(string + 8, buffer.wrapping_add(size));
}

/// The same as [`construct_buffer`] over zeroed words (`0x00404cf4`). Returns `string`.
pub(crate) fn construct_reserved(string: u32, size: u32) -> u32 {
    save_to_memory(string, [0u32; 3]);
    construct_buffer(string, size);
    string
}

/// Default constructor (`0x00404d5e`): zeroes the words, allocates an 8-byte buffer and writes the leading NUL.
/// Returns `string`.
pub(crate) fn construct_default(string: u32) -> u32 {
    construct_reserved(string, 8);
    save_to_memory(get_from_memory::<u32>(string), 0u8);
    string
}

/// Constructs the string at `string` over a copy of the bytes `[first, last)` (`0x00401a94`, `0x00401cab`,
/// `0x00401da8`). Returns its end.
pub(crate) fn construct_range(string: u32, first: u32, last: u32) -> u32 {
    let length = last.wrapping_sub(first);
    construct_buffer(string, length.wrapping_add(1));
    let buffer: u32 = get_from_memory(string);
    move_bytes(first, buffer, length);
    let end = buffer.wrapping_add(length);
    save_to_memory(string + 4, end);
    save_to_memory(end, 0u8);
    end
}

/// The copy constructor (`0x0040495e`). Returns `string`.
pub(crate) fn construct_copy(string: u32, source: u32) -> u32 {
    save_to_memory(string, [0u32; 3]);
    construct_range(string, get_from_memory(source), get_from_memory(source + 4));
    string
}

/// Constructs the string at `string` from a NUL-terminated C string at `cstr` (`0x0040505a`). Returns `string`.
pub(crate) fn construct_cstr(string: u32, cstr: u32) -> u32 {
    save_to_memory(string, [0u32; 3]);
    let mut len = 0u32;
    while get_from_memory::<u8>(cstr.wrapping_add(len)) != 0 {
        len = len.wrapping_add(1);
    }
    construct_range(string, cstr, cstr.wrapping_add(len));
    string
}

/// `erase(first, last)` (`0x00404b60`): moves the tail and its terminator down to `first`. Returns `first`.
pub(crate) fn erase_range(string: u32, first: u32, last: u32) -> u32 {
    if first != last {
        let end: u32 = get_from_memory(string + 4);
        move_bytes(last, first, end.wrapping_sub(last).wrapping_add(1));
        save_to_memory(string + 4, get_from_memory::<u32>(string + 4).wrapping_add(first.wrapping_sub(last)));
    }
    first
}

/// `append(first, last)` (`0x004055f1`, `0x00405c1f`, `0x00405cc0`, `0x00405eff`). A string that outgrows its buffer moves to one of
/// `size + max(size, added) + 1` bytes. Returns `string`.
///
/// A string with no buffer at all takes one too; vanilla writes through null there.
pub(crate) fn append_range(string: u32, first: u32, last: u32) -> u32 {
    if first == last {
        return string;
    }
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(string);
    let size = end.wrapping_sub(begin);
    let added = last.wrapping_sub(first);
    if added > u32::MAX - 1 || size > u32::MAX - 1 - added {
        length_error();
    }
    if size + added < capacity_end.wrapping_sub(begin) {
        // The new terminator is written before the first new byte replaces the old one.
        move_bytes(first + 1, end + 1, added - 1);
        save_to_memory(end + added, 0u8);
        save_to_memory(end, get_from_memory::<u8>(first));
        save_to_memory(string + 4, end + added);
    } else {
        let capacity = size.max(added).wrapping_add(size).wrapping_add(1);
        let buffer = std_vectors::allocate(capacity);
        move_bytes(begin, buffer, size);
        move_bytes(first, buffer + size, added);
        save_to_memory(buffer + size + added, 0u8);
        vanilla_pool::free(begin, capacity_end.wrapping_sub(begin));
        save_to_memory(string, [buffer, buffer + size + added, buffer.wrapping_add(capacity)]);
    }
    string
}

/// `assign(first, last)` (`0x00404c52`, `0x00406c55`): overwrites the bytes the string already has, then appends the
/// rest of the range or erases the rest of the string. Returns `string`.
pub(crate) fn assign_range(string: u32, first: u32, last: u32) -> u32 {
    let mut source = first;
    let mut cursor: u32 = get_from_memory(string);
    while source != last {
        if cursor == get_from_memory::<u32>(string + 4) {
            return append_range(string, source, last);
        }
        save_to_memory(cursor, get_from_memory::<u8>(source));
        source += 1;
        cursor += 1;
    }
    erase_range(string, cursor, get_from_memory(string + 4));
    string
}

/// `assign(other)` (`0x004ab456`). Returns `string`.
pub(crate) fn assign(string: u32, source: u32) -> u32 {
    if string != source {
        assign_range(string, get_from_memory(source), get_from_memory(source + 4));
    }
    string
}

/// `resize(new_size, fill)` (`0x0044f13a`): shrinks by moving the terminator down to `begin + new_size`, or grows by
/// reallocating (with the same `size + max(size, added) + 1` rule as [`append_range`]) and filling the added bytes
/// with `fill`.
pub(crate) fn resize(string: u32, new_size: u32, fill: u8) {
    let [begin, end, capacity_end]: [u32; 3] = get_from_memory(string);
    let size = end.wrapping_sub(begin);
    if new_size <= size {
        let new_end = begin.wrapping_add(new_size);
        if new_end != end {
            save_to_memory(new_end, get_from_memory::<u8>(end));
            save_to_memory(string + 4, new_end);
        }
        return;
    }
    let added = new_size.wrapping_sub(size);
    if added > u32::MAX - 1 || size > u32::MAX - 1 - added {
        length_error();
    }
    let cap_minus_one = capacity_end.wrapping_sub(begin).wrapping_sub(1);
    if new_size > cap_minus_one {
        let new_len = size.max(added).wrapping_add(size);
        if new_len > u32::MAX - 1 {
            length_error();
        }
        let alloc_size = new_len.max(size).wrapping_add(1);
        let buffer = if alloc_size == 0 { 0 } else { std_vectors::allocate(alloc_size) };
        move_bytes(begin, buffer, size);
        let new_end = buffer.wrapping_add(size);
        save_to_memory(new_end, 0u8);
        vanilla_pool::free(begin, capacity_end.wrapping_sub(begin));
        save_to_memory(string, [buffer, new_end, buffer.wrapping_add(alloc_size)]);
    }
    let cur_end: u32 = get_from_memory(string + 4);
    for i in 1..added {
        save_to_memory(cur_end.wrapping_add(i), fill);
    }
    save_to_memory(cur_end.wrapping_add(added), 0u8);
    save_to_memory(cur_end, fill);
    save_to_memory(string + 4, cur_end.wrapping_add(added));
}

/// `std::string`'s buffer release (`0x004012ba`): hands the buffer of the `{begin, end, cap_end}` object at `string` back to
/// vanilla's allocator, sized `cap_end - begin`. The three words are left as they were. Any vanilla vector of plain
/// elements frees its buffer the same way.
pub(crate) fn free_buffer(string: u32) {
    let (begin, cap_end): (u32, u32) = (get_from_memory(string), get_from_memory(string + 8));
    vanilla_pool::free(begin, cap_end.wrapping_sub(begin));
}

/// The bytes of a vanilla `{begin, end}` string range, empty when it is unset (`begin` null or `end` not past it).
/// Reads volatile bytes straight from vanilla memory, so the string may be one the caller does not own.
pub(crate) fn range_bytes(begin: u32, end: u32) -> Vec<u8> {
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    (begin..end).map(get_from_memory::<u8>).collect()
}

/// [`range_bytes`] of the string object (`{begin, end, ..}`) at `address`.
pub(crate) fn object_bytes(address: u32) -> Vec<u8> {
    range_bytes(get_from_memory(address), get_from_memory(address + 4))
}

/// Whether the string objects at `a` and `b` hold the same bytes (two unset strings are equal). Compares in place, without
/// copying either string: `isClass` runs millions of times in a zoo load.
pub(crate) fn objects_equal(a: u32, b: u32) -> bool {
    let (a_begin, a_end): (u32, u32) = (get_from_memory(a), get_from_memory(a + 4));
    let (b_begin, b_end): (u32, u32) = (get_from_memory(b), get_from_memory(b + 4));
    let len = |begin: u32, end: u32| if begin == 0 || end <= begin { 0 } else { end - begin };
    let length = len(a_begin, a_end);
    length == len(b_begin, b_end) && (0..length).all(|i| get_from_memory::<u8>(a_begin + i) == get_from_memory::<u8>(b_begin + i))
}

/// The bytes of the NUL-terminated string at `address`, without the terminator.
pub(crate) fn c_string_bytes(address: u32) -> Vec<u8> {
    (address..).map(get_from_memory::<u8>).take_while(|&byte| byte != 0).collect()
}

#[repr(C)]
pub(crate) struct VanillaString {
    ptr: *mut u8,
    end: *mut u8,
    cap_end: *mut u8,
}

impl VanillaString {
    pub(crate) fn new(s: &str) -> Self {
        Self::from_bytes(s.as_bytes())
    }

    /// [`Self::new`] for arbitrary bytes (a call parameter need not be UTF-8).
    pub(crate) fn from_bytes(s: &[u8]) -> Self {
        let mut this = VanillaString { ptr: std::ptr::null_mut(), end: std::ptr::null_mut(), cap_end: std::ptr::null_mut() };
        let first = s.as_ptr() as u32;
        construct_range(&mut this as *mut VanillaString as u32, first, first + s.len() as u32);
        this
    }

    /// A zeroed instance suitable as an RVO out-parameter for a vanilla function that
    /// placement-constructs its return value at the address it's given - the callee never reads this
    /// memory before writing it, so a zeroed instance is a safe destination.
    pub(crate) fn rvo_target() -> Self {
        VanillaString { ptr: std::ptr::null_mut(), end: std::ptr::null_mut(), cap_end: std::ptr::null_mut() }
    }

    pub(crate) fn words(&self) -> [u32; 3] {
        [self.ptr as u32, self.end as u32, self.cap_end as u32]
    }

    /// Hands the string's three words to a caller that takes ownership (vanilla frees them), without running the destructor.
    pub(crate) fn release(self) -> [u32; 3] {
        let words = self.words();
        std::mem::forget(self);
        words
    }

    pub(crate) fn as_ptr(&self) -> *const u32 {
        self as *const VanillaString as *const u32
    }

    /// The string's bytes (empty when unset).
    pub(crate) fn bytes(&self) -> Vec<u8> {
        if self.ptr.is_null() || self.end <= self.ptr {
            return Vec::new();
        }
        unsafe { std::slice::from_raw_parts(self.ptr, self.end as usize - self.ptr as usize) }.to_vec()
    }

    pub(crate) fn as_str(&self) -> std::borrow::Cow<'_, str> {
        if self.ptr.is_null() || self.end <= self.ptr {
            return std::borrow::Cow::Borrowed("");
        }
        let len = self.end as usize - self.ptr as usize;
        let bytes = unsafe { std::slice::from_raw_parts(self.ptr, len) };
        String::from_utf8_lossy(bytes)
    }
}

impl Drop for VanillaString {
    fn drop(&mut self) {
        free_buffer(self as *mut VanillaString as u32);
    }
}
