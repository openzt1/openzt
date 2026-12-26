//! Teardown of `GXLLEAnim` and `GXLLEAnimSet`, and the `BFResource` handle release the two use.
//!
//! - `GXLLEAnim::release` (`0x402f13`) and its destructor (`0x40bc77`)
//! - `GXLLEAnimSet::release` (`0x4069d0`)
//! - `BFResource::release` (`0x40bc8a`) and `setHandle` (`0x40bc93`). The copies of the pair at `0x402f43`/`0x402f4c` and
//!   `0x5015f5`/`0x5015fe` have no `generated.rs` entry and are only reached from the bodies above.
//!
//! The fragments at `0x402f83`, `0x40bcca` and `0x501635` are tails of these bodies. `GXLLEAnimSet::release` opens with
//! a `std::copy` over an empty range, so the element assignment inside it, and with it the frame list assignment
//! `0x61ccfe`, never runs.
//!
//! ## Layout used here
//! - `GXLLEAnim` (`0x1c` bytes): two words cleared on release, a vector of 4-byte frames at `+0x08` and a
//!   `BFResourcePtr*` handle at `+0x14`.
//! - `GXLLEAnimSet`: three words cleared on release and a `vector<GXLLEAnim>` at `+0x10`.
//!
//! Vanilla owns both objects, so they are read and written in place (style 1) and their buffers go back to vanilla's
//! allocator.

use std::ffi::c_void;

use openzt_detour::generated::{
    bfresource::{RELEASE_2, SET_HANDLE_6},
    gxlleanim::{DESTRUCTOR, RELEASE},
    gxlleanimset::RELEASE as SET_RELEASE,
    msvc_std_vector_deleter::VECTOR_DELETER as ANIM_DELETING_DESTRUCTOR,
    standalone::OPERATOR_DELETE,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    resource_manager::lazyresourcemap::{deref_resource_ptr, increment_ref_ptr},
    std_vectors::{self, WORD_SIZE},
    util::{get_from_memory, save_to_memory},
};

pub(crate) const ANIM_SIZE: u32 = 0x1c;
const ANIM_FRAMES: u32 = 0x08;
const ANIM_HANDLE: u32 = 0x14;
const SET_ANIMS: u32 = 0x10;

/// `BFResource::setHandle(resource)` on the handle at `slot`: a different resource releases the old one, is stored and
/// gains a holder. With `resource` zero this is `BFResource::release`.
pub(crate) fn set_handle(slot: u32, resource: u32) {
    let old: u32 = get_from_memory(slot);
    if old == resource {
        return;
    }
    if old != 0 {
        deref_resource_ptr(old);
    }
    save_to_memory(slot, resource);
    if resource != 0 {
        save_to_memory(resource, get_from_memory::<u32>(resource).wrapping_add(1));
    }
}

/// `GXLLEAnim::release()`: clears the two leading words, empties the frame list but keeps its buffer, and releases the
/// resource.
pub(crate) fn release_anim(anim: u32) {
    save_to_memory(anim, 0u32);
    save_to_memory(anim + 4, 0u32);
    let begin: u32 = get_from_memory(anim + ANIM_FRAMES);
    save_to_memory(anim + ANIM_FRAMES + 4, begin);
    set_handle(anim + ANIM_HANDLE, 0);
}

/// `GXLLEAnim::~GXLLEAnim()`: releases the animation and frees the frame list's buffer, leaving the vector's words
/// pointing at it.
pub(crate) fn destruct_anim(anim: u32) {
    release_anim(anim);
    std_vectors::free_buffer(anim + ANIM_FRAMES, WORD_SIZE);
}

/// `GXLLEAnim::scalar_deleting_destructor` (`0x0060e4f5`, named `VECTOR_DELETER` in `generated.rs`): runs
/// [`destruct_anim`] and frees `anim` via `operator delete` when bit 0 of `flags` is set. Returns `anim`.
pub(crate) fn destruct_anim_deleting(anim: u32, flags: u8) -> u32 {
    destruct_anim(anim);
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(anim) };
    }
    anim
}

