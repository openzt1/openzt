//! `BFConfigFile` is the vanilla base class for anything that loads itself from a `.cfg`-style INI
//! block via `getInt`/`getFloat`/`getString`/`getStringList` (e.g. `ZTResearchProgram`,
//! `ZTResearchCategory`, `ZTResearchBranch` - see `resources/decompiles/BFConfigFile_*` and
//! `resources/decompiles/ZTResearch*_load*`). Those classes inherit it directly (`this` gets cast
//! straight to `BFConfigFile*` when calling its methods), so it occupies their first `0xc` bytes.
//! [`BFConfigFile`] itself models only that raw layout - callers that already have a live vanilla
//! object just need to know these bytes aren't theirs to interpret.
//!
//! [`ini_compat`] is the other half: a real reimplementation of `BFConfigFile`'s *parsing* behavior,
//! built on the existing generic `openzt-configparser` `Ini` parser rather than a bespoke port of
//! `BFConfigFile`'s own tree-based engine. It exists so a caller that only ever opens a `.cfg`
//! resource, reads a handful of keys out of it, and throws it away (no other code shares that
//! particular `BFConfigFile` instance) can do the whole thing in Rust - loading through
//! `resource_manager::lazyresourcemap::get_file` instead of a real vanilla `attempt`/`getInt`/
//! `release` call sequence - which also retires the "hand the ctor's tree-root node back to vanilla's
//! shared small-object freelist" dance that pattern otherwise requires (see `ztshowmgr.rs`'s
//! `init_show_params` and `ambients.rs`'s `Ambients::construct` for the pre-existing shape of that
//! dance). First used by `ztresearch.rs`'s `research_config_reimplementation` module for the whole
//! `ZTResearchBranch`/`Category`/`Program` tree; extracted here once `ztshowmgr.rs`/`ambients.rs`
//! needed the identical semantics-matching helpers.
//!
//! This is **not** a drop-in replacement for every `BFConfigFile` use: it only applies where nothing
//! else needs the *object* to keep existing afterward (a config-backed struct another, still-un-ported
//! vanilla caller reads by raw offset must stay real vanilla memory - CLAUDE.md's style-1 constraint -
//! regardless of how the parsing step itself is done).

//!
//! The lookups over a live vanilla config (`getString`, `getStringList`, `getStringListPtr`, `getInt`, `getIntList`,
//! `getFloat`, `getFloatList`, `getKeys`, `getBlocks` and the map search they share) are ported below. A config is a `map<const char*, map<const char*, vector<const char*>>>`: the section map
//! is the object's first word, a section node holds its key map at `+0x14`, and a key node holds its value vector there.
//!
//! The section map's teardown is ported too: its destructor (`0x004ab2f7`), `clear` (`0x00401e85`) and the subtree erase
//! (`0x0040a959`, with the outlined half `0x0040d74d`), over the section node's `pair<name, key map>` destructor
//! (`0x0040a970`), the key map's destructor (`0x005fe6a2`), subtree erase (`0x0040a944`), node release (`0x0040d83c`,
//! `0x0040a5e5`) and value destructor (`0x0040aa2f`). Every node of both maps, heads included, is [`TREE_NODE_SIZE`]
//! bytes of vanilla's pool. The strings belong to vanilla's reference-counted string table: `release` (`0x0040a5bc`)
//! drops them through `delString` (`0x0040a6ad`) before emptying the map.
//!
//! Building a config is ported as well: `parse` (`0x0040ade7`), `addBlock` (`0x0040b540`), `addKeyVal` (`0x0040af4f`),
//! the string table's `addString` (`0x0040ae55`) and the destructor (`0x004ab152`). Every name, key and value is a
//! reference held on the table's one copy of that string.
//!
//! So are the four constructors (`0x004b4516`, `0x004d56f9`, `0x0058e133`, `0x005fed91`), both forms of `attempt`
//! (`0x00409ac0`, `0x0040aeda`) and `acquire(path)` (`0x004aaf2d`), which load through `BFResource`.

use std::{ffi::c_void, fmt};

use openzt_configparser::ini::Ini;
use openzt_detour::{
    generated::{
        ai_cls_0x404fd6::TREE_CLEAR_0X401E85,
        bfconfigfile::{
            ACQUIRE, ADD_BLOCK, ADD_KEY_VAL, ATTEMPT_0, ATTEMPT_1, CONSTRUCTOR_0, CONSTRUCTOR_1, CONSTRUCTOR_2, CONSTRUCTOR_3, DESTRUCTOR, GET_BLOCKS, GET_FLOAT,
            GET_FLOAT_LIST, GET_INT, GET_INT_LIST, GET_KEYS, GET_STRING, GET_STRING_LIST, GET_STRING_LIST_PTR, PARSE, RELEASE,
        },
        bfconfigstringtable::{ADD_STRING, DEL_STRING},
        msvc_std_tree32::ERASE_SUBTREE_0X40A959,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    encoding_utils::decode_game_text,
    resource_manager::{
        lazyresourcemap::get_file,
        resource_attempt,
        vanilla_lookup::set_handle,
    },
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{
        rb_c_string_map_find_or_insert_with, rb_find_c_string, rb_string_map_erase_node, rb_string_map_find, rb_string_map_find_or_insert, rb_tree_new, walk_nodes,
    },
    vanilla_string::{self, VanillaString},
    vanilla_vector,
};

/// `searchConfigMethod(out, key)` (`0x00401eb1`): `key` points at the key's `char*`. It answers `out` in `EAX`, which
/// every vanilla caller reads and the `void` `generated.rs` entry does not say.
pub(crate) const SEARCH_CONFIG_METHOD_WITH_RESULT: FunctionDef<unsafe extern "thiscall" fn(*const u32, *mut u32, *const u32) -> *mut u32> =
    FunctionDef::new(0x0040_1eb1);

/// The destructor of a config's section map (`0x004ab2f7`), which has no `generated.rs` entry.
pub(crate) const SECTION_MAP_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x004a_b2f7);

/// A tree node's key (`const char*`) and value.
const NODE_KEY: u32 = 0x10;
const NODE_VALUE: u32 = 0x14;
const NODE_PARENT: u32 = 0x4;
const NODE_LEFT: u32 = 0x8;
const NODE_RIGHT: u32 = 0xc;
/// A tree object's size word, after its head pointer.
const TREE_SIZE: u32 = 0x4;
/// The size of every node of the section map and of a key map.
pub(crate) const TREE_NODE_SIZE: u32 = 0x20;
/// The byte after a config's section map, the map's comparator.
const COMPARATOR: u32 = 0x8;

