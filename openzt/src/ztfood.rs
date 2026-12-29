//! `ZTFood`, the `ZTScenery` subclass for food piles (hay, meat, fish and the like). An instance is the `0x158` bytes of a
//! `ZTScenery`: the class adds no fields, it reads the food unit count at `+0x154`. It is still read and written by
//! un-ported vanilla code, so it keeps vanilla's layout and is built in place.
//!
//! ## What the class does
//! The pile has three fullness levels (`0`, `1`, `2`) from the unit count divided by the type's maximum
//! (`ZTFoodType+0x118`, treated as at least `1`), against two float thresholds in the executable's data. Every change of
//! the unit count (`ZTScenery::setFoodUnits`/`setAmountFoodUnitsDelta` call `changedFoodValue`) plays the type's
//! animation for the level and renames the pile from the strings `0x1932 + fullness`, formatted with the type's name
//! string.
//!
//! ## Differences from vanilla
//! - A missing or non-food type is skipped where vanilla faults.
//! - The fullness ratio is computed in `f64`; vanilla divides on the FPU.

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfentitytype::FIND_ANIM,
    standalone::OPERATOR_DELETE,
    ztfood::{CHANGED_FOOD_VALUE, CONSTRUCTOR, CREATE_NAME, DESTRUCTOR_0, DESTRUCTOR_1, GET_FULLNESS, SET_ANIMATION},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{APP, APP_GUARD, APP_GUARD_INIT, ENTITY_TYPE},
    globals::get_module_base,
    gxmixer,
    localisation::{self, game::Arg, specifiers::BuildArg},
    util::{get_from_memory, save_to_memory, virtual_method},
    vanilla_string::VanillaString,
    ztbuilding::{rubble::build_string, tick::with_link_entry},
    ztmegatilemgr::entity_type_matches,
    ztscenery,
};

pub(crate) const VTABLE_ZTFOOD: u32 = 0x0062_dd08;
pub(crate) const ZTFOOD_SIZE: usize = 0x158;

const FOOD_UNITS: u32 = 0x154;
const MIXER: u32 = 0x74;
/// `ZTFoodType`: the unit count of a full pile.
const TYPE_MAX_UNITS: u32 = 0x118;
const TYPE_VTABLE_NAME_ID: u32 = 0x20;
const VTABLE_SET_NAME: u32 = 0x1c;
const VTABLE_CREATE_NAME: u32 = 0x20;

const FOOD_TAG_RVA: u32 = 0x0023_86c0;
/// The fullness thresholds: below the first is level `0`, from the second up is level `2`.
const THRESHOLD_LOW_RVA: u32 = 0x0023_5560;
const THRESHOLD_HIGH_RVA: u32 = 0x0023_5564;
/// Three pointers to the animation names for the fullness levels.
const ANIM_NAME_TABLE_RVA: u32 = 0x0023_b134;
const STRING_FULLNESS_BASE: u32 = 0x1932;
const NAME_BUFFER_SIZE: usize = 2048;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn word(address: u32) -> u32 {
    get_from_memory(address)
}

/// The entity's type when it is a food type, else `0`.
fn food_type(this: u32) -> u32 {
    if unsafe { entity_type_matches(this, FOOD_TAG_RVA) } {
        word(this + ENTITY_TYPE)
    } else {
        0
    }
}

/// `ZTFood::ZTFood` (`0x4fd1be`): the `ZTScenery` constructor, the `ZTFood` vtable, then `changedFoodValue`.
pub(crate) unsafe fn construct(this: u32, entity_type: u32) {
    unsafe { ztscenery::construct(this, entity_type) };
    save_to_memory(this, VTABLE_ZTFOOD);
    unsafe { changed_food_value(this) };
}

/// `ZTFood::~ZTFood` (`0x4f9f64`): restores the `ZTFood` vtable and runs the `ZTScenery` destructor.
pub(crate) unsafe fn destroy(this: u32) {
    save_to_memory(this, VTABLE_ZTFOOD);
    unsafe { ztscenery::destroy(this) };
}

/// `ZTFood::changedFoodValue` (`0x4fd3c1`): the animation for the current level, then the entity's own `createName`.
pub(crate) unsafe fn changed_food_value(this: u32) {
    unsafe {
        set_animation(this, 0);
        let create_name: unsafe extern "thiscall" fn(u32) = virtual_method(this, VTABLE_CREATE_NAME);
        create_name(this);
    }
}

