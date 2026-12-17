//! Scenario goal objects: their vanilla layouts, and the constructors, destructors and factory of
//! `ZTScenarioSimpleGoal`, `ZTScenarioComplexGoal`, `ZTScenarioChainGoal` and `ZTScenarioTimer`.
//!
//! Every goal is a heap object with a vtable and the `BFScenarioGoal` base (vtable `0x006358d0`, which only
//! destroys). Un-ported UI code walks a manager's goal vector and calls goal vtable slots, so the layouts stay
//! exactly vanilla's. The goal text strings and group child vectors are `{begin, end, cap}` buffers from Rust's allocator
//! (see [`crate::owned_strings`], which also releases vanilla-built buffers through vanilla's pool when mixed).
//! The goal objects themselves are always vanilla's `operator new`/`operator delete` blocks.
//!
//! A simple goal is built from a `[section]` of a scenario `BFConfigFile`: `rulea`/`ruleb`/`arga`/`argb` pick what
//! `eval` measures, `type` and `value` how that is compared, `trulea`/`truleb`/`targa`/`targb` the trigger that runs when the
//! state changes, and `text` a string id formatted over `value`, `arga` and `argb`. A goal without a `text` key is hidden.
//! `rtype` in the section selects the class ([`create_goal`]): 1 an AND group, 2 an ordered chain, anything else a simple
//! goal. A group builds its children from the section's `child` list.
//!
//! The constructor of a simple goal calls `eval` once at the end, and `eval` can write (`eval14` inserts into a show's
//! unit-type map), so it goes through the hooked address like every other caller.

use std::{
    ffi::c_void,
    mem::{offset_of, size_of},
};

use openzt_detour::generated::{
    bfconfigfile::{GET_INT, GET_STRING, GET_STRING_LIST},
    bfapp::BUILD_STRING,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztapp::GET_APP,
    ztscenariosimplegoal::EVAL,
};

use crate::{
    globals::get_module_base,
    owned_strings::{alloc_buffer, free_buffer, string_assign, string_construct, string_release, StringSlot},
    pool_vec::PoolVec,
    util::{function_at, get_from_memory, save_to_memory, virtual_method, LiveMemory},
    vanilla_string::{c_string_bytes, VanillaString},
};

/// `ZTScenarioSimpleGoal`, `0x50` bytes.
#[repr(C)]
pub(crate) struct ZTScenarioSimpleGoal {
    pub vtable: u32,
    /// The scenario `BFConfigFile` the goal was read from.
    pub config: u32,
    /// The goal's section name (`const char*` into the config).
    pub section: u32,
    pub rulea: i32,
    pub ruleb: i32,
    /// How `eval`'s value is compared with `value` (0-8).
    pub compare_type: i32,
    pub value: i32,
    pub arga: i32,
    pub argb: i32,
    pub sticky: i32,
    pub hidden: i32,
    pub optional: i32,
    pub trulea: i32,
    pub truleb: i32,
    pub targa: i32,
    pub targb: i32,
    /// 0 pending, 1 complete, 2 failed, 3 (see the manager's tick).
    pub state: i32,
    pub text: [u32; 3],
    pub _live: LiveMemory,
}

/// `ZTScenarioComplexGoal` and `ZTScenarioChainGoal` (which only changes the vtable), `0x18` bytes.
#[repr(C)]
pub(crate) struct ZTScenarioComplexGoal {
    pub vtable: u32,
    /// `vector<ZTScenarioGoal*>`: `{begin, end, cap}` over a Rust-tracked buffer (or vanilla pool buffer for a
    /// vanilla-constructed group). A child the factory could not build is a null entry.
    pub children: [u32; 3],
    pub state: i32,
    pub optional: i32,
    pub _live: LiveMemory,
}

/// `ZTScenarioTimer`, `0x28` bytes.
#[repr(C)]
pub(crate) struct ZTScenarioTimer {
    pub vtable: u32,
    pub state: i32,
    /// The `[duration]` `nummonths` key; 0 means no time limit (and the timer starts complete).
    pub months: i32,
    /// Set to 1 when `[duration]` has a `display` key; otherwise never written, so it holds whatever the allocator gave.
    pub display: u8,
    pub _display_padding: [u8; 3],
    pub text: [u32; 3],
    pub icon: [u32; 3],
    pub _live: LiveMemory,
}

pub(crate) const SIMPLE_GOAL_SIZE: u32 = 0x50;
pub(crate) const GROUP_GOAL_SIZE: u32 = 0x18;
pub(crate) const TIMER_SIZE: u32 = 0x28;