/// The path `attempt` is loading, `0` outside a load (`DAT_006380e8`).
const LOADING_PATH_RVA: u32 = 0x0063_80e8 - 0x40_0000;
/// A loaded resource's data pointer and size.
const RESOURCE_DATA: u32 = 0xc;
const RESOURCE_SIZE: u32 = 0x10;

/// `searchConfigMethod`: writes to `out` the node of the C-string-keyed map at `map` that holds the key `*key_slot`, or
/// the head node (`end()`), and returns `out`.
pub(crate) fn search(map: u32, out: u32, key_slot: u32) -> u32 {
    let node = rb_find_c_string(map, get_from_memory(key_slot)).unwrap_or_else(|| get_from_memory(map));
    save_to_memory(out, node);
    out
}

/// The address of the map of keys of `section` in the config at `config`.
fn section_keys(config: u32, section: u32) -> Option<u32> {
    rb_find_c_string(config, section).map(|node| node + NODE_VALUE)
}

/// `BFConfigFile::getStringListPtr`: the address of the config's own `vector<const char*>` for `key` in `section`, or `0`.
pub(crate) fn get_string_list_ptr(config: u32, section: u32, key: u32) -> u32 {
    section_keys(config, section).and_then(|keys| rb_find_c_string(keys, key)).map_or(0, |node| node + NODE_VALUE)
}

/// The values of `key` in `section`, empty when the key is absent.
fn value_list(config: u32, section: u32, key: u32) -> Vec<u32> {
    let list = get_string_list_ptr(config, section, key);
    if list == 0 {
        return Vec::new();
    }
    let (begin, end): (u32, u32) = (get_from_memory(list), get_from_memory(list + 4));
    (begin..end).step_by(4).map(get_from_memory).collect()
}

fn first_value(config: u32, section: u32, key: u32) -> Option<u32> {
    let list = get_string_list_ptr(config, section, key);
    if list == 0 {
        return None;
    }
    let (begin, end): (u32, u32) = (get_from_memory(list), get_from_memory(list + 4));
    (begin != end).then(|| get_from_memory(begin))
}

/// The text of the value string at `string`. The number conversions only look at ASCII bytes.
fn value_text(string: u32) -> String {
    String::from_utf8_lossy(&vanilla_string::c_string_bytes(string)).into_owned()
}

/// `BFConfigFile::getString`: stores the first value of `key` at `out`. Leaves `out` alone and answers `false` when the
/// key is absent or has no value.
pub(crate) fn get_string(config: u32, section: u32, key: u32, out: u32) -> bool {
    let Some(value) = first_value(config, section, key) else {
        return false;
    };
    save_to_memory(out, value);
    true
}

/// `BFConfigFile::getInt` (`0x00409c14`): converts the first value of `key` into the int at `out`. Answers `true`
/// whenever there is a value, though a `0x` value with no hex digits leaves `out` alone.
pub(crate) fn get_int(config: u32, section: u32, key: u32, out: u32) -> bool {
    let Some(value) = first_value(config, section, key).filter(|&value| value != 0) else {
        return false;
    };
    if let Some(number) = ini_compat::vanilla_int(&value_text(value)) {
        save_to_memory(out, number);
    }
    true
}

/// `BFConfigFile::getFloat` (`0x004b37c3`): converts the first value of `key` into the float at `out`.
pub(crate) fn get_float(config: u32, section: u32, key: u32, out: u32) -> bool {
    let Some(value) = first_value(config, section, key).filter(|&value| value != 0) else {
        return false;
    };
    save_to_memory(out, ini_compat::c_atof(&value_text(value)) as f32);
    true
}

/// Constructs at `out` an exact-size vector of `words`; an empty one holds no buffer.
fn construct_vector(out: u32, words: &[u32]) {
    save_to_memory(out, [0u32; 3]);
    if !words.is_empty() {
        vanilla_vector::construct_words(out, words);
    }
}

/// `BFConfigFile::getStringList`: constructs at `out` a copy of the values of `key` in `section`, empty when the key is
/// absent. Returns `out`.
pub(crate) fn get_string_list(config: u32, out: u32, section: u32, key: u32) -> u32 {
    construct_vector(out, &value_list(config, section, key));
    out
}

/// `BFConfigFile::getIntList` (`0x004aabb8`): constructs at `out` a `vector<int>` with one element per value of `key`,
/// `0` for a value whose conversion writes nothing. Returns `out`.
pub(crate) fn get_int_list(config: u32, out: u32, section: u32, key: u32) -> u32 {
    let numbers: Vec<u32> =
        value_list(config, section, key).into_iter().map(|value| ini_compat::vanilla_int(&value_text(value)).unwrap_or(0) as u32).collect();
    construct_vector(out, &numbers);
    out
}

/// `BFConfigFile::getFloatList` (`0x00591a5a`): constructs at `out` a `vector<float>` with one element per value of
/// `key`. Returns `out`.
pub(crate) fn get_float_list(config: u32, out: u32, section: u32, key: u32) -> u32 {
    let numbers: Vec<u32> = value_list(config, section, key).into_iter().map(|value| (ini_compat::c_atof(&value_text(value)) as f32).to_bits()).collect();
    construct_vector(out, &numbers);
    out
}

/// `BFConfigFile::getKeys`: constructs at `out` the keys of `section` in the map's order, empty when the section is
/// absent. The strings stay the config's own. Returns `out`.
pub(crate) fn get_keys(config: u32, out: u32, section: u32) -> u32 {
    let keys: Vec<u32> = section_keys(config, section).map_or_else(Vec::new, |map| walk_nodes(get_from_memory(map)).map(|node| get_from_memory(node + NODE_KEY)).collect());
    construct_vector(out, &keys);
    out
}

/// `BFConfigFile::getBlocks` (`0x004b435e`): constructs at `out` the section names in the map's order. The strings stay
/// the config's own. Returns `out`.
pub(crate) fn get_blocks(config: u32, out: u32) -> u32 {
    let names: Vec<u32> = walk_nodes(get_from_memory(config)).map(|node| get_from_memory(node + NODE_KEY)).collect();
    construct_vector(out, &names);
    out
}

/// The pointer to the string table's `map<string, int>` of reference counts.
const STRING_TABLE_RVA: u32 = 0x0063_80e4 - 0x40_0000;
/// A string table node's reference count, after its key string.
const STRING_COUNT: u32 = 0x1c;

/// The address of the string table's map.
pub(crate) fn string_table() -> u32 {
    get_from_memory(get_module_base("zoo.exe") as u32 + STRING_TABLE_RVA)
}