/// `GXLLEAnimSet::release()`: destroys every animation, empties the list but keeps its buffer, and clears the three
/// leading words.
pub(crate) fn release_set(set: u32) {
    let begin: u32 = get_from_memory(set + SET_ANIMS);
    let end: u32 = get_from_memory(set + SET_ANIMS + 4);
    let mut anim = begin;
    while anim != end {
        destruct_anim(anim);
        anim = anim.wrapping_add(ANIM_SIZE);
    }
    save_to_memory(set + SET_ANIMS + 4, begin);
    save_to_memory(set + 8, 0u32);
    save_to_memory(set + 4, 0u32);
    save_to_memory(set, 0u32);
}

/// `msvc_std::vector_GXLLEAnim::uninitialized_copy_GXLLEAnim` (`0x004bff2d`). It returns the advanced destination
/// pointer in `EAX`, which callers store as the vector's `end` and the `void` `generated.rs` entry does not say.
pub(crate) const UNINITIALIZED_COPY_GXLLEANIM: FunctionDef<unsafe extern "cdecl" fn(*const u32, *const u32, *mut u32) -> *mut u32> =
    FunctionDef::new(0x004b_ff2d);

/// `uninitialized_copy(first, last, dst)` for `GXLLEAnim` (`0x1c`-byte elements): placement-copies each animation
/// (copying its frame vector into a new buffer and taking a reference on its `BFResource` handle) and returns `dst`
/// advanced past the last element.
pub(crate) fn uninitialized_copy_gxlleanim(mut first: u32, last: u32, mut dst: u32) -> u32 {
    while first != last {
        if dst != 0 {
            save_to_memory(dst, get_from_memory::<u32>(first));
            save_to_memory(dst + 4, get_from_memory::<u32>(first + 4));
            let frames_begin: u32 = get_from_memory(first + ANIM_FRAMES);
            let frames_end: u32 = get_from_memory(first + ANIM_FRAMES + 4);
            let count = (frames_end.wrapping_sub(frames_begin) as i32 >> 2) as u32;
            std_vectors::reserve_empty(dst + ANIM_FRAMES, count, WORD_SIZE);
            let mut out: u32 = get_from_memory(dst + ANIM_FRAMES);
            let mut src = frames_begin;
            while src != frames_end {
                if out != 0 {
                    save_to_memory(out, get_from_memory::<u32>(src));
                }
                src = src.wrapping_add(4);
                out = out.wrapping_add(4);
            }
            save_to_memory(dst + ANIM_FRAMES + 4, out);
            save_to_memory(dst + ANIM_HANDLE, 0u32);
            let handle: u32 = get_from_memory(first + ANIM_HANDLE);
            set_handle(dst + ANIM_HANDLE, handle);
            if handle != 0 {
                increment_ref_ptr(handle);
            }
            save_to_memory(dst + 0x18, get_from_memory::<u8>(first + 0x18));
        }
        first = first.wrapping_add(ANIM_SIZE);
        dst = dst.wrapping_add(ANIM_SIZE);
    }
    dst
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_HANDLE_6)]
    unsafe extern "thiscall" fn set_handle_detour(this: *const u32, resource: *const u32) {
        set_handle(this as u32, resource as u32);
    }

    #[detour(RELEASE_2)]
    unsafe extern "fastcall" fn resource_release_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(RELEASE)]
    unsafe extern "thiscall" fn anim_release_detour(this: *const u32) {
        release_anim(this as u32);
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn anim_destructor_detour(this: *const u32) {
        destruct_anim(this as u32);
    }

    #[detour(ANIM_DELETING_DESTRUCTOR)]
    unsafe extern "thiscall" fn anim_deleting_destructor_detour(this: *const c_void, flags: u8) -> *const u32 {
        destruct_anim_deleting(this as u32, flags) as *const u32
    }

    #[detour(SET_RELEASE)]
    unsafe extern "thiscall" fn set_release_detour(this: *const c_void) {
        release_set(this as u32);
    }

    #[detour(UNINITIALIZED_COPY_GXLLEANIM)]
    unsafe extern "cdecl" fn uninitialized_copy_gxlleanim_detour(first: *const u32, last: *const u32, dst: *mut u32) -> *mut u32 {
        uninitialized_copy_gxlleanim(first as u32, last as u32, dst as u32) as *mut u32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise gxlleanim detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