const _: () = assert!(size_of::<ZTScenarioSimpleGoal>() == SIMPLE_GOAL_SIZE as usize);
const _: () = assert!(size_of::<ZTScenarioComplexGoal>() == GROUP_GOAL_SIZE as usize);
const _: () = assert!(size_of::<ZTScenarioTimer>() == TIMER_SIZE as usize);
const _: () = assert!(offset_of!(ZTScenarioSimpleGoal, text) == 0x44);
const _: () = assert!(offset_of!(ZTScenarioComplexGoal, optional) == 0x14);
const _: () = assert!(offset_of!(ZTScenarioTimer, icon) == 0x1c);

pub(crate) mod simple_offsets {
    use super::*;
    pub const CONFIG: u32 = offset_of!(ZTScenarioSimpleGoal, config) as u32;
    pub const SECTION: u32 = offset_of!(ZTScenarioSimpleGoal, section) as u32;
    pub const RULEA: u32 = offset_of!(ZTScenarioSimpleGoal, rulea) as u32;
    pub const RULEB: u32 = offset_of!(ZTScenarioSimpleGoal, ruleb) as u32;
    pub const COMPARE_TYPE: u32 = offset_of!(ZTScenarioSimpleGoal, compare_type) as u32;
    pub const VALUE: u32 = offset_of!(ZTScenarioSimpleGoal, value) as u32;
    pub const ARGA: u32 = offset_of!(ZTScenarioSimpleGoal, arga) as u32;
    pub const ARGB: u32 = offset_of!(ZTScenarioSimpleGoal, argb) as u32;
    pub const STICKY: u32 = offset_of!(ZTScenarioSimpleGoal, sticky) as u32;
    pub const HIDDEN: u32 = offset_of!(ZTScenarioSimpleGoal, hidden) as u32;
    pub const OPTIONAL: u32 = offset_of!(ZTScenarioSimpleGoal, optional) as u32;
    pub const TRULEA: u32 = offset_of!(ZTScenarioSimpleGoal, trulea) as u32;
    pub const TRULEB: u32 = offset_of!(ZTScenarioSimpleGoal, truleb) as u32;
    pub const TARGA: u32 = offset_of!(ZTScenarioSimpleGoal, targa) as u32;
    pub const TARGB: u32 = offset_of!(ZTScenarioSimpleGoal, targb) as u32;
    pub const STATE: u32 = offset_of!(ZTScenarioSimpleGoal, state) as u32;
    pub const TEXT: u32 = offset_of!(ZTScenarioSimpleGoal, text) as u32;
}

pub(crate) mod group_offsets {
    use super::*;
    pub const CHILDREN: u32 = offset_of!(ZTScenarioComplexGoal, children) as u32;
    pub const STATE: u32 = offset_of!(ZTScenarioComplexGoal, state) as u32;
    pub const OPTIONAL: u32 = offset_of!(ZTScenarioComplexGoal, optional) as u32;
}

pub(crate) mod timer_offsets {
    use super::*;
    pub const STATE: u32 = offset_of!(ZTScenarioTimer, state) as u32;
    pub const MONTHS: u32 = offset_of!(ZTScenarioTimer, months) as u32;
    pub const DISPLAY: u32 = offset_of!(ZTScenarioTimer, display) as u32;
    pub const TEXT: u32 = offset_of!(ZTScenarioTimer, text) as u32;
    pub const ICON: u32 = offset_of!(ZTScenarioTimer, icon) as u32;
}

pub(crate) const BFSCENARIOGOAL_VTABLE_RVA: u32 = 0x0063_58d0 - 0x400000;
pub(crate) const COMPLEX_GOAL_VTABLE_RVA: u32 = 0x0063_52f8 - 0x400000;
pub(crate) const CHAIN_GOAL_VTABLE_RVA: u32 = 0x0063_52cc - 0x400000;
pub(crate) const SIMPLE_GOAL_VTABLE_RVA: u32 = 0x0063_5510 - 0x400000;
pub(crate) const TIMER_VTABLE_RVA: u32 = 0x0063_54e4 - 0x400000;

