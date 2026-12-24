//! `ZTHabitatMgr::instantiate` and the manager's constructor. The destructor is [`super::destruct_manager`].

use openzt_detour::generated::{
    bfmgr::CREATE_MANAGER,
    standalone::LOAD_INI_VALUE_FLOAT,
    zthabitatmgr::{CONSTRUCTOR, INSTANTIATE},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfinifile,
    globals::get_module_base,
    sound::{sndsound, Sound},
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    zthabitat::tank_exhibit::ZTTankExhibit,
};

const ZT_HABITAT_MGR_RVA: u32 = 0x0023_805c;
/// The `std::string` `instantiate` keeps the manager's name in.
const NAME_STRING_RVA: u32 = 0x0064_15b0 - 0x40_0000;
const VTABLE_RVA: u32 = 0x0063_55c8 - 0x40_0000;
const SOUND_MANAGER_RVA: u32 = 0x0063_80a8 - 0x40_0000;
const EXHIBIT_WAV_RVA: u32 = 0x0064_55a4 - 0x40_0000;

const PENDING_REPLACE_ROTATION: u32 = 0x50;
const POPULARITY_SCALE: u32 = 0x58;
const SOUND: u32 = 0x5c;
const SERVICE_INTERVAL: u32 = 0x64;
const HABITAT_NUM: u32 = 0x68;

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `ZTHabitatMgr::ZTHabitatMgr` (`0x00463737`). Returns `this`. The map size at `+0x8` is left for `init`.
pub(crate) fn construct_manager(this: u32) -> u32 {
    save_to_memory(this + 0x4, 0u8);
    crate::bfmgr::destruct(this);
    // The zoo entrance, the two arrays and the pending gate requests.
    for offset in (0x10..PENDING_REPLACE_ROTATION).step_by(4) {
        save_to_memory(this + offset, 0u32);
    }
    save_to_memory(this + PENDING_REPLACE_ROTATION, u32::MAX);
    save_to_memory(this + 0x54, 0u32);
    save_to_memory(this + POPULARITY_SCALE, 15.0f32);

    let sound_manager: u32 = get_from_memory(address(SOUND_MANAGER_RVA));
    sndsound::construct(this + SOUND);
    Sound(this + SOUND).attempt(sound_manager, address(EXHIBIT_WAV_RVA) as *const i8);
    save_to_memory(this + HABITAT_NUM, 1u32);
    save_to_memory(this + 0x6c, [1u8, 0, 0]);
    save_to_memory(this, address(VTABLE_RVA));

    let ai = VanillaString::new("AI");
    let ui = VanillaString::new("UI");
    {
        // The result is discarded; the read still writes the setting back when `zoo.ini` asks for that.
        let key = VanillaString::new("popularityScaleFactor");
        unsafe { LOAD_INI_VALUE_FLOAT.original()(ai.as_ptr(), key.as_ptr(), get_from_memory(this + POPULARITY_SCALE)) };
    }
    {
        let key = VanillaString::new("completedExhibitAttenuation");
        bfinifile::read(ui.as_ptr() as u32, key.as_ptr() as u32, 100);
    }
    // Vanilla passes the constant, not the value it has just read.
    Sound(this + SOUND).set_base_attenuation(100);
    let key = VanillaString::new("exhibitServiceInterval");
    save_to_memory(this + SERVICE_INTERVAL, bfinifile::read(ai.as_ptr() as u32, key.as_ptr() as u32, 90));
    ZTTankExhibit::load_properties();
    this
}

/// `ZTHabitatMgr::instantiate` (`0x004635aa`): creates the manager through the factory registered as `name`, a
/// `std::string`, if there is none yet, and keeps the name. Returns whether there is a manager.
pub(crate) fn instantiate(name: u32) -> bool {
    let global = address(ZT_HABITAT_MGR_RVA);
    if get_from_memory::<u32>(global) == 0 {
        let manager = unsafe { CREATE_MANAGER.original()(name as *const i8) };
        save_to_memory(global, manager);
        if manager != 0 && name != address(NAME_STRING_RVA) {
            vanilla_string::assign(address(NAME_STRING_RVA), name);
        }
    }
    get_from_memory::<u32>(global) != 0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32) -> *const u32 {
        construct_manager(this as u32) as *const u32
    }

    #[detour(INSTANTIATE)]
    unsafe extern "cdecl" fn instantiate_detour(name: *const i8) -> *const i16 {
        // Vanilla clears `EAX` before setting `AL`.
        u32::from(instantiate(name as u32)) as *const i16
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise zthabitatmgr lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