/// `ZTFood::createName` (`0x4fd3d4`): the string `0x1932 + fullness` formatted into the type's name string, given to the
/// entity's own `setName`.
pub(crate) unsafe fn create_name(this: u32) {
    let entity_type = word(this + ENTITY_TYPE);
    if entity_type == 0 {
        return;
    }
    unsafe {
        let name_id: unsafe extern "thiscall" fn(u32) -> u32 = virtual_method(entity_type, TYPE_VTABLE_NAME_ID);
        let id = name_id(entity_type);
        let fullness = get_fullness(this);
        if word(APP_GUARD) == 0 {
            save_to_memory(APP_GUARD, APP_GUARD_INIT);
        }
        let mut buffer = [0u8; NAME_BUFFER_SIZE];
        LOAD_STRING.hooked()(APP as *const u32, (STRING_FULLNESS_BASE + fullness) as *const u32, buffer.as_mut_ptr());
        let fullness_text = || buffer.iter().copied().take_while(|&byte| byte != 0).collect();
        let name = localisation::game::message_or(id, || vec![Arg::Text("fullness", fullness_text())], || format_name(id, buffer.as_ptr()));
        let set_name: unsafe extern "thiscall" fn(u32, *const u32) = virtual_method(this, VTABLE_SET_NAME);
        set_name(this, name.as_ptr());
    }
}

/// String `id` with the NUL-terminated `fullness` text formatted into it by `BFApp::buildString`.
pub(crate) unsafe fn format_name(id: u32, fullness: *const u8) -> VanillaString {
    let fullness = fullness as u32;
    localisation::game::built(id, &[BuildArg::Text(fullness)], || {
        let name = VanillaString::rvo_target();
        unsafe { build_string(crate::leaf_queries::app() as *const u32, name.as_ptr(), id, fullness) };
        name
    })
}

/// `ZTFood::getFullness` (`0x4fd494`): `0`, `1` or `2` from the food units over the type's maximum.
pub(crate) unsafe fn get_fullness(this: u32) -> u32 {
    let units = word(this + FOOD_UNITS) as i32;
    let food_type = food_type(this);
    let max_units = if food_type == 0 { 0 } else { word(food_type + TYPE_MAX_UNITS) as i32 };
    let ratio = f64::from(units) / f64::from(max_units.max(1));
    let threshold = |rva: u32| f64::from(get_from_memory::<f32>(base() + rva));
    if ratio < threshold(THRESHOLD_LOW_RVA) {
        0
    } else if ratio < threshold(THRESHOLD_HIGH_RVA) {
        1
    } else {
        2
    }
}

/// `ZTFood::setAnimation` (`0x4fd512`): makes the type's animation for the current level the whole base of the mixer.
/// `flag` is the link's flag byte (every caller passes `0`).
pub(crate) unsafe fn set_animation(this: u32, flag: u8) {
    let food_type = food_type(this);
    if food_type == 0 {
        return;
    }
    unsafe {
        let name = word(base() + ANIM_NAME_TABLE_RVA + get_fullness(this) * 4);
        let anim = FIND_ANIM.hooked()(food_type as *const u32, name as *const i8) as u32;
        if anim == 0 {
            return;
        }
        with_link_entry([anim, 0, u32::from(flag)], |links| {
            gxmixer::set_base(this + MIXER, links, true);
            gxmixer::total_clear(this + MIXER);
        });
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, entity_type: i32) -> *const u32 {
        unsafe { construct(this as u32, entity_type as u32) };
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const u32, flags: u8) -> *const u32 {
        unsafe { destroy(this as u32) };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        unsafe { destroy(this as u32) };
        this
    }

    #[detour(CHANGED_FOOD_VALUE)]
    unsafe extern "thiscall" fn changed_food_value_detour(this: *const u32) {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(hook) = *super::live_support::CHANGED_FOOD_VALUE_OVERRIDE.lock().unwrap() {
            if hook(this as u32) {
                return;
            }
        }
        unsafe { changed_food_value(this as u32) }
    }

    #[detour(CREATE_NAME)]
    unsafe extern "thiscall" fn create_name_detour(this: *const u32) {
        unsafe { create_name(this as u32) }
    }

    #[detour(GET_FULLNESS)]
    unsafe extern "thiscall" fn get_fullness_detour(this: *const u32) -> u32 {
        unsafe { get_fullness(this as u32) }
    }

    #[detour(SET_ANIMATION)]
    unsafe extern "thiscall" fn set_animation_detour(this: *const u32, flag: u8) {
        unsafe { set_animation(this as u32, flag) }
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type as i32) };
        }
        pub(crate) fn destructor(this: u32) {
            unsafe { DESTRUCTOR_1_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn changed_food_value(this: u32) {
            unsafe { CHANGED_FOOD_VALUE_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn create_name(this: u32) {
            unsafe { CREATE_NAME_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn get_fullness(this: u32) -> u32 {
            unsafe { GET_FULLNESS_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn set_animation(this: u32, flag: u8) {
            unsafe { SET_ANIMATION_DETOUR.call(this as *const u32, flag) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztfood detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::Mutex;

    pub(crate) static CHANGED_FOOD_VALUE_OVERRIDE: Mutex<Option<fn(u32) -> bool>> = Mutex::new(None);

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

