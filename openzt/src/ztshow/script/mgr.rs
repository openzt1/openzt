use std::{
    collections::{BTreeMap, HashMap},
    sync::{LazyLock, Mutex},
};

use openzt_detour::generated::standalone::{OPERATOR_DELETE, WRITE_BYTES_TO_FILE};

use crate::{
    globals::{get_module_base, globals},
    util::{get_from_memory, save_to_memory},
    vanilla_list::{self, WORD_NODE_SIZE},
    vanilla_rbtree::rb_tree_destroy,
};

use super::{
    item::{release_item, GET_ITEM_BY_TRICK_ID_POOL, GET_ITEM_POOL, ItemSnapshot, ShowScriptItem, ZTShowScriptItemRaw},
    script::{
        encode_script, next_script_id, read_script, synthetic_script_handle, MAX_SCRIPT_COUNT,
        ShowScriptData,
    },
};

const RVA_SHOW_SCRIPT_VTABLE: u32 = 0x0023_55e4;
const RVA_SHOW_SCRIPT_MGR_VTABLE: u32 = 0x0023_0d28;
/// Node size of the script manager's (empty, vanilla-layout) id map.
const SCRIPT_MAP_NODE_SIZE: u32 = 0x18;
/// The script map object inside a `ZTShowScriptMgr`.
const SCRIPT_MAP: u32 = 0x4;

/// The vanilla layout of a `ZTShowScript`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTShowScriptLayout {
    vtable: u32,
    pub id: u16,
    _gap_6: [u8; 2],
    pub unused_8: u32,
    pub species_type_id: u32,
    /// The `list<ZTShowScriptItem>` object.
    pub items: u32,
    pub _live: crate::util::LiveMemory,
}

pub(crate) mod script_offsets {
    use super::ZTShowScriptLayout;
    use std::mem::offset_of;

    pub const ID: u32 = offset_of!(ZTShowScriptLayout, id) as u32;
    pub const UNUSED_8: u32 = offset_of!(ZTShowScriptLayout, unused_8) as u32;
    pub const SPECIES_TYPE_ID: u32 = offset_of!(ZTShowScriptLayout, species_type_id) as u32;
    pub const ITEMS: u32 = offset_of!(ZTShowScriptLayout, items) as u32;
}

const _: () = {
    assert!(std::mem::size_of::<ZTShowScriptLayout>() == 0x14);
    assert!(script_offsets::ID == 0x4 && script_offsets::UNUSED_8 == 0x8);
    assert!(script_offsets::SPECIES_TYPE_ID == 0xc && script_offsets::ITEMS == 0x10);
};

/// Ports `ZTShowScript`'s constructor (`0x0059f837`) over the `0x14`-byte object at `this`: no id, the unit type,
/// an empty item list, and registration with the show manager when `register` is set and one exists. Items live
/// in the Rust store, so the list stays empty.
pub fn construct_script(this: u32, script_type: u32, register: bool) -> u32 {
    save_to_memory(this + script_offsets::ID, 0u16);
    save_to_memory(this + script_offsets::UNUSED_8, 0xffff_ffffu32);
    save_to_memory(this + script_offsets::SPECIES_TYPE_ID, script_type);
    vanilla_list::construct(this + script_offsets::ITEMS, WORD_NODE_SIZE);
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_SCRIPT_VTABLE);
    if register && !globals().ztshowmgr_ptr().is_null() {
        register_script_object(this);
    }
    this
}

/// `ZTShowScript::init` (`0x0061c812`, vtable `+0x0`): no id, no show-info id and no unit type. The items stay.
pub fn init_script(this: u32) -> bool {
    save_to_memory(this + script_offsets::ID, 0u16);
    save_to_memory(this + script_offsets::UNUSED_8, 0xffff_ffffu32);
    save_to_memory(this + script_offsets::SPECIES_TYPE_ID, 0u32);
    let mut state = STATE.lock().unwrap();
    if let Some(id) = resolve(&state, this)
        && let Some(script) = state.scripts.get_mut(&id)
    {
        script.script_type = 0;
    }
    true
}