/// `BFConfigStringTable::delString` (`0x0040a6ad`): drops one reference to the table's copy of `string`, and the
/// entry with its last one.
pub(crate) fn delete_string(string: u32) {
    let table = string_table();
    let Some(node) = rb_string_map_find(table, &vanilla_string::c_string_bytes(string)) else {
        return;
    };
    let count = get_from_memory::<u32>(node + STRING_COUNT).wrapping_sub(1);
    save_to_memory(node + STRING_COUNT, count);
    if count == 0 {
        rb_string_map_erase_node(table, node, &vanilla_string::free_buffer);
    }
}

/// `BFConfigFile::release` (`0x0040a5bc`): drops the strings of every section, key and value, then empties the map.
pub(crate) fn release(config: u32) {
    for section in walk_nodes(get_from_memory(config)) {
        for key in walk_nodes(get_from_memory(section + NODE_VALUE)) {
            let (begin, end): (u32, u32) = (get_from_memory(key + NODE_VALUE), get_from_memory(key + NODE_VALUE + 4));
            for value in (begin..end).step_by(4) {
                delete_string(get_from_memory(value));
            }
            delete_string(get_from_memory(key + NODE_KEY));
        }
        delete_string(get_from_memory(section + NODE_KEY));
    }
    clear_sections(config);
}

/// `BFConfigStringTable::addString` (`0x0040ae55`): the table's copy of `text`, with one more reference.
pub(crate) fn add_string(text: &[u8]) -> u32 {
    let (node, _) = rb_string_map_find_or_insert(string_table(), text, &|bytes| VanillaString::from_bytes(bytes).release());
    save_to_memory(node + STRING_COUNT, get_from_memory::<u32>(node + STRING_COUNT).wrapping_add(1));
    get_from_memory(node + NODE_KEY)
}

/// [`add_string`] of a name, key or value without the bytes up to a space around it, or `0` when nothing is left. Bytes
/// from `0x80` up are text.
fn add_trimmed(text: &[u8]) -> u32 {
    let Some(start) = text.iter().position(|&byte| byte > b' ') else {
        return 0;
    };
    let end = text.iter().rposition(|&byte| byte > b' ').map_or(start, |last| last + 1);
    add_string(&text[start..end])
}

/// The position of the first byte at or after `from` that `stops` accepts, else the end of `data` (`from` when it is
/// already past the end).
fn find_from(data: &[u8], from: usize, stops: impl Fn(u8) -> bool) -> usize {
    data.get(from..).and_then(|rest| rest.iter().position(|&byte| stops(byte))).map_or(data.len().max(from), |offset| from + offset)
}

/// The node of the section `name` of the config at `config`, added with an empty key map when absent. The node holds the
/// pointer `name` itself.
fn add_section(config: u32, name: u32) -> (u32, bool) {
    rb_c_string_map_find_or_insert_with(config, name, TREE_NODE_SIZE, |node| rb_tree_new(node + NODE_VALUE, TREE_NODE_SIZE))
}

/// `BFConfigFile::addBlock` (`0x0040b540`): reads the `[name]` header at `position` and adds a section of that name
/// unless there is one. Returns the interned name and the position after the `]`. A blank name returns `0`, as does a
/// header with no `]` on its line, which is skipped.
pub(crate) fn add_block(config: u32, data: &[u8], position: usize) -> (u32, usize) {
    let start = position + 1;
    let close = find_from(data, start, |byte| byte == b']' || byte == b'\n');
    if data.get(close) != Some(&b']') {
        let line_end = if position < data.len() { find_from(data, position, |byte| byte == b'\n') } else { position };
        return (0, line_end);
    }
    let name = add_trimmed(&data[start..close]);
    if name != 0 && !add_section(config, name).1 {
        delete_string(name);
    }
    (name, close + 1)
}

/// `BFConfigFile::addKeyVal` (`0x0040af4f`): reads the `key` or `key = value` line at `position` into `section`, adding
/// the section and the key when absent and appending the value to the key's. Returns the position after what it read. A
/// blank key is read only up to its `=`, so what follows is read as the next line.
pub(crate) fn add_key_val(config: u32, data: &[u8], position: usize, section: u32) -> usize {
    let separator = find_from(data, position, |byte| byte == b'\n' || byte == b'=');
    let key = add_trimmed(data.get(position..separator).unwrap_or_default());
    let next = separator + 1;
    if key == 0 {
        return next;
    }
    let keys = add_section(config, section).0 + NODE_VALUE;
    let (node, inserted) = rb_c_string_map_find_or_insert_with(keys, key, TREE_NODE_SIZE, |node| save_to_memory(node + NODE_VALUE, [0u32; 3]));
    if !inserted {
        delete_string(key);
    }
    if data.get(separator) != Some(&b'=') {
        return next;
    }
    let line_end = find_from(data, next, |byte| byte == b'\n');
    let value = add_trimmed(data.get(next..line_end).unwrap_or_default());
    if value != 0 {
        vanilla_vector::push_word(node + NODE_VALUE, value, |begin, capacity| vanilla_pool::free(begin, capacity & !3));
    }
    line_end + 1
}

/// `BFConfigFile::parse` (`0x0040ade7`): adds the sections, keys and values of the INI text `data`. A `;` at the start of
/// a line makes it a comment, and lines outside a section are ignored. Answers whether the config holds any section.
pub(crate) fn parse(config: u32, data: &[u8]) -> bool {
    let (mut position, mut section) = (0, 0);
    while position < data.len() {
        match data[position] {
            0..=b' ' => position += 1,
            b'[' => (section, position) = add_block(config, data, position),
            byte if byte == b';' || section == 0 => position = find_from(data, position, |byte| byte == b'\n'),
            _ => position = add_key_val(config, data, position, section),
        }
    }
    get_from_memory::<u32>(config + TREE_SIZE) != 0
}

/// The `(section, key)` pairs [`parse`] would add from `data`, in file order, without building a config.
pub(crate) fn entries(data: &[u8]) -> Vec<(&[u8], &[u8])> {
    let trimmed = |from: usize, to: usize| {
        let text = data.get(from..to).unwrap_or_default();
        let start = text.iter().position(|&byte| byte > b' ')?;
        let end = text.iter().rposition(|&byte| byte > b' ')?;
        Some(&text[start..=end])
    };
    let line_end = |from: usize| find_from(data, from, |byte| byte == b'\n');
    let (mut entries, mut position, mut section) = (Vec::new(), 0, None);
    while position < data.len() {
        match data[position] {
            0..=b' ' => position += 1,
            b'[' => {
                let close = find_from(data, position + 1, |byte| byte == b']' || byte == b'\n');
                if data.get(close) == Some(&b']') {
                    section = trimmed(position + 1, close);
                    position = close + 1;
                } else {
                    section = None;
                    position = line_end(position);
                }
            }
            byte => match section {
                Some(section) if byte != b';' => {
                    let separator = find_from(data, position, |byte| byte == b'\n' || byte == b'=');
                    let key = trimmed(position, separator);
                    entries.extend(key.map(|key| (section, key)));
                    position = if key.is_some() && data.get(separator) == Some(&b'=') { line_end(separator + 1) + 1 } else { separator + 1 };
                }
                _ => position = line_end(position),
            },
        }
    }
    entries
}

