//! `BFEntity`'s constructor (`0x412693`) and non-deleting destructor (`0x41df2e`), the base of every entity
//! class: `BFUnit`, `BFOverlay` and `ZTScenery` call them first/last, and `BFEntityType::createEntity` builds a
//! bare `BFEntity` with the constructor. The object is `0x154`
//! bytes and is still read and written by un-ported vanilla code, so it keeps vanilla's layout and is built in
//! place (style 1). Every string, vector and container inside is built through vanilla's own helpers, except the
//! embedded behavior set's strings, vectors and parsed call object, whose buffers are Rust-allocated
//! (`owned_strings.rs`, `bfscriptmgr.rs`).
//!
//! ## Layout written by the constructor
//! `+0x00` vtable (`BFEventListenerInterface`'s while building, `BFEntity`'s at the end, since derived
//! constructors overwrite it afterwards); `+0x04..+0x10` a `vector<BFEvent>`; `+0x14` the embedded
//! `BFBehaviorSet` (`0x60` bytes, see `bfbehaviorset.rs`); `+0x74` a `GXMixer` (`0x68` bytes); `+0xdc` a
//! `BFBSCall` (a string with a Rust-owned buffer plus the flag byte at `+0xe8`; see `set_pending_bs`); `+0xf8`/`+0xf9` flag bytes (0 and 1); `+0xfc` the colour choices vector, left empty and never
//! constructed; `+0x108` a byte vector of capacity 8 whose first byte is 0; `+0x114..+0x124` position and
//! height; `+0x128` the entity type; `+0x13c..+0x146` flag bytes.
//!
//! ## Differences from vanilla
//! - Bytes vanilla does not write (`+0x68`, `+0x141`, `+0x147..+0x154`, the tails of the helper objects) keep
//!   whatever the allocation held.
//!
//! ## Destructor
//! Sets the base vtable (so virtual calls during teardown reach `BFEntity`), frees the strings at `+0x108`,
//! `+0xfc` and the `BFBSCall`'s at `+0xdc`, tears down the `GXMixer`, then the embedded set
//! (`bfbehaviorset::destroy_set_members`) and the `vector<BFEvent>` at `+0x04`. The mixer teardown is inlined in
//! vanilla: the `deque<GXMixerChain>` is cleared between its first and last iterators, then freed; the vector at
//! `+0x80` is destroyed; the vector at `+0x74` has the reference count (`+0x20`) of each non-null entry
//! decremented before its buffer is freed. Everything is freed through vanilla's own helpers.

use openzt_detour::generated::{
    bfentity::{CLEAR_BS, CLEAR_QUEUE, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, LOAD, SAVE, SET_BS, SET_BSNEW, SET_NAME, SET_QUEUED_CALL, SET_QUEUED_CALL_NEW},
    standalone::{CRT_ISMBCGRAPH, OPERATOR_DELETE},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfbehaviorset::{clear_string, construct_set_members, destroy_set_members, BfBehaviorSet},
    bfscriptmgr::{clear_call_args, read_file_bytes, reset_call, write_file_bytes, write_file_string, RawString},
    msvc_deque::{self, MsvcDeque, MIXER_QUEUE_BLOCK_BYTES},
    owned_strings::{free_buffer, string_construct, string_fill_new, string_release, string_assign, StringSlot},
    std_vectors,
    util::{get_from_memory, ref_from_memory},
    zthabitat::habitat::name_has_meaningful_byte,
    vanilla_string::VanillaString,
    write_live,
};

pub(crate) mod draw;
pub(crate) mod geometry;
pub(crate) mod leaves;
pub(crate) mod lifecycle;
pub(crate) mod orientation;
pub(crate) mod tick;

pub(crate) const BFENTITY_SIZE: usize = 0x154;
/// Vtable offset of `getIdleAnim`.
const VTABLE_GET_IDLE_ANIM: u32 = 0x8c;
const VTABLE_BASE: u32 = 0x0063_21a4;
const VTABLE_BFENTITY: u32 = 0x0062_d4b4;

const EMBEDDED_SET: u32 = 0x14;
const MIXER: u32 = 0x74;
const BS_CALL: u32 = 0xdc;

unsafe fn write<T>(address: u32, value: T) {
    unsafe { (address as *mut T).write_volatile(value) };
}