const KEY_TRULEA_RVA: u32 = 0x0063_e378 - 0x400000;
const KEY_TRULEB_RVA: u32 = 0x0063_e384 - 0x400000;
const KEY_TARGA_RVA: u32 = 0x0063_e390 - 0x400000;
const KEY_TARGB_RVA: u32 = 0x0063_e39c - 0x400000;
const KEY_RULEA_RVA: u32 = 0x0063_f6c0 - 0x400000;
const KEY_RULEB_RVA: u32 = 0x0063_f6cc - 0x400000;
const KEY_TYPE_RVA: u32 = 0x0063_8d98 - 0x400000;
const KEY_VALUE_RVA: u32 = 0x0063_914c - 0x400000;
pub(super) const KEY_ARGA_RVA: u32 = 0x0063_f6d8 - 0x400000;
const KEY_ARGB_RVA: u32 = 0x0063_f6e4 - 0x400000;
const KEY_STICKY_RVA: u32 = 0x0063_f700 - 0x400000;
const KEY_HIDDEN_RVA: u32 = 0x0063_f6f8 - 0x400000;
const KEY_OPTIONAL_RVA: u32 = 0x0063_f6ec - 0x400000;
const KEY_TEXT_RVA: u32 = 0x0063_e3d4 - 0x400000;
const KEY_RTYPE_RVA: u32 = 0x0063_f6b4 - 0x400000;
const KEY_CHILD_RVA: u32 = 0x0063_f848 - 0x400000;
const KEY_NUMMONTHS_RVA: u32 = 0x0063_f744 - 0x400000;
const KEY_DISPLAY_RVA: u32 = 0x0063_f754 - 0x400000;
const KEY_ICON_RVA: u32 = 0x0063_8da0 - 0x400000;
/// The timer's fixed section name, `duration`.
pub(crate) const SECTION_DURATION_RVA: u32 = 0x0063_f734 - 0x400000;

/// `rtype` values of the factory.
const RTYPE_AND_GROUP: i32 = 1;
const RTYPE_CHAIN: i32 = 2;

/// Vanilla's capacity for an empty string.
const EMPTY_STRING_CAPACITY: usize = 8;

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `getInt` over `out`, which is zeroed first the way vanilla's constructors do. Returns whether the key was found.
unsafe fn load_int(config: u32, section: u32, key_rva: u32, out: u32) -> bool {
    save_to_memory(out, 0i32);
    unsafe { GET_INT.hooked()(config as *const u32, section, module_address(key_rva), out as *const u32) }
}

/// `BFApp::buildString(app, &text, id, args...)` into a vanilla string. The call is `cdecl` and variadic, so the caller
/// pushes exactly the arguments the format takes and cleans up after the call.
pub(super) unsafe fn build_text(id: u32, args: &[i32]) -> VanillaString {
    let text = VanillaString::rvo_target();
    let app = unsafe { GET_APP.hooked()() };
    let address = BUILD_STRING.address;
    unsafe {
        match *args {
            [a] => function_at::<unsafe extern "cdecl" fn(*const u32, *const u32, u32, i32) -> *const u32>(address)(app, text.as_ptr(), id, a),
            [a, b, c] => function_at::<unsafe extern "cdecl" fn(*const u32, *const u32, u32, i32, i32, i32) -> *const u32>(address)(app, text.as_ptr(), id, a, b, c),
            _ => unreachable!("scenario text formats take one or three arguments"),
        };
    }
    text
}

/// Builds the text from string `id` over `args` and stores it in the string at `slot`.
unsafe fn assign_formatted_text(slot: u32, id: u32, args: &[i32]) {
    let text = unsafe { build_text(id, args) };
    unsafe { string_assign(slot as StringSlot, &text.bytes()) };
}

