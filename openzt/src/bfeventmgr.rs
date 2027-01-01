//! `BFEventMgr`: the double-buffered event queue embedded in `BFAIMgr` at `+0xa0`.
//!
//! Style 1: the `0x2c`-byte block is read and written in place, since the manager's own `BFAIMgr` code
//! (`bfaimgr_destruct`, the fixed-offset `getEvents`/`sendEvent` listener slots, `save`/`load`) reaches it by
//! raw offset. No struct; every access goes through `get_from_memory`/`save_to_memory` (volatile).
//!
//! ## Layout
//! | Offset | Member |
//! |---|---|
//! | `+0x00` | vector A `{begin, end, cap_end}` of `BFEvent` (`0x1c`-byte records) |
//! | `+0x0c` | vector B, same shape |
//! | `+0x18` | pointer to the *current* vector (`postEvent` appends here) |
//! | `+0x1c` | pointer to the *next* vector (`getEvents` reads here; `update` drains it) |
//! | `+0x20`/`+0x24`/`+0x28` | a `set<u16>` `{head, size, byte}` of event codes; nodes are `0x14` bytes |
//!
//! `load` reads and drops every saved event whose code the set holds; the other functions ignore it. The constructor
//! leaves it empty and it is filled outside this module (7 codes in a running game); `bfaimgr_destruct` tears it down.
//!
//! ## Event countdown
//! A record's `+0x18` word is its remaining ticks. `update` moves every record of the *next* vector whose
//! countdown is above 1 into the *current* vector with the countdown decremented, empties the next vector and
//! swaps the two pointers, so an event posted during tick N is first visible to `getEvents` after tick N's
//! `update` and is visible for exactly one `update` unless its countdown is above 1. `getEvents` returns records
//! whose countdown is below 2.
//!
//! ## Allocation
//! The vectors' buffers are vanilla `PoolAlloc` memory (`init` allocates `0xaf0` bytes = 100 records, growth
//! doubles), and `getEvents` appends to a vector its caller owns and later frees through vanilla. Every push
//! therefore goes through [`push_words`], which allocates and releases exactly as vanilla's growth does.

use openzt_detour::generated::{
    bfeventmgr::{CONSTRUCTOR, GET_EVENTS, INIT, LOAD, POST_EVENT, SAVE, UPDATE},
    msvc_crt::FREAD as READ_BYTES_FROM_FILE,
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE},
    standalone::{OPERATOR_NEW, WRITE_BYTES_TO_FILE},
};
use openzt_detour_macro::detour_mod;
use std::ffi::c_void;
use tracing::error;

use crate::{
    bfevent::{self, BFEVENT_SIZE},
    util::{get_from_memory, save_to_memory},
    vanilla_rbtree,
    vanilla_vector::push_words,
};

/// The vanilla layout of a `BFEventMgr`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct BFEventMgrLayout {
    pub vector_a: [u32; 3],
    pub vector_b: [u32; 3],
    /// Whether `postEvent` appends to vector A.
    pub current_is_a: u8,
    _gap_19: [u8; 0x3],
    /// The vector `getEvents` reads.
    pub reading: u32,
    /// Head of the set of event codes `load` drops.
    pub dropped_codes: u32,
    pub dropped_codes_size: u32,
    pub dropped_codes_flag: u8,
    _gap_29: [u8; 0x3],
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<BFEventMgrLayout>() == 0x2c);
    assert!(std::mem::offset_of!(BFEventMgrLayout, vector_a) == 0x0);
    assert!(std::mem::offset_of!(BFEventMgrLayout, vector_b) == 0xc);
    assert!(std::mem::offset_of!(BFEventMgrLayout, current_is_a) == 0x18);
    assert!(std::mem::offset_of!(BFEventMgrLayout, reading) == 0x1c);
    assert!(std::mem::offset_of!(BFEventMgrLayout, dropped_codes) == 0x20);
    assert!(std::mem::offset_of!(BFEventMgrLayout, dropped_codes_size) == 0x24);
    assert!(std::mem::offset_of!(BFEventMgrLayout, dropped_codes_flag) == 0x28);
};

