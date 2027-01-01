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
//! - `ZTUI::general::formatDoubleArg` (`0x006069e8`), `deselectBulldozer` (`0x00443b60`), `setTempEntityRotation`
//!   (`0x004df56d`), `hidePlaques` (`0x0044410c`), `hideMiscPanels` (`0x00443af8`), `hideMultiPanels` (`0x005b1426`) and
//!   `hideObjectPanels` (`0x005b135b`)
//! - `ZTUI::infoplaque::hide` (`0x004440d6`), `ZTUI::keeperinfo::hide` (`0x004440f1`) and `ZTUI::main::setMoneyText`
//!   (`0x0040ee3d`)

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfinternat::SET_MONEY_TEXT_1,
    bflog::FORMAT_LOG_MESSAGE,
    standalone::{
        AVAIL_LIST_SELECT, CHECK_NAME, CLICK_HIRE_STAFF_LIST, CLICK_NCBUILDING_UPGRADE, DEPOPULATE_OBJ_LIST_4,
        HIDE_ROTATE_BUTTONS_1, REPOPULATE_OBJ_LIST_4, SHOW_INFO_2, SHOW_INFO_LABELS_1, SHOW_ROTATE_BUTTONS,
        UNCLICK_HIRE_STAFF_LIST, UPDATE_INFO_8,
    },
    ztshowmgr::GET_SHOW_INFO,
    ztui_animalinfo::{SET_ANIMAL_DYING, SET_ANIMAL_ESCAPED, SET_ANIMAL_VISIBLE, SET_CAN_SELL},
    ztui_expansionselect::{DISABLE_EXPANSION_ID, ENABLE_EXPANSION_ID, GET_ANY_EXPANSIONS_DISABLED, IS_EXPANSION_DISABLED},
    ztui_gameopts::STOP_GAME,
    ztui_general::{
        DESELECT_BULLDOZER, FORMAT_DOUBLE_ARG, HIDE_ALL_LAYOUTS, HIDE_INFO_PANELS, HIDE_MISC_PANELS, HIDE_MULTI_PANELS,
        HIDE_OBJECT_PANELS, HIDE_PLAQUES, SET_TEMP_ENTITY_ROTATION,
    },
    ztui_guestinfo::SET_GUEST_VISIBLE,
    ztui_habitatinfo::REMOVE_ALL_HABITATS,
    ztui_hirestaff::{HIDE_INFO, HIDE_INFO_LABELS, RANDOMIZE_SEX},
    ztui_infoplaque::HIDE as INFO_PLAQUE_HIDE,
    ztui_keeperinfo::HIDE as KEEPER_INFO_HIDE,
    ztui_main::{SET_MONEY_TEXT, UNPAUSE_GAME},
    ztui_showpanel::UPDATE_AVAILABLE_TRICK_LIST,
    ztui_staffplaque::SET_STAFF,
};
use openzt_detour::FunctionDef;
use std::ffi::c_void;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfinternat,
    bfuimgr::{deselect_element, disable_element, enable_element, get_element, map_view, selected_entity, set_control_fore_color, set_element_enabled, ui_mgr},
    globals::get_module_base,
    leaf_queries,
    localisation::{self, game::Arg},
    ui_leaves::{self, ELEMENT_FLAG_GRAYED},
    util::{ftol_low32, get_from_memory, ref_from_memory, save_to_memory, virtual_method},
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
const HABITAT_NAME: u32 = crate::zthabitat::habitat::habitat_offsets::NAME;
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

/// `UIElement` hide/setText(string_id) vtable slots.
const ELEMENT_VT_HIDE: u32 = 0x48;
const ELEMENT_VT_SET_TEXT_ID: u32 = 0xc8;

