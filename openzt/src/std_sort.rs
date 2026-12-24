//! The MSVC `std::sort` instantiations:
//!
//! - over 4-byte elements with a `cdecl` predicate, which every such sort in vanilla shares: the quicksort loop
//!   `0x0049d9c2`, with its heap-sort fallback (`make_heap` `0x006062a1`, `pop_heap` `0x00600e6b`), and the
//!   insertion-sort pass `0x004112df` that finishes it
//! - `BF3DSorter::sortPositions` (`0x0049f91c`), over 12-byte positions ordered by `BF3DSorter::posCompare`
//!   (`0x0049f888`), with its own copies of the same steps (`0x00623020`, `0x0062322c`, `0x006233c2`, `0x006234ee`,
//!   `0x0049fa0a`, `0x0049fa67`)
//!
//! A range is two element addresses.
//!
//! Equal elements end up in the order vanilla leaves them in, since the predicate is called on the same pairs in the
//! same order. As in vanilla, a predicate that is not a strict weak ordering walks past the range.

use openzt_detour::generated::{
    bf3dsorter::SORT_POSITIONS,
    msvc_std::{FINAL_INSERTION_SORT_0X4112DF as FINAL_INSERTION_SORT, SORT_LOOP_0X49D9C2 as SORT_LOOP},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory},
};

/// Ranges of at most this many elements are left to the insertion sort.
const INSERTION_SORT_MAX: i32 = 16;
/// The position `sortPositions` orders by distance from, a global.
const SORT_ORIGIN_RVA: u32 = 0x0023_c5d0;

/// A value `std::sort` moves about.
pub(crate) trait Element: Copy {
    const SIZE: u32;

    fn read(at: u32) -> Self;

    fn write(at: u32, value: Self);
}

impl Element for u32 {
    const SIZE: u32 = 4;

    fn read(at: u32) -> Self {
        get_from_memory(at)
    }

    fn write(at: u32, value: Self) {
        save_to_memory(at, value);
    }
}

impl Element for [i32; 3] {
    const SIZE: u32 = 12;

    fn read(at: u32) -> Self {
        get_from_memory(at)
    }

    fn write(at: u32, value: Self) {
        save_to_memory(at, value);
    }
}

/// `predicate(left, right)`: whether `left` sorts before `right`. Only `AL` of the result is defined.
type Predicate = unsafe extern "cdecl" fn(u32, u32) -> u32;

/// The predicate at `address`, which must be the address of a [`Predicate`].
fn predicate_at(address: u32) -> impl Fn(u32, u32) -> bool {
    let predicate = unsafe { std::mem::transmute::<usize, Predicate>(address as usize) };
    move |left, right| low_byte_bool(unsafe { predicate(left, right) })
}

fn read<T: Element>(at: u32) -> T {
    T::read(at)
}

fn write<T: Element>(at: u32, value: T) {
    T::write(at, value);
}

/// The elements of `[first, last)`.
fn length<T: Element>(first: u32, last: u32) -> i32 {
    last.wrapping_sub(first) as i32 / T::SIZE as i32
}

fn element<T: Element>(first: u32, index: i32) -> u32 {
    first.wrapping_add((index as u32).wrapping_mul(T::SIZE))
}

/// Sinks the hole at `hole` of the heap of `len` elements to the bottom, then raises `value` from there, no higher than
/// where the hole started.
fn adjust_heap<T: Element>(first: u32, hole: i32, len: i32, value: T, less: &impl Fn(T, T) -> bool) {
    let mut at = hole;
    let mut child = 2 * hole + 2;
    while child < len {
        if less(read(element::<T>(first, child)), read(element::<T>(first, child - 1))) {
            child -= 1;
        }
        write(element::<T>(first, at), read::<T>(element::<T>(first, child)));
        at = child;
        child = 2 * child + 2;
    }
    if child == len {
        write(element::<T>(first, at), read::<T>(element::<T>(first, child - 1)));
        at = child - 1;
    }
    let mut parent = (at - 1) / 2;
    while at > hole && less(read(element::<T>(first, parent)), value) {
        write(element::<T>(first, at), read::<T>(element::<T>(first, parent)));
        at = parent;
        parent = (at - 1) / 2;
    }
    write(element::<T>(first, at), value);
}

/// `make_heap` (`0x006062a1`).
fn make_heap<T: Element>(first: u32, last: u32, less: &impl Fn(T, T) -> bool) {
    let len = length::<T>(first, last);
    if len < 2 {
        return;
    }
    for hole in (0..=(len - 2) / 2).rev() {
        adjust_heap(first, hole, len, read(element::<T>(first, hole)), less);
    }
}

/// `pop_heap` (`0x00600e6b`): moves the top of the heap to `destination` and puts `value` into the heap in its place.
fn pop_heap<T: Element>(first: u32, last: u32, destination: u32, value: T, less: &impl Fn(T, T) -> bool) {
    write(destination, read::<T>(first));
    adjust_heap(first, 0, length::<T>(first, last), value, less);
}

fn median<T: Element>(x: T, y: T, z: T, less: &impl Fn(T, T) -> bool) -> T {
    if less(x, y) {
        if less(y, z) {
            y
        } else if less(x, z) {
            z
        } else {
            x
        }
    } else if less(x, z) {
        x
    } else if less(y, z) {
        z
    } else {
        y
    }
}

