//! Typed values of the entity-type fields that are not plain numbers, strings or flags, for `#[field_value(..)]` and,
//! for those that can be replaced without breaking what else reads them, `#[field_set(..)]`. Text is left in the game's
//! encoding.

use field_accessor_as_string_trait::{FieldValue, FromFieldValue, ToFieldValue};
use glam::i32::IVec3;

use super::base::{MsvcTree, MsvcVec3, MsvcVecBool};
use super::scenery::ZTBuildingSlotType;
use crate::util::{get_from_memory, save_to_memory, ZTBufferString};
use crate::vanilla_rbtree::{rb_int_map_insert, rb_tree_clear, walk_nodes};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::vanilla_vector::VanillaVector;

/// Size of a `std::string` or `vector` header, and so of an element of a vector of them.
const HEADER_STRIDE: u32 = 12;
/// `{i32, i32, std::string}`.
const RECORD_STRIDE: u32 = 0x14;
const NODE_KEY: u32 = 0x10;
const NODE_VALUE: u32 = 0x14;

impl ToFieldValue for ZTBufferString {
    fn to_field_value(&self) -> FieldValue {
        FieldValue::Text(self.bytes())
    }
}

/// The addresses of the elements of the vector at `{begin, end}`.
fn elements(begin: u32, end: u32, stride: u32) -> impl Iterator<Item = u32> {
    let count = if begin == 0 { 0 } else { end.saturating_sub(begin) / stride };
    (0..count).map(move |index| begin + index * stride)
}

fn list(begin: u32, end: u32, stride: u32, value: impl Fn(u32) -> FieldValue) -> FieldValue {
    FieldValue::List(elements(begin, end, stride).map(value).collect())
}

/// The list of the vector header at `address`.
fn list_at(address: u32, stride: u32, value: impl Fn(u32) -> FieldValue) -> FieldValue {
    list(get_from_memory(address), get_from_memory(address + 4), stride, value)
}

fn integer(address: u32) -> FieldValue {
    FieldValue::Integer(get_from_memory::<i32>(address).into())
}

/// The string a `char*` points at, `nil` for a null one.
fn text_at(pointer: u32) -> FieldValue {
    if pointer == 0 {
        FieldValue::Nil
    } else {
        FieldValue::Text(c_string_bytes(pointer))
    }
}

fn point([x, y, z]: [i32; 3]) -> FieldValue {
    FieldValue::Record(vec![("x", x.to_field_value()), ("y", y.to_field_value()), ("z", z.to_field_value())])
}

pub(super) fn ivec3(value: &IVec3) -> FieldValue {
    point(value.to_array())
}

pub(super) fn c_string(pointer: &u32) -> FieldValue {
    text_at(*pointer)
}

/// `vector<int>`.
pub(super) fn ints(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, 4, integer)
}

/// `vector<char*>`.
pub(super) fn strings(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, 4, |element| text_at(get_from_memory(element)))
}

/// A pointer to a `vector<char*>` owned by a config file.
pub(super) fn string_list_pointer(pointer: &u32) -> FieldValue {
    if *pointer == 0 {
        return FieldValue::List(Vec::new());
    }
    list_at(*pointer, 4, |element| text_at(get_from_memory(element)))
}

/// A `vector<char>` used as a NUL-terminated string.
pub(super) fn char_vector(vector: &MsvcVec3) -> FieldValue {
    text_at(vector.begin)
}

/// `vector<u8>`.
pub(super) fn bytes(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, 1, |element| get_from_memory::<u8>(element).to_field_value())
}

/// `vector<vector<int>>`.
pub(super) fn int_lists(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, HEADER_STRIDE, |element| list_at(element, 4, integer))
}

/// `vector<vector<byte[3]>>` of colours.
pub(super) fn color_lists(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, HEADER_STRIDE, |element| {
        list_at(element, 3, |color| {
            let [r, g, b] = get_from_memory::<[u8; 3]>(color);
            FieldValue::Record(vec![("r", r.to_field_value()), ("g", g.to_field_value()), ("b", b.to_field_value())])
        })
    })
}

/// `vector<{i32, i32, std::string}>`, such as the behaviour names with their two numbers.
pub(super) fn records(vector: &MsvcVec3) -> FieldValue {
    list(vector.begin, vector.end, RECORD_STRIDE, |element| {
        FieldValue::Record(vec![("first", integer(element)), ("second", integer(element + 4)), ("name", FieldValue::Text(object_bytes(element + 8)))])
    })
}