/// `ZTScenarioSimpleGoal::ZTScenarioSimpleGoal(config, section, skip_rules)` (`0x58db3f`). `skip_rules` reads only the trigger keys
/// (the saved-goal path, which restores the rules itself). Returns `this`.
pub(crate) unsafe fn construct_simple(this: u32, config: u32, section: u32, skip_rules: bool) -> u32 {
    use simple_offsets::*;
    save_to_memory(this, module_address(SIMPLE_GOAL_VTABLE_RVA));
    save_to_memory(this + CONFIG, config);
    save_to_memory(this + SECTION, section);
    save_to_memory(this + STATE, 0i32);
    unsafe { string_construct((this + TEXT) as StringSlot, EMPTY_STRING_CAPACITY) };

    let load_triggers = || unsafe {
        load_int(config, section, KEY_TRULEA_RVA, this + TRULEA);
        load_int(config, section, KEY_TRULEB_RVA, this + TRULEB);
        load_int(config, section, KEY_TARGA_RVA, this + TARGA);
        load_int(config, section, KEY_TARGB_RVA, this + TARGB);
    };
    load_triggers();
    if skip_rules {
        return this;
    }
    unsafe {
        load_int(config, section, KEY_RULEA_RVA, this + RULEA);
        load_int(config, section, KEY_RULEB_RVA, this + RULEB);
        load_int(config, section, KEY_TYPE_RVA, this + COMPARE_TYPE);
        load_int(config, section, KEY_VALUE_RVA, this + VALUE);
        load_int(config, section, KEY_ARGA_RVA, this + ARGA);
        load_int(config, section, KEY_ARGB_RVA, this + ARGB);
        load_int(config, section, KEY_STICKY_RVA, this + STICKY);
        load_int(config, section, KEY_HIDDEN_RVA, this + HIDDEN);
        load_int(config, section, KEY_OPTIONAL_RVA, this + OPTIONAL);
    }
    load_triggers();

    let mut text_id = 0i32;
    if unsafe { load_int(config, section, KEY_TEXT_RVA, &raw mut text_id as u32) } {
        let args = [get_from_memory::<i32>(this + VALUE), get_from_memory::<i32>(this + ARGA), get_from_memory::<i32>(this + ARGB)];
        unsafe { assign_formatted_text(this + TEXT, text_id as u32, &args) };
    } else {
        save_to_memory(this + HIDDEN, 1i32);
    }
    unsafe { EVAL.hooked()(this as *const u32) };
    this
}

/// Reads a string-valued key (`getString`), the pointer it yields lives in the config. `None` when absent or empty.
unsafe fn load_string(config: u32, section: u32, key_rva: u32) -> Option<u32> {
    let mut value = 0u32;
    let found = unsafe { GET_STRING.hooked()(config as *const u32, section as *const u32, module_address(key_rva) as *const u32, &raw mut value as *const u32) };
    (found && value != 0).then_some(value)
}

/// `ZTScenarioTimer::ZTScenarioTimer(config)` (`0x58e218`): reads the config's `[duration]` section. Returns `this`.
pub(crate) unsafe fn construct_timer(this: u32, config: u32) -> u32 {
    use timer_offsets::*;
    save_to_memory(this + STATE, 0i32);
    save_to_memory(this + MONTHS, 0i32);
    unsafe {
        string_construct((this + TEXT) as StringSlot, EMPTY_STRING_CAPACITY);
        string_construct((this + ICON) as StringSlot, EMPTY_STRING_CAPACITY);
    }
    save_to_memory(this, module_address(TIMER_VTABLE_RVA));

    let section = module_address(SECTION_DURATION_RVA);
    let mut loaded = 0i32;
    if unsafe { GET_INT.hooked()(config as *const u32, section, module_address(KEY_NUMMONTHS_RVA), &raw mut loaded as *const u32) } {
        save_to_memory(this + MONTHS, loaded);
    }
    if unsafe { GET_INT.hooked()(config as *const u32, section, module_address(KEY_DISPLAY_RVA), &raw mut loaded as *const u32) } {
        save_to_memory(this + DISPLAY, 1u8);
    }
    if unsafe { GET_INT.hooked()(config as *const u32, section, module_address(KEY_TEXT_RVA), &raw mut loaded as *const u32) } {
        let months = get_from_memory::<i32>(this + MONTHS);
        unsafe { assign_formatted_text(this + TEXT, loaded as u32, &[months]) };
    }
    if let Some(icon) = unsafe { load_string(config, section, KEY_ICON_RVA) } {
        unsafe { string_assign((this + ICON) as StringSlot, &c_string_bytes(icon)) };
    }
    if get_from_memory::<i32>(this + MONTHS) == 0 {
        save_to_memory(this + STATE, 1i32);
    }
    this
}