/// Puts the elements that sort before `pivot` in front of those that sort after it. Returns the boundary.
fn partition<T: Element>(mut first: u32, mut last: u32, pivot: T, less: &impl Fn(T, T) -> bool) -> u32 {
    loop {
        while less(read(first), pivot) {
            first = first.wrapping_add(T::SIZE);
        }
        last = last.wrapping_sub(T::SIZE);
        while less(pivot, read(last)) {
            last = last.wrapping_sub(T::SIZE);
        }
        if first >= last {
            return first;
        }
        let (front, back) = (read::<T>(first), read::<T>(last));
        write(first, back);
        write(last, front);
        first = first.wrapping_add(T::SIZE);
    }
}

fn quicksort<T: Element>(first: u32, mut last: u32, mut depth: i32, less: &impl Fn(T, T) -> bool) {
    while length::<T>(first, last) > INSERTION_SORT_MAX {
        if depth == 0 {
            make_heap(first, last, less);
            while length::<T>(first, last) > 1 {
                last = last.wrapping_sub(T::SIZE);
                pop_heap(first, last, last, read::<T>(last), less);
            }
            return;
        }
        depth -= 1;
        let middle = element::<T>(first, length::<T>(first, last) / 2);
        let pivot = median(read::<T>(first), read(middle), read(last - T::SIZE), less);
        let cut = partition(first, last, pivot, less);
        quicksort(cut, last, depth, less);
        last = cut;
    }
}

/// `std::sort`'s loop (`0x0049d9c2`): partitions `[first, last)` until every run is short, switching to a heap sort
/// after `depth` partitions.
pub(crate) fn sort_loop(first: u32, last: u32, depth: i32, predicate: u32) {
    quicksort(first, last, depth, &predicate_at(predicate));
}

/// Moves the elements before `at` that `value` sorts before up by one and writes `value` into the gap.
fn linear_insert<T: Element>(mut at: u32, value: T, less: &impl Fn(T, T) -> bool) {
    let mut previous = at.wrapping_sub(T::SIZE);
    while less(value, read(previous)) {
        write(at, read::<T>(previous));
        at = previous;
        previous = previous.wrapping_sub(T::SIZE);
    }
    write(at, value);
}

fn insertion_sort<T: Element>(first: u32, last: u32, less: &impl Fn(T, T) -> bool) {
    if first == last {
        return;
    }
    let mut at = first.wrapping_add(T::SIZE);
    while at != last {
        let value = read::<T>(at);
        if less(value, read(first)) {
            for index in (0..length::<T>(first, at)).rev() {
                write(element::<T>(first, index + 1), read::<T>(element::<T>(first, index)));
            }
            write(first, value);
        } else {
            linear_insert(at, value, less);
        }
        at = at.wrapping_add(T::SIZE);
    }
}

fn finish_insertion<T: Element>(first: u32, last: u32, less: &impl Fn(T, T) -> bool) {
    if length::<T>(first, last) <= INSERTION_SORT_MAX {
        insertion_sort(first, last, less);
        return;
    }
    let mut at = element::<T>(first, INSERTION_SORT_MAX);
    insertion_sort(first, at, less);
    while at != last {
        linear_insert(at, read::<T>(at), less);
        at = at.wrapping_add(T::SIZE);
    }
}

/// `std::sort`'s last pass (`0x004112df`) over `[first, last)`, whose elements are already within one short run of
/// their places.
pub(crate) fn final_insertion_sort(first: u32, last: u32, predicate: u32) {
    finish_insertion(first, last, &predicate_at(predicate));
}

/// `BF3DSorter::sortPositions`: sorts the `vector` of positions at `vector` by their distance from the position at
/// `origin`, which it first copies to vanilla's global. `posCompare` answers `<=`, so equal distances are compared as
/// vanilla compares them.
pub(crate) fn sort_positions(vector: u32, origin: u32) {
    let origin: [i32; 3] = get_from_memory(origin);
    save_to_memory(get_module_base("zoo.exe") as u32 + SORT_ORIGIN_RVA, origin);
    let distance = |position: [i32; 3]| {
        origin.iter().zip(position).fold(0i32, |sum, (&from, to)| {
            let delta = from.wrapping_sub(to);
            sum.wrapping_add(delta.wrapping_mul(delta))
        })
    };
    let closer = |left: [i32; 3], right: [i32; 3]| distance(left) <= distance(right);
    let (first, last): (u32, u32) = (get_from_memory(vector), get_from_memory(vector + 4));
    if first == last {
        return;
    }
    let depth = 2 * length::<[i32; 3]>(first, last).checked_ilog2().unwrap_or(0) as i32;
    quicksort(first, last, depth, &closer);
    finish_insertion(first, last, &closer);
}

#[detour_mod]
mod detours {
    use std::ffi::c_void;

    use super::*;

    #[detour(SORT_LOOP)]
    unsafe extern "cdecl" fn sort_loop_detour(first: *const c_void, last: *const c_void, _value_type: *const c_void, depth: i32, predicate: *const c_void) {
        sort_loop(first as u32, last as u32, depth, predicate as u32);
    }

    #[detour(SORT_POSITIONS)]
    unsafe extern "cdecl" fn sort_positions_detour(vector: *const i32, origin: *const u32) {
        sort_positions(vector as u32, origin as u32);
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