/// `vector<bool>`.
pub(super) fn bools(vector: &MsvcVecBool) -> FieldValue {
    let MsvcVecBool { start_word, start_bit, finish_word, finish_bit, .. } = *vector;
    if start_word == 0 {
        return FieldValue::List(Vec::new());
    }
    let bits = (finish_word.saturating_sub(start_word) / 4) * 32 + finish_bit;
    let values = (start_bit..bits).map(|bit| FieldValue::Bool(get_from_memory::<u32>(start_word + bit / 32 * 4) & (1 << (bit % 32)) != 0));
    FieldValue::List(values.collect())
}

fn map(head: u32, entry: impl Fn(u32) -> (FieldValue, FieldValue)) -> FieldValue {
    if head == 0 {
        return FieldValue::Map(Vec::new());
    }
    FieldValue::Map(walk_nodes(head).map(entry).collect())
}

/// `map<int, int>`: a `BFCategory`.
pub(super) fn int_map(tree: &MsvcTree) -> FieldValue {
    map(tree.head, |node| (integer(node + NODE_KEY), integer(node + NODE_VALUE)))
}

/// Size of a `map<int, int>` node.
const INT_MAP_NODE_SIZE: u32 = 0x18;

fn integers(value: &FieldValue) -> Result<Vec<u32>, String> {
    match value {
        FieldValue::List(values) => values.iter().map(|value| Ok(i32::from_field_value(value)? as u32)).collect(),
        _ => Err("expected a list of whole numbers".to_string()),
    }
}

/// Replaces a `vector<int>` of any length, in the game's own pool.
pub(super) fn set_ints(vector: *mut MsvcVec3, value: &FieldValue) -> Result<(), String> {
    let words = integers(value)?;
    let words_begin = words.as_ptr() as u32;
    crate::vanilla_vector::assign_words(vector as u32, words_begin, words_begin + words.len() as u32 * 4);
    Ok(())
}

/// [`set_ints`] for a list that is indexed by something else, so its length has to stay.
pub(super) fn set_ints_in_place(vector: *mut MsvcVec3, value: &FieldValue) -> Result<(), String> {
    let (begin, end): (u32, u32) = (get_from_memory(vector as u32), get_from_memory(vector as u32 + 4));
    let length = elements(begin, end, 4).count();
    if integers(value)?.len() != length {
        return Err(format!("expected a list of {length} whole numbers"));
    }
    set_ints(vector, value)
}

/// Sets the flags of a `vector<bool>`, one for each it has.
pub(super) fn set_bools(vector: *mut MsvcVecBool, value: &FieldValue) -> Result<(), String> {
    let MsvcVecBool { start_word, start_bit, finish_word, finish_bit, .. } = get_from_memory(vector as u32);
    let bits = if start_word == 0 { 0 } else { (finish_word.saturating_sub(start_word) / 4) * 32 + finish_bit };
    let length = bits.saturating_sub(start_bit);
    let FieldValue::List(values) = value else { return Err(format!("expected a list of {length} booleans")) };
    if values.len() != length as usize {
        return Err(format!("expected a list of {length} booleans"));
    }
    let flags = values.iter().map(bool::from_field_value).collect::<Result<Vec<_>, _>>()?;
    for (bit, flag) in (start_bit..bits).zip(flags) {
        let address = start_word + bit / 32 * 4;
        let word: u32 = get_from_memory(address);
        let mask = 1 << (bit % 32);
        save_to_memory(address, if flag { word | mask } else { word & !mask });
    }
    Ok(())
}

/// The entries of a map with whole-number keys and values; an empty list is an empty map, as a script cannot tell them
/// apart.
fn integer_entries(value: &FieldValue) -> Result<Vec<(i32, i32)>, String> {
    match value {
        FieldValue::Map(entries) => entries.iter().map(|(key, value)| Ok((i32::from_field_value(key)?, i32::from_field_value(value)?))).collect(),
        // A table with keys `1..=n` reads as a list.
        FieldValue::List(values) => (1..).zip(values).map(|(key, value)| Ok((key, i32::from_field_value(value)?))).collect(),
        _ => Err("expected a table of whole numbers by whole number".to_string()),
    }
}