const OFFSET_VECTOR_A: u32 = std::mem::offset_of!(BFEventMgrLayout, vector_a) as u32;
const OFFSET_VECTOR_B: u32 = std::mem::offset_of!(BFEventMgrLayout, vector_b) as u32;
const OFFSET_CURRENT: u32 = std::mem::offset_of!(BFEventMgrLayout, current_is_a) as u32;
const OFFSET_NEXT: u32 = std::mem::offset_of!(BFEventMgrLayout, reading) as u32;
const OFFSET_TREE_HEAD: u32 = std::mem::offset_of!(BFEventMgrLayout, dropped_codes) as u32;
const OFFSET_TREE_SIZE: u32 = std::mem::offset_of!(BFEventMgrLayout, dropped_codes_size) as u32;
const OFFSET_TREE_FLAG: u32 = std::mem::offset_of!(BFEventMgrLayout, dropped_codes_flag) as u32;

/// Size of the tree head node (`PoolAlloc` size class `9..=0x18`).
const TREE_HEAD_SIZE: u32 = 0x14;
/// Records `init` reserves in each vector, and the byte size of that buffer.
const RESERVED_RECORDS: u32 = 100;
const RESERVED_BYTES: u32 = 0xaf0;
/// First save version that carries event payloads (`BFEvent::load`'s gate, and `BFEventMgr::load`'s).
const MIN_SAVE_VERSION_EXCLUSIVE: u32 = 0x60;

/// Record fields the manager reads: the target id, the event code, the countdown, and the kind byte.
const RECORD_TARGET: u32 = 0x0c;
const RECORD_CODE: u32 = 0x16;
const RECORD_COUNTDOWN: u32 = 0x18;
const RECORD_KIND: u32 = 0x1b;

const VTABLE_BFEVENT: u32 = 0x0063_556c;
const VTABLE_BFEVENT_INFO: u32 = 0x0063_5568;

type Record = [u32; (BFEVENT_SIZE / 4) as usize];

fn read_record(address: u32) -> Record {
    let mut record = [0u32; (BFEVENT_SIZE / 4) as usize];
    for (index, word) in record.iter_mut().enumerate() {
        *word = get_from_memory::<u32>(address + index as u32 * 4);
    }
    record
}

/// Returns a vector buffer to the `PoolAlloc` rule vanilla applies; a null buffer is skipped (vanilla guards it).
fn free_buffer(begin: u32, capacity_bytes: u32) {
    if begin != 0 {
        unsafe { POOL_DEALLOCATE.original()(begin as *const u32, capacity_bytes) };
    }
}

/// Appends `record` to the vanilla `vector<BFEvent>` header at `vector`, growing as vanilla does.
fn push_record(vector: u32, record: Record) {
    push_words(vector, record, free_buffer);
}

fn record_count(vector: u32) -> i32 {
    (get_from_memory::<u32>(vector + 4).wrapping_sub(get_from_memory::<u32>(vector)) as i32) / BFEVENT_SIZE as i32
}

/// `BFEventMgr::BFEventMgr()` (`0x0052603f`): empty vectors, current = A and next = B, an empty filtered-code set
/// (head from `PoolAlloc`, self-linked), then `init`. The tree's flag byte is stale stack data in vanilla; it is
/// zeroed here. Returns `this`.
pub fn construct(this: u32) -> u32 {
    for offset in (0..0x18).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + OFFSET_CURRENT, this + OFFSET_VECTOR_A);
    save_to_memory(this + OFFSET_NEXT, this + OFFSET_VECTOR_B);
    save_to_memory(this + OFFSET_TREE_HEAD, 0u32);
    let head = unsafe { POOL_ALLOCATE.original()(TREE_HEAD_SIZE) } as u32;
    save_to_memory(this + OFFSET_TREE_HEAD, head);
    save_to_memory(this + OFFSET_TREE_SIZE, 0u32);
    save_to_memory(this + OFFSET_TREE_FLAG, 0u8);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    init(this);
    this
}

