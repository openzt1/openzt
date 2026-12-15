//! What a scenario goal does when its state changes: `ZTScenarioSimpleGoal::trigger` and its ten kinds, and `doDialog`.
//!
//! `trigger` switches on the goal's `trulea` and runs one of `trigger01` to `trigger10`; `truleb`, `targa` and `targb`
//! refine it. A goal reaching a new state runs its trigger with `completing` false, a goal restored from a save with
//! `completing` true, which keeps the messages and dialogs quiet.
//!
//! | `trulea` | Kind | `truleb` | `targa`, `targb` |
//! |---|---|---|---|
//! | 1 | message | message priority | string id, string argument |
//! | 2 | UI element | what to do to it (see [`trigger02`]) | element id or id list, dialog |
//! | 3 | cash | 0 donation, 1 add, 2 set | amount, message string |
//! | 4 | entity type availability | which types, and whether to unlock or lock them | type id or class value, message or dialog |
//! | 5 | animal placed at the entrance | 0 to 2: which name the type must have | species type id, dialog |
//! | 6 | award | 0 also adds the award | award id, message string |
//! | 7 | availability of a list of types | as 4 | section name holding the ids, message or dialog |
//! | 8 | removes entities | 0 type id, 1 family, 2 genus, 3 species | the value, dialog |
//! | 9 | animal selling | | above 0 allows it, dialog |
//! | 10 | research | | above 0 forces research on, off otherwise |
//!
//! A dialog is a section of the scenario file named by the dialog id; [`do_dialog`] opens it. The UI helpers the element
//! triggers use (`0x5a0ddb` grays an element out, `0x61c1bf` hides it, `0x506f04` is `UIElement::click`) record what they
//! changed in a table of their own, so they stay vanilla and are called here.
//!
//! Where vanilla dereferences a null (a world entity without a type in kind 8) the port skips the entity.

use std::ffi::c_void;

use glam::IVec3;
use openzt_detour::generated::{
    bfconfigfile::{GET_KEYS, GET_STRING},
    bfentity::SET_WORLD_POS,
    bfinternat::GET_MONEY_TEXT_1,
    bfmap::TILE_TO_WORLD,
    bftile::IS_IN_ZOO,
    bfuimgr::{CONFIGURE_AND_SHOW_DIALOG, CONFIRM_DIALOG_1, DISPLAY_MESSAGE_0, DISPLAY_MESSAGE_1, GET_ELEMENT_0},
    bfworldmgr::UNLOCK_ENTITY,
    standalone::ATOI,
    zoostatus::INCREASE_DONATIONS,
    ztanimal::BOX,
    ztawardmgr::{ADD_AWARD, GET_AWARD},
    ztgamemgr::ADD_CASH,
    zthabitatmgr::GET_ZOO_ENTRANCE_TILE,
    ztmapview::PREPARE_TO_DELETE_ENTITY,
    ztresearchmgr::FORCE_RESEARCH,
    ztui_animalinfo::SET_CAN_SELL,
    ztui_general::GET_MAPVIEW,
};

use super::goals::{build_text, simple_offsets};
use crate::{
    globals::{get_module_base, globals},
    pool_vec::PoolVec,
    util::{function_at, get_from_memory, low_byte_bool, virtual_method},
    vanilla_list,
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    ztanimaltype,
    ztanimaltype_config::int_list,
};

/// `GLOBAL_BFUIMgr`, an object, as an RVA.
const GLOBAL_BFUIMGR_RVA: u32 = 0x0063_8de0 - 0x40_0000;
/// `GLOBAL_ZTAwardMgr`, an object, as an RVA.
const GLOBAL_ZTAWARDMGR_RVA: u32 = 0x0063_90e8 - 0x40_0000;
/// `GLOBAL_ZTResearchMgr`, a pointer variable, as an RVA.
const GLOBAL_ZTRESEARCHMGR_RVA: u32 = 0x0063_9010 - 0x40_0000;
/// The key `"id"`, which every section of an id list holds its values under.
const KEY_ID_RVA: u32 = 0x0063_8d88 - 0x40_0000;
/// `PTR_DAT_0063cf68`: the three type names trigger 5 chooses between, one `const char*` per `truleb`.
const ANIMAL_NAME_TABLE_RVA: u32 = 0x0063_cf68 - 0x40_0000;

/// `FUN_005a0ddb`: grays element `id` out and records it. `cdecl`, answers in `AL` whether it found the element.
const DISABLE_ELEMENT_ADDRESS: u32 = 0x005a_0ddb;
/// `FUN_0061c1bf`: hides element `id` and records it. `cdecl`, same answer.
const HIDE_ELEMENT_ADDRESS: u32 = 0x0061_c1bf;
/// `FUN_00506f04`, `UIElement::click(this, milliseconds)`: presses the element, waits, releases it.
const CLICK_ELEMENT_ADDRESS: u32 = 0x0050_6f04;