/// `ZTScenarioComplexGoal::ZTScenarioComplexGoal(config, section)` (`0x59364c`): the `optional` key, then one child per entry of
/// the section's `child` list, each built by [`create_goal`] and pushed whether or not it came back null. Returns `this`.
pub(crate) unsafe fn construct_group(this: u32, config: u32, section: u32) -> u32 {
    use group_offsets::*;
    for offset in [CHILDREN, CHILDREN + 4, CHILDREN + 8, STATE, OPTIONAL] {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this, module_address(COMPLEX_GOAL_VTABLE_RVA));
    unsafe { load_int(config, section, KEY_OPTIONAL_RVA, this + OPTIONAL) };

    let mut names = PoolVec::sized(4);
    unsafe { GET_STRING_LIST.hooked()(config as *const u32, names.out_pointer() as *mut u32, section as *const i8, module_address(KEY_CHILD_RVA) as *const i8) };
    let [begin, end, _] = names.words();
    let count = (end.wrapping_sub(begin) as i32 >> 2).max(0) as u32;
    let mut children = Vec::with_capacity(count as usize);
    for index in 0..count {
        let name = get_from_memory::<u32>(begin + index * 4);
        let child = unsafe { create_goal(config, name) };
        children.push(child);
    }
    if !children.is_empty() {
        let bytes = children.len() * 4;
        let buffer = alloc_buffer(bytes, 4) as u32;
        unsafe { std::ptr::copy_nonoverlapping(children.as_ptr(), buffer as *mut u32, children.len()) };
        let children_end = buffer + bytes as u32;
        save_to_memory(this + CHILDREN, buffer);
        save_to_memory(this + CHILDREN + 4, children_end);
        save_to_memory(this + CHILDREN + 8, children_end);
    }
    this
}

/// `ZTScenarioChainGoal::ZTScenarioChainGoal(config, section)` (`0x593793`): a group with the chain vtable. Returns `this`.
pub(crate) unsafe fn construct_chain(this: u32, config: u32, section: u32) -> u32 {
    unsafe { construct_group(this, config, section) };
    save_to_memory(this, module_address(CHAIN_GOAL_VTABLE_RVA));
    this
}

/// `ZTScenarioGoal::create(config, section)` (`0x58e066`): a new goal of the class `rtype` names, in vanilla's allocator. Null
/// when the allocation fails.
pub(crate) unsafe fn create_goal(config: u32, section: u32) -> u32 {
    let mut rtype = 0i32;
    unsafe { load_int(config, section, KEY_RTYPE_RVA, &raw mut rtype as u32) };
    let size = match rtype {
        RTYPE_AND_GROUP | RTYPE_CHAIN => GROUP_GOAL_SIZE,
        _ => SIMPLE_GOAL_SIZE,
    };
    let goal = unsafe { OPERATOR_NEW.original()(size) } as u32;
    if goal == 0 {
        return 0;
    }
    unsafe {
        match rtype {
            RTYPE_AND_GROUP => construct_group(goal, config, section),
            RTYPE_CHAIN => construct_chain(goal, config, section),
            _ => construct_simple(goal, config, section, false),
        }
    }
}

