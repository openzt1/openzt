//! The MSVC `std::sort` instantiation over 4-byte elements with a `cdecl` predicate, which every such sort in vanilla
//! shares: the quicksort loop `0x0049d9c2`, with its heap-sort fallback (`make_heap` `0x006062a1`, `pop_heap`
//! `0x00600e6b`), and the insertion-sort pass `0x004112df` that finishes it. A range is two element addresses.
//!
//! Equal elements end up in the order vanilla leaves them in, since the predicate is called on the same pairs in the
//! same order. As in vanilla, a predicate that is not a strict weak ordering walks past the range.

use openzt_detour::generated::msvc_std::{FINAL_INSERTION_SORT_0X4112DF as FINAL_INSERTION_SORT, SORT_LOOP_0X49D9C2 as SORT_LOOP};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::util::{get_from_memory, low_byte_bool, save_to_memory};

/// Ranges of at most this many elements are left to the insertion sort.
const INSERTION_SORT_MAX: i32 = 16;
const ELEMENT: u32 = 4;

/// `predicate(left, right)`: whether `left` sorts before `right`. Only `AL` of the result is defined.
type Predicate = unsafe extern "cdecl" fn(u32, u32) -> u32;

#[derive(Clone, Copy)]
struct Less(Predicate);

impl Less {
    /// `address` must be the address of a [`Predicate`].
    fn at(address: u32) -> Self {
        Less(unsafe { std::mem::transmute::<usize, Predicate>(address as usize) })
    }

    fn call(self, left: u32, right: u32) -> bool {
        low_byte_bool(unsafe { (self.0)(left, right) })
    }
}

fn read(at: u32) -> u32 {
    get_from_memory(at)
}

fn write(at: u32, value: u32) {
    save_to_memory(at, value);
}

/// The elements of `[first, last)`.
fn length(first: u32, last: u32) -> i32 {
    last.wrapping_sub(first) as i32 >> 2
}

fn element(first: u32, index: i32) -> u32 {
    first.wrapping_add((index as u32).wrapping_mul(ELEMENT))
}

/// Sinks the hole at `hole` of the heap of `len` elements to the bottom, then raises `value` from there, no higher than
/// where the hole started.
fn adjust_heap(first: u32, hole: i32, len: i32, value: u32, less: Less) {
    let mut at = hole;
    let mut child = 2 * hole + 2;
    while child < len {
        if less.call(read(element(first, child)), read(element(first, child - 1))) {
            child -= 1;
        }
        write(element(first, at), read(element(first, child)));
        at = child;
        child = 2 * child + 2;
    }
    if child == len {
        write(element(first, at), read(element(first, child - 1)));
        at = child - 1;
    }
    let mut parent = (at - 1) / 2;
    while at > hole && less.call(read(element(first, parent)), value) {
        write(element(first, at), read(element(first, parent)));
        at = parent;
        parent = (at - 1) / 2;
    }
    write(element(first, at), value);
}

/// `make_heap` (`0x006062a1`).
fn make_heap(first: u32, last: u32, less: Less) {
    let len = length(first, last);
    if len < 2 {
        return;
    }
    for hole in (0..=(len - 2) / 2).rev() {
        adjust_heap(first, hole, len, read(element(first, hole)), less);
    }
}

/// `pop_heap` (`0x00600e6b`): moves the top of the heap to `destination` and puts `value` into the heap in its place.
fn pop_heap(first: u32, last: u32, destination: u32, value: u32, less: Less) {
    write(destination, read(first));
    adjust_heap(first, 0, length(first, last), value, less);
}

fn median(x: u32, y: u32, z: u32, less: Less) -> u32 {
    if less.call(x, y) {
        if less.call(y, z) {
            y
        } else if less.call(x, z) {
            z
        } else {
            x
        }
    } else if less.call(x, z) {
        x
    } else if less.call(y, z) {
        z
    } else {
        y
    }
}

/// Puts the elements that sort before `pivot` in front of those that sort after it. Returns the boundary.
fn partition(mut first: u32, mut last: u32, pivot: u32, less: Less) -> u32 {
    loop {
        while less.call(read(first), pivot) {
            first = first.wrapping_add(ELEMENT);
        }
        last = last.wrapping_sub(ELEMENT);
        while less.call(pivot, read(last)) {
            last = last.wrapping_sub(ELEMENT);
        }
        if first >= last {
            return first;
        }
        let (front, back) = (read(first), read(last));
        write(first, back);
        write(last, front);
        first = first.wrapping_add(ELEMENT);
    }
}

