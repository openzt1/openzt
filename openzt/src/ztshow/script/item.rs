use std::cell::{Cell, RefCell};

use openzt_detour::{
    generated::{
        standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    },
};

use crate::{
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method, ZTBufferString, ZTString},
    vanilla_string,
};

/// `ZTShowScriptItem`'s vtable (`0x6322b0`) as an RVA from the `zoo.exe` base.
const ITEM_VTABLE_RVA: u32 = 0x0023_22b0;

/// `ZTShowScriptItem::ZTShowScriptItem` (`0x004b9024`): makes the `0x7c` bytes at `this` an empty item of `species_type_id`
/// with no trick id. The two names are one-byte strings and the four other strings empty 8-byte buffers. Returns `this`.
pub(crate) fn construct_item(this: u32, species_type_id: u32) -> u32 {
    init_item_scalars(this, species_type_id);
    let empty = 0u8;
    let empty = &empty as *const u8 as u32;
    for string in [this + item_offsets::NAME, this + item_offsets::ANIM] {
        save_to_memory(string, [0u32; 3]);
        vanilla_string::construct_range(string, empty, empty);
    }
    let buffer_string = |string: u32| {
        save_to_memory(string, [0u32; 3]);
        vanilla_string::construct_buffer(string, 8);
        save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
    };
    buffer_string(this + item_offsets::KEEPER_PRE_TRICK);
    buffer_string(this + item_offsets::KEEPER_POST_TRICK);
    buffer_string(this + item_offsets::NORMAL_ICON);
    buffer_string(this + item_offsets::GRAYED_ICON);
    save_to_memory(this, get_module_base("zoo.exe") as u32 + ITEM_VTABLE_RVA);
    this
}

/// Every field of an item but its vtable pointer and strings.
fn init_item_scalars(this: u32, species_type_id: u32) {
    save_to_memory(this + item_offsets::DEFAULT_AVAILABLE, 0u8);
    save_to_memory(this + item_offsets::VISIBLE, 1u8);
    save_to_memory(this + item_offsets::ID, 0u16);
    save_to_memory(this + item_offsets::SPECIES_TYPE_ID, species_type_id);
    save_to_memory(this + item_offsets::TRICK_TYPE, 0xffff_ffffu32);
    save_to_memory(this + item_offsets::BUILDING, 0u32);
    save_to_memory(this + item_offsets::COMPLEXITY, 1u32);
    save_to_memory(this + item_offsets::RETURN_TO_KEEPER, 0u8);
    save_to_memory(this + item_offsets::SATISFACTION, [1u32; 4]);
    save_to_memory(this + item_offsets::NORMAL_HELP_ID, [0u32; 2]);
}

/// `ZTShowScriptItem::init` (`0x0061c43a`, vtable `+0x0`): resets every scalar field, leaving the strings as they are.
pub(crate) fn init_item(this: u32) -> bool {
    init_item_scalars(this, 0);
    true
}