/// Hire-staff list globals in `.data`.
const HIRE_STAFF_LIST_BEGIN_RVA: u32 = 0x0023_ba10;
const HIRE_STAFF_LIST_END_RVA: u32 = 0x0023_ba14;
const HIRE_STAFF_SELECTED_INDEX_RVA: u32 = 0x0023_e470;
const HIRE_STAFF_SELECTED_TYPE_ID_RVA: u32 = 0x0023_e474;
const HIRE_STAFF_CREATE_ARG_RVA: u32 = 0x0023_51a4;
const HIRE_STAFF_ROTATION_RVA: u32 = 0x0023_e46c;
const HIRE_STAFF_SEX_STRING_RVA: u32 = 0x0023_e420;
const CRT_RAND_SEED_RVA: u32 = 0x0023_8060;
const CAST_ZTSTAFF_RVA: u32 = 0x0023_8710;
const CAST_ZTBUILDING_RVA: u32 = 0x0023_8680;
const STAFF_PLAQUE_ELEMENT: i32 = 0xe73;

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
pub(crate) fn set_label_text(label: u32, text: u32) {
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

/// The buffers `formatDoubleArg` loads the format string into and formats the message in.
const FORMAT_BUFFER_RVA: u32 = 0x0025_48d8;
const MESSAGE_BUFFER_RVA: u32 = 0x0025_46d8;
/// The CRT's `sprintf`, which `generated.rs` declares without its variable arguments.
type Sprintf = unsafe extern "C" fn(u32, u32, ...) -> i32;
/// The bulldozer button.
const BULLDOZER_ELEMENT: i32 = 0x404;
/// The map view's rotation of the entity being placed.
const MAPVIEW_TEMP_ROTATION: u32 = 0x370;
const INFO_PLAQUE_ELEMENT: i32 = 0x1b;
const KEEPER_INFO_ELEMENT: i32 = 0x1c;
const MISC_PANELS: [i32; 3] = [0xe, 0x323, 0x29];
const MULTI_PANELS: [i32; 4] = [0x10, 0xc, 0x1f, 0x1e];
const OBJECT_PANELS: [i32; 7] = [8, 3, 4, 10, 0xf, 5, 0x22];
/// The game manager pointer variable and its cash.
const GAME_MGR_RVA: u32 = 0x0023_8048;
const GAME_MGR_CASH: u32 = 0xc;
/// The money label and its text colours, three bytes each.
const MONEY_ELEMENT: i32 = 0x3f8;
const MONEY_COLOR_POSITIVE_RVA: u32 = 0x0023_8fbc;
const MONEY_COLOR_ZERO_RVA: u32 = 0x0024_3184;
const MONEY_COLOR_NEGATIVE_RVA: u32 = 0x0024_3618;

/// `ZTUI::general::formatDoubleArg`: constructs the string at `out` over the string `string_id` formatted with the two
/// arguments. Returns `out`.
pub(crate) fn format_double_arg(out: u32, string_id: u32, first: u32, second: u32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    {
        let intercept = *live_support::FORMAT_DOUBLE_ARG.lock().unwrap();
        if let Some(intercept) = intercept {
            intercept(out, string_id, first, second);
            return out;
        }
    }
    let args = || vec![Arg::Text("first", vanilla_string::c_string_bytes(first)), Arg::Text("second", vanilla_string::c_string_bytes(second))];
    if let Some(text) = localisation::game::message(string_id, args) {
        let begin = text.as_ptr() as u32;
        vanilla_string::construct_range(out, begin, begin + text.len() as u32);
        return out;
    }
    let (format, message) = (base() + FORMAT_BUFFER_RVA, base() + MESSAGE_BUFFER_RVA);
    unsafe {
        LOAD_STRING.hooked()(leaf_queries::app() as *const u32, string_id as *const u32, format as *const u8);
        let sprintf: Sprintf = std::mem::transmute(FORMAT_LOG_MESSAGE.address as usize);
        sprintf(message, format, first, second);
    }
    let length = vanilla_string::c_string_bytes(message).len() as u32;
    vanilla_string::construct_range(out, message, message + length);
    out
}

/// `ZTUI::general::deselectBulldozer`.
pub(crate) fn deselect_bulldozer() {
    deselect_element(BULLDOZER_ELEMENT);
}

/// `ZTUI::general::setTempEntityRotation`.
pub(crate) fn set_temp_entity_rotation(rotation: u32) {
    let view = map_view();
    if view != 0 {
        save_to_memory(view + MAPVIEW_TEMP_ROTATION, rotation);
    }
}

fn hide_by_id(id: i32) {
    let element = get_element(id);
    if element != 0 {
        ui_leaves::hide_element(element);
    }
}

/// Hides each of `panels` other than `keep`.
fn hide_all_but(panels: &[i32], keep: i32) {
    for &panel in panels.iter().filter(|&&panel| panel != keep) {
        hide_by_id(panel);
    }
}

/// `ZTUI::infoplaque::hide`.
pub(crate) fn hide_info_plaque() {
    hide_by_id(INFO_PLAQUE_ELEMENT);
}

/// `ZTUI::keeperinfo::hide`.
pub(crate) fn hide_keeper_info() {
    hide_by_id(KEEPER_INFO_ELEMENT);
}

/// `ZTUI::general::hidePlaques`: hides the info plaque and the keeper panel, other than the element `keep`.
pub(crate) fn hide_plaques(keep: i32) {
    if keep != INFO_PLAQUE_ELEMENT {
        hide_info_plaque();
    }
    if keep != KEEPER_INFO_ELEMENT {
        hide_keeper_info();
    }
}

/// `ZTUI::general::hideMiscPanels`.
pub(crate) fn hide_misc_panels(keep: i32) {
    hide_all_but(&MISC_PANELS, keep);
}

/// `ZTUI::general::hideMultiPanels`.
pub(crate) fn hide_multi_panels(keep: i32) {
    hide_all_but(&MULTI_PANELS, keep);
}

/// `ZTUI::general::hideObjectPanels`.
pub(crate) fn hide_object_panels(keep: i32) {
    hide_all_but(&OBJECT_PANELS, keep);
}

/// `ZTUI::general::hideInfoPanels` (`0x004b2355`): clears the map view's selected entity (which hides any open entity
/// info panel).
pub(crate) fn hide_info_panels() {
    let view = map_view();
    if view != 0 {
        crate::ztmapview::selection::set_selected_entity(view, 0, true);
    }
}

/// `ZTUI::general::hideAllLayouts` (`0x005b14a4`): hides object panels, multi panels, info panels (clearing map-view
/// selection), and misc panels.
pub(crate) fn hide_all_layouts(keep: i32) {
    hide_object_panels(keep);
    hide_multi_panels(keep);
    hide_info_panels();
    hide_misc_panels(keep);
}

/// `ZTUI::animalinfo::setAnimalDying` (`0x005a55f6`): if `animal` is currently selected and `dying != 0`, clears the
/// map view's selection.
pub(crate) fn set_animal_dying(animal: u32, dying: i8) {
    if animal == selected_entity() && dying != 0 {
        let view = map_view();
        if view != 0 {
            crate::ztmapview::selection::set_selected_entity(view, 0, true);
        }
    }
}

/// `ZTUI::gameopts::stopGame` (`0x00501dfb`): deselects the menu button (`0x3ee`), sets `DAT_00638f0b = 1`, hides
/// persistent text, runs [`crate::ztgame::mgr::ZTGameMgr::stop_game_simulation`], and hides the main HUD layout (`2`).
pub(crate) fn stop_game() {
    #[cfg(feature = "reimplementation-tests")]
    {
        if let Some(intercept) = *live_support::STOP_GAME.lock().unwrap() {
            if intercept() {
                return;
            }
        }
    }
    deselect_element(0x3ee);
    save_to_memory::<u8>(base() + 0x0023_8f0b, 1);
    ui_leaves::hide_persistent_text(ui_mgr(), true);
    crate::ztgame::mgr::ZTGameMgr::stop_game_simulation();
    hide_by_id(2);
}

/// `ZTUI::main::setMoneyText`: shows the zoo's cash, truncated to a whole amount, in the colour of its sign.
pub(crate) fn set_money_text() {
    let manager: u32 = get_from_memory(base() + GAME_MGR_RVA);
    let cash = ftol_low32(get_from_memory::<f32>(manager + GAME_MGR_CASH));
    let color_rva = match cash.signum() {
        1 => MONEY_COLOR_POSITIVE_RVA,
        0 => MONEY_COLOR_ZERO_RVA,
        _ => MONEY_COLOR_NEGATIVE_RVA,
    };
    let [red, green, blue]: [u8; 3] = get_from_memory(base() + color_rva);
    set_control_fore_color(ui_mgr(), MONEY_ELEMENT, u32::from_le_bytes([red, green, blue, 0]));
    bfinternat::set_money_text(MONEY_ELEMENT, cash, true);
}

/// `unclickHireStaffList` (`0x004e6711`): hides the hire-staff info/labels/rotate buttons and clears the map view's
/// temporary placement entity.
pub fn unclick_hire_staff_list() {
    unsafe {
        HIDE_INFO.original()();
        HIDE_INFO_LABELS.original()();
        HIDE_ROTATE_BUTTONS_1.original()();
    }
    let mv = map_view();
    if mv != 0 {
        crate::ztmapview::placement_preview::set_temp_entity(mv, 0, 0, false, true, true);
    }
}

/// `clickHireStaffList` (`0x004e69b8`): selects the staff type at `index`, creates a temporary preview entity on the
/// map view, updates rotation/info/plaque UI, and handles the `0x1f5f` -> `0x254e` type lookup for helibase/guide.
pub fn click_hire_staff_list(index: i32) {
    let begin = get_from_memory::<u32>(base() + HIRE_STAFF_LIST_BEGIN_RVA);
    let end = get_from_memory::<u32>(base() + HIRE_STAFF_LIST_END_RVA);
    if begin == end {
        save_to_memory(base() + HIRE_STAFF_SELECTED_INDEX_RVA, 0i32);
        save_to_memory(base() + HIRE_STAFF_SELECTED_TYPE_ID_RVA, 0u32);
        return;
    }
    let mut entity_type = get_from_memory::<u32>(begin + (index as u32) * 4);
    save_to_memory(base() + HIRE_STAFF_SELECTED_INDEX_RVA, index);
    let get_id: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, 0x20) };
    let type_id = unsafe { get_id(entity_type) };
    save_to_memory(base() + HIRE_STAFF_SELECTED_TYPE_ID_RVA, type_id);

    let mv = map_view();
    if mv == 0 {
        return;
    }
    let create_arg = get_from_memory::<u8>(base() + HIRE_STAFF_CREATE_ARG_RVA);
    let create_entity: unsafe extern "thiscall" fn(u32, u8) -> u32 = unsafe { virtual_method(entity_type, 0x24) };
    let entity = unsafe { create_entity(entity_type, create_arg) };
    let type_id2 = unsafe { get_id(entity_type) };
    if type_id2 == 0x1f5f {
        let world_mgr = crate::globals::globals().ztworldmgr_ptr() as u32;
        let get_type: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(world_mgr, 0xc) };
        entity_type = unsafe { get_type(world_mgr, 0x254e) };
        unsafe { SHOW_ROTATE_BUTTONS.original()() };
    } else {
        unsafe { HIDE_ROTATE_BUTTONS_1.original()() };
    }
    if entity_type != 0 {
        let is_cast: unsafe extern "thiscall" fn(u32, u32) -> bool = unsafe { virtual_method(entity_type, 0x1c) };
        if !unsafe { is_cast(entity_type, base() + CAST_ZTSTAFF_RVA) } {
            entity_type = 0;
        }
    }
    if entity != 0 && entity_type != 0 {
        unsafe {
            SHOW_INFO_2.original()(entity_type as *const i32);
            SHOW_INFO_LABELS_1.original()();
        }
        crate::ztmapview::placement_preview::set_temp_entity(mv, entity, 0, false, true, true);
        set_temp_entity_rotation(get_from_memory::<u32>(base() + HIRE_STAFF_ROTATION_RVA));
        let plaque = get_element(STAFF_PLAQUE_ELEMENT);
        if plaque != 0 && ((get_from_memory::<u32>(plaque + ELEMENT_FLAGS) >> 3) & 1) != 0 {
            unsafe { SET_STAFF.original()(entity_type as i32) };
        }
    }
}