/// Builds a `BFEntity` in place at `this` (`0x154` bytes of uninitialised memory) for `entity_type`.
pub(crate) unsafe fn construct_entity(this: u32, entity_type: u32) {
    unsafe {
        write(this, VTABLE_BASE);
        for offset in [0x04u32, 0x08, 0x0c] {
            write(this + offset, 0u32);
        }
        write(this + 0x10, 0u8);
        write(this + 0x11, 0u8);

        construct_set_members(this + EMBEDDED_SET);

        crate::gxmixer::construct(this + MIXER);

        // The pending `BFBSCall` is an empty string of capacity 8 and a flag byte (`+0xe8`) of 1. Its buffer is
        // Rust-owned: only this module and `set_pending_bs` write the string, and vanilla only truncates it.
        string_construct((this + BS_CALL) as StringSlot, 8);
        write(this + BS_CALL + 0xc, 1u8);

        write(this + 0xec, 0u32);
        write(this + 0xf4, 0u32);
        write(this + 0xf8, 0u8);
        write(this + 0xf9, 1u8);
        for offset in [COLOUR_CHOICES, COLOUR_CHOICES + 4, COLOUR_CHOICES + 8] {
            write(this + offset, 0u32);
        }

        // The name is an empty byte string of capacity 8 with a Rust-owned buffer; `set_name` and `load` are its only
        // writers.
        string_construct((this + NAME) as StringSlot, 8);

        for offset in [POSITION, POSITION + 4, POSITION + 8, 0x120] {
            write(this + offset, 0u32);
        }
        write(this + 0x128, entity_type);
        write(this + 0x130, 0u32);
        write(this + AI_CLOCK_STAMP, 0u32);
        for offset in [REMOVED, 0x13d, 0x142, 0x143, 0x144, 0x145, 0x146] {
            write(this + offset, 0u8);
        }
        for offset in [0x13eu32, VISIBLE, 0x140] {
            write(this + offset, 1u8);
        }
        write(this, VTABLE_BFENTITY);
    }
}

unsafe fn read(address: u32) -> u32 {
    unsafe { (address as *const u32).read_volatile() }
}

/// Tears down the `GXMixer` at `mixer` without freeing it. The teardown is inlined in vanilla: the `deque<GXMixerChain>`
/// is cleared between its first and last iterators, then freed; the vector at `+0xc` is destroyed; the vector at `+0` has
/// the reference count (`+0x20`) of each non-null entry decremented before its buffer is freed.
pub(crate) unsafe fn destroy_mixer(mixer: u32) {
    unsafe {
        let deque = mixer + 0x18;
        msvc_deque::destroy_mixer_chains([read(deque), read(deque + 4), read(deque + 8), read(deque + 0xc)], read(deque + 0x10));
        MsvcDeque::new(deque, MIXER_QUEUE_BLOCK_BYTES).destroy();
        std_vectors::mixer_links_destroy(mixer + 0xc);

        let mut entry = read(mixer);
        let end = read(mixer + 4);
        while entry != end {
            let link = read(entry);
            if link != 0 {
                write(link + 0x20, read(link + 0x20).wrapping_sub(1));
            }
            entry += 12;
        }
        std_vectors::free_buffer(mixer, std_vectors::MIXER_LINK_SIZE);
    }
}

/// Tears down the `BFEntity` at `this` without freeing it.
pub(crate) unsafe fn destroy_entity(this: u32) {
    unsafe {
        write(this, VTABLE_BFENTITY);

        string_release((this + NAME) as StringSlot);
        let begin = read(this + COLOUR_CHOICES);
        crate::vanilla_pool::free(begin, read(this + COLOUR_CHOICES + 8).wrapping_sub(begin));

        string_release((this + BS_CALL) as StringSlot);

        destroy_mixer(this + MIXER);

        destroy_set_members(this + EMBEDDED_SET);
        std_vectors::free_buffer(this + 4, std_vectors::EVENT_SIZE);
    }
}