/// Ports `ZTShowScriptItem::load` (`0x004b9690`, plus its split tail blocks `0x004b9a30` and `0x005ee80a`):
/// populates a `ZTShowScriptItem` from `section` of the `BFConfigFile` at `config`. Returns `false` if the
/// config file has no loaded sections (`*(config + 4) == 0`).
pub(crate) fn load_item(this: u32, config: u32, section: u32) -> bool {
    const ID_KEY_RVA: u32 = 0x0063_8d88 - 0x0040_0000;
    const DEFAULT_AVAILABLE_KEY_RVA: u32 = 0x0064_091c - 0x0040_0000;
    const VISIBLE_KEY_RVA: u32 = 0x0064_0914 - 0x0040_0000;
    const TYPE_KEY_RVA: u32 = 0x0063_8d98 - 0x0040_0000;
    const NAME_KEY_RVA: u32 = 0x0063_8d8c - 0x0040_0000;
    const ANIM_KEY_RVA: u32 = 0x0064_090c - 0x0040_0000;
    const KEEPER_PRE_TRICK_KEY_RVA: u32 = 0x0064_08fc - 0x0040_0000;
    const KEEPER_POST_TRICK_KEY_RVA: u32 = 0x0064_08ec - 0x0040_0000;
    const RETURN_TO_KEEPER_KEY_RVA: u32 = 0x0064_08dc - 0x0040_0000;
    const BUILDING_KEY_RVA: u32 = 0x0063_f350 - 0x0040_0000;
    const COMPLEXITY_KEY_RVA: u32 = 0x0064_08d0 - 0x0040_0000;
    const SATISFACTION_KEY_RVA: u32 = 0x0064_08c0 - 0x0040_0000;
    const SATISFACTION_DELTA_KEY_RVA: u32 = 0x0064_08ac - 0x0040_0000;
    const MINIMUM_DEPTH_KEY_RVA: u32 = 0x0064_089c - 0x0040_0000;
    const NORMAL_HELP_ID_KEY_RVA: u32 = 0x0064_088c - 0x0040_0000;
    const GRAYED_HELP_ID_KEY_RVA: u32 = 0x0064_087c - 0x0040_0000;
    const NORMAL_ICON_KEY_RVA: u32 = 0x0064_0870 - 0x0040_0000;
    const GRAYED_ICON_KEY_RVA: u32 = 0x0064_0864 - 0x0040_0000;

    if get_from_memory::<u32>(config + 4) == 0 {
        return false;
    }

    let base = get_module_base("zoo.exe") as u32;
    let assign_cfg_string = |key_rva: u32, field_offset: u32| {
        let mut cstr: u32 = 0;
        if crate::bfconfigfile::get_string(config, section, base + key_rva, &mut cstr as *mut u32 as u32) {
            let mut end = cstr;
            while get_from_memory::<u8>(end) != 0 {
                end += 1;
            }
            vanilla_string::assign_range(this + field_offset, cstr, end);
        }
    };

    let mut val: u32 = 0;
    let val_ptr = &mut val as *mut u32 as u32;

    if crate::bfconfigfile::get_int(config, section, base + ID_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::ID, val as u16);
    }
    if crate::bfconfigfile::get_int(config, section, base + DEFAULT_AVAILABLE_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::DEFAULT_AVAILABLE, u8::from(val != 0));
    }
    if crate::bfconfigfile::get_int(config, section, base + VISIBLE_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::VISIBLE, u8::from(val != 0));
    }
    if crate::bfconfigfile::get_int(config, section, base + TYPE_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::TRICK_TYPE, val);
    }

    assign_cfg_string(NAME_KEY_RVA, item_offsets::NAME);
    assign_cfg_string(ANIM_KEY_RVA, item_offsets::ANIM);
    assign_cfg_string(KEEPER_PRE_TRICK_KEY_RVA, item_offsets::KEEPER_PRE_TRICK);
    assign_cfg_string(KEEPER_POST_TRICK_KEY_RVA, item_offsets::KEEPER_POST_TRICK);

    if crate::bfconfigfile::get_int(config, section, base + RETURN_TO_KEEPER_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::RETURN_TO_KEEPER, u8::from(val != 0));
    }
    if crate::bfconfigfile::get_int(config, section, base + BUILDING_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::BUILDING, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + COMPLEXITY_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::COMPLEXITY, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + SATISFACTION_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::SATISFACTION, val);
        save_to_memory(this + item_offsets::CURRENT_SATISFACTION, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + SATISFACTION_DELTA_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::SATISFACTION_DELTA, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + MINIMUM_DEPTH_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::MINIMUM_DEPTH, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + NORMAL_HELP_ID_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::NORMAL_HELP_ID, val);
    }
    if crate::bfconfigfile::get_int(config, section, base + GRAYED_HELP_ID_KEY_RVA, val_ptr) {
        save_to_memory(this + item_offsets::GRAYED_HELP_ID, val);
    }

    assign_cfg_string(NORMAL_ICON_KEY_RVA, item_offsets::NORMAL_ICON);
    assign_cfg_string(GRAYED_ICON_KEY_RVA, item_offsets::GRAYED_ICON);
    true
}

/// The offsets of an item's six strings, in the order they are copied.
const ITEM_STRINGS: [u32; 5] = [item_offsets::NAME, item_offsets::ANIM, item_offsets::KEEPER_PRE_TRICK, item_offsets::KEEPER_POST_TRICK, item_offsets::NORMAL_ICON];
/// The last string, copied with the string copy constructor.
const ITEM_LAST_STRING: u32 = item_offsets::GRAYED_ICON;
/// A `list<ZTShowScriptItem>` node: its links, then the item.
const ITEM_NODE_SIZE: u32 = 0x84;
pub(crate) const ITEM_NODE_ITEM: u32 = 0x8;