/// `ZTUI::hirestaff::randomizeSex` (`0x004e770d`): depopulates the staff list, advances the vanilla CRT `rand` seed
/// at `DAT_00638060` to pick `"f"` or `"m"`, writes it into `DAT_0063e420`, and repopulates the list.
pub fn randomize_sex() {
    unsafe { DEPOPULATE_OBJ_LIST_4.original()() };
    let seed = get_from_memory::<u32>(base() + CRT_RAND_SEED_RVA)
        .wrapping_mul(0x343fd)
        .wrapping_add(0x269ec3);
    save_to_memory(base() + CRT_RAND_SEED_RVA, seed);
    let r = ((seed >> 16) & 0x7fff) as i32;
    let sex = if (r & 1) == 0 { "f" } else { "m" };
    let tmp = vanilla_string::VanillaString::new(sex);
    vanilla_string::assign(base() + HIRE_STAFF_SEX_STRING_RVA, tmp.as_ptr() as u32);
    unsafe { REPOPULATE_OBJ_LIST_4.original()() };
}

fn update_upgrade_change_elements(val_id: i32, icon_id: i32, extra_id: i32, change: i32) {
    let val_elem = get_element(val_id);
    if val_elem == 0 {
        return;
    }
    if change == -1 {
        for elem in [val_elem, get_element(icon_id), get_element(extra_id)] {
            if elem != 0 {
                let hide: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(elem, ELEMENT_VT_HIDE) };
                unsafe { hide(elem) };
                ui_leaves::set_element_flag(elem, 0x10, 1);
            }
        }
    } else {
        let show: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(val_elem, ELEMENT_VT_SHOW) };
        unsafe { show(val_elem) };
        ui_leaves::set_element_flag(val_elem, 0x10, 0);
        let text = vanilla_string::VanillaString::new(&format!("+{change}"));
        set_label_text(val_elem, text.as_ptr() as u32);
        for id in [icon_id, extra_id] {
            let elem = get_element(id);
            if elem != 0 {
                let show_other: unsafe extern "thiscall" fn(u32) = unsafe { virtual_method(elem, ELEMENT_VT_SHOW) };
                unsafe { show_other(elem) };
                ui_leaves::set_element_flag(elem, 0x10, 0);
            }
        }
    }
}