/// `BFEntity::setBS(name, callFlag, force, clearMode)`: replaces the entity's current behavior set with
/// `name`. Unless a finished, unforced set is already running (`running` set, `+0x6c` clear, `force` 0), it tears
/// down the child, call list, strings and parsed call, resets the flags, assigns the name (the entity's `+0x6c`
/// byte becomes `call_flag`), loads the script when the name is non-empty, clears the mixer by `clear_mode`
/// (`0` total, `1` everything, else untouched) and requests a restart when forced. Returns whether the
/// script loaded. `name` is passed by value and its buffer is freed to the pool on return, as vanilla does.
pub(crate) unsafe fn set_bs(this: u32, name: RawString, call_flag: u8, force: u8, clear_mode: i32) -> bool {
    let mut loaded = false;
    let set = unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET) };
    if set.running == 0 || set.replaceable != 0 || force != 0 {
        write_live!(set, running, 0u8);
        unsafe {
            set.kill_child();
            set.erase_list();
            set.clear();
            clear_string(std::ptr::addr_of!(set.name));
        }
        write_live!(set, replaceable, 1u8);
        unsafe {
            clear_string(std::ptr::addr_of!(set.current_call));
            reset_call(std::ptr::addr_of!(set.call) as *const u32);
            set.erase_list();
            set.kill_child();
        }
        write_live!(set, loaded, 0u8);
        write_live!(set, call_done, 0u8);
        write_live!(set, running, 0u8);
        write_live!(set, restart_requested, 0u8);
        unsafe {
            write(this + 0xf8, 0u8);
            write(this + 0xf9, 1u8);
            set.set_name(&name);
        }
        write_live!(set, replaceable, call_flag);
        if name.begin != name.end {
            loaded = unsafe { set.load() };
            match clear_mode {
                0 => unsafe { crate::gxmixer::total_clear(this + MIXER) },
                1 => unsafe { crate::gxmixer::clear_all(this + MIXER) },
                _ => {}
            }
        }
        if force != 0 {
            write_live!(set, restart_requested, 1u8);
        }
    }
    unsafe { free_buffer(name.begin as *mut u8, (name.capacity as usize).wrapping_sub(name.begin as usize), 1) };
    loaded
}

/// `set_bs`, except that under the live battery an installed [`set_bs_override`] hook may answer in its place.
/// `setBSNew` reaches `setBS` through here, as vanilla's `setBSNew` reaches the hooked `setBS` address.
pub(crate) unsafe fn set_bs_overridable(this: u32, name: RawString, call_flag: u8, force: u8, clear_mode: i32) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    {
        if let Some(hook) = set_bs_override::HOOK.lock().ok().and_then(|hook| *hook) {
            if let Some(answer) = hook(this, name.begin as u32, name.end as u32, call_flag as i8, force as i8, clear_mode) {
                return answer;
            }
        }
    }
    unsafe { set_bs(this, name, call_flag, force, clear_mode) }
}

/// A Rust-owned string holding `bytes`, as the by-value argument words a callee takes and releases.
pub(crate) unsafe fn new_owned_name(bytes: &[u8]) -> RawString {
    let mut slot: [*mut u8; 3] = [std::ptr::null_mut(); 3];
    unsafe { string_fill_new(&mut slot, bytes, 1) };
    RawString { begin: slot[0], end: slot[1], capacity: slot[2] }
}

/// `ZTAnimal::setPendingBS(name, callFlag, force)` (`0x4300f6`): when the pending-call flag (`+0xe8`) is set or
/// `force` is, stores `name` as the pending call string (`+0xdc`) and sets the flag to `call_flag`. Returns whether
/// it stored it. `name` is passed by value and its buffer is released on return, stored or not. Vanilla copies
/// over the existing text and appends the remainder, so only the buffer's capacity can differ from the port's.
pub(crate) unsafe fn set_pending_bs(this: u32, name: RawString, call_flag: u8, force: u8) -> bool {
    let stored = unsafe { read(this + BS_CALL + 0xc) } as u8 != 0 || force != 0;
    if stored {
        let text = unsafe { string_bytes(name.begin as u32, name.end as u32) };
        unsafe {
            string_assign((this + BS_CALL) as StringSlot, &text);
            write(this + BS_CALL + 0xc, call_flag);
        }
    }
    unsafe { free_buffer(name.begin as *mut u8, (name.capacity as usize).wrapping_sub(name.begin as usize), 1) };
    stored
}

unsafe fn string_bytes(begin: u32, end: u32) -> Vec<u8> {
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(begin as *const u8, (end - begin) as usize) }.to_vec()
}

/// `BFEntity::setBSNew(name, callFlag, force, clearMode)`: when `name` equals the set's current name, returns
/// true and does nothing. Otherwise runs `setBS` on a copy of `name`, and when the call queued at `+0xdc`
/// (read before `setBS`) equals `name`, queues an empty call (`0x4300f6`, call flag 1, forced). Returns `setBS`'s
/// result. `name` is passed by value and its buffer is released on return, as vanilla does.
pub(crate) unsafe fn set_bs_new(this: u32, name: RawString, call_flag: u8, force: u8, clear_mode: i32) -> bool {
    let set = unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET) };
    let wanted = unsafe { string_bytes(name.begin as u32, name.end as u32) };
    let current = unsafe { string_bytes(set.name.begin as u32, set.name.end as u32) };
    let queued = unsafe { string_bytes(read(this + BS_CALL), read(this + BS_CALL + 4)) };

    let result = if wanted == current {
        true
    } else {
        // `setBS` frees the string it is given, so it gets a copy of its own.
        let copy_words = unsafe { new_owned_name(&wanted) };
        let loaded = unsafe { set_bs_overridable(this, copy_words, call_flag, force, clear_mode) };
        if queued == wanted {
            unsafe { set_pending_bs(this, new_owned_name(b""), 1, 1) };
        }
        loaded
    };
    unsafe { free_buffer(name.begin as *mut u8, (name.capacity as usize).wrapping_sub(name.begin as usize), 1) };
    result
}