fn quicksort(first: u32, mut last: u32, mut depth: i32, less: Less) {
    while length(first, last) > INSERTION_SORT_MAX {
        if depth == 0 {
            make_heap(first, last, less);
            while length(first, last) > 1 {
                last = last.wrapping_sub(ELEMENT);
                pop_heap(first, last, last, read(last), less);
            }
            return;
        }
        depth -= 1;
        let middle = element(first, length(first, last) / 2);
        let pivot = median(read(first), read(middle), read(last - ELEMENT), less);
        let cut = partition(first, last, pivot, less);
        quicksort(cut, last, depth, less);
        last = cut;
    }
}

/// `std::sort`'s loop (`0x0049d9c2`): partitions `[first, last)` until every run is short, switching to a heap sort
/// after `depth` partitions.
pub(crate) fn sort_loop(first: u32, last: u32, depth: i32, predicate: u32) {
    quicksort(first, last, depth, Less::at(predicate));
}

/// Moves the elements before `at` that `value` sorts before up by one and writes `value` into the gap.
fn linear_insert(mut at: u32, value: u32, less: Less) {
    let mut previous = at.wrapping_sub(ELEMENT);
    while less.call(value, read(previous)) {
        write(at, read(previous));
        at = previous;
        previous = previous.wrapping_sub(ELEMENT);
    }
    write(at, value);
}

fn insertion_sort(first: u32, last: u32, less: Less) {
    if first == last {
        return;
    }
    let mut at = first.wrapping_add(ELEMENT);
    while at != last {
        let value = read(at);
        if less.call(value, read(first)) {
            for index in (0..length(first, at)).rev() {
                write(element(first, index + 1), read(element(first, index)));
            }
            write(first, value);
        } else {
            linear_insert(at, value, less);
        }
        at = at.wrapping_add(ELEMENT);
    }
}

/// `std::sort`'s last pass (`0x004112df`) over `[first, last)`, whose elements are already within one short run of
/// their places.
pub(crate) fn final_insertion_sort(first: u32, last: u32, predicate: u32) {
    let less = Less::at(predicate);
    if length(first, last) <= INSERTION_SORT_MAX {
        insertion_sort(first, last, less);
        return;
    }
    let mut at = element(first, INSERTION_SORT_MAX);
    insertion_sort(first, at, less);
    while at != last {
        linear_insert(at, read(at), less);
        at = at.wrapping_add(ELEMENT);
    }
}

#[detour_mod]
mod detours {
    use std::ffi::c_void;

    use super::*;

    #[detour(SORT_LOOP)]
    unsafe extern "cdecl" fn sort_loop_detour(first: *const c_void, last: *const c_void, _value_type: *const c_void, depth: i32, predicate: *const c_void) {
        sort_loop(first as u32, last as u32, depth, predicate as u32);
    }

    #[detour(FINAL_INSERTION_SORT)]
    unsafe extern "cdecl" fn final_insertion_sort_detour(first: *const c_void, last: *const c_void, predicate: *const c_void) {
        final_insertion_sort(first as u32, last as u32, predicate as u32);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise std sort detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    static CALLS: AtomicU32 = AtomicU32::new(0);

    unsafe extern "cdecl" fn low_half_less(left: u32, right: u32) -> u32 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        0x1234_5600 | ((left & 0xffff) < (right & 0xffff)) as u32
    }

    #[test]
    fn sorts_every_length_at_every_depth() {
        for len in [0usize, 1, 2, 3, 15, 16, 17, 18, 31, 64, 257] {
            for depth in [0, 1, 2, 64] {
                let mut values: Vec<u32> = (0..len as u32).map(|index| index.wrapping_mul(0x9e37_79b9) >> 7).collect();
                let mut expected: Vec<u32> = values.iter().map(|value| value & 0xffff).collect();
                expected.sort_unstable();
                let range = values.as_mut_ptr_range();
                let (first, last) = (range.start as u32, range.end as u32);
                let predicate = low_half_less as *const () as u32;
                sort_loop(first, last, depth, predicate);
                final_insertion_sort(first, last, predicate);
                let sorted: Vec<u32> = values.iter().map(|value| value & 0xffff).collect();
                assert_eq!(sorted, expected, "length {len} depth {depth}");
            }
        }
        assert!(CALLS.load(Ordering::Relaxed) > 0);
    }
}