/// Vtable slots of a `UIElement`.
mod element_slot {
    pub const SHOW: u32 = 0x4c;
    pub const SET_GLOBAL_GRAYED: u32 = 0x70;
}

/// The `UIElement` flags word: bit 0 hides the element, bit `0x13` marks it grayed out.
const ELEMENT_FLAGS_OFFSET: u32 = 0x7c;

/// Vtable slots of a `BFEntityType` (a world entity type).
mod type_slot {
    pub const IS_CAST_CLASS: u32 = 0x1c;
    pub const GET_ID: u32 = 0x20;
    pub const CREATE: u32 = 0x24;
    pub const SET_AVAILABLE: u32 = 0x3c;
}

/// `BFEntityType` fields.
mod type_field {
    /// The type's name, a `std::string`.
    pub const NAME: u32 = 0xa4;
    /// The byte `setAvailable` writes, which the availability triggers compare to see whether anything changed.
    pub const AVAILABLE: u32 = 0xcc;
}

mod world_slot {
    pub const ADD_ENTITY: u32 = 0x18;
    pub const REMOVE_ENTITY: u32 = 0x1c;
}

/// `BFEntity`'s vtable slots and its type pointer.
mod entity {
    pub const DESTRUCTOR: u32 = 0x18;
    pub const IS_WALKABLE_SLOT: u32 = 0xb4;
    pub const TYPE: u32 = 0x128;
}

/// `BFWorldMgr` fields: the entity vector, the entity type vector, the map size and the tile array.
mod world_offsets {
    pub const MAP: u32 = 0x8;
    pub const MAP_X: u32 = 0x34;
    pub const MAP_Y: u32 = 0x38;
    pub const TILE_ARRAY: u32 = 0x40;
    pub const ENTITIES: u32 = 0x80;
    pub const ENTITY_TYPES: u32 = 0x98;
}

/// `BFTile` fields trigger 5 reads: the entity list's sentinel, four slots that hold fences and walls (read as entities
/// that answer `isWalkable`), the tile position, and flag bytes.
mod tile {
    pub const SIZE: u32 = 0x8c;
    pub const ENTITY_LIST: u32 = 0x0;
    pub const SLOTS: u32 = 0x4;
    pub const POSITION: u32 = 0x34;
    pub const SPARE_FLAG: u32 = 0x81;
    pub const BLOCKED_BITS_BYTE: u32 = 0x83;
}

/// The `ZTHabitat` byte that marks the zoo's outside habitat.
const HABITAT_OUTSIDE_FLAG: u32 = 0x2c;

const ZTGAMEMGR_ZOO_STATUS: u32 = 0x10;
const ZTGAMEMGR_CASH: u32 = 0xc;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn bfuimgr() -> *const u32 {
    (base() + GLOBAL_BFUIMGR_RVA) as *const u32
}

fn world() -> u32 {
    globals().ztworldmgr_ptr() as u32
}

fn field(goal: u32, offset: u32) -> i32 {
    get_from_memory::<i32>(goal + offset)
}

/// `_itoa(value, buffer, 10)` into a zeroed 256-byte buffer, as the triggers build a section name.
fn section_name(value: i32) -> [u8; 256] {
    let mut buffer = [0u8; 256];
    let digits = value.to_string();
    buffer[..digits.len()].copy_from_slice(digits.as_bytes());
    buffer
}

unsafe fn is_animal_type(entity_type: u32) -> bool {
    low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, type_slot::IS_CAST_CLASS)(entity_type, ztanimaltype::class_tag()) })
}

unsafe fn type_id(entity_type: u32) -> u32 {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity_type, type_slot::GET_ID)(entity_type) }
}

unsafe fn set_available(entity_type: u32, available: bool) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity_type, type_slot::SET_AVAILABLE)(entity_type, available as u32) }
}

/// Applies the availability to one type, and says whether it changed.
unsafe fn apply_availability(entity_type: u32, available: bool) -> bool {
    let changed = get_from_memory::<u8>(entity_type + type_field::AVAILABLE) != available as u8;
    unsafe { set_available(entity_type, available) };
    changed
}

