//! `ZTUI` panel functions:
//!
//! - `ZTUI::guestinfo::setGuestVisible` (`0x0042a9fa`)
//! - `ZTUI::animalinfo::setAnimalVisible` (`0x0043f0c5`), `setAnimalEscaped` (`0x00440a27`) and `setCanSell`
//!   (`0x00592fe3`)
//! - `ZTUI::expansionselect::enableExpansionID` (`0x0058f5a9`), `disableExpansionID` (`0x00457754`),
//!   `getAnyExpansionsDisabled` (`0x0041eee3`) and `isExpansionDisabled` (`0x0041ef86`)
//! - `ZTUI::main::unpauseGame` (`0x0059c7a9`)
//! - `ZTUI::habitatinfo::removeAllHabitats` (`0x005b1244`), `updateInfo` (`0x005b108b`) and `checkName`
//!   (`0x005b10f4`)
//! - `ZTUI::showpanel::updateAvailableTrickList` (`0x004522ae`) and `availListSelect` (`0x004743cf`)

use openzt_detour::generated::{
    ztui_animalinfo::{SET_ANIMAL_ESCAPED, SET_ANIMAL_VISIBLE, SET_CAN_SELL},
    ztui_expansionselect::{DISABLE_EXPANSION_ID, ENABLE_EXPANSION_ID, GET_ANY_EXPANSIONS_DISABLED, IS_EXPANSION_DISABLED},
    ztui_guestinfo::SET_GUEST_VISIBLE,
    standalone::{AVAIL_LIST_SELECT, CHECK_NAME, UPDATE_INFO_8},
    ztshowmgr::GET_SHOW_INFO,
    ztui_showpanel::UPDATE_AVAILABLE_TRICK_LIST,
    ztui_habitatinfo::REMOVE_ALL_HABITATS,
    ztui_main::UNPAUSE_GAME,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfuimgr::{disable_element, enable_element, get_element, selected_entity, set_element_enabled},
    globals::get_module_base,
    ui_leaves::{self, ELEMENT_FLAG_GRAYED},
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method},
    vanilla_list, vanilla_string,
    zthabitatmgr::ZTHabitat,
    ztshow::script::{list_construct, list_destroy, show_script_items},
};

const GUEST_INFO_ELEMENT: i32 = 0xd58;
const ANIMAL_INFO_ELEMENT: i32 = 0xc2b;
/// The animal panel's sell button, and the byte that says whether selling is allowed.
const ANIMAL_SELL_ELEMENT: i32 = 0xc27;
const CAN_SELL_RVA: u32 = 0x0023_8856;

/// The expansion selection list box, and the `vector` of expansions its rows show, each `0x14` bytes starting with
/// the expansion id.
const EXPANSION_LIST_ELEMENT: i32 = 0x5974;
const EXPANSIONS_RVA: u32 = 0x0023_9030;
const EXPANSION_SIZE: u32 = 0x14;
const ITEM_DISABLED: u32 = 0x19;

/// The pause elements `unpauseGame` hides and shows.
const PAUSED_ELEMENT: i32 = 0x430;
const PAUSE_BUTTON_ELEMENT: i32 = 0x42f;
const ELEMENT_VT_SHOW: u32 = 0x4c;
/// The habitat panel: the selected habitat, the list of the habitats it shows, its two list boxes, its name label and
/// the three tabs with the panel they replace.
const SELECTED_HABITAT_RVA: u32 = 0x0023_915c;
const PANEL_HABITATS_RVA: u32 = 0x0023_9160;
const HABITAT_LIST_ELEMENTS: [i32; 2] = [0x10ea, 0x10d1];
const HABITAT_NAME_ELEMENT: i32 = 0x10d0;
const HABITAT_PANEL_ELEMENT: i32 = 0x2bc;
const HABITAT_TAB_ELEMENTS: [i32; 3] = [0x2bd, 0x2be, 0x2bf];
/// A habitat's name string, and the byte that keeps it from being edited.
const HABITAT_NAME: u32 = 0x154;
const HABITAT_UNNAMED: u32 = 0x2c;
const ELEMENT_FLAGS: u32 = 0x7c;
/// The label's `setText(string, flag)` slot; its enable and disable slots.
const ELEMENT_VT_SET_TEXT: u32 = 0xc4;
const ELEMENT_VT_ENABLE: u32 = 0x68;
const ELEMENT_VT_DISABLE: u32 = 0x6c;
/// The static `ZTApp`, the function pointer it sets up on first use, and its simulation hold byte.
const APP_RVA: u32 = 0x0023_8148;
const APP_HOOK: u32 = 0xc;
const APP_HOOK_FUNCTION: u32 = 0x0044_1880;
const APP_SIM_HELD: u32 = 0x440;
/// The sound manager pointer variable and its resume slot.
const SOUND_MGR_RVA: u32 = 0x0023_80a8;
const SOUND_MGR_VT_RESUME: u32 = 0x38;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn show_element_for(entity: u32, element: i32, enabled: bool) {
    if entity != selected_entity() {
        return;
    }
    if enabled {
        enable_element(element);
    } else {
        disable_element(element);
    }
}