/// The `size` bytes of config text at `data`, which may be null when `size` is `0`.
///
/// # Safety
/// `data` points at `size` bytes that outlive the slice and are not written while it lives.
unsafe fn config_text<'a>(data: u32, size: u32) -> &'a [u8] {
    if size == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(data as *const u8, size as usize) }
    }
}

/// `BFConfigFile::attempt(data, size)` (`0x0040aeda`, and `acquire(data, size)` at `0x005fedf4`): replaces what the
/// config holds with the INI text at `data`. Answers `false` when there is no text or it holds no section.
pub(crate) fn attempt_data(config: u32, data: u32, size: u32) -> bool {
    release(config);
    data != 0 && size != 0 && parse(config, unsafe { config_text(data, size) })
}

/// `BFConfigFile::attempt(path)` (`0x00409ac0`, and `acquire(path)` at `0x004aaf2d`): loads the resource named by the
/// C string at `path` into the config. A resource that cannot be found leaves the config as it was.
pub(crate) fn attempt(config: u32, path: u32) -> bool {
    let loading_path = get_module_base("zoo.exe") as u32 + LOADING_PATH_RVA;
    let mut handle = 0u32;
    let slot = &raw mut handle as u32;
    save_to_memory(loading_path, path);
    let loaded = resource_attempt(slot, path) && {
        let resource: u32 = get_from_memory(slot);
        let (data, size) = if resource == 0 { (0, 0) } else { (get_from_memory(resource + RESOURCE_DATA), get_from_memory(resource + RESOURCE_SIZE)) };
        attempt_data(config, data, size)
    };
    save_to_memory(loading_path, 0u32);
    set_handle(slot, 0);
    loaded
}

/// The empty section map every constructor starts with. The comparator is an empty class, so its byte is whatever
/// each constructor had at hand.
fn construct_sections(config: u32, comparator: u8) {
    save_to_memory(config, 0u32);
    rb_tree_new(config, TREE_NODE_SIZE);
    save_to_memory(config + COMPARATOR, comparator);
}

/// `BFConfigFile::BFConfigFile()` (`0x0058e133`).
pub(crate) fn construct(config: u32) {
    construct_sections(config, (config >> 24) as u8);
    release(config);
}

/// `BFConfigFile::BFConfigFile(char const*)` (`0x004b4516`): a config of the resource named at `path`.
pub(crate) fn construct_from_path(config: u32, path: u32) {
    construct_sections(config, path as u8);
    attempt(config, path);
}

/// `BFConfigFile::BFConfigFile(std::string const&)` (`0x004d56f9`): [`construct_from_path`] over the string's buffer.
pub(crate) fn construct_from_string(config: u32, string: u32) {
    construct_sections(config, string as u8);
    attempt(config, get_from_memory(string));
}

/// `BFConfigFile::BFConfigFile(char const*, unsigned long)` (`0x005fed91`): a config of the INI text at `data`.
pub(crate) fn construct_from_data(config: u32, data: u32, size: u32) {
    construct_sections(config, size as u8);
    attempt_data(config, data, size);
}

/// Releases the buffer of the value vector at `values`.
fn free_values(values: u32) {
    let begin: u32 = get_from_memory(values);
    if begin != 0 {
        let capacity = get_from_memory::<u32>(values + 8).wrapping_sub(begin);
        vanilla_pool::free(begin, capacity & !3);
    }
}

/// Frees a key map's subtree: each node's right subtree, then the node with its values, down the left spine.
fn erase_key_subtree(mut node: u32) {
    while node != 0 {
        erase_key_subtree(get_from_memory(node + NODE_RIGHT));
        let left = get_from_memory(node + NODE_LEFT);
        free_values(node + NODE_VALUE);
        vanilla_pool::free(node, TREE_NODE_SIZE);
        node = left;
    }
}

/// Empties the tree at `tree`, freeing its nodes through `erase` and leaving its head self-linked. An empty tree is left
/// alone.
fn clear_tree(tree: u32, erase: fn(u32)) {
    if get_from_memory::<u32>(tree + TREE_SIZE) == 0 {
        return;
    }
    let head: u32 = get_from_memory(tree);
    erase(get_from_memory(head + NODE_PARENT));
    save_to_memory(head + NODE_LEFT, head);
    save_to_memory(head + NODE_PARENT, 0u32);
    save_to_memory(head + NODE_RIGHT, head);
    save_to_memory(tree + TREE_SIZE, 0u32);
}

/// Empties the tree at `tree` and returns its head node to the pool. The tree object's head pointer is left dangling.
fn destroy_tree(tree: u32, erase: fn(u32)) {
    clear_tree(tree, erase);
    vanilla_pool::free(get_from_memory(tree), TREE_NODE_SIZE);
}

/// `map<const char*, map<...>>::_Erase` (`0x0040a959`): frees a section map's subtree, each node with its key map.
pub(crate) fn erase_section_subtree(mut node: u32) {
    while node != 0 {
        erase_section_subtree(get_from_memory(node + NODE_RIGHT));
        let left = get_from_memory(node + NODE_LEFT);
        destroy_tree(node + NODE_VALUE, erase_key_subtree);
        vanilla_pool::free(node, TREE_NODE_SIZE);
        node = left;
    }
}

/// `clear` of the section map of the config at `config` (`0x00401e85`). The head node stays.
pub(crate) fn clear_sections(config: u32) {
    clear_tree(config, erase_section_subtree);
}

/// The destructor of the section map of the config at `config` (`0x004ab2f7`), the step of `~BFConfigFile` that follows
/// `release`.
pub(crate) fn destroy_sections(config: u32) {
    destroy_tree(config, erase_section_subtree);
}