/// `BFEntity::setQueuedCallNew(name, callFlag, force)` (`0x4301b7`): when `name` equals the embedded set's current
/// name (`+0x54`) it queues nothing and returns false; otherwise it queues a copy through `setQueuedCall` and
/// returns that result. `name` is passed by value and its buffer is released on return, as vanilla does.
pub(crate) unsafe fn set_queued_call_new(this: u32, name: RawString, call_flag: u8, force: u8) -> bool {
    #[cfg(feature = "reimplementation-tests")]
    {
        if let Some(hook) = set_queued_call_new_override::HOOK.lock().ok().and_then(|hook| *hook) {
            if let Some(answer) = hook(this, name.begin as u32, name.end as u32, call_flag, force) {
                unsafe {
                    free_buffer(name.begin as *mut u8, (name.capacity as usize).wrapping_sub(name.begin as usize), 1);
                }
                return answer;
            }
        }
    }
    let set = unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET) };
    let wanted = unsafe { string_bytes(name.begin as u32, name.end as u32) };
    let current = unsafe { string_bytes(set.name.begin as u32, set.name.end as u32) };
    let queued = if wanted == current {
        false
    } else {
        unsafe { set_pending_bs(this, new_owned_name(&wanted), call_flag, force) }
    };
    unsafe { free_buffer(name.begin as *mut u8, (name.capacity as usize).wrapping_sub(name.begin as usize), 1) };
    queued
}

pub(crate) use crate::ztworld::entity::entity_offsets::{AI_CLOCK_STAMP, COLOUR_CHOICES, ENTITY_TYPE, ID, NAME, POSITION, REMOVED, ROTATION, VISIBLE};
const ID_BUCKET: u32 = 0x148;
const ID_BUCKET_RESERVED: u32 = 0x14c;
/// `GLOBAL_ZTAIMgr`, `GLOBAL_ZTApp`'s lazily set word, the app object, and the counter that numbers entities of
/// pre-`0xb` saves.
const GLOBAL_ZTAIMGR: u32 = 0x0063_8098;
pub(crate) const APP_GUARD: u32 = 0x0063_8154;
pub(crate) const APP_GUARD_INIT: u32 = 0x0044_1880;
pub(crate) const APP: u32 = 0x0063_8148;
const APP_KEEP_NAME_FLAG: u32 = 0x4d0;
const ENTITY_ID_COUNTER: u32 = 0x0063_8738;
const STRING_LIMIT: u32 = 0x1000;

/// `BFEntity::save`: position, rotation, id, name string, visible byte, `+0x138`, `+0x13c`, the behavior set,
/// then the `+0xfc` byte buffer as a count and one write per byte. Every write is attempted whatever came
/// before; the result is whether all succeeded.
pub(crate) unsafe fn save_entity(this: u32, file: *const i8) -> bool {
    let write = |address: u32, size: u32| unsafe { write_file_bytes(address as *const u8, size, file) };
    let mut ok = write(this + POSITION, 0xc);
    ok &= write(this + ROTATION, 4);
    ok &= write(this + ID, 4);
    ok &= unsafe { write_file_string(file, (this + NAME) as *const RawString) };
    if cfg!(feature = "experimental") {
        let name = unsafe { string_bytes(read(this + NAME), read(this + NAME + 4)) };
        crate::save_trailer::note_entity_name(unsafe { read(this + ID) }, unsafe { read(this + ENTITY_TYPE) }, &name);
    }
    ok &= write(this + VISIBLE, 1);
    ok &= write(this + AI_CLOCK_STAMP, 4);
    ok &= write(this + REMOVED, 1);
    ok &= unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET).save(file) };
    let length = unsafe { read(this + COLOUR_CHOICES + 4).wrapping_sub(read(this + COLOUR_CHOICES)) };
    ok &= unsafe { write_file_bytes(std::ptr::addr_of!(length) as *const u8, 4, file) };
    for index in 0..length {
        ok &= write(unsafe { read(this + COLOUR_CHOICES) } + index, 1);
    }
    ok
}