/// `ZTUI::guestinfo::setGuestVisible`: enables or disables the guest panel's button when `guest` is selected.
pub(crate) fn set_guest_visible(guest: u32, visible: bool) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::SET_GUEST_VISIBLE.lock().unwrap().is_some_and(|intercept| intercept(visible)) {
        return;
    }
    show_element_for(guest, GUEST_INFO_ELEMENT, visible);
}

/// `ZTUI::animalinfo::setAnimalVisible`.
pub(crate) fn set_animal_visible(animal: u32, visible: bool) {
    show_element_for(animal, ANIMAL_INFO_ELEMENT, visible);
}

/// `ZTUI::animalinfo::setAnimalEscaped`: an escaped selected animal cannot be sold; a returned one can again, if
/// selling is allowed.
pub(crate) fn set_animal_escaped(animal: u32, escaped: bool) {
    if animal != selected_entity() {
        return;
    }
    if escaped {
        disable_element(ANIMAL_SELL_ELEMENT);
    } else if get_from_memory::<u8>(base() + CAN_SELL_RVA) != 0 {
        enable_element(ANIMAL_SELL_ELEMENT);
    }
}

/// `ZTUI::animalinfo::setCanSell`: records whether selling is allowed and sets the sell button to match.
pub(crate) fn set_can_sell(allowed: u8) {
    save_to_memory(base() + CAN_SELL_RVA, allowed);
    set_element_enabled(ANIMAL_SELL_ELEMENT, allowed != 0);
}

/// The ids of the expansion rows, and how many there are.
fn expansion_count() -> u32 {
    let begin: u32 = get_from_memory(base() + EXPANSIONS_RVA);
    let end: u32 = get_from_memory(base() + EXPANSIONS_RVA + 4);
    (end.wrapping_sub(begin) as i32 / EXPANSION_SIZE as i32) as u32
}

fn expansion_id_at(index: u32) -> i32 {
    let begin: u32 = get_from_memory(base() + EXPANSIONS_RVA);
    get_from_memory(begin + index * EXPANSION_SIZE)
}

fn set_expansion_disabled(id: i32, disabled: bool) {
    let list_box = get_element(EXPANSION_LIST_ELEMENT);
    if list_box == 0 {
        return;
    }
    if let Some(index) = (0..expansion_count()).find(|&index| expansion_id_at(index) == id) {
        let item = ui_leaves::list_box_item(list_box, index as i32);
        if item != 0 {
            ui_leaves::disable_list_box_item(item, disabled);
        }
    }
}

/// `ZTUI::expansionselect::enableExpansionID`: enables the row of the expansion `id`.
pub(crate) fn enable_expansion(id: i32) {
    set_expansion_disabled(id, false);
}

/// `ZTUI::expansionselect::disableExpansionID`: disables the row of the expansion `id`.
pub(crate) fn disable_expansion(id: i32) {
    set_expansion_disabled(id, true);
}

/// `ZTUI::expansionselect::getAnyExpansionsDisabled`: whether any expansion row is disabled.
pub(crate) fn any_expansions_disabled() -> bool {
    let list_box = get_element(EXPANSION_LIST_ELEMENT);
    if list_box == 0 {
        return false;
    }
    let mut disabled = 0u8;
    let mut index = 0;
    while index < expansion_count() && disabled == 0 {
        let item = ui_leaves::list_box_item(list_box, index as i32);
        if item != 0 {
            disabled = get_from_memory(item + ITEM_DISABLED);
        }
        index += 1;
    }
    disabled != 0
}