/// Grows the vector at `vector` to a `0xaf0`-byte buffer when its capacity is under 100 records, carrying the
/// existing records across and releasing the old buffer.
fn reserve_records(vector: u32) {
    let begin = get_from_memory::<u32>(vector);
    let end = get_from_memory::<u32>(vector + 4);
    let capacity_bytes = get_from_memory::<u32>(vector + 8).wrapping_sub(begin);
    if ((capacity_bytes as i32) / BFEVENT_SIZE as i32) as u32 >= RESERVED_RECORDS {
        return;
    }
    let count = (end.wrapping_sub(begin) as i32) / BFEVENT_SIZE as i32;
    let buffer = if begin == 0 {
        unsafe { OPERATOR_NEW.original()(RESERVED_BYTES) }
    } else {
        unsafe { POOL_ALLOCATE.original()(RESERVED_BYTES) }
    } as u32;
    if buffer == 0 {
        return;
    }
    for word in 0..(count.max(0) as u32 * BFEVENT_SIZE / 4) {
        save_to_memory(buffer + word * 4, get_from_memory::<u32>(begin + word * 4));
    }
    free_buffer(begin, (capacity_bytes as i32 / BFEVENT_SIZE as i32) as u32 * BFEVENT_SIZE);
    save_to_memory(vector, buffer);
    save_to_memory(vector + 4, buffer + count.max(0) as u32 * BFEVENT_SIZE);
    save_to_memory(vector + 8, buffer + RESERVED_BYTES);
}

/// `BFEventMgr::init()` (`0x00525f3e`): reserves 100 records in the current and then the next vector. Vanilla's
/// return value is `1` in the low byte over undefined upper bytes; callers ignore it.
pub fn init(this: u32) -> u32 {
    reserve_records(get_from_memory::<u32>(this + OFFSET_CURRENT));
    reserve_records(get_from_memory::<u32>(this + OFFSET_NEXT));
    1
}

/// `BFEventMgr::update()` (`0x00434d64`): moves records whose countdown is above 1 from the next vector to the
/// current one (countdown decremented in the source record first, then copied), empties the next vector and swaps
/// the two pointers.
pub fn update(this: u32) {
    let current = get_from_memory::<u32>(this + OFFSET_CURRENT);
    let next = get_from_memory::<u32>(this + OFFSET_NEXT);
    let mut record = get_from_memory::<u32>(next);
    while record != get_from_memory::<u32>(next + 4) {
        let countdown = get_from_memory::<u16>(record + RECORD_COUNTDOWN);
        if countdown > 1 {
            save_to_memory(record + RECORD_COUNTDOWN, countdown - 1);
            push_record(current, read_record(record));
        }
        record += BFEVENT_SIZE;
    }
    save_to_memory(next + 4, get_from_memory::<u32>(next));
    save_to_memory(this + OFFSET_CURRENT, next);
    save_to_memory(this + OFFSET_NEXT, current);
}

/// `BFEventMgr::postEvent(info)` (`0x0059d9e0`): appends an event built from the `BFEventInfo` at `info` (the
/// record without its leading vtable word) to the current vector.
pub fn post_event(this: u32, info: u32) {
    let mut record: Record = [0; (BFEVENT_SIZE / 4) as usize];
    record[0] = VTABLE_BFEVENT;
    record[1] = VTABLE_BFEVENT_INFO;
    for (word, slot) in record.iter_mut().enumerate().skip(2) {
        *slot = get_from_memory::<u32>(info + (word as u32 - 1) * 4);
    }
    push_record(get_from_memory::<u32>(this + OFFSET_CURRENT), record);
}

/// `BFEventMgr::getEvents(out, target, kind)` (`0x0043f3ea`): appends to the caller's vector every record of the
/// next vector addressed to `target` (or to id `0`), of kind `kind`, whose countdown is below 2.
pub fn get_events(this: u32, out: u32, target: i32, kind: i8) {
    let next = get_from_memory::<u32>(this + OFFSET_NEXT);
    let mut record = get_from_memory::<u32>(next);
    while record != get_from_memory::<u32>(next + 4) {
        let record_target = get_from_memory::<u32>(record + RECORD_TARGET) as i32;
        if (record_target == target || record_target == 0)
            && get_from_memory::<i8>(record + RECORD_KIND) == kind
            && get_from_memory::<u16>(record + RECORD_COUNTDOWN) < 2
        {
            push_record(out, read_record(record));
        }
        record += BFEVENT_SIZE;
    }
}

fn write_count(count: i32, file: *const i8) -> bool {
    let value = count;
    unsafe { WRITE_BYTES_TO_FILE.hooked()(&value as *const i32 as *const u32, 4, 1, file) == 1 }
}

