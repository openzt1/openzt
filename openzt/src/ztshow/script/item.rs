use std::cell::{Cell, RefCell};

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory, ZTBufferString, ZTString},
    vanilla_string,
};

/// `ZTShowScriptItem`'s vtable (`0x6322b0`) as an RVA from the `zoo.exe` base.
const ITEM_VTABLE_RVA: u32 = 0x0023_22b0;

/// `ZTShowScriptItem::ZTShowScriptItem` (`0x004b9024`): makes the `0x7c` bytes at `this` an empty item of `item_type`
/// with no trick id. The two names are one-byte strings and the four other strings empty 8-byte buffers. Returns `this`.
pub(crate) fn construct_item(this: u32, item_type: u32) -> u32 {
    save_to_memory(this + 0x4, 0u8);
    save_to_memory(this + 0x5, 1u8);
    save_to_memory(this + 0x6, 0u16);
    save_to_memory(this + 0x8, item_type);
    save_to_memory(this + 0xc, 0xffff_ffffu32);
    let empty = 0u8;
    let empty = &empty as *const u8 as u32;
    for string in [this + 0x10, this + 0x1c] {
        save_to_memory(string, [0u32; 3]);
        vanilla_string::construct_range(string, empty, empty);
    }
    let buffer_string = |string: u32| {
        save_to_memory(string, [0u32; 3]);
        vanilla_string::construct_buffer(string, 8);
        save_to_memory(get_from_memory::<u32>(string + 4), 0u8);
    };
    buffer_string(this + 0x28);
    buffer_string(this + 0x34);
    save_to_memory(this + 0x40, 0u32);
    save_to_memory(this + 0x44, 1u32);
    save_to_memory(this + 0x48, 0u8);
    save_to_memory(this + 0x4c, [1u32; 4]);
    save_to_memory(this + 0x5c, [0u32; 2]);
    buffer_string(this + 0x64);
    buffer_string(this + 0x70);
    save_to_memory(this, get_module_base("zoo.exe") as u32 + ITEM_VTABLE_RVA);
    this
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShowScriptItem {
    pub(crate) default_available: bool,
    pub(crate) visible: bool,
    pub(crate) id: u16,
    pub(crate) item_type: u32,
    pub(crate) sentinel: u32,
    pub(crate) name: String,
    pub(crate) anim: String,
    pub(crate) keeper_pre_trick: String,
    pub(crate) keeper_post_trick: String,
    pub(crate) building: u32,
    pub(crate) complexity: u32,
    pub(crate) return_to_keeper: bool,
    pub(crate) satisfaction: u32,
    pub(crate) satisfaction_delta: u32,
    pub(crate) satisfaction_mirror: u32,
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
            item_type: 0,
            sentinel: 0xffff_ffff,
            name: String::new(),
            anim: String::new(),
            keeper_pre_trick: String::new(),
            keeper_post_trick: String::new(),
            building: 0,
            complexity: 1,
            return_to_keeper: false,
            satisfaction: 1,
            satisfaction_delta: 1,
            satisfaction_mirror: 1,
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
    pub(crate) item_type: u32,
    pub(crate) sentinel: u32,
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
    pub(crate) satisfaction_mirror: u32,
    pub(crate) minimum_depth: u32,
    pub(crate) normal_help_id: u32,
    pub(crate) grayed_help_id: u32,
    pub(crate) normal_icon: ZTBufferString,
    pub(crate) grayed_icon: ZTBufferString,
}

const _: () = assert!(std::mem::size_of::<ZTShowScriptItemRaw>() == 0x7c);

impl ZTShowScriptItemRaw {
    pub(crate) fn to_owned_item(&self) -> ShowScriptItem {
        ShowScriptItem {
            default_available: self.default_available != 0,
            visible: self.visible != 0,
            id: self.id,
            item_type: self.item_type,
            sentinel: self.sentinel,
            name: self.name.copy_to_string(),
            anim: self.anim.copy_to_string(),
            keeper_pre_trick: self.keeper_pre_trick.copy_to_string(),
            keeper_post_trick: self.keeper_post_trick.copy_to_string(),
            building: self.building,
            complexity: self.complexity,
            return_to_keeper: self.return_to_keeper != 0,
            satisfaction: self.satisfaction,
            satisfaction_delta: self.satisfaction_delta,
            satisfaction_mirror: self.satisfaction_mirror,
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
            item_type: item.item_type,
            sentinel: item.sentinel,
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
            satisfaction_mirror: item.satisfaction_mirror,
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
    pub item_type: u32,
    pub satisfaction: u32,
    pub satisfaction_mirror: u32,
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