/// Puts the vtable back to `BFScenarioGoal`'s and deletes the object when `delete` says so.
unsafe fn finish_destroy(this: u32, delete: bool) -> u32 {
    save_to_memory(this, module_address(BFSCENARIOGOAL_VTABLE_RVA));
    if delete {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

/// `BFScenarioGoal::~BFScenarioGoal(delete)` (`0x61b9f6`).
pub(crate) unsafe fn destroy_base(this: u32, delete: bool) -> u32 {
    unsafe { finish_destroy(this, delete) }
}

/// `ZTScenarioSimpleGoal::~ZTScenarioSimpleGoal(flags)` (`0x5b12c1`): frees the text, then the object when bit 0 of `flags` is set.
pub(crate) unsafe fn destroy_simple(this: u32, flags: u8) -> u32 {
    unsafe { string_release((this + simple_offsets::TEXT) as StringSlot) };
    unsafe { finish_destroy(this, flags & 1 != 0) }
}

/// `ZTScenarioTimer::~ZTScenarioTimer(flags)` (`0x5b130f`): frees the icon and text strings, then the object when bit 0 of `flags` is set.
pub(crate) unsafe fn destroy_timer(this: u32, flags: u8) -> u32 {
    unsafe {
        string_release((this + timer_offsets::ICON) as StringSlot);
        string_release((this + timer_offsets::TEXT) as StringSlot);
        finish_destroy(this, flags & 1 != 0)
    }
}

/// The group teardown both group destructors share (`0x5017ce`): every non-null child is destroyed and deleted through its own
/// vtable, the vector empties and its buffer is released through whichever allocator owns it (Rust or vanilla's pool).
unsafe fn teardown_group(this: u32) {
    use group_offsets::*;
    let begin = get_from_memory::<u32>(this + CHILDREN);
    let end = get_from_memory::<u32>(this + CHILDREN + 4);
    let capacity_end = get_from_memory::<u32>(this + CHILDREN + 8);
    let count = (end.wrapping_sub(begin) as i32 >> 2).max(0) as u32;
    for index in 0..count {
        let child = get_from_memory::<u32>(begin + index * 4);
        if child != 0 {
            unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(child, 0)(child, 1) };
        }
    }
    if begin != 0 {
        let capacity_bytes = ((capacity_end.wrapping_sub(begin) >> 2) << 2) as usize;
        if capacity_bytes > 0 {
            unsafe { free_buffer(begin as *mut u8, capacity_bytes, 4) };
        }
    }
    save_to_memory(this + CHILDREN, 0u32);
    save_to_memory(this + CHILDREN + 4, 0u32);
    save_to_memory(this + CHILDREN + 8, 0u32);
}

/// `ZTScenarioComplexGoal::~ZTScenarioComplexGoal(flags)` (`0x501884`) and `ZTScenarioChainGoal::~ZTScenarioChainGoal(flags)`
/// (`0x501860`), which differ only in the vtable they set on the way out.
pub(crate) unsafe fn destroy_group(this: u32, flags: u8) -> u32 {
    unsafe { teardown_group(this) };
    unsafe { finish_destroy(this, flags & 1 != 0) }
}

mod goal_lifecycle_detours {
    use openzt_detour::generated::{
        bfscenariogoal::DESTRUCTOR as BASE_DESTRUCTOR,
        ztscenariochaingoal::{CONSTRUCTOR as CHAIN_CONSTRUCTOR, DESTRUCTOR as CHAIN_DESTRUCTOR},
        ztscenariocomplexgoal::{CONSTRUCTOR as COMPLEX_CONSTRUCTOR, DESTRUCTOR as COMPLEX_DESTRUCTOR},
        ztscenariogoal::CREATE,
        ztscenariosimplegoal::{CONSTRUCTOR as SIMPLE_CONSTRUCTOR, DESTRUCTOR as SIMPLE_DESTRUCTOR},
        ztscenariotimer::{CONSTRUCTOR as TIMER_CONSTRUCTOR, DESTRUCTOR as TIMER_DESTRUCTOR},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(SIMPLE_CONSTRUCTOR)]
        unsafe extern "thiscall" fn simple_constructor(this: *const u32, config: *const u32, section: *const i8, skip_rules: bool) -> *const u32 {
            unsafe { construct_simple(this as u32, config as u32, section as u32, skip_rules) as *const u32 }
        }

        #[detour(SIMPLE_DESTRUCTOR)]
        unsafe extern "thiscall" fn simple_destructor(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_simple(this as u32, flags) as *const u32 }
        }

        #[detour(COMPLEX_CONSTRUCTOR)]
        unsafe extern "thiscall" fn complex_constructor(this: *const u32, config: *const u32, section: *const i8) -> *const u32 {
            unsafe { construct_group(this as u32, config as u32, section as u32) as *const u32 }
        }

        #[detour(COMPLEX_DESTRUCTOR)]
        unsafe extern "thiscall" fn complex_destructor(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_group(this as u32, flags) as *const u32 }
        }

        #[detour(CHAIN_CONSTRUCTOR)]
        unsafe extern "thiscall" fn chain_constructor(this: *const u32, config: *const u32, section: *const i8) -> *const u32 {
            unsafe { construct_chain(this as u32, config as u32, section as u32) as *const u32 }
        }

        #[detour(CHAIN_DESTRUCTOR)]
        unsafe extern "thiscall" fn chain_destructor(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_group(this as u32, flags) as *const u32 }
        }

        #[detour(TIMER_CONSTRUCTOR)]
        unsafe extern "thiscall" fn timer_constructor(this: *const u32, config: *const c_void) -> *const u32 {
            unsafe { construct_timer(this as u32, config as u32) as *const u32 }
        }

        #[detour(TIMER_DESTRUCTOR)]
        unsafe extern "thiscall" fn timer_destructor(this: *const u32, flags: u8) -> *const u32 {
            unsafe { destroy_timer(this as u32, flags) as *const u32 }
        }

        #[detour(BASE_DESTRUCTOR)]
        unsafe extern "thiscall" fn base_destructor(this: *const u32, delete: bool) -> *const u32 {
            unsafe { destroy_base(this as u32, delete) as *const u32 }
        }

        #[detour(CREATE)]
        unsafe extern "cdecl" fn create(config: *const u32, section: u32) -> *const u32 {
            unsafe { create_goal(config as u32, section) as *const u32 }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario goal lifecycle detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    goal_lifecycle_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::goal_lifecycle_detours::detour_status()
    }
}