/// `ZTShowScriptItem`'s copy constructor (`0x004b91d6`): copies the item at `source` into the `0x7c` bytes at `this`,
/// its strings into buffers of their own. Returns `this`.
pub(crate) fn copy_item(this: u32, source: u32) -> u32 {
    save_to_memory(this + item_offsets::DEFAULT_AVAILABLE, get_from_memory::<u16>(source + item_offsets::DEFAULT_AVAILABLE));
    save_to_memory(this + item_offsets::ID, get_from_memory::<u16>(source + item_offsets::ID));
    save_to_memory(this + item_offsets::SPECIES_TYPE_ID, get_from_memory::<[u32; 2]>(source + item_offsets::SPECIES_TYPE_ID));
    for offset in ITEM_STRINGS {
        if offset == 0x64 {
            save_to_memory(this + item_offsets::BUILDING, get_from_memory::<[u32; 2]>(source + item_offsets::BUILDING));
            save_to_memory(this + item_offsets::RETURN_TO_KEEPER, get_from_memory::<u8>(source + item_offsets::RETURN_TO_KEEPER));
            save_to_memory(this + item_offsets::SATISFACTION, get_from_memory::<[u32; 6]>(source + item_offsets::SATISFACTION));
        }
        save_to_memory(this + offset, [0u32; 3]);
        vanilla_string::construct_range(this + offset, get_from_memory(source + offset), get_from_memory(source + offset + 4));
    }
    vanilla_string::construct_copy(this + ITEM_LAST_STRING, source + ITEM_LAST_STRING);
    save_to_memory(this, get_module_base("zoo.exe") as u32 + ITEM_VTABLE_RVA);
    this
}

/// `list<ZTShowScriptItem>::insert` (`0x004b919a`): links a node holding a copy of the item at `item` before the node
/// `before`. Returns the new node.
pub(crate) fn list_insert_item(before: u32, item: u32) -> u32 {
    let node = unsafe { OPERATOR_NEW.original()(ITEM_NODE_SIZE) } as u32;
    copy_item(node + ITEM_NODE_ITEM, item);
    let previous: u32 = get_from_memory(before + 4);
    save_to_memory(node, [before, previous]);
    save_to_memory(previous, node);
    save_to_memory(before + 4, node);
    node
}

/// `ZTShowMgr::getShowScriptItems` (`0x004755d1`) passes its whole second argument on as the type id; the
/// `generated.rs` entry declares a byte.
pub(crate) use openzt_detour::generated::ztshowscriptmgr::GET_SHOW_SCRIPT_ITEMS as SHOW_MGR_GET_SHOW_SCRIPT_ITEMS;

/// `ZTShowScriptItem::init` returns `true` in `AL`; the `generated.rs` entry declares no return value.
pub(crate) use openzt_detour::generated::ztshowscriptitem::INIT as ITEM_INIT;

/// Frees an item's strings (`0x0046d633`).
pub(crate) fn release_item(item: u32) {
    for offset in [ITEM_LAST_STRING, 0x64, 0x34, 0x28, 0x1c, 0x10] {
        vanilla_string::free_buffer(item + offset);
    }
}

/// `ZTShowScriptItem`'s assignment: everything but the vtable pointer.
fn assign_item(this: u32, source: u32) {
    save_to_memory(this + item_offsets::DEFAULT_AVAILABLE, get_from_memory::<u16>(source + item_offsets::DEFAULT_AVAILABLE));
    save_to_memory(this + item_offsets::ID, get_from_memory::<u16>(source + item_offsets::ID));
    save_to_memory(this + item_offsets::SPECIES_TYPE_ID, get_from_memory::<[u32; 2]>(source + item_offsets::SPECIES_TYPE_ID));
    for offset in [0x10, 0x1c, 0x28, 0x34] {
        vanilla_string::assign(this + offset, source + offset);
    }
    save_to_memory(this + item_offsets::BUILDING, get_from_memory::<[u32; 2]>(source + item_offsets::BUILDING));
    save_to_memory(this + item_offsets::RETURN_TO_KEEPER, get_from_memory::<u8>(source + item_offsets::RETURN_TO_KEEPER));
    save_to_memory(this + item_offsets::SATISFACTION, get_from_memory::<[u32; 6]>(source + item_offsets::SATISFACTION));
    vanilla_string::assign(this + item_offsets::NORMAL_ICON, source + item_offsets::NORMAL_ICON);
    vanilla_string::assign(this + ITEM_LAST_STRING, source + ITEM_LAST_STRING);
}