/// `ZTUI::expansionselect::isExpansionDisabled`: the disabled byte of the row of the expansion `id`; `1` without the
/// list box or a row for it.
pub(crate) fn expansion_disabled(id: i32) -> u8 {
    let list_box = get_element(EXPANSION_LIST_ELEMENT);
    if list_box == 0 {
        return 1;
    }
    (0..expansion_count())
        .filter(|&index| expansion_id_at(index) == id)
        .map(|index| ui_leaves::list_box_item(list_box, index as i32))
        .find(|&item| item != 0)
        .map_or(1, |item| get_from_memory(item + ITEM_DISABLED))
}

fn call_element(element: u32, slot: u32) {
    let method: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(element, slot) };
    unsafe { method(element) };
}

/// `ZTUI::main::unpauseGame`: hides the paused banner, shows the pause button, releases the simulation and resumes the
/// sound.
pub(crate) fn unpause_game() {
    let banner = get_element(PAUSED_ELEMENT);
    if banner != 0 {
        ui_leaves::hide_element(banner);
        ui_leaves::set_element_flag(banner, ELEMENT_FLAG_GRAYED, 1);
    }
    let button = get_element(PAUSE_BUTTON_ELEMENT);
    if button != 0 {
        ui_leaves::set_element_flag(button, ELEMENT_FLAG_GRAYED, 0);
        call_element(button, ELEMENT_VT_SHOW);
    }
    let app = base() + APP_RVA;
    if get_from_memory::<u32>(app + APP_HOOK) == 0 {
        save_to_memory(app + APP_HOOK, APP_HOOK_FUNCTION);
    }
    save_to_memory(app + APP_SIM_HELD, 0u8);
    let sound: u32 = get_from_memory(base() + SOUND_MGR_RVA);
    if sound != 0 {
        call_element(sound, SOUND_MGR_VT_RESUME);
    }
}

/// Hides an element and grays it.
fn hide_grayed(element: u32) {
    ui_leaves::hide_element(element);
    ui_leaves::set_element_flag(element, ELEMENT_FLAG_GRAYED, 1);
}

/// `ZTUI::habitatinfo::updateInfo`: without a selected habitat, hides the habitat panel. With one, shows the first tab
/// that exists and is not grayed, or the panel when there is none, and hides the rest.
pub(crate) fn update_habitat_info() {
    let selected: u32 = get_from_memory(base() + SELECTED_HABITAT_RVA);
    let panel = get_element(HABITAT_PANEL_ELEMENT);
    if panel == 0 {
        return;
    }
    if selected == 0 {
        hide_grayed(panel);
        return;
    }
    let tabs = HABITAT_TAB_ELEMENTS.map(get_element);
    let ungrayed = |element: u32| element != 0 && get_from_memory::<u32>(element + ELEMENT_FLAGS) & ELEMENT_FLAG_GRAYED == 0;
    let shown = tabs.into_iter().find(|&tab| ungrayed(tab)).unwrap_or(panel);
    for element in [panel].into_iter().chain(tabs).filter(|&element| element != 0) {
        if element != shown {
            hide_grayed(element);
            continue;
        }
        if element == panel {
            ui_leaves::set_element_flag(panel, ELEMENT_FLAG_GRAYED, 0);
        }
        call_element(element, ELEMENT_VT_SHOW);
    }
}

/// Passes a copy of the string at `text` to the label's `setText` slot, which takes it over.
fn set_label_text(label: u32, text: u32) {
    let mut copy = [0u32; 3];
    vanilla_string::construct_copy(copy.as_mut_ptr() as u32, text);
    let set_text: unsafe extern "thiscall" fn(u32, u32, u32, u32, u32) = unsafe { virtual_method(label, ELEMENT_VT_SET_TEXT) };
    unsafe { set_text(label, copy[0], copy[1], copy[2], 0) };
}

/// `ZTUI::habitatinfo::checkName`: puts the selected habitat's name in the name label and enables it, or empties and
/// disables it without a nameable habitat.
pub(crate) fn check_habitat_name() {
    let selected: u32 = get_from_memory(base() + SELECTED_HABITAT_RVA);
    let label = get_element(HABITAT_NAME_ELEMENT);
    if label == 0 {
        return;
    }
    if selected != 0 && get_from_memory::<u8>(selected + HABITAT_UNNAMED) == 0 {
        set_label_text(label, selected + HABITAT_NAME);
        call_element(label, ELEMENT_VT_ENABLE);
    } else {
        let empty = 0u8;
        let empty = &empty as *const u8 as u32;
        set_label_text(label, [empty, empty, empty].as_ptr() as u32);
        call_element(label, ELEMENT_VT_DISABLE);
    }
}