/// Ports `ZTShowScript::~ZTShowScript` (`0x00472f62`): unregisters the script from the show manager, if one
/// exists, then deletes each item in the list at `+0x10` and frees the list. Returns `this`; vanilla leaves `EAX`
/// unspecified.
pub fn destruct_script(this: u32) -> u32 {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_SCRIPT_VTABLE);
    if !globals().ztshowmgr_ptr().is_null() {
        unregister_script(this);
    }
    for node in vanilla_list::nodes(get_from_memory(this + script_offsets::ITEMS)) {
        let item = vanilla_list::value(node);
        if item != 0 {
            release_item(item);
            unsafe { OPERATOR_DELETE.original()(item) };
            save_to_memory(node + vanilla_list::NODE_VALUE_OFFSET, 0u32);
        }
    }
    vanilla_list::destroy(this + script_offsets::ITEMS, WORD_NODE_SIZE);
    this
}

/// `ZTShowScriptMgr::registerScript` over a script object: assigns the next id, writes it to the object's `+0x4`
/// and returns `1`, or `0` for a null object.
pub fn register_script_object(script: u32) -> u32 {
    if script == 0 {
        return 0;
    }
    match register_script(script, get_from_memory(script + script_offsets::SPECIES_TYPE_ID)) {
        Some(id) => {
            save_to_memory::<u16>(script + script_offsets::ID, id);
            1
        }
        None => 0,
    }
}

/// `ZTShowScriptMgr::ZTShowScriptMgr` (`0x0051f7b7`) over the `0x10`-byte object at `this`: an empty id map. Returns
/// `this`.
pub(crate) fn construct_script_mgr(this: u32) -> u32 {
    // The comparator byte is the top byte of `this`, left on vanilla's stack.
    crate::std_trees::construct_tree24(this + SCRIPT_MAP, (this >> 24) as u8);
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_SCRIPT_MGR_VTABLE);
    this
}

/// Ports `~ZTShowScriptMgr` (`0x0057dd6c`) over a vanilla-layout manager at `this`: empties the script store, then
/// releases the id map's nodes and head.
pub fn destruct_script_mgr(this: u32) {
    save_to_memory(this, get_module_base("zoo.exe") as u32 + RVA_SHOW_SCRIPT_MGR_VTABLE);
    clear_all_scripts();
    rb_tree_destroy(this + SCRIPT_MAP, SCRIPT_MAP_NODE_SIZE);
}

pub(crate) struct ShowScriptMgrState {
    pub(crate) scripts: BTreeMap<u16, ShowScriptData>,
    pub(crate) aliases: HashMap<u32, u16>,
    pub(crate) next_id_counter: u16,
}

/// The initial value of vanilla's id counter (`DAT_0063e484`). Saves of version `0x60` and older do not carry it, so
/// it is written back out by the next save.
const FIRST_ID_COUNTER: u16 = 2000;

impl Default for ShowScriptMgrState {
    fn default() -> Self {
        Self { scripts: BTreeMap::new(), aliases: HashMap::new(), next_id_counter: FIRST_ID_COUNTER }
    }
}

pub(crate) static STATE: LazyLock<Mutex<ShowScriptMgrState>> =
    LazyLock::new(|| Mutex::new(ShowScriptMgrState::default()));

#[cfg(test)]
pub(crate) static SHOW_SCRIPT_STORE_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn reset_store_for_test() {
    let mut state = STATE.lock().unwrap();
    state.scripts.clear();
    state.aliases.clear();
    state.next_id_counter = 0;
}

pub fn register_script(ctor_ptr: u32, script_type: u32) -> Option<u16> {
    if ctor_ptr == 0 {
        return None;
    }
    let mut state = STATE.lock().unwrap();
    let id = next_script_id(&mut state.next_id_counter);
    state.scripts.insert(id, ShowScriptData { unused_8: 0xffff_ffff, script_type, items: Vec::new() });
    state.aliases.insert(ctor_ptr, id);
    Some(id)
}

pub fn get_script(id: u16) -> u32 {
    let mut state = STATE.lock().unwrap();
    if !state.scripts.contains_key(&id) {
        return 0;
    }
    let handle = synthetic_script_handle(id);
    state.aliases.insert(handle, id);
    handle
}