/// Replaces the entries of a `map<int, int>`, in the game's own pool.
pub(super) fn set_int_map(tree: *mut MsvcTree, value: &FieldValue) -> Result<(), String> {
    let entries = integer_entries(value)?;
    let container = tree as u32;
    if get_from_memory::<u32>(container) == 0 {
        return Err("the type has no such map".to_string());
    }
    rb_tree_clear(container, INT_MAP_NODE_SIZE);
    for (key, value) in entries {
        rb_int_map_insert(container, key, value as u32);
    }
    Ok(())
}

/// `map<int, int>` by its head node.
pub(super) fn int_map_head(head: &u32) -> FieldValue {
    int_map(&MsvcTree { head: *head, size: 0, compare: 0, _pad: [0; 3] })
}

/// `map<const char*, const char*>`.
pub(super) fn string_map(tree: &MsvcTree) -> FieldValue {
    map(tree.head, |node| (text_at(get_from_memory(node + NODE_KEY)), text_at(get_from_memory(node + NODE_VALUE))))
}

/// The keys of a `map<const char*, ..>`.
pub(super) fn string_keys(tree: &MsvcTree) -> FieldValue {
    if tree.head == 0 {
        return FieldValue::List(Vec::new());
    }
    FieldValue::List(walk_nodes(tree.head).map(|node| text_at(get_from_memory(node + NODE_KEY))).collect())
}

/// The nodes of the list with sentinel `head`.
fn list_nodes(head: u32) -> impl Iterator<Item = u32> {
    let mut node = if head == 0 { 0 } else { get_from_memory::<u32>(head) };
    std::iter::from_fn(move || {
        if node == head {
            return None;
        }
        let current = node;
        node = get_from_memory(current);
        Some(current)
    })
}

/// The ids of a unit type's tricks.
pub(super) fn trick_ids(head: &u32) -> FieldValue {
    const ID: u32 = 0xe;
    FieldValue::List(list_nodes(*head).map(|node| get_from_memory::<u16>(node + ID).to_field_value()).collect())
}

/// A building type's upgrades, by the sentinel of their list.
pub(super) fn upgrades(head: &u32) -> FieldValue {
    let upgrade = |node: u32| {
        let element = node + 8;
        FieldValue::Record(vec![("upkeep", integer(element + 0x10)), ("adult_change", integer(element + 0x14)), ("child_change", integer(element + 0x18))])
    };
    FieldValue::List(list_nodes(*head).map(upgrade).collect())
}

/// The 0x14-byte block of a user type's own strings, `nil` for other types.
pub(super) fn user_data(pointer: &u32) -> FieldValue {
    if *pointer == 0 {
        return FieldValue::Nil;
    }
    let [thoughts, name, long_help, the_string, general_info_file_name] = get_from_memory::<[u32; 5]>(*pointer);
    FieldValue::Record(vec![
        ("used_thoughts", string_list_pointer(&thoughts)),
        ("name", text_at(name)),
        ("long_help", text_at(long_help)),
        ("the_string", text_at(the_string)),
        ("general_info_file_name", text_at(general_info_file_name)),
    ])
}

pub(super) fn slots(slots: &VanillaVector<ZTBuildingSlotType>) -> FieldValue {
    let positions = |[begin, end, _]: [u32; 3]| list(begin, end, 12, |element| point(get_from_memory(element)));
    let ids = |[begin, end, _]: [u32; 3]| list(begin, end, 4, integer);
    let slot = |slot: &ZTBuildingSlotType| {
        FieldValue::Record(vec![
            ("position", point(slot.position)),
            ("entrances", positions(slot.entrances)),
            ("user_type_ids", ids(slot.user_type_ids)),
            ("exit_position", point(slot.exit_position)),
            ("capacity", slot.capacity.to_field_value()),
            ("facing", slot.facing.to_field_value()),
            ("birth_user_type_id", slot.birth_user_type_id.to_field_value()),
            ("filter", text_at(slot.filter)),
            ("has_draw_slots", (slot.has_draw_slots != 0).to_field_value()),
            ("is_return_slot", (slot.is_return_slot != 0).to_field_value()),
            ("entrance_on_water", (slot.entrance_on_water != 0).to_field_value()),
            ("entrance_on_land", (slot.entrance_on_land != 0).to_field_value()),
            ("exit_on_water", (slot.exit_on_water != 0).to_field_value()),
            ("exit_on_land", (slot.exit_on_land != 0).to_field_value()),
            ("draw_positions", positions(slot.draw_positions)),
            ("draw_orders", FieldValue::List(slot.draw_orders.iter().map(|&order| ids(order)).collect())),
        ])
    };
    FieldValue::List(slots.as_slice().iter().map(slot).collect())
}