/// `clickNCBuildingUpgrade` (`0x00617ff2`): applies the selected upgrade (`element_id - 0x1217`) to the selected
/// `ZTBuilding` and updates its upkeep, description, and adult/child change labels.
pub fn click_ncbuilding_upgrade(element_id: i32) {
    let upgrade_index = element_id.wrapping_sub(0x1217) as u32;
    let entity = selected_entity();
    if entity == 0 {
        return;
    }
    let entity_type = get_from_memory::<u32>(entity + 0x128);
    let is_cast: unsafe extern "thiscall" fn(u32, u32) -> bool = unsafe { virtual_method(entity_type, 0x1c) };
    if !unsafe { is_cast(entity_type, base() + CAST_ZTBUILDING_RVA) } {
        return;
    }
    let building = crate::ztbuilding::ZTBuilding(entity);
    building.use_upgrade(upgrade_index);
    let upkeep1 = building.upkeep();
    unsafe { SET_MONEY_TEXT_1.original()(0x1222, upkeep1.to_bits(), 0) };
    let upkeep2 = building.upkeep();
    unsafe { SET_MONEY_TEXT_1.original()(0x1258, upkeep2.to_bits(), 0) };

    let desc_elem = get_element(0x1220);
    if desc_elem != 0 {
        let upgrade_ptr = building.current_upgrade();
        if upgrade_ptr != 0 {
            let str_id = get_from_memory::<u32>(upgrade_ptr + 0xc);
            let set_text_id: unsafe extern "thiscall" fn(u32, u32, u8) = unsafe { virtual_method(desc_elem, ELEMENT_VT_SET_TEXT_ID) };
            unsafe { set_text_id(desc_elem, str_id, 0) };
        }
    }
    update_upgrade_change_elements(0x1224, 0x1223, 0x1227, building.adult_change());
    update_upgrade_change_elements(0x1226, 0x1225, 0x1228, building.child_change());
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

    #[detour(FORMAT_DOUBLE_ARG)]
    unsafe extern "cdecl" fn format_double_arg_detour(out: *const c_void, string_id: u32, first: *const i8, second: *const i8) -> *const c_void {
        format_double_arg(out as u32, string_id, first as u32, second as u32) as *const c_void
    }

    #[detour(DESELECT_BULLDOZER)]
    unsafe extern "stdcall" fn deselect_bulldozer_detour() {
        deselect_bulldozer();
    }

    #[detour(SET_TEMP_ENTITY_ROTATION)]
    unsafe extern "cdecl" fn set_temp_entity_rotation_detour(rotation: u32) {
        set_temp_entity_rotation(rotation);
    }

    #[detour(INFO_PLAQUE_HIDE)]
    unsafe extern "stdcall" fn hide_info_plaque_detour() {
        hide_info_plaque();
    }

    #[detour(KEEPER_INFO_HIDE)]
    unsafe extern "stdcall" fn hide_keeper_info_detour() {
        hide_keeper_info();
    }

    #[detour(HIDE_PLAQUES)]
    unsafe extern "cdecl" fn hide_plaques_detour(keep: i32) {
        hide_plaques(keep);
    }

    #[detour(HIDE_MISC_PANELS)]
    unsafe extern "cdecl" fn hide_misc_panels_detour(keep: i32) {
        hide_misc_panels(keep);
    }

    #[detour(HIDE_MULTI_PANELS)]
    unsafe extern "cdecl" fn hide_multi_panels_detour(keep: i32) {
        hide_multi_panels(keep);
    }

    #[detour(HIDE_OBJECT_PANELS)]
    unsafe extern "cdecl" fn hide_object_panels_detour(keep: i32) {
        hide_object_panels(keep);
    }

    #[detour(SET_MONEY_TEXT)]
    unsafe extern "stdcall" fn set_money_text_detour() {
        set_money_text();
    }

    #[detour(UNPAUSE_GAME)]
    unsafe extern "stdcall" fn unpause_game_detour() {
        unpause_game();
    }
}

