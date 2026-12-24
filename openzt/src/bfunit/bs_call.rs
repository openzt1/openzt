//! `BFBSCall`: the behaviour call a unit holds, `{ std::string name; bool flag @ 0xc }`.

use openzt_detour::generated::bfbscall::{CONSTRUCTOR, LOAD, SAVE};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfscriptmgr::{read_file_bytes, write_file_bytes},
    util::{get_from_memory, save_to_memory},
    vanilla_pool, vanilla_string,
};

const FLAG: u32 = 0xc;
const NAME_CAPACITY: u32 = 8;
/// Saved names are shorter than this.
const NAME_LIMIT: u32 = 0x1000;
/// The first save version that holds a behaviour call.
const FIRST_VERSION: u32 = 0x23;

/// `BFBSCall::BFBSCall` (`0x004109fe`): copies the string passed by value as `[begin, end, capacity_end]` into the
/// call's name and frees the argument's buffer. Returns `this`.
pub(crate) fn construct(this: u32, begin: u32, end: u32, capacity_end: u32, flag: u8) -> u32 {
    save_to_memory(this, [0u32; 3]);
    vanilla_string::construct_buffer(this, NAME_CAPACITY);
    save_to_memory(get_from_memory::<u32>(this + 4), 0u8);
    vanilla_string::assign_range(this, begin, end);
    save_to_memory(this + FLAG, flag);
    if begin != 0 {
        vanilla_pool::free(begin, capacity_end.wrapping_sub(begin));
    }
    this
}

/// `BFBSCall::save` (`0x004781e9`): the name's length and bytes, then the flag. A name of 4096 bytes or more writes
/// only the flag and fails.
pub(crate) fn save(this: u32, file: u32) -> bool {
    let file = file as *const i8;
    let write = |address: u32, size: u32| unsafe { write_file_bytes(address as *const u8, size, file) };
    let (begin, end): (u32, u32) = (get_from_memory(this), get_from_memory(this + 4));
    let length = end.wrapping_sub(begin);
    let mut ok = false;
    if length < NAME_LIMIT {
        ok = write(&length as *const u32 as u32, 4);
        if length != 0 {
            ok &= write(begin, length);
        }
    }
    write(this + FLAG, 1) & ok
}

/// `BFBSCall::load` (`0x00454d93`): reads what [`save`] wrote. A save older than version 0x23 holds nothing and leaves
/// the call alone. A failed or oversized length leaves the name alone; a failed name read still assigns what arrived.
pub(crate) fn load(this: u32, file: u32, version: u32) -> bool {
    if version < FIRST_VERSION {
        return true;
    }
    let file = file as *const u8;
    let read = |address: u32, size: u32| unsafe { read_file_bytes(address as *mut u8, size, file) };
    let mut length = 0u32;
    let mut ok = read(&mut length as *mut u32 as u32, 4);
    if ok && length < NAME_LIMIT {
        let mut name = vec![0u8; length as usize];
        let buffer = name.as_mut_ptr() as u32;
        if length != 0 {
            ok &= read(buffer, length);
        }
        vanilla_string::assign_range(this, buffer, buffer + length);
    } else {
        ok = false;
    }
    read(this + FLAG, 1) & ok
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32, begin: *const u32, end: *const u32, capacity_end: *const u32, flag: i8) -> *const u32 {
        construct(this as u32, begin as u32, end as u32, capacity_end as u32, flag as u8) as *const u32
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save_detour(this: *const u32, file: *const u32) -> bool {
        save(this as u32, file as u32)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load_detour(this: *const u32, file: *const u8, version: u32) -> u8 {
        u8::from(load(this as u32, file as u32, version))
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfbscall detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