pub(crate) fn resolve(state: &ShowScriptMgrState, this_ptr: u32) -> Option<u16> {
    state.aliases.get(&this_ptr).copied()
}

pub fn unregister_script(this_ptr: u32) -> bool {
    let mut state = STATE.lock().unwrap();
    let Some(id) = resolve(&state, this_ptr) else { return false };
    state.scripts.remove(&id);
    state.aliases.retain(|_, v| *v != id);
    true
}

pub fn clear_all_scripts() -> bool {
    let mut state = STATE.lock().unwrap();
    state.scripts.clear();
    state.aliases.clear();
    true
}

pub fn size(this_ptr: u32) -> i32 {
    let state = STATE.lock().unwrap();
    resolve(&state, this_ptr).and_then(|id| state.scripts.get(&id)).map(|s| s.items.len() as i32).unwrap_or(0)
}

pub fn clear_all(this_ptr: u32) {
    let mut state = STATE.lock().unwrap();
    if let Some(id) = resolve(&state, this_ptr)
        && let Some(script) = state.scripts.get_mut(&id)
    {
        script.items.clear();
    }
}

pub fn get_item(this_ptr: u32, index: u16) -> u32 {
    let state = STATE.lock().unwrap();
    let Some(item) = resolve(&state, this_ptr).and_then(|id| state.scripts.get(&id)).and_then(|s| s.items.get(index as usize)) else {
        return 0;
    };
    GET_ITEM_POOL.with(|pool| pool.write(item))
}

pub fn get_item_by_trick_id(this_ptr: u32, trick_id: u16) -> u32 {
    let state = STATE.lock().unwrap();
    let Some(item) = resolve(&state, this_ptr).and_then(|id| state.scripts.get(&id)).and_then(|s| s.items.iter().find(|it| it.id == trick_id))
    else {
        return 0;
    };
    GET_ITEM_BY_TRICK_ID_POOL.with(|pool| pool.write(item))
}

pub fn remove_item(this_ptr: u32, index: u16) -> bool {
    let mut state = STATE.lock().unwrap();
    let Some(id) = resolve(&state, this_ptr) else { return false };
    let Some(script) = state.scripts.get_mut(&id) else { return false };
    if (index as usize) < script.items.len() {
        script.items.remove(index as usize);
        true
    } else {
        false
    }
}

pub fn item_snapshot_by_id(id: u16, index: u16) -> Option<ItemSnapshot> {
    let state = STATE.lock().unwrap();
    let item = state.scripts.get(&id)?.items.get(index as usize)?;
    Some(ItemSnapshot { id: item.id, trick_type: item.trick_type, satisfaction: item.satisfaction, current_satisfaction: item.current_satisfaction })
}

/// The "return to keeper" trick's id.
pub(crate) const RETURN_TO_KEEPER_TRICK_ID: u16 = 0x2c23;

/// `ZTUI::showpanel::recalcShowStats` (`0x00474826`) over a script's items: sets each item's current satisfaction and
/// returns their total. A trick's first item starts at its full satisfaction; every third item of it, or one straight
/// after another, loses its delta. Each time the complexity reaches `budget` the unit type's "return to keeper" trick,
/// the vanilla item at `keeper_trick`, is counted the same way (without the back-to-back rule).
fn recalc_items(items: &mut [ShowScriptItem], keeper_trick: Option<u32>, budget: i32) -> i32 {
    let mut uses: HashMap<u16, u32> = HashMap::new();
    let mut previous = 0u16;
    let (mut complexity, mut total) = (0i32, 0i32);
    for item in items {
        let count = uses.entry(item.id).or_insert(0);
        *count += 1;
        if *count == 1 {
            item.current_satisfaction = item.satisfaction;
        } else if count.is_multiple_of(3) || previous == item.id {
            item.current_satisfaction = item.current_satisfaction.wrapping_sub(item.satisfaction_delta);
        }
        previous = item.id;
        complexity = complexity.wrapping_add(item.complexity as i32);
        total = total.wrapping_add(item.current_satisfaction as i32);
        if budget > complexity {
            continue;
        }
        complexity = 0;
        let Some(keeper) = keeper_trick else { continue };
        let [satisfaction, delta, current]: [u32; 3] = get_from_memory(keeper + 0x4c);
        let count = uses.entry(RETURN_TO_KEEPER_TRICK_ID).or_insert(0);
        *count += 1;
        let current = match *count {
            1 => satisfaction,
            count if count.is_multiple_of(3) => current.wrapping_sub(delta),
            _ => current,
        };
        save_to_memory(keeper + 0x54, current);
        total = total.wrapping_add(current as i32);
    }
    total
}