/// `BFConfigFile::~BFConfigFile` (`0x004ab152`): releases the config's strings and destroys its section map.
pub(crate) fn destroy(config: u32) {
    release(config);
    destroy_sections(config);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(ATTEMPT_0)]
    unsafe extern "thiscall" fn attempt_path_detour(this: *const u32, path: *const i8) -> bool {
        attempt(this as u32, path as u32)
    }

    #[detour(ATTEMPT_1)]
    unsafe extern "thiscall" fn attempt_data_detour(this: *const u32, data: *const i8, size: u32) -> bool {
        attempt_data(this as u32, data as u32, size)
    }

    #[detour(ACQUIRE)]
    unsafe extern "thiscall" fn acquire_detour(this: *const u32, path: *const u8) {
        attempt(this as u32, path as u32);
    }

    #[detour(CONSTRUCTOR_0)]
    unsafe extern "thiscall" fn constructor_path_detour(this: *const u32, path: *const u8) -> *const u32 {
        construct_from_path(this as u32, path as u32);
        this
    }

    #[detour(CONSTRUCTOR_1)]
    unsafe extern "thiscall" fn constructor_string_detour(this: *const u32, string: *const u8) -> *const i32 {
        construct_from_string(this as u32, string as u32);
        this as *const i32
    }

    #[detour(CONSTRUCTOR_2)]
    unsafe extern "thiscall" fn constructor_detour(this: *const u32) -> *const i32 {
        construct(this as u32);
        this as *const i32
    }

    #[detour(CONSTRUCTOR_3)]
    unsafe extern "thiscall" fn constructor_data_detour(this: *const u32, data: i32, size: u32) -> *const u32 {
        construct_from_data(this as u32, data as u32, size);
        this
    }

    #[detour(RELEASE)]
    unsafe extern "thiscall" fn release_detour(this: *const u32) {
        release(this as u32);
    }

    #[detour(DEL_STRING)]
    unsafe extern "cdecl" fn del_string_detour(string: *const u32) {
        delete_string(string as u32);
    }

    #[detour(ADD_STRING)]
    unsafe extern "cdecl" fn add_string_detour(text: *const i8, length: u32) -> u32 {
        add_string(unsafe { config_text(text as u32, length) })
    }

    #[detour(ADD_BLOCK)]
    unsafe extern "thiscall" fn add_block_detour(this: *const u32, data: *const i8, size: u32, position: *const u32) -> *const u32 {
        let text = unsafe { config_text(data as u32, size) };
        let (name, next) = add_block(this as u32, text, get_from_memory::<u32>(position as u32) as usize);
        save_to_memory(position as u32, next as u32);
        name as *const u32
    }

    #[detour(ADD_KEY_VAL)]
    unsafe extern "thiscall" fn add_key_val_detour(this: *const u32, data: *const i8, size: u32, position: *const u32, section: *const i8) {
        let text = unsafe { config_text(data as u32, size) };
        let next = add_key_val(this as u32, text, get_from_memory::<u32>(position as u32) as usize, section as u32);
        save_to_memory(position as u32, next as u32);
    }

    #[detour(PARSE)]
    unsafe extern "thiscall" fn parse_detour(this: *const u32, data: *const i8, size: u32) -> bool {
        parse(this as u32, unsafe { config_text(data as u32, size) })
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn destructor_detour(this: *const u32) {
        destroy(this as u32);
    }

    #[detour(SEARCH_CONFIG_METHOD_WITH_RESULT)]
    unsafe extern "thiscall" fn search_detour(this: *const u32, out: *mut u32, key_slot: *const u32) -> *mut u32 {
        search(this as u32, out as u32, key_slot as u32) as *mut u32
    }

    #[detour(GET_STRING_LIST_PTR)]
    unsafe extern "thiscall" fn get_string_list_ptr_detour(this: *const u32, section: *const i8, key: *const i8) -> *const c_void {
        get_string_list_ptr(this as u32, section as u32, key as u32) as *const c_void
    }

    #[detour(GET_STRING)]
    unsafe extern "thiscall" fn get_string_detour(this: *const u32, section: *const u32, key: *const u32, out: *const u32) -> bool {
        get_string(this as u32, section as u32, key as u32, out as u32)
    }

    #[detour(GET_STRING_LIST)]
    unsafe extern "thiscall" fn get_string_list_detour(this: *const u32, out: *mut u32, section: *const i8, key: *const i8) -> *const u32 {
        get_string_list(this as u32, out as u32, section as u32, key as u32) as *const u32
    }

    #[detour(GET_INT)]
    unsafe extern "thiscall" fn get_int_detour(this: *const u32, section: u32, key: u32, out: *const u32) -> bool {
        get_int(this as u32, section, key, out as u32)
    }

    #[detour(GET_INT_LIST)]
    unsafe extern "thiscall" fn get_int_list_detour(this: *const u32, out: *mut u32, section: *const i8, key: *const i8) -> *const u32 {
        get_int_list(this as u32, out as u32, section as u32, key as u32) as *const u32
    }

    #[detour(GET_FLOAT)]
    unsafe extern "thiscall" fn get_float_detour(this: *const u32, section: u32, key: u32, out: *const f32) -> bool {
        get_float(this as u32, section, key, out as u32)
    }

    #[detour(GET_FLOAT_LIST)]
    unsafe extern "thiscall" fn get_float_list_detour(this: *const u32, out: *mut u32, section: *const i8, key: *const i8) -> *const u32 {
        get_float_list(this as u32, out as u32, section as u32, key as u32) as *const u32
    }

    #[detour(GET_BLOCKS)]
    unsafe extern "thiscall" fn get_blocks_detour(this: *const u32, out: *const u32) -> *const u32 {
        get_blocks(this as u32, out as u32) as *const u32
    }

    #[detour(TREE_CLEAR_0X401E85)]
    unsafe extern "thiscall" fn clear_sections_detour(this: *const u32) {
        clear_sections(this as u32);
    }

    #[detour(SECTION_MAP_DESTRUCTOR)]
    unsafe extern "thiscall" fn destroy_sections_detour(this: *const u32) {
        destroy_sections(this as u32);
    }

    #[detour(ERASE_SUBTREE_0X40A959)]
    unsafe extern "thiscall" fn erase_section_subtree_detour(_this: *const u32, node: *const c_void) {
        erase_section_subtree(node as u32);
    }

    #[detour(GET_KEYS)]
    unsafe extern "thiscall" fn get_keys_detour(this: *const u32, out: *const u32, section: *const u8) -> *const u32 {
        get_keys(this as u32, out as u32, section as u32) as *const u32
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise BFConfigFile detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

/// Confirmed via `resources/decompiles/BFConfigFile_BFConfigFile.c`/`_attempt.c`/`_parse.c` and
/// cross-checked against every `ZTResearch*::load*` function that inherits it.
#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct BFConfigFile {
    section_map_head: u32,   // 0x0 - head node of the section map
    section_count: u32,      // 0x4 - the section map's size
    comparator: u8,          // 0x8 - the section map's comparator, an empty class: the byte holds no information
    pad_comparator: [u8; 3], // 0x9 - never written
}

impl BFConfigFile {
    pub fn has_sections(&self) -> bool {
        self.section_count != 0
    }
}

impl fmt::Display for BFConfigFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BFConfigFile {{ section_count: {} }}", self.section_count)
    }
}

/// `Ini`-backed reimplementation of `BFConfigFile`'s parsing behavior - see the module doc comment for
/// scope and rationale.
pub mod ini_compat {
    use super::*;