/// Calls `visit` on every non-null entity type of the world, reading the vector's end each time round.
unsafe fn for_each_entity_type(mut visit: impl FnMut(u32)) {
    let world = world();
    let mut cursor = get_from_memory::<u32>(world + world_offsets::ENTITY_TYPES);
    while cursor != get_from_memory::<u32>(world + world_offsets::ENTITY_TYPES + 4) {
        let entity_type = get_from_memory::<u32>(cursor);
        if entity_type != 0 {
            visit(entity_type);
        }
        cursor += 4;
    }
}

unsafe fn element(id: i32) -> u32 {
    unsafe { GET_ELEMENT_0.hooked()(bfuimgr(), id) as u32 }
}

unsafe fn show_message(text: &VanillaString, priority: i32) {
    unsafe { DISPLAY_MESSAGE_1.hooked()(bfuimgr(), text.as_ptr() as *const i32, priority, std::ptr::null(), std::ptr::null(), true, false) };
}

unsafe fn show_message_id(string_id: u32, priority: i32) {
    unsafe { DISPLAY_MESSAGE_0.hooked()(bfuimgr(), string_id, priority, std::ptr::null(), std::ptr::null(), true, false) };
}

/// The helper `FUN_005a0ddb` or `FUN_0061c1bf`: `cdecl`, takes an element id and answers in `AL`.
unsafe fn call_element_helper(address: u32, id: i32) -> bool {
    low_byte_bool(unsafe { function_at::<unsafe extern "cdecl" fn(i32) -> u32>(address)(id) })
}

unsafe fn disable_element(id: i32) -> bool {
    unsafe { call_element_helper(DISABLE_ELEMENT_ADDRESS, id) }
}

unsafe fn hide_element(id: i32) -> bool {
    unsafe { call_element_helper(HIDE_ELEMENT_ADDRESS, id) }
}

unsafe fn gray_out_if_grayed(element: u32) -> bool {
    if element == 0 || (get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET) >> 0x13) & 1 == 0 {
        return false;
    }
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(element, element_slot::SET_GLOBAL_GRAYED)(element, 0) };
    true
}

unsafe fn show_if_hidden(element: u32) -> bool {
    if element == 0 || get_from_memory::<u32>(element + ELEMENT_FLAGS_OFFSET) & 1 == 0 {
        return false;
    }
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(element, element_slot::SHOW)(element) };
    true
}

/// `ZTScenarioSimpleGoal::doDialog` (`0x4fc812`): opens the section of the scenario file named by the dialog id, for a
/// positive id and a goal that is not being restored.
pub(crate) unsafe fn do_dialog(this: u32, dialog_id: i32, completing: bool) {
    if dialog_id <= 0 || completing {
        return;
    }
    let section = section_name(dialog_id);
    unsafe {
        CONFIGURE_AND_SHOW_DIALOG.hooked()(bfuimgr(), field(this, simple_offsets::CONFIG) as u32 as *const c_void, section.as_ptr() as *const i8, true);
    }
}

/// `trigger` (`0x4fc783`): runs the kind `trulea` names. Kind 0 and anything above 10 do nothing.
pub(crate) unsafe fn trigger(this: u32, completing: bool) {
    unsafe {
        match get_from_memory::<u32>(this + simple_offsets::TRULEA) {
            1 => trigger01(this, completing),
            2 => trigger02(this, completing),
            3 => trigger03(this, completing),
            4 => trigger04(this, completing),
            5 => trigger05(this, completing),
            6 => trigger06(this, completing),
            7 => trigger07(this, completing),
            8 => trigger08(this, completing),
            9 => trigger09(this, completing),
            10 => trigger10(this),
            _ => {}
        }
    }
}

/// `trigger01` (`0x61c139`): shows string `targa` formatted over `targb`, at priority `truleb`.
pub(crate) unsafe fn trigger01(this: u32, completing: bool) {
    if completing {
        return;
    }
    let text = unsafe { build_text(field(this, simple_offsets::TARGA) as u32, &[field(this, simple_offsets::TARGB)]) };
    unsafe { show_message(&text, field(this, simple_offsets::TRULEB)) };
}