/// `BFEventMgr::save(file)` (`0x0047afa5`): vector A then vector B, each as a count and its records, then one byte
/// that is set when the current vector is A. Stops at the first failed record.
pub fn save(this: u32, file: *const i8) -> bool {
    let mut ok = true;
    for vector in [this + OFFSET_VECTOR_A, this + OFFSET_VECTOR_B] {
        let count = record_count(vector);
        ok &= write_count(count, file);
        let mut record = get_from_memory::<u32>(vector);
        for _ in 0..count.max(0) {
            ok &= bfevent::save_at(record, file);
            if !ok {
                return false;
            }
            record += BFEVENT_SIZE;
        }
    }
    let current_is_first = u8::from(get_from_memory::<u32>(this + OFFSET_CURRENT) == this);
    let flag = current_is_first;
    let written = unsafe { WRITE_BYTES_TO_FILE.hooked()(&flag as *const u8 as *const u32, 1, 1, file) == 1 };
    written && ok
}

fn read_bytes(buffer: *mut u8, size: u32, file: *const u32) -> bool {
    unsafe { READ_BYTES_FROM_FILE.hooked()(buffer as *const u32, size, 1, file as *const u8) == 1 }
}

/// `BFEventMgr::load(file, version)` (`0x00594d17`): for versions above `0x60`, empties each vector and reads its
/// count and records, keeping those whose code is not in the set at `+0x20`, then the current-vector byte. A failed
/// record read returns false at once and leaves the pointers as they were.
pub fn load(this: u32, file: *const u32, version: u32) -> bool {
    if version <= MIN_SAVE_VERSION_EXCLUSIVE {
        return true;
    }
    let mut ok = true;
    // One count variable serves both vectors: a failed read of the second count leaves the first one's value.
    let mut count = 0i32;
    for vector in [this + OFFSET_VECTOR_A, this + OFFSET_VECTOR_B] {
        save_to_memory(vector + 4, get_from_memory::<u32>(vector));
        ok &= read_bytes(&mut count as *mut i32 as *mut u8, 4, file);
        for _ in 0..count.max(0) {
            let mut record: Record = [0; (BFEVENT_SIZE / 4) as usize];
            let address = record.as_mut_ptr() as u32;
            bfevent::construct_at(address);
            ok &= bfevent::load_at(address, file, version);
            if !ok {
                return false;
            }
            if vanilla_rbtree::rb_u16_map_find(this + OFFSET_TREE_HEAD, get_from_memory(address + RECORD_CODE)).is_none() {
                push_record(vector, read_record(address));
            }
        }
    }
    let mut current_is_first = 0u8;
    ok &= read_bytes(&mut current_is_first, 1, file);
    if current_is_first != 0 {
        save_to_memory(this + OFFSET_NEXT, this + OFFSET_VECTOR_B);
        save_to_memory(this + OFFSET_CURRENT, this + OFFSET_VECTOR_A);
    } else {
        save_to_memory(this + OFFSET_CURRENT, this + OFFSET_VECTOR_B);
        save_to_memory(this + OFFSET_NEXT, this + OFFSET_VECTOR_A);
    }
    ok
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32) -> *const u32 {
        construct(this as u32) as *const u32
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_detour(this: *const u32) -> u32 {
        init(this as u32)
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update_detour(this: *const u32) {
        update(this as u32)
    }

    #[detour(POST_EVENT)]
    unsafe extern "thiscall" fn post_event_detour(this: *const u32, info: *const u32) {
        post_event(this as u32, info as u32)
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn get_events_detour(this: *const u32, out: *const c_void, target: i32, kind: i8) {
        get_events(this as u32, out as u32, target, kind)
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const i8) -> bool {
        save(this as u32, file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        load(this as u32, file, version)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: *const u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this) };
        }

        pub(crate) fn init(this: *const u32) {
            unsafe { super::INIT_DETOUR.call(this) };
        }

        pub(crate) fn update(this: *const u32) {
            unsafe { super::UPDATE_DETOUR.call(this) }
        }

        pub(crate) fn post_event(this: *const u32, info: *const u32) {
            unsafe { super::POST_EVENT_DETOUR.call(this, info) }
        }

        pub(crate) fn get_events(this: *const u32, out: *const std::ffi::c_void, target: i32, kind: i8) {
            unsafe { super::GET_EVENTS_DETOUR.call(this, out, target, kind) }
        }

        pub(crate) fn save(this: *const u32, file: *const i8) -> bool {
            unsafe { super::SAVE_DETOUR.call(this, file) }
        }

        pub(crate) fn load(this: *const u32, file: *const u32, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this, file, version) }
        }
    }
}

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init_detours() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfeventmgr detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) use super::detours::test_real::*;

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