/// Stage 10 & 11 panel-command and UI-state-sync detours, initialised only when `experimental` is enabled
/// (and from `reimplementation_tests::init()`).
#[detour_mod]
mod experimental_detours {
    use super::*;

    #[detour(HIDE_INFO_PANELS)]
    unsafe extern "stdcall" fn hide_info_panels_detour() {
        hide_info_panels();
    }

    #[detour(HIDE_ALL_LAYOUTS)]
    unsafe extern "cdecl" fn hide_all_layouts_detour(keep: i32) {
        hide_all_layouts(keep);
    }

    #[detour(SET_ANIMAL_DYING)]
    unsafe extern "cdecl" fn set_animal_dying_detour(animal: *const u32, dying: i8) {
        set_animal_dying(animal as u32, dying);
    }

    #[detour(STOP_GAME)]
    unsafe extern "stdcall" fn stop_game_detour() {
        stop_game();
    }

    #[detour(UNCLICK_HIRE_STAFF_LIST)]
    unsafe extern "stdcall" fn unclick_hire_staff_list_detour() {
        unclick_hire_staff_list();
    }

    #[detour(CLICK_HIRE_STAFF_LIST)]
    unsafe extern "cdecl" fn click_hire_staff_list_detour(index: i32) {
        click_hire_staff_list(index);
    }