/// `trigger02` (`0x5a0a10`): changes the UI. `truleb` picks what happens to element `targa` (or, for 12 to 15, every
/// element in the id list of section `targa`; for 16, the elements named by the section's keys):
///
/// | `truleb` | Action | Dialog `targb` opens |
/// |---|---|---|
/// | 0 | nothing | always |
/// | 1, 2 | clicks the element (not while restoring) | always |
/// | 3, 4 | grays the element out | if it exists |
/// | 5, 6 | restores a grayed element | if it was grayed |
/// | 7, 8 | hides the element | if it exists |
/// | 9, 10 | shows a hidden element | if it was hidden |
/// | 11 | confirmation dialog `targa` (not while restoring) | no |
/// | 12, 13 | the same as 3, 4 / 5, 6 over a list | if any changed |
/// | 14, 15 | the same as 7, 8 / 9, 10 over a list | if any changed |
/// | 16 | each key of the section is an element id, its value `d`isable, `e`nable, `h`ide or `s`how | always |
pub(crate) unsafe fn trigger02(this: u32, completing: bool) {
    let kind = field(this, simple_offsets::TRULEB) as u32;
    let target = field(this, simple_offsets::TARGA);
    let dialog = field(this, simple_offsets::TARGB);
    unsafe {
        match kind {
            0 => do_dialog(this, target, completing),
            1 | 2 => {
                if !completing {
                    let found = element(target);
                    if found != 0 {
                        function_at::<unsafe extern "thiscall" fn(u32, u32)>(CLICK_ELEMENT_ADDRESS)(found, 0);
                    }
                    do_dialog(this, dialog, false);
                }
            }
            3 | 4 => {
                if disable_element(target) {
                    do_dialog(this, dialog, completing);
                }
            }
            5 | 6 => {
                if gray_out_if_grayed(element(target)) {
                    do_dialog(this, dialog, completing);
                }
            }
            7 | 8 => {
                if hide_element(target) {
                    do_dialog(this, dialog, completing);
                }
            }
            9 | 10 => {
                if show_if_hidden(element(target)) {
                    do_dialog(this, dialog, completing);
                }
            }
            0xb => {
                if !completing {
                    CONFIRM_DIALOG_1.hooked()(bfuimgr(), target, std::ptr::null(), 0, std::ptr::null(), (dialog > 0) as i8, 0, 0, 0);
                }
            }
            0xc..=0xf => trigger02_list(this, kind, completing),
            0x10 => trigger02_keys(this, completing),
            _ => {}
        }
    }
}

/// `trigger02` kinds 12 to 15: the same actions over the id list of section `targa`.
unsafe fn trigger02_list(this: u32, kind: u32, completing: bool) {
    let section = section_name(field(this, simple_offsets::TARGA));
    let ids = unsafe { int_list(field(this, simple_offsets::CONFIG) as u32, section.as_ptr() as u32, base() + KEY_ID_RVA) };
    let count = ids.end().wrapping_sub(ids.begin()) >> 2;
    if count == 0 {
        return;
    }
    let mut any = false;
    for index in 0..count {
        let id = get_from_memory::<i32>(ids.begin() + index * 4);
        any |= unsafe {
            match kind {
                0xc => disable_element(id),
                0xd => gray_out_if_grayed(element(id)),
                0xe => hide_element(id),
                _ => show_if_hidden(element(id)),
            }
        };
    }
    if any {
        unsafe { do_dialog(this, field(this, simple_offsets::TARGB), completing) };
    }
}

/// `trigger02` kind 16: every key of section `targa` is an element id and its value picks the action by first letter.
unsafe fn trigger02_keys(this: u32, completing: bool) {
    let config = field(this, simple_offsets::CONFIG) as u32;
    let section = section_name(field(this, simple_offsets::TARGA));
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.hooked()(config as *const u32, keys.out_pointer() as *const u32, section.as_ptr()) };
    let count = keys.end().wrapping_sub(keys.begin()) >> 2;
    for index in 0..count {
        let key = get_from_memory::<u32>(keys.begin() + index * 4);
        let id = unsafe { ATOI.hooked()(key as *const i8) };
        let mut value = 0u32;
        let found = unsafe { GET_STRING.hooked()(config as *const u32, section.as_ptr() as *const u32, key as *const u32, &raw mut value as *const u32) };
        if !found || value == 0 {
            continue;
        }
        unsafe {
            match get_from_memory::<u8>(value) {
                b'd' => {
                    disable_element(id);
                }
                b'e' => {
                    let found = element(id);
                    if found != 0 {
                        virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(found, element_slot::SET_GLOBAL_GRAYED)(found, 0);
                    }
                }
                b'h' => {
                    hide_element(id);
                }
                b's' => {
                    let found = element(id);
                    if found != 0 {
                        virtual_method::<unsafe extern "thiscall" fn(u32)>(found, element_slot::SHOW)(found);
                    }
                }
                _ => {}
            }
        }
    }
    unsafe { do_dialog(this, field(this, simple_offsets::TARGB), completing) };
}

unsafe fn add_cash(amount: f32) {
    unsafe { ADD_CASH.hooked()(globals().ztgamemgr_ptr() as *const u32, amount) };
}