    /// Loads and parses a resource-relative `.cfg` path, with vanilla's actual comment convention
    /// (`;` only - `BFConfigFile::parse` never treats `#`/`:` as comments, unlike the leniency
    /// OpenZT's own mod loader allows for `legacy_loading.rs`'s mod `.cfg` files).
    pub fn read_cfg(path: &str) -> Option<Ini> {
        let Some((_, data)) = get_file(path) else {
            tracing::error!("bfconfigfile::ini_compat: resource '{path}' not found");
            return None;
        };
        let text = decode_game_text(&data);
        let mut ini = Ini::new_cs();
        ini.set_comment_symbols(&[';']);
        match ini.read(text) {
            Ok(_) => Some(ini),
            Err(e) => {
                tracing::error!("bfconfigfile::ini_compat: failed to parse '{path}': {e}");
                None
            }
        }
    }

    /// All values for a repeated key, dropping any that trim to empty. Confirmed against real vanilla
    /// `BFConfigFile::addKeyVal` (`BFConfigFile_addKeyVal.c`): a value that trims to nothing is never
    /// pushed onto the key's value vector at all, so from `getString`/`getStringList`'s perspective an
    /// empty `key=` line is indistinguishable from no `key=` line at all - both leave the vector empty.
    /// `Ini::get_vec` keeps the empty string, so this filters it back out to match.
    pub fn values(ini: &Ini, section: &str, key: &str) -> Vec<String> {
        ini.get_vec(section, key).unwrap_or_default().into_iter().filter(|v| !v.trim().is_empty()).collect()
    }

    /// `BFConfigFile::getString`/`getInt`/`getFloat` all return the *first* value for a repeated key
    /// (see `BFConfigFile_getString.c`); `Ini::get` returns the *last* one instead, so pull from
    /// [`values`] directly to match vanilla.
    pub fn first(ini: &Ini, section: &str, key: &str) -> Option<String> {
        values(ini, section, key).into_iter().next()
    }

    /// `isspace` in the C locale, which is what the game's C runtime uses for `atoi`/`atof`/`sscanf`
    /// (`0x09..=0x0d` and space).
    fn is_c_space(byte: u8) -> bool {
        byte == b' ' || (0x09..=0x0d).contains(&byte)
    }

    /// The decimal path of `BFConfigFile::getInt`/`getIntList` (`FUN_00405218` -> `FUN_00405199` in `zoo.exe`),
    /// which is the classic C runtime `atoi`: skip leading whitespace, take one optional `+`/`-`, accumulate
    /// decimal digits with 32-bit wrapping arithmetic (no overflow check) and stop at the first non-digit.
    /// Text with no leading digits is `0`; trailing text is ignored.
    pub fn c_atoi(text: &str) -> i32 {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() && is_c_space(bytes[i]) {
            i += 1;
        }
        let negative = bytes.get(i) == Some(&b'-');
        if matches!(bytes.get(i), Some(b'-') | Some(b'+')) {
            i += 1;
        }
        let mut value: i32 = 0;
        while let Some(digit) = bytes.get(i).filter(|b| b.is_ascii_digit()) {
            value = value.wrapping_mul(10).wrapping_add(i32::from(digit - b'0'));
            i += 1;
        }
        if negative {
            value.wrapping_neg()
        } else {
            value
        }
    }

    /// The hex path of `BFConfigFile::getInt`/`getIntList`: `sscanf(text, "0x%x", &out)` for a string that starts
    /// with the exact lowercase prefix `0x`. After the literal `0x` the `%x` conversion skips whitespace, takes an
    /// optional sign and consumes a second `0x`/`0X`, then reads hex digits with 32-bit wrapping arithmetic.
    /// `None` when no digit follows: `sscanf` then writes nothing, so the caller's value is left untouched.
    fn c_sscanf_hex(after_prefix: &str) -> Option<i32> {
        let bytes = after_prefix.as_bytes();
        let mut i = 0;
        while i < bytes.len() && is_c_space(bytes[i]) {
            i += 1;
        }
        let negative = bytes.get(i) == Some(&b'-');
        if matches!(bytes.get(i), Some(b'-') | Some(b'+')) {
            i += 1;
        }
        if bytes.get(i) == Some(&b'0') && matches!(bytes.get(i + 1), Some(b'x') | Some(b'X')) {
            i += 2;
        }
        let mut value: u32 = 0;
        let mut any_digit = false;
        while let Some(digit) = bytes.get(i).and_then(|b| (*b as char).to_digit(16)) {
            value = value.wrapping_mul(16).wrapping_add(digit);
            any_digit = true;
            i += 1;
        }
        if !any_digit {
            return None;
        }
        Some(if negative { value.wrapping_neg() } else { value } as i32)
    }

    /// `sscanf(text, "%d", &out)`: what it writes, or `None` when no digit follows the whitespace and sign and it
    /// writes nothing.
    pub fn c_sscanf_int(text: &[u8]) -> Option<i32> {
        let mut i = 0;
        while i < text.len() && is_c_space(text[i]) {
            i += 1;
        }
        let negative = text.get(i) == Some(&b'-');
        if matches!(text.get(i), Some(b'-') | Some(b'+')) {
            i += 1;
        }
        let digits = text.get(i..).unwrap_or_default();
        let count = digits.iter().take_while(|b| b.is_ascii_digit()).count();
        if count == 0 {
            return None;
        }
        let value = digits[..count].iter().fold(0i32, |value, digit| value.wrapping_mul(10).wrapping_add(i32::from(digit - b'0')));
        Some(if negative { value.wrapping_neg() } else { value })
    }