/// A length-prefixed string as `load` reads it: `(all reads succeeded, bytes)`. `None` when the length cannot
/// be read or is at least `0x1000`. A short read of the bytes still yields the (zeroed) bytes and fails.
unsafe fn read_prefixed_bytes(file: *const u8) -> (bool, Option<Vec<u8>>) {
    let mut length = 0u32;
    if !unsafe { read_file_bytes(std::ptr::addr_of_mut!(length) as *mut u8, 4, file) } || length >= STRING_LIMIT {
        return (false, None);
    }
    let mut bytes = vec![0u8; length as usize];
    let ok = length == 0 || unsafe { read_file_bytes(bytes.as_mut_ptr(), length, file) };
    (ok, Some(bytes))
}

/// Which parts of a saved entity a given save `version` carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct LoadGates {
    id: bool,
    /// Saves up to `0xa` renumber a typed entity's id from the global counter.
    renumber_id: bool,
    legacy_behavior_name: bool,
    visible_and_field_138: bool,
    flag_13c: bool,
    behavior_set: bool,
    extra_bytes: bool,
}

impl LoadGates {
    const fn for_version(version: u32) -> Self {
        Self {
            id: version >= 7,
            renumber_id: version >= 7 && version <= 0xa,
            legacy_behavior_name: version < 0x3f,
            visible_and_field_138: version >= 0x23,
            flag_13c: version >= 0x3a,
            behavior_set: version >= 0x3f,
            extra_bytes: version >= 0x43,
        }
    }
}

/// The behavior name `load` hands to `setBS`: saves up to `0x16` call `bRunFromPredator` `bAvoidPredator`.
fn migrate_legacy_behavior_name(version: u32, name: Vec<u8>) -> Vec<u8> {
    if version <= 0x16 && name == b"bAvoidPredator" {
        b"bRunFromPredator".to_vec()
    } else {
        name
    }
}