/// `trigger03` (`0x5a13c5`): `truleb` 0 donates `targa` (it counts as a donation and as cash), 1 adds `targa` cash, 2 sets cash
/// to `targa`; other values leave the cash alone. A positive `targb` then shows string `targb` over the amount as money text.
pub(crate) unsafe fn trigger03(this: u32, completing: bool) {
    if completing {
        return;
    }
    let amount = field(this, simple_offsets::TARGA) as f32;
    let game_mgr = globals().ztgamemgr_ptr() as u32;
    unsafe {
        match field(this, simple_offsets::TRULEB) {
            0 => {
                INCREASE_DONATIONS.hooked()((game_mgr + ZTGAMEMGR_ZOO_STATUS) as *const u32, amount);
                add_cash(amount);
            }
            1 => add_cash(amount),
            2 => add_cash(amount - get_from_memory::<f32>(game_mgr + ZTGAMEMGR_CASH)),
            _ => {}
        }
    }
    let message_id = field(this, simple_offsets::TARGB);
    if message_id > 0 {
        let money = VanillaString::rvo_target();
        unsafe { GET_MONEY_TEXT_1.hooked()(money.as_ptr(), amount.to_bits(), 1) };
        let text = unsafe { build_text(message_id as u32, &[money.words()[0] as i32]) };
        unsafe { show_message(&text, 4) };
    }
}

/// Kinds 4 and 7 tell the player what changed: dialog `targb` for `truleb` 4 and 5, the string for 2 and 3.
fn availability_unlocks(kind: i32) -> bool {
    matches!(kind, 0 | 2 | 4 | 6 | 8)
}

/// `trigger04` (`0x5a0fc2`): sets the availability of entity types. `truleb` 10 unlocks entity type `targa` outright. Otherwise
/// even values unlock and odd ones lock, and the types are: 0 to 5 those whose id is `targa`, 6 and 7 every animal type, 8 and 9
/// every type. When something changed and the goal is not being restored, 4 and 5 open dialog `targb` and 2 and 3 show string
/// `targb` over `targa`.
pub(crate) unsafe fn trigger04(this: u32, completing: bool) {
    let kind = field(this, simple_offsets::TRULEB);
    let target = field(this, simple_offsets::TARGA);
    if kind == 10 {
        unsafe { UNLOCK_ENTITY.hooked()(world() as *const u32, target) };
        return;
    }
    let available = availability_unlocks(kind);
    let mut changed = false;
    unsafe {
        for_each_entity_type(|entity_type| {
            let selected = match kind {
                8 | 9 => true,
                6 | 7 => is_animal_type(entity_type),
                _ => type_id(entity_type) == target as u32,
            };
            if selected {
                changed |= apply_availability(entity_type, available);
            }
        });
    }
    if completing || !changed {
        return;
    }
    let dialog = field(this, simple_offsets::TARGB);
    match kind {
        4 | 5 => unsafe { do_dialog(this, dialog, false) },
        2 | 3 => {
            let text = unsafe { build_text(dialog as u32, &[target]) };
            unsafe { show_message(&text, 0) };
        }
        _ => {}
    }
}

/// Whether the type's name is trigger 5's `PTR_DAT_0063cf68[kind]`.
fn animal_name_matches(entity_type: u32, kind: i32) -> bool {
    let wanted = get_from_memory::<u32>(base() + ANIMAL_NAME_TABLE_RVA + kind as u32 * 4);
    object_bytes(entity_type + type_field::NAME) == c_string_bytes(wanted)
}

unsafe fn delete_entity(entity: u32) {
    unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, entity::DESTRUCTOR)(entity, 1) };
}

/// A tile near the entrance for the animal, scored 0 to 3 by how clear it is.
unsafe fn tile_score(tile: u32) -> i32 {
    let slots = || (0..4u32).map(|slot| get_from_memory::<u32>(tile + tile::SLOTS + slot * 4));
    let clear = slots().any(|neighbour| {
        neighbour == 0 || low_byte_bool(unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(neighbour, entity::IS_WALKABLE_SLOT)(neighbour) })
    });
    let empty_slots = slots().all(|neighbour| neighbour == 0);
    clear as i32 + empty_slots as i32 + (get_from_memory::<u8>(tile + tile::SPARE_FLAG) == 0) as i32
}