/// [`recalc_items`] over script `id`. Returns the total and the number of items.
pub(crate) fn recalc_satisfaction(id: u16, keeper_trick: Option<u32>, budget: i32) -> (i32, usize) {
    let mut state = STATE.lock().unwrap();
    state.scripts.get_mut(&id).map_or((0, 0), |script| (recalc_items(&mut script.items, keeper_trick, budget), script.items.len()))
}

pub fn script_item_count_by_id(id: u16) -> usize {
    STATE.lock().unwrap().scripts.get(&id).map(|s| s.items.len()).unwrap_or(0)
}

pub fn script_type_by_id(id: u16) -> Option<u32> {
    STATE.lock().unwrap().scripts.get(&id).map(|s| s.script_type)
}

pub fn script_exists_by_id(id: u16) -> bool {
    STATE.lock().unwrap().scripts.contains_key(&id)
}

pub(crate) fn item_full_by_id(id: u16, index: u16) -> Option<ShowScriptItem> {
    let state = STATE.lock().unwrap();
    state.scripts.get(&id)?.items.get(index as usize).cloned()
}

pub fn unregister_script_by_id(id: u16) -> bool {
    let mut state = STATE.lock().unwrap();
    if state.scripts.remove(&id).is_some() {
        state.aliases.retain(|_, v| *v != id);
        true
    } else {
        false
    }
}

pub fn add_item(this_ptr: u32, item: &ZTShowScriptItemRaw) -> u32 {
    let mut state = STATE.lock().unwrap();
    if let Some(id) = resolve(&state, this_ptr)
        && let Some(script) = state.scripts.get_mut(&id)
        && item.species_type_id == script.script_type
    {
        script.items.push(item.to_owned_item());
    }
    0
}

pub(crate) fn encode_mgr(state: &ShowScriptMgrState) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&(state.scripts.len() as u32).to_le_bytes());
    for (&id, script) in &state.scripts {
        buf.extend_from_slice(&encode_script(id, script));
    }
    buf.extend_from_slice(&state.next_id_counter.to_le_bytes());
    buf
}

pub fn save_mgr(file: *const u32) -> bool {
    let state = STATE.lock().unwrap();
    let bytes = encode_mgr(&state);
    (unsafe { WRITE_BYTES_TO_FILE.hooked()(bytes.as_ptr() as *const u32, bytes.len() as u32, 1, file as *const i8) }) == 1
}

pub fn save_script(this_ptr: u32, file: *const u32) -> bool {
    let state = STATE.lock().unwrap();
    let Some(id) = resolve(&state, this_ptr) else { return false };
    let Some(script) = state.scripts.get(&id) else { return false };
    let bytes = encode_script(id, script);
    (unsafe { WRITE_BYTES_TO_FILE.hooked()(bytes.as_ptr() as *const u32, bytes.len() as u32, 1, file as *const i8) }) == 1
}

pub fn load_mgr(file: *const u32, version: u32) -> bool {
    let mut state = STATE.lock().unwrap();
    if version <= 0x58 {
        return true;
    }
    state.scripts.clear();
    state.aliases.clear();
    let Some(count) = super::script::read_u32(file) else {
        return false;
    };
    if count > MAX_SCRIPT_COUNT {
        return false;
    }
    for _ in 0..count {
        let Some((id, script)) = read_script(file, version) else {
            return false;
        };
        state.scripts.insert(id, script);
    }
    if version > 0x60 {
        let Some(counter) = super::script::read_u16(file) else {
            return false;
        };
        state.next_id_counter = counter;
    }
    true
}