/// `ZTUI::habitatinfo::removeAllHabitats`: deselects, empties the panel's habitat list and its list boxes, and updates
/// the name and the panel.
pub(crate) fn remove_all_habitats() {
    save_to_memory(base() + SELECTED_HABITAT_RVA, 0u32);
    vanilla_list::clear(get_from_memory(base() + PANEL_HABITATS_RVA));
    for id in HABITAT_LIST_ELEMENTS {
        let list_box = get_element(id);
        if list_box != 0 {
            ui_leaves::clear_list_box(list_box);
        }
    }
    check_habitat_name();
    update_habitat_info();
}

/// The show panel's habitat and unit type, and the byte that keeps its add button disabled.
const SHOW_PANEL_HABITAT_RVA: u32 = 0x0023_e44c;
const SHOW_PANEL_TYPE_RVA: u32 = 0x0023_e450;
const SHOW_PANEL_ADD_BLOCKED_RVA: u32 = 0x0024_e808;
const SHOW_MGR_RVA: u32 = 0x0023_9008;
/// The available trick list box and the button that adds its selection.
const AVAILABLE_TRICKS_ELEMENT: i32 = 0x2b67;
const ADD_TRICK_ELEMENT: i32 = 0x2b69;
const LIST_BOX_SELECTED: u32 = 0x37c;
const ROW_HELP_ID: u32 = 0x14;
const UNIT_TYPE_VT_GET_ID: u32 = 0x20;
/// A trick's id, and its help text ids when it can and cannot be added.
const ITEM_TRICK_ID: u32 = 0x6;
const ITEM_HELP_ID: u32 = 0x5c;
const ITEM_GRAYED_HELP_ID: u32 = 0x60;
/// The trick id that stands for returning to the keeper.
const RETURN_TO_KEEPER_TRICK: u16 = 0x2c23;

/// `availListSelect` is `cdecl`: its callers pop the argument. The `generated.rs` entry declares `stdcall`.
pub(crate) const AVAIL_LIST_SELECT_CDECL: FunctionDef<unsafe extern "cdecl" fn(i32)> = FunctionDef::new(AVAIL_LIST_SELECT.address);

/// `availListSelect`: enables the add button when the available trick at `index` is an enabled row, and disables it
/// otherwise.
pub(crate) fn avail_list_select(index: i32) {
    let mut enabled = false;
    if index != -1 {
        let list_box = get_element(AVAILABLE_TRICKS_ELEMENT);
        if list_box != 0 {
            let row = ui_leaves::list_box_item(list_box, index);
            enabled = row != 0 && get_from_memory::<u8>(row + ITEM_DISABLED) == 0;
        }
    }
    let button = get_element(ADD_TRICK_ELEMENT);
    if button != 0 {
        let blocked = enabled && get_from_memory::<u8>(base() + SHOW_PANEL_ADD_BLOCKED_RVA) != 0;
        call_element(button, if enabled && !blocked { ELEMENT_VT_ENABLE } else { ELEMENT_VT_DISABLE });
    }
}