/// Whether `tile` can take the animal, and the score it earns. Tiles outside the zoo, off the habitat grid, with entities on
/// them, flagged as blocked, or not in the outside habitat do not count.
unsafe fn candidate_score(tile: u32) -> Option<i32> {
    let (x, y) = (get_from_memory::<i32>(tile + tile::POSITION), get_from_memory::<i32>(tile + tile::POSITION + 4));
    let habitat = globals().zthabitatmgr().get_habitat_ptr(x, y);
    let in_zoo = low_byte_bool(unsafe { IS_IN_ZOO.hooked()(tile as *const u32, 1) });
    if !in_zoo || habitat == 0 {
        return None;
    }
    let entity_count = vanilla_list::nodes(get_from_memory::<u32>(tile + tile::ENTITY_LIST)).count();
    if entity_count > 0 || get_from_memory::<u8>(tile + tile::BLOCKED_BITS_BYTE) & 3 != 0 || get_from_memory::<u8>(habitat + HABITAT_OUTSIDE_FLAG) == 0 {
        return None;
    }
    Some(unsafe { tile_score(tile) })
}

/// The tile near the zoo entrance that fits an animal best: rings of growing radius (3 to 20) around the entrance, stopping at
/// the first tile that scores 3.
unsafe fn best_entrance_tile(world: u32, entrance: u32) -> Option<u32> {
    let (x0, y0) = (get_from_memory::<i32>(entrance + tile::POSITION), get_from_memory::<i32>(entrance + tile::POSITION + 4));
    let (map_x, map_y) = (get_from_memory::<i32>(world + world_offsets::MAP_X), get_from_memory::<i32>(world + world_offsets::MAP_Y));
    let tiles = get_from_memory::<u32>(world + world_offsets::TILE_ARRAY);
    let mut best: Option<(u32, i32)> = None;
    for radius in 3..=20i32 {
        for dx in -radius..=radius {
            let depth = radius - dx.abs();
            for sign in 0..2 {
                let (x, y) = (x0 + dx, y0 + if sign == 0 { -depth } else { depth });
                if x < 0 || y < 0 || x >= map_x || y >= map_y {
                    continue;
                }
                let candidate = tiles + (map_x * y + x) as u32 * tile::SIZE;
                let Some(score) = (unsafe { candidate_score(candidate) }) else {
                    continue;
                };
                if best.is_none_or(|(_, best_score)| score > best_score) {
                    best = Some((candidate, score));
                    if score == 3 {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    best.map(|(tile, _)| tile)
}

/// Creates the animal trigger 5 places: the first animal type whose id is `targa` and whose name is the `truleb`th table name.
unsafe fn create_trigger_animal(this: u32, kind: i32) -> u32 {
    let target = field(this, simple_offsets::TARGA) as u32;
    let mut animal = 0u32;
    unsafe {
        let world = world();
        let mut cursor = get_from_memory::<u32>(world + world_offsets::ENTITY_TYPES);
        while animal == 0 && cursor != get_from_memory::<u32>(world + world_offsets::ENTITY_TYPES + 4) {
            let entity_type = get_from_memory::<u32>(cursor);
            cursor += 4;
            if entity_type == 0 || !is_animal_type(entity_type) || type_id(entity_type) != target || !animal_name_matches(entity_type, kind) {
                continue;
            }
            let created = virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, type_slot::CREATE)(entity_type, 0);
            if created == 0 {
                continue;
            }
            if is_animal_type(get_from_memory::<u32>(created + entity::TYPE)) {
                animal = created;
            } else {
                delete_entity(created);
            }
        }
    }
    animal
}

/// `trigger05` (`0x5a17a8`): makes an animal of species `targa` (the type whose name is the `truleb`th of three) and boxes it
/// on the best free tile near the zoo entrance, then opens dialog `targb`. Nothing happens while restoring, for a `truleb`
/// outside 0 to 2, when no type fits, or when there is no entrance. An animal that finds no tile, or that the world refuses,
/// is destroyed and no dialog opens. Vanilla leaves the animal alive when the zoo has no entrance; the port destroys it.
pub(crate) unsafe fn trigger05(this: u32, completing: bool) {
    let kind = field(this, simple_offsets::TRULEB);
    if completing || !(0..=2).contains(&kind) {
        return;
    }
    let animal = unsafe { create_trigger_animal(this, kind) };
    if animal == 0 {
        return;
    }
    let world = world();
    let entrance = unsafe { GET_ZOO_ENTRANCE_TILE.hooked()(globals().zthabitatmgr_ptr() as *const u32) } as u32;
    if entrance == 0 {
        unsafe { delete_entity(animal) };
        return;
    }
    let placed = unsafe {
        best_entrance_tile(world, entrance).is_some_and(|best| {
            let offset = [0x20i32, 0x20, 0];
            let mut position = [0i32; 3];
            let converted = TILE_TO_WORLD.hooked()((world + world_offsets::MAP) as *const u32, position.as_mut_ptr(), (best + tile::POSITION) as *const i32, offset.as_ptr());
            let at = [get_from_memory::<i32>(converted as u32), get_from_memory::<i32>(converted as u32 + 4), get_from_memory::<i32>(converted as u32 + 8)];
            SET_WORLD_POS.hooked()(animal as *const u32, at.as_ptr() as *const IVec3);
            low_byte_bool(virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, world_slot::ADD_ENTITY)(world, animal))
        })
    };
    if placed {
        unsafe {
            BOX.hooked()(animal as *const u32);
            do_dialog(this, field(this, simple_offsets::TARGB), false);
        }
    } else {
        unsafe { delete_entity(animal) };
    }
}

/// `trigger06` (`0x5a154a`): `truleb` 0 adds award `targa`. Then, unless the goal is being restored and when the award exists
/// and `targb` is positive, shows string `targb` over the award's name id at priority 4.
pub(crate) unsafe fn trigger06(this: u32, completing: bool) {
    let award = field(this, simple_offsets::TARGA);
    let award_mgr = (base() + GLOBAL_ZTAWARDMGR_RVA) as *const u32;
    if field(this, simple_offsets::TRULEB) == 0 {
        unsafe { ADD_AWARD.hooked()(award_mgr, award) };
    }
    let payload = unsafe { GET_AWARD.hooked()(award_mgr, award) } as u32;
    let message_id = field(this, simple_offsets::TARGB);
    if completing || payload == 0 || message_id <= 0 {
        return;
    }
    let text = unsafe { build_text(message_id as u32, &[get_from_memory::<i32>(payload)]) };
    unsafe { show_message(&text, 4) };
}

/// `trigger07` (`0x5a1139`): `trigger04`'s availability change over the types whose id is in the id list of section `targa`.
/// An empty list does nothing. When something changed and the goal is not being restored, `truleb` 4 and 5 open dialog `targb`
/// and 2 and 3 show string `targb` as it is.
pub(crate) unsafe fn trigger07(this: u32, completing: bool) {
    let section = section_name(field(this, simple_offsets::TARGA));
    let ids = unsafe { int_list(field(this, simple_offsets::CONFIG) as u32, section.as_ptr() as u32, base() + KEY_ID_RVA) };
    let count = ids.end().wrapping_sub(ids.begin()) >> 2;
    if count == 0 {
        return;
    }
    let kind = field(this, simple_offsets::TRULEB);
    let available = matches!(kind, 0 | 2 | 4);
    let mut changed = false;
    unsafe {
        for_each_entity_type(|entity_type| {
            for index in 0..count {
                if type_id(entity_type) == get_from_memory::<u32>(ids.begin() + index * 4) {
                    changed |= apply_availability(entity_type, available);
                }
            }
        });
    }
    if completing || !changed {
        return;
    }
    let dialog = field(this, simple_offsets::TARGB);
    match kind {
        4 | 5 => unsafe { do_dialog(this, dialog, false) },
        2 | 3 => unsafe { show_message_id(dialog as u32, 0) },
        _ => {}
    }
}

/// `trigger08` (`0x61c27d`): removes every world entity whose type id (`truleb` 0), animal family (1), genus (2) or species (3) is
/// `targa`, then opens dialog `targb`. The entities are taken from a copy of the world's list, since removing one changes it.
pub(crate) unsafe fn trigger08(this: u32, completing: bool) {
    let world = world();
    let begin = get_from_memory::<u32>(world + world_offsets::ENTITIES);
    let end = get_from_memory::<u32>(world + world_offsets::ENTITIES + 4);
    let entities: Vec<u32> = (0..end.wrapping_sub(begin) >> 2).map(|index| get_from_memory::<u32>(begin + index * 4)).collect();
    let kind = field(this, simple_offsets::TRULEB);
    let target = field(this, simple_offsets::TARGA);
    for entity in entities.into_iter().filter(|&entity| entity != 0) {
        let entity_type = get_from_memory::<u32>(entity + entity::TYPE);
        if entity_type == 0 {
            continue;
        }
        let animal_field = |offset: u32| unsafe { is_animal_type(entity_type) }.then(|| get_from_memory::<i32>(entity_type + offset));
        let selected = match kind {
            0 => (unsafe { type_id(entity_type) }) == target as u32,
            1 => animal_field(0x1e4) == Some(target),
            2 => animal_field(0x1e8) == Some(target),
            3 => animal_field(0x1ec) == Some(target),
            _ => false,
        };
        if selected {
            unsafe {
                PREPARE_TO_DELETE_ENTITY.hooked()(GET_MAPVIEW.hooked()(), entity as *const u32);
                virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(world, world_slot::REMOVE_ENTITY)(world, entity, 1);
            }
        }
    }
    unsafe { do_dialog(this, field(this, simple_offsets::TARGB), completing) };
}

/// `trigger09` (`0x61c408`): allows animals to be sold when `targa` is positive and forbids it otherwise, then opens dialog `targb`.
pub(crate) unsafe fn trigger09(this: u32, completing: bool) {
    unsafe {
        SET_CAN_SELL.hooked()((field(this, simple_offsets::TARGA) > 0) as i8);
        do_dialog(this, field(this, simple_offsets::TARGB), completing);
    }
}

/// `trigger10` (`0x47e76a`): forces research on when `targa` is positive, off otherwise. The manager is read from
/// `GLOBAL_ZTResearchMgr` at the time of the call, as vanilla does.
pub(crate) unsafe fn trigger10(this: u32) {
    let research_mgr = get_from_memory::<u32>(base() + GLOBAL_ZTRESEARCHMGR_RVA);
    unsafe { FORCE_RESEARCH.hooked()(research_mgr as *const u32, field(this, simple_offsets::TARGA) > 0) };
}

mod trigger_detours {
    use openzt_detour::generated::ztscenariosimplegoal::{
        DO_DIALOG, TRIGGER, TRIGGER01, TRIGGER02, TRIGGER03, TRIGGER04, TRIGGER05, TRIGGER06, TRIGGER07, TRIGGER08, TRIGGER09, TRIGGER10,
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    use super::*;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(DO_DIALOG)]
        unsafe extern "thiscall" fn do_dialog_detour(this: *const u32, dialog_id: i32, completing: bool) {
            unsafe { do_dialog(this as u32, dialog_id, completing) }
        }

        #[detour(TRIGGER)]
        unsafe extern "thiscall" fn trigger_detour(this: *const u32, completing: bool) {
            unsafe { trigger(this as u32, completing) }
        }

        #[detour(TRIGGER01)]
        unsafe extern "thiscall" fn trigger01_detour(this: *const u32, completing: bool) {
            unsafe { trigger01(this as u32, completing) }
        }

        #[detour(TRIGGER02)]
        unsafe extern "thiscall" fn trigger02_detour(this: *const u32, completing: bool) {
            unsafe { trigger02(this as u32, completing) }
        }

        #[detour(TRIGGER03)]
        unsafe extern "thiscall" fn trigger03_detour(this: *const u32, completing: bool) {
            unsafe { trigger03(this as u32, completing) }
        }

        #[detour(TRIGGER04)]
        unsafe extern "thiscall" fn trigger04_detour(this: *const u32, completing: bool) {
            unsafe { trigger04(this as u32, completing) }
        }

        #[detour(TRIGGER05)]
        unsafe extern "thiscall" fn trigger05_detour(this: *const u32, completing: bool) {
            unsafe { trigger05(this as u32, completing) }
        }

        #[detour(TRIGGER06)]
        unsafe extern "thiscall" fn trigger06_detour(this: *const u32, completing: bool) {
            unsafe { trigger06(this as u32, completing) }
        }

        #[detour(TRIGGER07)]
        unsafe extern "thiscall" fn trigger07_detour(this: *const u32, completing: bool) {
            unsafe { trigger07(this as u32, completing) }
        }

        #[detour(TRIGGER08)]
        unsafe extern "thiscall" fn trigger08_detour(this: *const u32, completing: bool) {
            unsafe { trigger08(this as u32, completing) }
        }

        #[detour(TRIGGER09)]
        unsafe extern "thiscall" fn trigger09_detour(this: *const u32, completing: bool) {
            unsafe { trigger09(this as u32, completing) }
        }

        /// `trigger10` takes the goal in `ECX` and the `completing` flag on the stack (`RET 4`); `EDX` is unused. The generated
        /// signature reads it as a three-argument `fastcall`, which has the same stack effect.
        #[detour(TRIGGER10)]
        unsafe extern "fastcall" fn trigger10_detour(this: i32, _unused: u32, _completing: u32) {
            unsafe { trigger10(this as u32) }
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise scenario trigger detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

pub fn init() {
    trigger_detours::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::trigger_detours::detour_status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_kinds_unlock_on_even_values() {
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(availability_unlocks), [true, false, true, false, true, false, true, false, true, false]);
    }

    #[test]
    fn section_names_are_decimal_and_nul_padded() {
        let name = section_name(-120);
        assert_eq!(&name[..5], b"-120\0");
        assert!(name[4..].iter().all(|&byte| byte == 0));
        assert_eq!(name.len(), 256);
    }
}