    /// `sscanf(text, "%f", &out)`: what it writes, or `None` when no mantissa digit follows the optional whitespace
    /// and sign and `sscanf` leaves `*out` untouched.
    pub fn c_sscanf_float(text: &[u8]) -> Option<f32> {
        let mut i = 0;
        while i < text.len() && is_c_space(text[i]) {
            i += 1;
        }
        let start = i;
        if matches!(text.get(i), Some(b'-') | Some(b'+')) {
            i += 1;
        }
        let digits_from = i;
        while text.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let mut mantissa_digits = i - digits_from;
        if text.get(i) == Some(&b'.') {
            let fraction_from = i + 1;
            let mut j = fraction_from;
            while text.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            mantissa_digits += j - fraction_from;
            if mantissa_digits > 0 {
                i = j;
            }
        }
        if mantissa_digits == 0 {
            return None;
        }
        if matches!(text.get(i), Some(b'd') | Some(b'D') | Some(b'e') | Some(b'E')) {
            let mut j = i + 1;
            if matches!(text.get(j), Some(b'-') | Some(b'+')) {
                j += 1;
            }
            if text.get(j).is_some_and(u8::is_ascii_digit) {
                while text.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1;
                }
                i = j;
            }
        }
        let slice = std::str::from_utf8(&text[start..i]).ok()?;
        let normalized = slice.replace(['d', 'D'], "e");
        normalized.parse::<f64>().ok().map(|value| value as f32)
    }

    /// What one real `BFConfigFile::getInt` does to its out-parameter for one stored value string: `Some(v)` when
    /// the game writes `v`, `None` when it writes nothing (a `0x` string with no hex digits after it). Never fails
    /// on non-numeric text: that converts to `0`.
    pub fn vanilla_int(text: &str) -> Option<i32> {
        if text.as_bytes().starts_with(b"0x") {
            c_sscanf_hex(&text[2..])
        } else {
            Some(c_atoi(text))
        }
    }

    /// The string-to-float conversion `BFConfigFile::getFloat`/`getFloatList` use (`FUN_004b40ae`), modelled as the
    /// C runtime's `atof`: skip whitespace, then convert the longest prefix of the form
    /// `[+-]digits[.digits][(d|D|e|E)[+-]digits]` (a mantissa needs at least one digit, an exponent needs at least one
    /// digit or it is not consumed). No match is `0.0`, which covers the `inf`/`nan` spellings. The game keeps 25
    /// significant digits and converts through an 80-bit intermediate, so a decimal string that lands exactly between
    /// two doubles can differ in the last bit; the result is then narrowed to `f32`.
    pub fn c_atof(text: &str) -> f64 {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() && is_c_space(bytes[i]) {
            i += 1;
        }
        let start = i;
        if matches!(bytes.get(i), Some(b'-') | Some(b'+')) {
            i += 1;
        }
        let digits_from = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let mut mantissa_digits = i - digits_from;
        if bytes.get(i) == Some(&b'.') {
            let fraction_from = i + 1;
            let mut j = fraction_from;
            while bytes.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            mantissa_digits += j - fraction_from;
            if mantissa_digits > 0 {
                i = j;
            }
        }
        if mantissa_digits == 0 {
            return 0.0;
        }
        if matches!(bytes.get(i), Some(b'd') | Some(b'D') | Some(b'e') | Some(b'E')) {
            let mut j = i + 1;
            if matches!(bytes.get(j), Some(b'-') | Some(b'+')) {
                j += 1;
            }
            if bytes.get(j).is_some_and(u8::is_ascii_digit) {
                while bytes.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1;
                }
                i = j;
            }
        }
        text[start..i].replace(['d', 'D'], "e").parse::<f64>().unwrap_or(0.0)
    }

    /// The `Ini`-backed equivalent of one real `BFConfigFile::getInt(section, key, &mut out)`. Returns whether the
    /// call would return true: the section and key exist and the key has at least one non-empty value. On true,
    /// `*out` is assigned exactly as vanilla assigns it - the first value's [`vanilla_int`] result - so text that is
    /// not a number assigns `0`, and a bare `0x` leaves `*out` untouched. On false `*out` is untouched.
    pub fn get_int(ini: &Ini, section: &str, key: &str, out: &mut i32) -> bool {
        let Some(text) = first(ini, section, key) else {
            return false;
        };
        if let Some(value) = vanilla_int(&text) {
            *out = value;
        }
        true
    }

    /// [`get_int`] for `BFConfigFile::getFloat`: on true, `*out` is the first value converted with [`c_atof`] and
    /// narrowed to `f32`.
    pub fn get_float(ini: &Ini, section: &str, key: &str, out: &mut f32) -> bool {
        let Some(text) = first(ini, section, key) else {
            return false;
        };
        *out = c_atof(&text) as f32;
        true
    }

    /// `getInt` for a caller whose out-parameter already holds `default`.
    pub fn int_or(ini: &Ini, section: &str, key: &str, default: i32) -> i32 {
        let mut value = default;
        get_int(ini, section, key, &mut value);
        value
    }

    /// `getFloat` for a caller whose out-parameter already holds `default`.
    pub fn float_or(ini: &Ini, section: &str, key: &str, default: f32) -> f32 {
        let mut value = default;
        get_float(ini, section, key, &mut value);
        value
    }

    /// `BFConfigFile::getIntList`: one element per value line of the key (each value string kept whole, not split
    /// on whitespace), every one converted with [`vanilla_int`]. The result vector starts zeroed in vanilla, so an
    /// element whose conversion writes nothing stays `0`; no element is ever dropped.
    pub fn int_list(ini: &Ini, section: &str, key: &str) -> Vec<i32> {
        values(ini, section, key).iter().map(|text| vanilla_int(text).unwrap_or(0)).collect()
    }

    /// Every whitespace-separated word across every occurrence of `key`, in order. Real vanilla's
    /// `getStringList` returns one element per `key=` line with the whole trimmed value kept intact
    /// (`BFConfigFile::addKeyVal` interns the entire value), so `key = a b c` is a single element there
    /// and three words here. The two agree whenever every value is a single word, which is how the shipped
    /// data this is used on appears to be authored (the live `AMBIENTS_LIVE_GROUP_COMPARE` test compares
    /// against real vanilla). Prefer [`values`] for an exact match and [`int_list`] for integer lists.
    pub fn word_list(ini: &Ini, section: &str, key: &str) -> Vec<String> {
        values(ini, section, key).iter().flat_map(|v| v.split_whitespace().map(str::to_owned)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::entries;
    use super::ini_compat::*;
    use openzt_configparser::ini::Ini;

    #[test]
    fn test_entries_follow_the_games_parser() {
        let text = b"stray = 1\r\n; [no]\r\n[ animals ]\r\nlion = animals/lion.ai\r\n  ; off = 1\r\n Tiger=\r\nbare\r\n= orphan\r\n#kept = 1\r\n[lion/subtypes]m\r\nf\r\n[]\r\nlost = 1\r\n[open\r\nlost = 2";
        let found: Vec<(&str, &str)> = entries(text).into_iter().map(|(section, key)| (str::from_utf8(section).unwrap(), str::from_utf8(key).unwrap())).collect();
        assert_eq!(
            found,
            [
                ("animals", "lion"),
                ("animals", "Tiger"),
                ("animals", "bare"),
                ("animals", "orphan"),
                ("animals", "#kept"),
                ("lion/subtypes", "m"),
                ("lion/subtypes", "f"),
            ]
        );
    }

    fn ini(text: &str) -> Ini {
        let mut ini = Ini::new_cs();
        ini.set_comment_symbols(&[';']);
        ini.read(text.to_string()).expect("test config parses");
        ini
    }

    #[test]
    fn atoi_matches_the_c_runtime() {
        assert_eq!(c_atoi("12"), 12);
        assert_eq!(c_atoi("  -7"), -7);
        assert_eq!(c_atoi("+5"), 5);
        assert_eq!(c_atoi("12abc"), 12);
        assert_eq!(c_atoi("abc"), 0);
        assert_eq!(c_atoi(""), 0);
        assert_eq!(c_atoi("-"), 0);
        assert_eq!(c_atoi("1 2"), 1);
        assert_eq!(c_atoi("0X1F"), 0, "only a lowercase 0x prefix selects the hex path");
        assert_eq!(c_atoi("99999999999"), 1_215_752_191, "accumulates with 32-bit wrapping");
    }

    #[test]
    fn sscanf_int_writes_nothing_without_a_digit() {
        assert_eq!(c_sscanf_int(b"12abc"), Some(12));
        assert_eq!(c_sscanf_int(b"  -7"), Some(-7));
        assert_eq!(c_sscanf_int(b"+5"), Some(5));
        assert_eq!(c_sscanf_int(b"0x10"), Some(0));
        assert_eq!(c_sscanf_int(b"99999999999"), Some(1_215_752_191));
        assert_eq!(c_sscanf_int(b""), None);
        assert_eq!(c_sscanf_int(b"-"), None);
        assert_eq!(c_sscanf_int(b"abc"), None);
        assert_eq!(c_sscanf_int(b"- 1"), None);
    }

    #[test]
    fn sscanf_float_parses_prefix_or_none() {
        assert_eq!(c_sscanf_float(b"1.75"), Some(1.75));
        assert_eq!(c_sscanf_float(b"  -0.25abc"), Some(-0.25));
        assert_eq!(c_sscanf_float(b"+3.5"), Some(3.5));
        assert_eq!(c_sscanf_float(b"1.5e2"), Some(150.0));
        assert_eq!(c_sscanf_float(b".5"), Some(0.5));
        assert_eq!(c_sscanf_float(b""), None);
        assert_eq!(c_sscanf_float(b"-"), None);
        assert_eq!(c_sscanf_float(b"abc"), None);
        assert_eq!(c_sscanf_float(b"."), None);
    }

    #[test]
    fn vanilla_int_hex_and_decimal_paths() {
        assert_eq!(vanilla_int("0x1F"), Some(31));
        assert_eq!(vanilla_int("0xff"), Some(255));
        assert_eq!(vanilla_int("0x 1F"), Some(31));
        assert_eq!(vanilla_int("0x0x1F"), Some(31));
        assert_eq!(vanilla_int("0x0x"), None, "the second prefix is consumed even with no digit after it");
        assert_eq!(vanilla_int("0x-1"), Some(-1));
        assert_eq!(vanilla_int("0xFFFFFFFF"), Some(-1));
        assert_eq!(vanilla_int("0x"), None, "sscanf matches nothing, the out-parameter is left alone");
        assert_eq!(vanilla_int("0xZZ"), None);
        assert_eq!(vanilla_int("0X1F"), Some(0));
        assert_eq!(vanilla_int("abc"), Some(0));
        assert_eq!(vanilla_int("42"), Some(42));
    }

    #[test]
    fn atof_takes_the_longest_numeric_prefix() {
        assert_eq!(c_atof("1.5"), 1.5);
        assert_eq!(c_atof("  -2.25e1xyz"), -22.5);
        assert_eq!(c_atof(".5"), 0.5);
        assert_eq!(c_atof("5."), 5.0);
        assert_eq!(c_atof("1.5f"), 1.5);
        assert_eq!(c_atof("1e"), 1.0);
        assert_eq!(c_atof("1e+"), 1.0);
        assert_eq!(c_atof("2E2"), 200.0);
        assert_eq!(c_atof("1d3"), 1000.0);
        assert_eq!(c_atof("1.5D+2"), 150.0);
        assert_eq!(c_atof("inf"), 0.0);
        assert_eq!(c_atof("nan"), 0.0);
        assert_eq!(c_atof("e5"), 0.0);
        assert_eq!(c_atof("."), 0.0);
        assert_eq!(c_atof("abc"), 0.0);
        assert_eq!(c_atof(""), 0.0);
        assert_eq!(c_atof("0x10"), 0.0, "stops after the leading 0");
    }

    #[test]
    fn get_int_follows_vanilla_found_and_assign_rules() {
        let ini = ini("[a]
plain=12abc
junk=hello
hex=0x1F
bare=0x
empty=
first=1
first=2
");
        let mut out = 99;
        assert!(get_int(&ini, "a", "plain", &mut out));
        assert_eq!(out, 12);
        out = 99;
        assert!(get_int(&ini, "a", "junk", &mut out), "non-numeric text is found and converts to 0");
        assert_eq!(out, 0);
        out = 99;
        assert!(get_int(&ini, "a", "hex", &mut out));
        assert_eq!(out, 31);
        out = 99;
        assert!(get_int(&ini, "a", "bare", &mut out), "found, but sscanf writes nothing");
        assert_eq!(out, 99);
        out = 99;
        assert!(!get_int(&ini, "a", "empty", &mut out), "an empty value is never stored");
        assert_eq!(out, 99);
        assert!(!get_int(&ini, "a", "missing", &mut out));
        assert!(!get_int(&ini, "nosection", "plain", &mut out));
        assert_eq!(out, 99);
        assert!(get_int(&ini, "a", "first", &mut out));
        assert_eq!(out, 1, "a repeated key yields its first value");
        assert_eq!(int_or(&ini, "a", "missing", -1), -1);
        assert_eq!(int_or(&ini, "a", "junk", -1), 0);
    }

    #[test]
    fn get_float_converts_the_numeric_prefix() {
        let ini = ini("[a]
v=2.5e1abc
j=word
first=1.5
first=9
");
        let mut out = 7.0f32;
        assert!(get_float(&ini, "a", "v", &mut out));
        assert_eq!(out, 25.0);
        assert!(get_float(&ini, "a", "j", &mut out));
        assert_eq!(out, 0.0);
        assert!(get_float(&ini, "a", "first", &mut out));
        assert_eq!(out, 1.5);
        out = 7.0;
        assert!(!get_float(&ini, "a", "missing", &mut out));
        assert_eq!(out, 7.0);
        assert_eq!(float_or(&ini, "a", "missing", 3.5), 3.5);
    }

    #[test]
    fn int_list_keeps_one_element_per_value_line() {
        let ini = ini("[a]
v=5
v=oops
v=0x10
v=
v=7 8
");
        assert_eq!(int_list(&ini, "a", "v"), vec![5, 0, 16, 7], "junk is 0, an empty line is dropped, an inline pair stays one element");
        assert!(int_list(&ini, "a", "missing").is_empty());
    }
}