/// `BFEntity::load(file, version)`. Fields appear by version: position and rotation always; the id from `7`
/// (saves older than `0xb` renumber it from a global counter); a name string, kept only when the app's
/// keep-name flag is set; from `0x23` the visible byte and `+0x138` (defaulted from `ZTAIMgr` when 0); from
/// `0x3a` `+0x13c`; from `0x3f` the behavior set; from `0x43` the `+0xfc` byte buffer. Before `0x3f` a legacy
/// behavior name follows the name string (`bAvoidPredator` is renamed in saves older than `0x17`); when it is
/// non-empty the mixer is cleared and `setBS` runs with it. Each read after the first failure that vanilla
/// still performs is still performed. The result is whether everything read.
pub(crate) unsafe fn load_entity(this: u32, file: *const u8, version: u32) -> bool {
    let read_into = |address: u32, size: u32| unsafe { read_file_bytes(address as *mut u8, size, file) };
    let gates = LoadGates::for_version(version);

    let mut position = [0i32; 3];
    let mut ok = unsafe { read_file_bytes(position.as_mut_ptr() as *mut u8, 0xc, file) };
    unsafe { orientation::set_world_pos(this, position.as_ptr() as u32) };
    ok &= read_into(this + ROTATION, 4);
    if gates.id {
        ok &= read_into(this + ID, 4);
        if gates.renumber_id && unsafe { read(this + ENTITY_TYPE) } != 0 {
            let id = unsafe { read(ENTITY_ID_COUNTER) }.wrapping_add(1);
            unsafe {
                write(ENTITY_ID_COUNTER, id);
                write(this + ID, id);
            }
        }
    }
    if !ok {
        return false;
    }

    let modulus = unsafe { read(read(GLOBAL_ZTAIMGR) + crate::ztaimgr::manager::aimgr_offsets::STATUS_PERIOD) } as i32;
    let bucket = if modulus <= 0 { 0 } else { (unsafe { read(this + ID) } as i32).wrapping_rem(modulus) as u32 };
    unsafe {
        write(this + ID_BUCKET, bucket);
        write(this + ID_BUCKET_RESERVED, 0u32);
    }

    let (read_ok, name) = unsafe { read_prefixed_bytes(file) };
    ok &= read_ok;
    if !ok {
        return false;
    }
    let name = name.unwrap_or_default();
    unsafe {
        if read(APP_GUARD) == 0 {
            write(APP_GUARD, APP_GUARD_INIT);
        }
        let keep_name = get_from_memory::<u8>(APP + APP_KEEP_NAME_FLAG) != 0
            || (cfg!(feature = "experimental") && crate::save_trailer::keep_entity_name(read(this + ID)));
        if keep_name {
            string_assign((this + NAME) as StringSlot, &name);
        }
    }

    if gates.legacy_behavior_name {
        let (read_ok, legacy) = unsafe { read_prefixed_bytes(file) };
        ok &= read_ok;
        if !ok {
            return false;
        }
        let legacy = migrate_legacy_behavior_name(version, legacy.unwrap_or_default());
        if !legacy.is_empty() {
            let string = VanillaString::from_bytes(&legacy);
            let base = string.as_ptr() as u32;
            let name = RawString { begin: unsafe { read(base) } as *const u8, end: unsafe { read(base + 4) } as *const u8, capacity: unsafe { read(base + 8) } as *const u8 };
            // `setBS` takes the string by value and frees it.
            std::mem::forget(string);
            unsafe {
                crate::gxmixer::clear_all(this + MIXER);
                set_bs(this, name, 1, 1, 2);
            }
        }
    }

    if gates.visible_and_field_138 {
        ok &= read_into(this + VISIBLE, 1);
        ok &= read_into(this + AI_CLOCK_STAMP, 4);
        if unsafe { read(this + AI_CLOCK_STAMP) } == 0 {
            unsafe { write(this + AI_CLOCK_STAMP, read(read(GLOBAL_ZTAIMGR) + crate::ztaimgr::manager::aimgr_offsets::CLOCK)) };
        }
    }
    if gates.flag_13c {
        ok &= read_into(this + REMOVED, 1);
    }
    if gates.behavior_set {
        ok &= unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET).load_file(file, version, this as i32) };
    }
    if !ok {
        return false;
    }

    if gates.extra_bytes {
        let existing = unsafe { read(this + COLOUR_CHOICES + 4).wrapping_sub(read(this + COLOUR_CHOICES)) };
        let mut count = 0u32;
        ok &= unsafe { read_file_bytes(std::ptr::addr_of_mut!(count) as *mut u8, 4, file) };
        if !ok {
            return false;
        }
        let mut discarded = 0u8;
        for index in 0..count {
            ok &= if index < existing {
                read_into(unsafe { read(this + COLOUR_CHOICES) } + index, 1)
            } else {
                unsafe { read_file_bytes(&mut discarded, 1, file) }
            };
            if !ok {
                return false;
            }
        }
    }
    true
}

/// `BFEntity::setName(name)` (`0x449215`, `name` a pointer to a `{begin, end, cap}` string): replaces the entity's
/// name (`+0x108`) with `name` when at least one of its bytes is meaningful (see
/// `habitat::name_has_meaningful_byte`: a DBCS lead byte, a CRT graphic character, or on code page 932 a byte in
/// `0xa1..=0xdf`). An empty, all-blank or self-assigned name changes nothing. Vanilla overwrites the existing
/// bytes and appends or truncates; only the buffer's capacity can differ from the port's.
pub(crate) unsafe fn set_name(this: u32, name: u32) {
    let text = unsafe { string_bytes(read(name), read(name + 4)) };
    if text.is_empty() {
        return;
    }
    let accepted = name_has_meaningful_byte(
        &text,
        |byte| unsafe { windows::Win32::Globalization::IsDBCSLeadByte(byte) }.is_ok(),
        |byte| unsafe { CRT_ISMBCGRAPH.original()(byte as i8 as i32 as u32) } != 0,
        || unsafe { windows::Win32::Globalization::GetACP() },
    );
    if accepted && name != this + NAME {
        unsafe { string_assign((this + NAME) as StringSlot, &text) };
    }
}

/// `BFEntity::clearBS`: empties the embedded set's name, current call text, call name, call arguments and
/// call list, drops the child, sets the set replaceable (entity `+0x6c`), clears its loaded, call-done, running
/// and restart bytes (entity `+0x70`, `+0x6e`, `+0x6d`, `+0x6f`) and returns 1 in `AL`. Unlike `reset_call`,
/// the call name is only emptied when it is not already empty.
pub(crate) unsafe fn clear_bs(this: u32) -> u32 {
    let set = unsafe { ref_from_memory::<BfBehaviorSet>(this + EMBEDDED_SET) };
    unsafe { clear_string(std::ptr::addr_of!(set.name)) };
    write_live!(set, replaceable, 1u8);
    unsafe { clear_string(std::ptr::addr_of!(set.current_call)) };
    unsafe { clear_string(std::ptr::addr_of!(set.call) as *const RawString) };
    let call = &set.call;
    unsafe { clear_call_args(std::ptr::addr_of!(set.call) as u32) };
    write_live!(call, done, 0u8);
    write_live!(call, wait_mode, 0u8);
    write_live!(call, unused_1a, 0u8);
    unsafe {
        set.erase_list();
        set.kill_child();
    }
    write_live!(set, loaded, 0u8);
    write_live!(set, call_done, 0u8);
    write_live!(set, running, 0u8);
    write_live!(set, restart_requested, 0u8);
    1
}