/// `ZTUI::showpanel::updateAvailableTrickList`: for the panel's unit type (`unit_type` null or that type), grays the
/// available tricks the show cannot use and picks each row's help text, then updates the add button.
pub(crate) fn update_available_trick_list(unit_type: u32) {
    #[cfg(feature = "reimplementation-tests")]
    if live_support::UPDATE_AVAILABLE_TRICK_LIST.lock().unwrap().iter().any(|intercept| intercept(unit_type)) {
        return;
    }
    let panel_type: u32 = get_from_memory(base() + SHOW_PANEL_TYPE_RVA);
    let habitat: u32 = get_from_memory(base() + SHOW_PANEL_HABITAT_RVA);
    if panel_type == 0 || habitat == 0 || (unit_type != 0 && unit_type != panel_type) {
        return;
    }
    let show_mgr: u32 = get_from_memory(base() + SHOW_MGR_RVA);
    let show_info_id = unsafe { ref_from_memory::<ZTHabitat>(habitat) }.get_show_info_id();
    let show_info = unsafe { GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_info_id) } as u32;
    let list_box = get_element(AVAILABLE_TRICKS_ELEMENT);
    if list_box == 0 {
        return;
    }
    let mut tricks = 0u32;
    let tricks_list = &mut tricks as *mut u32 as u32;
    list_construct(tricks_list);
    let get_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(panel_type, UNIT_TYPE_VT_GET_ID) };
    show_script_items(tricks_list, unsafe { get_id(panel_type) });
    let sentinel: u32 = get_from_memory(tricks_list);
    for node in vanilla_list::nodes(sentinel) {
        let item = node + 8;
        // Vanilla asks a missing show info too, and faults there for a trick it would check further.
        let valid = show_info != 0 && crate::ztshow::info::validate_trick(show_info, item);
        let trick_id: u16 = get_from_memory(item + ITEM_TRICK_ID);
        if trick_id == RETURN_TO_KEEPER_TRICK {
            continue;
        }
        let row = ui_leaves::list_box_row(list_box, u32::from(trick_id));
        if row != 0 {
            ui_leaves::disable_list_box_item(row, !valid);
            let help = if valid { ITEM_HELP_ID } else { ITEM_GRAYED_HELP_ID };
            save_to_memory(row + ROW_HELP_ID, get_from_memory::<u32>(item + help));
        }
    }
    avail_list_select(get_from_memory(list_box + LIST_BOX_SELECTED));
    list_destroy(tricks_list);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(SET_GUEST_VISIBLE)]
    unsafe extern "cdecl" fn set_guest_visible_detour(guest: *const u32, visible: i8) {
        set_guest_visible(guest as u32, visible != 0);
    }

    #[detour(SET_ANIMAL_VISIBLE)]
    unsafe extern "cdecl" fn set_animal_visible_detour(animal: *const u32, visible: i8) {
        set_animal_visible(animal as u32, visible != 0);
    }

    #[detour(SET_ANIMAL_ESCAPED)]
    unsafe extern "cdecl" fn set_animal_escaped_detour(animal: *const u32, escaped: bool) {
        set_animal_escaped(animal as u32, escaped);
    }

    #[detour(SET_CAN_SELL)]
    unsafe extern "cdecl" fn set_can_sell_detour(allowed: i8) {
        set_can_sell(allowed as u8);
    }

    #[detour(ENABLE_EXPANSION_ID)]
    unsafe extern "cdecl" fn enable_expansion_detour(id: i32) {
        enable_expansion(id);
    }

    #[detour(DISABLE_EXPANSION_ID)]
    unsafe extern "cdecl" fn disable_expansion_detour(id: i32) {
        disable_expansion(id);
    }

    #[detour(GET_ANY_EXPANSIONS_DISABLED)]
    unsafe extern "stdcall" fn any_expansions_disabled_detour() -> bool {
        any_expansions_disabled()
    }

    #[detour(IS_EXPANSION_DISABLED)]
    unsafe extern "cdecl" fn expansion_disabled_detour(id: i32) -> u8 {
        expansion_disabled(id)
    }

    #[detour(UPDATE_INFO_8)]
    unsafe extern "stdcall" fn update_habitat_info_detour() {
        update_habitat_info();
    }

    #[detour(CHECK_NAME)]
    unsafe extern "stdcall" fn check_habitat_name_detour() {
        check_habitat_name();
    }

    #[detour(REMOVE_ALL_HABITATS)]
    unsafe extern "stdcall" fn remove_all_habitats_detour() {
        remove_all_habitats();
    }

    #[detour(AVAIL_LIST_SELECT_CDECL)]
    unsafe extern "cdecl" fn avail_list_select_detour(index: i32) {
        avail_list_select(index);
    }

    #[detour(UPDATE_AVAILABLE_TRICK_LIST)]
    unsafe extern "cdecl" fn update_available_trick_list_detour(unit_type: *const i32) {
        update_available_trick_list(unit_type as u32);
    }

    #[detour(UNPAUSE_GAME)]
    unsafe extern "stdcall" fn unpause_game_detour() {
        unpause_game();
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ZTUI panel detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    /// Each answers `true` to stand in for `updateAvailableTrickList`.
    pub(crate) static UPDATE_AVAILABLE_TRICK_LIST: std::sync::Mutex<Vec<fn(u32) -> bool>> = std::sync::Mutex::new(Vec::new());
    /// Answers `true` to stand in for `setGuestVisible`.
    pub(crate) static SET_GUEST_VISIBLE: std::sync::Mutex<Option<fn(bool) -> bool>> = std::sync::Mutex::new(None);

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