    #[detour(RANDOMIZE_SEX)]
    unsafe extern "stdcall" fn randomize_sex_detour() {
        randomize_sex();
    }

    #[detour(CLICK_NCBUILDING_UPGRADE)]
    unsafe extern "cdecl" fn click_ncbuilding_upgrade_detour(element_id: i32) {
        click_ncbuilding_upgrade(element_id);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ZTUI panel detours: {e:?}");
    }
}

pub fn init_experimental() {
    if let Err(e) = unsafe { experimental_detours::init_detours() } {
        error!("Failed to initialise experimental ZTUI panel detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    /// Each answers `true` to stand in for `updateAvailableTrickList`.
    pub(crate) static UPDATE_AVAILABLE_TRICK_LIST: std::sync::Mutex<Vec<fn(u32) -> bool>> = std::sync::Mutex::new(Vec::new());
    /// Answers `true` to stand in for `setGuestVisible`.
    pub(crate) static SET_GUEST_VISIBLE: std::sync::Mutex<Option<fn(bool) -> bool>> = std::sync::Mutex::new(None);
    /// Stands in for `formatDoubleArg`, taking `(out, string id, first, second)`; it must construct the string at `out`.
    pub(crate) static FORMAT_DOUBLE_ARG: std::sync::Mutex<Option<fn(u32, u32, u32, u32)>> = std::sync::Mutex::new(None);
    /// Answers `true` to stand in for `gameopts::stopGame`.
    pub(crate) static STOP_GAME: std::sync::Mutex<Option<fn() -> bool>> = std::sync::Mutex::new(None);

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
            .into_iter()
            .chain(super::experimental_detours::status())
            .collect()
    }
}