/// Constructs an empty `list<ZTShowScriptItem>` in the list object at `list`, which holds its sentinel node.
pub(crate) fn list_construct(list: u32) {
    let sentinel = unsafe { OPERATOR_NEW.original()(ITEM_NODE_SIZE) } as u32;
    save_to_memory(sentinel, [sentinel, sentinel]);
    save_to_memory(list, sentinel);
}

/// Unlinks and frees the nodes from `first` up to `last`.
fn list_erase(mut first: u32, last: u32) {
    while first != last {
        let [next, previous]: [u32; 2] = get_from_memory(first);
        save_to_memory(previous, next);
        save_to_memory(next + 4, previous);
        release_item(first + ITEM_NODE_ITEM);
        unsafe { OPERATOR_DELETE.original()(first) };
        first = next;
    }
}

/// Destroys the list in the list object at `list`: its items, nodes and sentinel.
pub(crate) fn list_destroy(list: u32) {
    let sentinel: u32 = get_from_memory(list);
    list_erase(get_from_memory(sentinel), sentinel);
    unsafe { OPERATOR_DELETE.original()(sentinel) };
}

/// `list<ZTShowScriptItem>::operator=`: assigns the items of the list at `source` over those of the list at
/// `destination`, then inserts the items left over or erases the nodes left over.
pub(crate) fn list_assign(destination: u32, source: u32) {
    if destination == source {
        return;
    }
    let end: u32 = get_from_memory(destination);
    let source_end: u32 = get_from_memory(source);
    let mut node: u32 = get_from_memory(end);
    let mut from: u32 = get_from_memory(source_end);
    while node != end && from != source_end {
        assign_item(node + ITEM_NODE_ITEM, from + ITEM_NODE_ITEM);
        node = get_from_memory(node);
        from = get_from_memory(from);
    }
    if from == source_end {
        list_erase(node, end);
        return;
    }
    while from != source_end {
        list_insert_item(end, from + ITEM_NODE_ITEM);
        from = get_from_memory(from);
    }
}

/// A unit type's trick list.
const UNIT_TYPE_TRICKS: u32 = 0x1ac;
const UNIT_TYPE_CAST_RVA: u32 = 0x0023_86b0;
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const WORLD_VT_GET_TYPE: u32 = 0xc;
const WORLD_VT_GET_TYPES: u32 = 0x14;
const TYPE_VT_GET_CLASS: u32 = 0x14;
const TYPE_VT_IS_CAST_CLASS: u32 = 0x1c;
/// The type fields `getTypes` matches the type and subtype names by.
const TYPE_SUBTYPE_NAME: u32 = 0x98;
const TYPE_TYPE_NAME: u32 = 0x10;

/// `ZTUnitType::getTrickList` (`0x0046e647`): copies the type's trick list into the list at `out`.
pub(crate) fn unit_type_trick_list(unit_type: u32, out: u32) {
    list_assign(out, unit_type + UNIT_TYPE_TRICKS);
}

fn is_unit_type(entity_type: u32) -> bool {
    let is_cast_class: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_IS_CAST_CLASS) };
    low_byte_bool(unsafe { is_cast_class(entity_type, get_module_base("zoo.exe") as u32 + UNIT_TYPE_CAST_RVA) })
}

