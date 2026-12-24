//! The `ZTResearchCategory` (`0x44` bytes) and `ZTResearchProgram` (`0x58` bytes) constructors, which vanilla's
//! `loadBranch`/`loadCategory` run over `operator_new` blocks. Every buffer they allocate comes from vanilla's pool.
//!
//! Vanilla's constructors end by calling `clearCategory`/`reset` on the object they just built. The category's
//! effect is written out here rather than called: the default build's `clearCategory` frees strings and programs
//! through Rust's allocator, which did not allocate these.

use openzt_detour::generated::{
    ztresearchcategory::CONSTRUCTOR as CATEGORY_CONSTRUCTOR, ztresearchprogram::CONSTRUCTOR as PROGRAM_CONSTRUCTOR,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfconfigfile, std_trees,
    util::{get_from_memory, ref_from_memory, save_to_memory},
    vanilla_string,
    ztresearch::ZTResearchProgram,
};

/// Capacity of each cached name/description string a constructor makes.
const STRING_CAPACITY: u32 = 8;

/// The inherited `BFConfigFile`: an empty section map at `+0x0`.
fn construct_config_file(this: u32) {
    std_trees::construct_tree32_default(this);
    bfconfigfile::release(this);
}

fn construct_empty_string(string: u32) {
    vanilla_string::construct_reserved(string, STRING_CAPACITY);
    save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
}

/// Ports `ZTResearchCategory::ZTResearchCategory` (`0x00590d52`): an enabled category with id `-1`, empty name and
/// description, and no programs. Returns `this`.
pub(crate) fn construct_category(this: u32) -> u32 {
    construct_config_file(this);
    construct_empty_string(this + 0x10);
    construct_empty_string(this + 0x1c);
    for offset in [0x38, 0x3c, 0x40] {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + 0xc, -1i32);
    save_to_memory(this + 0x34, 1u8);
    for offset in [0x28, 0x2c, 0x30] {
        save_to_memory(this + offset, 0u32);
    }
    this
}

/// Ports `ZTResearchProgram::ZTResearchProgram` (`0x0059109b`): a program with no target or effect, then
/// `reset`. The id at `+0x30` is left as the allocation held it. Returns `this`.
pub(crate) fn construct_program(this: u32) -> u32 {
    construct_config_file(this);
    construct_empty_string(this + 0xc);
    construct_empty_string(this + 0x18);
    for offset in [0x24, 0x28, 0x2c, 0x34, 0x38, 0x3c] {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + 0x40, -1i32);
    save_to_memory(this + 0x44, -1i32);
    for offset in [0x48, 0x4c, 0x50, 0x54] {
        save_to_memory(this + offset, 0u32);
    }
    unsafe { ref_from_memory::<ZTResearchProgram>(this as *const u32) }.reset();
    this
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CATEGORY_CONSTRUCTOR)]
    unsafe extern "thiscall" fn category_constructor(this: *const u32) -> *const u32 {
        construct_category(this as u32) as *const u32
    }

    #[detour(PROGRAM_CONSTRUCTOR)]
    unsafe extern "thiscall" fn program_constructor(this: *const u32) -> *const u32 {
        construct_program(this as u32) as *const u32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ZTResearchCategory/ZTResearchProgram constructor detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