/// `BFEntity::clearQueue`: empties the `BFBSCall` string at `+0xdc` and sets that call's flag byte (`+0xe8`).
/// Returns true; `clearBSAndQueue` reads it.
pub(crate) unsafe fn clear_queue(this: u32) -> bool {
    unsafe {
        clear_string((this + BS_CALL) as *const RawString);
        write(this + BS_CALL + 0xc, 1u8);
    }
    true
}

/// Hook the live tests install on `setBS`: gets the guest, the name `{begin, end}` and the three flags, and answers in
/// place of the real call (`None` runs the real one).
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod set_bs_override {
    use std::sync::Mutex;

    pub type Hook = fn(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool>;
    pub static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
}

/// Hook the live tests install on `setQueuedCallNew`: gets the entity, the name `{begin, end}`, `call_flag` and
/// `force`, and answers in place of the real call (`None` runs the real one).
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod set_queued_call_new_override {
    use std::sync::Mutex;

    pub type Hook = fn(this: u32, begin: u32, end: u32, call_flag: u8, force: u8) -> Option<bool>;
    pub static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        unsafe { save_entity(this as u32, file as *const i8) }
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u32, version: u32) -> bool {
        unsafe { load_entity(this as u32, file as *const u8, version) }
    }

    #[detour(CLEAR_QUEUE)]
    unsafe extern "thiscall" fn clear_queue_detour(this: *const u32) -> bool {
        unsafe { clear_queue(this as u32) }
    }

    #[detour(CLEAR_BS)]
    unsafe extern "thiscall" fn clear_bs_detour(this: *const u32) -> u32 {
        unsafe { clear_bs(this as u32) }
    }

    #[detour(SET_BS)]
    unsafe extern "thiscall" fn set_bs_detour(this: *const u32, begin: *const u32, end: *const u32, capacity: *const u32, call_flag: i8, force: i8, clear_mode: i32) -> bool {
        let name = RawString { begin: begin as *const u8, end: end as *const u8, capacity: capacity as *const u8 };
        unsafe { set_bs_overridable(this as u32, name, call_flag as u8, force as u8, clear_mode) }
    }

    #[detour(SET_BSNEW)]
    unsafe extern "thiscall" fn set_bs_new_detour(this: *const u32, begin: *const u32, end: *const u32, capacity: *const u32, call_flag: i8, force: i8, clear_mode: i32) -> bool {
        let name = RawString { begin: begin as *const u8, end: end as *const u8, capacity: capacity as *const u8 };
        unsafe { set_bs_new(this as u32, name, call_flag as u8, force as u8, clear_mode) }
    }

    #[detour(SET_QUEUED_CALL)]
    unsafe extern "thiscall" fn set_pending_bs_detour(this: *const u32, begin: *const u32, end: *const u32, capacity: *const u32, call_flag: i8, force: i8) -> bool {
        let name = RawString { begin: begin as *const u8, end: end as *const u8, capacity: capacity as *const u8 };
        unsafe { set_pending_bs(this as u32, name, call_flag as u8, force as u8) }
    }

    /// `generated.rs` declares five stack words after `this`: the three string words, the call flag and `force`.
    #[detour(SET_QUEUED_CALL_NEW)]
    unsafe extern "thiscall" fn set_queued_call_new_detour(this: *const u32, begin: *const u32, end: i32, capacity: i32, call_flag: u32, force: u32) -> u32 {
        let name = RawString { begin: begin as *const u8, end: end as usize as *const u8, capacity: capacity as usize as *const u8 };
        unsafe { set_queued_call_new(this as u32, name, call_flag as u8, force as u8) as u32 }
    }

    #[detour(SET_NAME)]
    unsafe extern "thiscall" fn set_name_detour(this: *const u32, name: *const u32) {
        unsafe { set_name(this as u32, name as u32) }
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, entity_type: u32) -> *const u32 {
        unsafe { construct_entity(this as u32, entity_type) };
        this
    }

    /// The destructor returns nothing meaningful; callers ignore `EAX`.
    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) -> *const u32 {
        unsafe { destroy_entity(this as u32) };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor_detour(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy_entity(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, entity_type: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type) as u32 }
        }
        pub(crate) fn set_bs(this: u32, name: [u32; 3], call_flag: u8, force: u8, clear_mode: i32) -> bool {
            unsafe { super::SET_BS_DETOUR.call(this as *const u32, name[0] as *const u32, name[1] as *const u32, name[2] as *const u32, call_flag as i8, force as i8, clear_mode) }
        }
        pub(crate) fn set_bs_new(this: u32, name: [u32; 3], call_flag: u8, force: u8, clear_mode: i32) -> bool {
            unsafe { super::SET_BSNEW_DETOUR.call(this as *const u32, name[0] as *const u32, name[1] as *const u32, name[2] as *const u32, call_flag as i8, force as i8, clear_mode) }
        }
        pub(crate) fn set_pending_bs(this: u32, name: [u32; 3], call_flag: u8, force: u8) -> bool {
            unsafe { super::SET_QUEUED_CALL_DETOUR.call(this as *const u32, name[0] as *const u32, name[1] as *const u32, name[2] as *const u32, call_flag as i8, force as i8) }
        }
        pub(crate) fn set_queued_call_new(this: u32, name: [u32; 3], call_flag: u8, force: u8) -> bool {
            unsafe { super::SET_QUEUED_CALL_NEW_DETOUR.call(this as *const u32, name[0] as *const u32, name[1] as i32, name[2] as i32, call_flag as u32, force as u32) as u8 != 0 }
        }
        pub(crate) fn set_name(this: u32, name: u32) {
            unsafe { super::SET_NAME_DETOUR.call(this as *const u32, name as *const u32) }
        }
        pub(crate) fn clear_bs(this: u32) -> u32 {
            unsafe { super::CLEAR_BS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn save(this: u32, file: *const u32) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const u32, file) }
        }
        pub(crate) fn load(this: u32, file: *const u32, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const u32, file, version) }
        }
        pub(crate) fn clear_queue(this: u32) -> bool {
            unsafe { super::CLEAR_QUEUE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor and destructors.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable entity destructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable entity deleting destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable entity destructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable entity deleting destructor detour");
            }
            result
        }
    }
}

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfentity detours: {e:?}");
    }
    leaves::init();
    geometry::init();
    orientation::init();
    lifecycle::init_detours();
    tick::init_detours();
    draw::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) use super::detours::test_real as real;

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = detours::status();
        status.extend(super::leaves::detour_status());
        status.extend(super::geometry::detour_status());
        status.extend(super::orientation::detour_status());
        status.extend(super::lifecycle::detour_status());
        status.extend(super::tick::detour_status());
        status.extend(super::draw::detour_status());
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gates_switch_on_at_their_documented_versions() {
        let at = LoadGates::for_version;
        assert!(!at(6).id && at(7).id);
        assert!(at(7).renumber_id && at(0xa).renumber_id && !at(0xb).renumber_id && !at(6).renumber_id);
        assert!(at(0x3e).legacy_behavior_name && !at(0x3f).legacy_behavior_name);
        assert!(!at(0x22).visible_and_field_138 && at(0x23).visible_and_field_138);
        assert!(!at(0x39).flag_13c && at(0x3a).flag_13c);
        assert!(!at(0x3e).behavior_set && at(0x3f).behavior_set);
        assert!(!at(0x42).extra_bytes && at(0x43).extra_bytes);
    }

    #[test]
    fn legacy_name_is_a_behavior_set_or_a_set_never_both() {
        for version in 0..0x60 {
            let gates = LoadGates::for_version(version);
            assert_ne!(gates.legacy_behavior_name, gates.behavior_set, "version {version:#x}");
        }
    }

    #[test]
    fn avoid_predator_is_renamed_only_in_old_saves() {
        assert_eq!(migrate_legacy_behavior_name(0x16, b"bAvoidPredator".to_vec()), b"bRunFromPredator");
        assert_eq!(migrate_legacy_behavior_name(0x17, b"bAvoidPredator".to_vec()), b"bAvoidPredator");
        assert_eq!(migrate_legacy_behavior_name(0x10, b"bAvoidPredatorX".to_vec()), b"bAvoidPredatorX");
        assert_eq!(migrate_legacy_behavior_name(0x10, Vec::new()), b"");
    }
}