/// `ZTShowScriptMgr::getShowScriptItems` (`0x00475505`): copies into the list at `out` the tricks of the first type
/// matching the unit type `type_id`'s class, type and subtype.
pub(crate) fn show_script_items(out: u32, type_id: u32) {
    let world: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA);
    let get_type: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(world, WORLD_VT_GET_TYPE) };
    let entity_type = unsafe { get_type(world, type_id) };
    if entity_type == 0 || !is_unit_type(entity_type) {
        return;
    }
    let mut types = [0u32; 3];
    let get_class: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { virtual_method(entity_type, TYPE_VT_GET_CLASS) };
    let get_types: unsafe extern "thiscall" fn(u32, *mut u32, u32, u32, u32) = unsafe { virtual_method(world, WORLD_VT_GET_TYPES) };
    let class = unsafe { get_class(entity_type) };
    unsafe { get_types(world, types.as_mut_ptr(), class, entity_type + TYPE_SUBTYPE_NAME, entity_type + TYPE_TYPE_NAME) };
    let [begin, end, capacity] = types;
    if (end.wrapping_sub(begin) >> 2) >= 1 {
        let first: u32 = get_from_memory(begin);
        if first != 0 && is_unit_type(first) {
            unit_type_trick_list(first, out);
        }
    }
    if begin != 0 {
        crate::vanilla_pool::free(begin, capacity.wrapping_sub(begin) & !3);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShowScriptItem {
    pub(crate) default_available: bool,
    pub(crate) visible: bool,
    pub(crate) id: u16,
    pub(crate) species_type_id: u32,
    pub(crate) trick_type: u32,
    pub(crate) name: String,
    pub(crate) anim: String,
    pub(crate) keeper_pre_trick: String,
    pub(crate) keeper_post_trick: String,
    pub(crate) building: u32,
    pub(crate) complexity: u32,
    pub(crate) return_to_keeper: bool,
    pub(crate) satisfaction: u32,
    pub(crate) satisfaction_delta: u32,
    pub(crate) current_satisfaction: u32,
    pub(crate) minimum_depth: u32,
    pub(crate) normal_help_id: u32,
    pub(crate) grayed_help_id: u32,
    pub(crate) normal_icon: String,
    pub(crate) grayed_icon: String,
}

impl Default for ShowScriptItem {
    fn default() -> Self {
        ShowScriptItem {
            default_available: false,
            visible: true,
            id: 0,
            species_type_id: 0,
            trick_type: 0xffff_ffff,
            name: String::new(),
            anim: String::new(),
            keeper_pre_trick: String::new(),
            keeper_post_trick: String::new(),
            building: 0,
            complexity: 1,
            return_to_keeper: false,
            satisfaction: 1,
            satisfaction_delta: 1,
            current_satisfaction: 1,
            minimum_depth: 1,
            normal_help_id: 0,
            grayed_help_id: 0,
            normal_icon: String::new(),
            grayed_icon: String::new(),
        }
    }
}

#[repr(C)]
pub struct ZTShowScriptItemRaw {
    pub(crate) _vtable: u32,
    pub(crate) default_available: u8,
    pub(crate) visible: u8,
    pub(crate) id: u16,
    pub(crate) species_type_id: u32,
    pub(crate) trick_type: u32,
    pub(crate) name: ZTBufferString,
    pub(crate) anim: ZTBufferString,
    pub(crate) keeper_pre_trick: ZTBufferString,
    pub(crate) keeper_post_trick: ZTBufferString,
    pub(crate) building: u32,
    pub(crate) complexity: u32,
    pub(crate) return_to_keeper: u8,
    pub(crate) _pad: [u8; 3],
    pub(crate) satisfaction: u32,
    pub(crate) satisfaction_delta: u32,
    pub(crate) current_satisfaction: u32,
    pub(crate) minimum_depth: u32,
    pub(crate) normal_help_id: u32,
    pub(crate) grayed_help_id: u32,
    pub(crate) normal_icon: ZTBufferString,
    pub(crate) grayed_icon: ZTBufferString,
}

const _: () = assert!(std::mem::size_of::<ZTShowScriptItemRaw>() == 0x7c);

/// Offsets of a `ZTShowScriptItem`'s fields, from [`ZTShowScriptItemRaw`].
pub(crate) mod item_offsets {
    use super::ZTShowScriptItemRaw;
    use std::mem::offset_of;

    pub const DEFAULT_AVAILABLE: u32 = offset_of!(ZTShowScriptItemRaw, default_available) as u32;
    pub const VISIBLE: u32 = offset_of!(ZTShowScriptItemRaw, visible) as u32;
    pub const ID: u32 = offset_of!(ZTShowScriptItemRaw, id) as u32;
    pub const SPECIES_TYPE_ID: u32 = offset_of!(ZTShowScriptItemRaw, species_type_id) as u32;
    pub const TRICK_TYPE: u32 = offset_of!(ZTShowScriptItemRaw, trick_type) as u32;
    pub const NAME: u32 = offset_of!(ZTShowScriptItemRaw, name) as u32;
    pub const ANIM: u32 = offset_of!(ZTShowScriptItemRaw, anim) as u32;
    pub const KEEPER_PRE_TRICK: u32 = offset_of!(ZTShowScriptItemRaw, keeper_pre_trick) as u32;
    pub const KEEPER_POST_TRICK: u32 = offset_of!(ZTShowScriptItemRaw, keeper_post_trick) as u32;
    pub const BUILDING: u32 = offset_of!(ZTShowScriptItemRaw, building) as u32;
    pub const COMPLEXITY: u32 = offset_of!(ZTShowScriptItemRaw, complexity) as u32;
    pub const RETURN_TO_KEEPER: u32 = offset_of!(ZTShowScriptItemRaw, return_to_keeper) as u32;
    pub const SATISFACTION: u32 = offset_of!(ZTShowScriptItemRaw, satisfaction) as u32;
    pub const SATISFACTION_DELTA: u32 = offset_of!(ZTShowScriptItemRaw, satisfaction_delta) as u32;
    pub const CURRENT_SATISFACTION: u32 = offset_of!(ZTShowScriptItemRaw, current_satisfaction) as u32;
    pub const MINIMUM_DEPTH: u32 = offset_of!(ZTShowScriptItemRaw, minimum_depth) as u32;
    pub const NORMAL_HELP_ID: u32 = offset_of!(ZTShowScriptItemRaw, normal_help_id) as u32;
    pub const GRAYED_HELP_ID: u32 = offset_of!(ZTShowScriptItemRaw, grayed_help_id) as u32;
    pub const NORMAL_ICON: u32 = offset_of!(ZTShowScriptItemRaw, normal_icon) as u32;
    pub const GRAYED_ICON: u32 = offset_of!(ZTShowScriptItemRaw, grayed_icon) as u32;
}

const _: () = {
    assert!(item_offsets::DEFAULT_AVAILABLE == 0x4);
    assert!(item_offsets::VISIBLE == 0x5);
    assert!(item_offsets::ID == 0x6);
    assert!(item_offsets::SPECIES_TYPE_ID == 0x8);
    assert!(item_offsets::TRICK_TYPE == 0xc);
    assert!(item_offsets::NAME == 0x10);
    assert!(item_offsets::ANIM == 0x1c);
    assert!(item_offsets::KEEPER_PRE_TRICK == 0x28);
    assert!(item_offsets::KEEPER_POST_TRICK == 0x34);
    assert!(item_offsets::BUILDING == 0x40);
    assert!(item_offsets::COMPLEXITY == 0x44);
    assert!(item_offsets::RETURN_TO_KEEPER == 0x48);
    assert!(item_offsets::SATISFACTION == 0x4c);
    assert!(item_offsets::SATISFACTION_DELTA == 0x50);
    assert!(item_offsets::CURRENT_SATISFACTION == 0x54);
    assert!(item_offsets::MINIMUM_DEPTH == 0x58);
    assert!(item_offsets::NORMAL_HELP_ID == 0x5c);
    assert!(item_offsets::GRAYED_HELP_ID == 0x60);
    assert!(item_offsets::NORMAL_ICON == 0x64);
    assert!(item_offsets::GRAYED_ICON == 0x70);
};

impl ZTShowScriptItemRaw {
    pub(crate) fn to_owned_item(&self) -> ShowScriptItem {
        ShowScriptItem {
            default_available: self.default_available != 0,
            visible: self.visible != 0,
            id: self.id,
            species_type_id: self.species_type_id,
            trick_type: self.trick_type,
            name: self.name.copy_to_string(),
            anim: self.anim.copy_to_string(),
            keeper_pre_trick: self.keeper_pre_trick.copy_to_string(),
            keeper_post_trick: self.keeper_post_trick.copy_to_string(),
            building: self.building,
            complexity: self.complexity,
            return_to_keeper: self.return_to_keeper != 0,
            satisfaction: self.satisfaction,
            satisfaction_delta: self.satisfaction_delta,
            current_satisfaction: self.current_satisfaction,
            minimum_depth: self.minimum_depth,
            normal_help_id: self.normal_help_id,
            grayed_help_id: self.grayed_help_id,
            normal_icon: self.normal_icon.copy_to_string(),
            grayed_icon: self.grayed_icon.copy_to_string(),
        }
    }

    pub(crate) fn from_owned(item: &ShowScriptItem) -> Self {
        let empty = ZTBufferString::from_raw_parts(0, 0, 0);
        ZTShowScriptItemRaw {
            _vtable: 0,
            default_available: item.default_available as u8,
            visible: item.visible as u8,
            id: item.id,
            species_type_id: item.species_type_id,
            trick_type: item.trick_type,
            name: empty.clone(),
            anim: empty.clone(),
            keeper_pre_trick: empty.clone(),
            keeper_post_trick: empty.clone(),
            building: item.building,
            complexity: item.complexity,
            return_to_keeper: item.return_to_keeper as u8,
            _pad: [0; 3],
            satisfaction: item.satisfaction,
            satisfaction_delta: item.satisfaction_delta,
            current_satisfaction: item.current_satisfaction,
            minimum_depth: item.minimum_depth,
            normal_help_id: item.normal_help_id,
            grayed_help_id: item.grayed_help_id,
            normal_icon: empty.clone(),
            grayed_icon: empty,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ItemSnapshot {
    pub id: u16,
    /// The item's `+0xc` field (the trick kind vanilla compares against `0`/`1`/`3`), not its `+8` unit-type id.
    pub trick_type: u32,
    pub satisfaction: u32,
    pub current_satisfaction: u32,
}

pub(crate) const ITEM_BUFFER_POOL_SIZE: usize = 4;

/// Backing bytes for the six string fields of one pooled [`ZTShowScriptItemRaw`]. Vanilla callers of
/// `getItem`/`getItemByTrickID` read the strings out of the returned item (e.g. `ZTAnimal::doBehaviorTrick`
/// builds the trick's behaviour-script call from the `name` at `+0x10`) but never free them, so they stay
/// Rust-owned and are replaced the next time the slot is written.
type ItemStringStorage = [Vec<u8>; 6];

fn point_at_bytes(string: &mut ZTBufferString, bytes: &[u8], storage: &mut Vec<u8>) {
    storage.clear();
    storage.extend_from_slice(bytes);
    storage.push(0);
    let start = storage.as_ptr() as u32;
    *string = ZTBufferString::from_raw_parts(start, start + bytes.len() as u32, start + storage.len() as u32);
}

pub(crate) struct ItemBufferPool {
    slots: RefCell<Vec<(*mut ZTShowScriptItemRaw, ItemStringStorage)>>,
    cursor: Cell<usize>,
}

impl ItemBufferPool {
    pub(crate) const fn new() -> Self {
        ItemBufferPool { slots: RefCell::new(Vec::new()), cursor: Cell::new(0) }
    }

    pub(crate) fn write(&self, item: &ShowScriptItem) -> u32 {
        let mut slots = self.slots.borrow_mut();
        if slots.is_empty() {
            slots.extend((0..ITEM_BUFFER_POOL_SIZE).map(|_| {
                (Box::leak(Box::new(ZTShowScriptItemRaw::from_owned(item))) as *mut ZTShowScriptItemRaw, Default::default())
            }));
        }
        let i = self.cursor.get();
        self.cursor.set((i + 1) % ITEM_BUFFER_POOL_SIZE);
        let (raw_ptr, storage) = &mut slots[i];
        let raw = unsafe { &mut **raw_ptr };
        *raw = ZTShowScriptItemRaw::from_owned(item);
        point_at_bytes(&mut raw.name, item.name.as_bytes(), &mut storage[0]);
        point_at_bytes(&mut raw.anim, item.anim.as_bytes(), &mut storage[1]);
        point_at_bytes(&mut raw.keeper_pre_trick, item.keeper_pre_trick.as_bytes(), &mut storage[2]);
        point_at_bytes(&mut raw.keeper_post_trick, item.keeper_post_trick.as_bytes(), &mut storage[3]);
        point_at_bytes(&mut raw.normal_icon, item.normal_icon.as_bytes(), &mut storage[4]);
        point_at_bytes(&mut raw.grayed_icon, item.grayed_icon.as_bytes(), &mut storage[5]);
        *raw_ptr as u32
    }
}

thread_local! {
    pub(crate) static GET_ITEM_POOL: ItemBufferPool = const { ItemBufferPool::new() };
    pub(crate) static GET_ITEM_BY_TRICK_ID_POOL: ItemBufferPool = const { ItemBufferPool::new() };
}
