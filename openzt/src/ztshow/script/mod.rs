pub(crate) mod item;
pub(crate) mod mgr;
#[allow(clippy::module_inception)]
pub mod script;

pub use item::*;
pub use mgr::*;
#[cfg(test)]
pub(crate) use script::test_item;

pub fn init() {
    ztshowscriptmgr_detours::init();
    ztshowscript_detours::init();
}

mod ztshowscriptmgr_detours {
    use openzt_detour::generated::{
        ztshowscript::SAVE as SAVE_SCRIPT_OLD,
        ztshowscriptmgr::{CLEAR_ALL_SCRIPTS, DESTRUCTOR, GET_SCRIPT, LOAD, REGISTER_SCRIPT, SAVE, UNREGISTER_SCRIPT},
    };
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(REGISTER_SCRIPT)]
        unsafe extern "thiscall" fn register_script(_this: *const u32, script: *const u32) -> u32 {
            super::super::mgr::register_script_object(script as u32)
        }

        #[detour(DESTRUCTOR)]
        unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
            super::super::mgr::destruct_script_mgr(this as u32);
            this
        }

        #[detour(SAVE)]
        unsafe extern "thiscall" fn save(_this: *const u32, file: *const i8) -> bool {
            super::super::mgr::save_mgr(file as *const u32)
        }

        #[detour(LOAD)]
        unsafe extern "thiscall" fn load(_this: *const u32, file: *const u32, version: u32) -> bool {
            super::super::mgr::load_mgr(file, version)
        }

        #[detour(GET_SCRIPT)]
        unsafe extern "thiscall" fn get_script(_this: *const u32, id: u16) -> u32 {
            #[cfg(feature = "reimplementation-tests")]
            if let Some(object) = super::super::live_support::script_object(id) {
                return object;
            }
            super::super::mgr::get_script(id)
        }

        #[detour(UNREGISTER_SCRIPT)]
        unsafe extern "thiscall" fn unregister_script(_this: *const u32, script: *const u32) -> u32 {
            super::super::mgr::unregister_script(script as u32) as u32
        }

        #[detour(CLEAR_ALL_SCRIPTS)]
        unsafe extern "thiscall" fn clear_all_scripts(_this: *const u32) -> u32 {
            super::super::mgr::clear_all_scripts() as u32
        }

        #[detour(SAVE_SCRIPT_OLD)]
        unsafe extern "thiscall" fn save_script_old(this: *const u32, file: *const i8) -> bool {
            super::super::mgr::save_script(this as u32, file as *const u32)
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztshowscriptmgr detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

mod ztshowscript_detours {
    use openzt_detour::generated::ztshowscript::{ADD_ITEM, CLEAR_ALL, CONSTRUCTOR, DESTRUCTOR, GET_ITEM, GET_ITEM_BY_TRICK_ID, INIT, LOAD, REMOVE_ITEM, SIZE};
    use openzt_detour::generated::{
        ztshowscriptitem::{CONSTRUCTOR_0 as ITEM_CONSTRUCTOR, CONSTRUCTOR_1 as ITEM_COPY_CONSTRUCTOR, LOAD_1 as ITEM_LOAD},
        ztshowscriptmgr::GET_SHOW_SCRIPT_ITEMS as SCRIPT_MGR_GET_SHOW_SCRIPT_ITEMS,
        ztunittype::GET_TRICK_LIST,
    };
    use crate::ztshow::script::{ITEM_INIT, SHOW_MGR_GET_SHOW_SCRIPT_ITEMS};
    use openzt_detour_macro::detour_mod;
    use tracing::error;

    #[detour_mod]
    mod detours {
        use super::*;

        #[detour(GET_TRICK_LIST)]
        unsafe extern "thiscall" fn get_trick_list(this: *const u32, out: *const i32) {
            super::super::item::unit_type_trick_list(this as u32, out as u32);
        }

        #[detour(SCRIPT_MGR_GET_SHOW_SCRIPT_ITEMS)]
        unsafe extern "stdcall" fn get_show_script_items(out: *const u32, type_id: u32) {
            super::super::item::show_script_items(out as u32, type_id);
        }

        #[detour(SHOW_MGR_GET_SHOW_SCRIPT_ITEMS)]
        unsafe extern "stdcall" fn show_mgr_get_show_script_items(out: *const u32, type_id: u32) {
            super::super::item::show_script_items(out as u32, type_id);
        }

        #[detour(ITEM_CONSTRUCTOR)]
        unsafe extern "thiscall" fn item_constructor(this: *const u32, item_type: u32) -> *const u32 {
            super::super::item::construct_item(this as u32, item_type) as *const u32
        }

        #[detour(ITEM_COPY_CONSTRUCTOR)]
        unsafe extern "thiscall" fn item_copy_constructor(this: *const u32, source: u32) -> *const u32 {
            super::super::item::copy_item(this as u32, source) as *const u32
        }

        #[detour(CONSTRUCTOR)]
        unsafe extern "thiscall" fn constructor(this: *const u32, script_type: u32, register: bool) -> *const u32 {
            super::super::mgr::construct_script(this as u32, script_type, register) as *const u32
        }

        #[detour(DESTRUCTOR)]
        unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
            super::super::mgr::destruct_script(this as u32) as *const u32
        }

        #[detour(INIT)]
        unsafe extern "thiscall" fn init_script(this: *const u32) -> u32 {
            u32::from(super::super::mgr::init_script(this as u32))
        }

        #[detour(ITEM_INIT)]
        unsafe extern "thiscall" fn init_item(this: *const u32) -> bool {
            super::super::item::init_item(this as u32)
        }

        #[detour(ITEM_LOAD)]
        unsafe extern "thiscall" fn load_item(this: *const u32, config: *const u32, section: *const i8) -> bool {
            super::super::item::load_item(this as u32, config as u32, section as u32)
        }

        #[detour(SIZE)]
        unsafe extern "thiscall" fn size(this: *const u32) -> i32 {
            super::super::mgr::size(this as u32)
        }

        #[detour(CLEAR_ALL)]
        unsafe extern "thiscall" fn clear_all(this: *const u32) {
            super::super::mgr::clear_all(this as u32);
        }

        #[detour(GET_ITEM)]
        unsafe extern "thiscall" fn get_item(this: *const u32, index: u16) -> u32 {
            super::super::mgr::get_item(this as u32, index)
        }

        #[detour(GET_ITEM_BY_TRICK_ID)]
        unsafe extern "thiscall" fn get_item_by_trick_id(this: *const u32, trick_id: u16) -> u32 {
            super::super::mgr::get_item_by_trick_id(this as u32, trick_id)
        }

        #[detour(REMOVE_ITEM)]
        unsafe extern "thiscall" fn remove_item(this: *const u32, index: u16) -> u32 {
            super::super::mgr::remove_item(this as u32, index) as u32
        }

        #[allow(improper_ctypes_definitions)]
        #[detour(ADD_ITEM)]
        unsafe extern "thiscall" fn add_item(this: *const u32, item: [u8; 0x7c]) -> u32 {
            let item = unsafe { &*(item.as_ptr() as *const super::super::item::ZTShowScriptItemRaw) };
            super::super::mgr::add_item(this as u32, item)
        }

        #[detour(LOAD)]
        unsafe extern "thiscall" fn load(this: *const u32, file: *const u32, version: u32) -> bool {
            let Some((id, script)) = super::super::script::read_script(file, version) else { return false };
            let mut state = super::super::mgr::STATE.lock().unwrap();
            state.aliases.insert(this as u32, id);
            state.scripts.insert(id, script);
            crate::util::save_to_memory::<u16>(this as u32 + 4, id);
            true
        }
    }

    pub fn init() {
        if let Err(e) = unsafe { detours::init_detours() } {
            error!("Failed to initialise ztshowscript detours: {e:?}");
        }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::status()
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    /// Objects the `GET_SCRIPT` hook answers with in place of the synthetic handle, by script id. Vanilla bodies walk
    /// the item list at `+0x10` of what `getScript` returns, so a vanilla side needs a real object there.
    pub(crate) static SCRIPT_OBJECTS: std::sync::Mutex<Vec<(u16, u32)>> = std::sync::Mutex::new(Vec::new());

    pub(super) fn script_object(id: u16) -> Option<u32> {
        SCRIPT_OBJECTS.lock().unwrap().iter().find(|(script, _)| *script == id).map(|&(_, object)| object)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        let mut status = super::ztshowscriptmgr_detours::detour_status();
        status.extend(super::ztshowscript_detours::detour_status());
        status
    }

    pub(crate) fn reset_state() {
        clear_all_scripts();
        STATE.lock().unwrap().next_id_counter = 0;
    }

    pub(crate) fn fresh_encoded() -> Vec<u8> {
        mgr::encode_mgr(&mgr::ShowScriptMgrState::default())
    }

    pub(crate) fn registered_script_count() -> usize {
        STATE.lock().unwrap().scripts.len()
    }

    pub(crate) fn edit_script(id: u16, edit: impl FnOnce(&mut super::script::ShowScriptData)) {
        if let Some(script) = STATE.lock().unwrap().scripts.get_mut(&id) {
            edit(script);
        }
    }

    /// `(trick id, current satisfaction)` of each item of script `id`.
    pub(crate) fn item_satisfaction(id: u16) -> Vec<(u16, u32)> {
        STATE.lock().unwrap().scripts.get(&id).map_or_else(Vec::new, |script| script.items.iter().map(|item| (item.id, item.current_satisfaction)).collect())
    }

    pub(crate) fn snapshot_script(id: u16) -> Option<super::script::ShowScriptData> {
        STATE.lock().unwrap().scripts.get(&id).cloned()
    }

    pub(crate) fn restore_script(id: u16, script: Option<super::script::ShowScriptData>) {
        let mut state = STATE.lock().unwrap();
        match script {
            Some(script) => state.scripts.insert(id, script),
            None => state.scripts.remove(&id),
        };
    }

    pub(crate) fn all_script_ids() -> Vec<u16> {
        STATE.lock().unwrap().scripts.keys().copied().collect()
    }

    pub(crate) fn snapshot_encoded() -> Vec<u8> {
        mgr::encode_mgr(&STATE.lock().unwrap())
    }

    pub(crate) fn next_id_counter() -> u16 {
        STATE.lock().unwrap().next_id_counter
    }

    pub(crate) fn raw_item_matching_type(item_type: u32, trick_id: u16) -> ZTShowScriptItemRaw {
        ZTShowScriptItemRaw {
            _vtable: 0,
            default_available: 0,
            visible: 1,
            id: trick_id,
            species_type_id: item_type,
            trick_type: 0xffff_ffff,
            name: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            anim: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            keeper_pre_trick: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            keeper_post_trick: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            building: 0,
            complexity: 1,
            return_to_keeper: 0,
            _pad: [0; 3],
            satisfaction: 1,
            satisfaction_delta: 1,
            current_satisfaction: 1,
            minimum_depth: 1,
            normal_help_id: 0,
            grayed_help_id: 0,
            normal_icon: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            grayed_icon: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
        }
    }

    pub(crate) fn raw_item_with_mirror(item_type: u32, trick_id: u16, satisfaction: u32, current_satisfaction: u32) -> ZTShowScriptItemRaw {
        let mut item = raw_item_matching_type(item_type, trick_id);
        item.satisfaction = satisfaction;
        item.current_satisfaction = current_satisfaction;
        item
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::script::*;

    #[test]
    fn next_script_id_wraps_at_0xffff_not_0x10000() {
        let mut counter = 0xfffeu16;
        assert_eq!(next_script_id(&mut counter), 0xffff % 0xffff);
        assert_eq!(counter, 0xffff);
        assert_eq!(next_script_id(&mut counter), 0);
        assert_eq!(counter, 0);
    }

    #[test]
    fn register_get_unregister_roundtrip() {
        let _guard = SHOW_SCRIPT_STORE_TEST_LOCK.lock().unwrap();
        reset_store_for_test();
        let id = register_script(0x1000, 42).unwrap();
        let handle = get_script(id);
        assert_ne!(handle, 0);
        assert_eq!(size(handle), 0);
        assert_eq!(size(0x1000), 0);
        assert!(unregister_script(0x1000));
        assert_eq!(get_script(id), 0, "unregistered id should no longer resolve via getScript");
    }

    #[test]
    fn init_script_resets_the_object_and_its_stored_type() {
        let _guard = SHOW_SCRIPT_STORE_TEST_LOCK.lock().unwrap();
        reset_store_for_test();
        let mut object = [0xcccc_ccccu32; 5];
        let this = object.as_mut_ptr() as u32;
        let id = register_script(this, 42).unwrap();
        assert!(init_script(this));
        assert_eq!(&crate::util::get_from_memory::<[u32; 3]>(this + 4), &[0xcccc_0000, 0xffff_ffff, 0]);
        assert_eq!(script_type_by_id(id), Some(0));
    }

    #[test]
    fn register_script_rejects_null() {
        let _guard = SHOW_SCRIPT_STORE_TEST_LOCK.lock().unwrap();
        reset_store_for_test();
        assert_eq!(register_script(0, 1), None);
    }

    #[test]
    fn add_item_only_inserts_matching_type() {
        let _guard = SHOW_SCRIPT_STORE_TEST_LOCK.lock().unwrap();
        reset_store_for_test();
        let _id = register_script(0x2000, 7).unwrap();
        let matching = raw_item(7, 5);
        let mismatched = raw_item(9, 6);
        assert_eq!(add_item(0x2000, &matching), 0);
        assert_eq!(add_item(0x2000, &mismatched), 0);
        assert_eq!(size(0x2000), 1, "only the type-matching item should have been inserted");
        let item_ptr = get_item(0x2000, 0);
        assert_ne!(item_ptr, 0, "found item should return a real, non-null pointer, not a boolean sentinel");
        let raw = unsafe { &*(item_ptr as *const ZTShowScriptItemRaw) };
        assert_eq!(raw.id, 5);
        assert_eq!(raw.species_type_id, 7);
        assert_eq!(get_item(0x2000, 1), 0, "out-of-range index should return 0");
        let found_ptr = get_item_by_trick_id(0x2000, 5);
        assert_ne!(found_ptr, 0, "found item should return a real, non-null pointer, not a boolean sentinel");
        let raw = unsafe { &*(found_ptr as *const ZTShowScriptItemRaw) };
        assert_eq!(raw.id, 5);
        assert_eq!(raw.species_type_id, 7);
        assert_eq!(get_item_by_trick_id(0x2000, 6), 0, "not found should return 0, matching vanilla's real getItemByTrickID");
    }

    #[test]
    fn remove_and_clear_items() {
        let _guard = SHOW_SCRIPT_STORE_TEST_LOCK.lock().unwrap();
        reset_store_for_test();
        register_script(0x3000, 1).unwrap();
        add_item(0x3000, &raw_item(1, 1));
        add_item(0x3000, &raw_item(1, 2));
        assert_eq!(size(0x3000), 2);
        assert!(remove_item(0x3000, 0));
        assert_eq!(size(0x3000), 1);
        assert!(!remove_item(0x3000, 5), "out-of-range index should fail");
        clear_all(0x3000);
        assert_eq!(size(0x3000), 0);
    }

    #[test]
    fn encode_decode_item_roundtrip_matches_wire_format() {
        let mut item = ShowScriptItem::default();
        item.id = 7;
        item.species_type_id = 3;
        item.name = "trick".to_string();
        item.satisfaction = 99;
        let bytes = encode_item(&item);
        assert_eq!(bytes[0], item.default_available as u8);
        assert_eq!(bytes[1], item.visible as u8);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), item.id);
        assert_eq!(u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]), item.species_type_id);
        assert_eq!(u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]), item.trick_type);
        let name_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        assert_eq!(name_len, item.name.len());
        assert_eq!(&bytes[16..16 + name_len], item.name.as_bytes());
    }

    #[test]
    fn encode_mgr_orders_scripts_ascending_by_id() {
        let mut state = mgr::ShowScriptMgrState::default();
        state.scripts.insert(5, ShowScriptData { unused_8: 0xffff_ffff, script_type: 1, items: Vec::new() });
        state.scripts.insert(2, ShowScriptData { unused_8: 0xffff_ffff, script_type: 1, items: Vec::new() });
        state.next_id_counter = 5;
        let bytes = mgr::encode_mgr(&state);
        assert_eq!(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]), 2, "script count");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 2);
    }

    fn raw_item(item_type: u32, trick_id: u16) -> ZTShowScriptItemRaw {
        ZTShowScriptItemRaw {
            _vtable: 0,
            default_available: 0,
            visible: 1,
            id: trick_id,
            species_type_id: item_type,
            trick_type: 0xffff_ffff,
            name: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            anim: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            keeper_pre_trick: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            keeper_post_trick: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            building: 0,
            complexity: 1,
            return_to_keeper: 0,
            _pad: [0; 3],
            satisfaction: 1,
            satisfaction_delta: 1,
            current_satisfaction: 1,
            minimum_depth: 1,
            normal_help_id: 0,
            grayed_help_id: 0,
            normal_icon: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
            grayed_icon: crate::util::ZTBufferString::from_raw_parts(0, 0, 0),
        }
    }

    #[test]
    fn encode_item_truncates_overlong_strings_at_string_length_cap() {
        let mut item = ShowScriptItem::default();
        item.name = "x".repeat(STRING_LENGTH_CAP as usize + 50);
        let bytes = encode_item(&item);
        let name_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        assert_eq!(name_len, (STRING_LENGTH_CAP - 1) as usize, "encoded length prefix should be truncated to STRING_LENGTH_CAP - 1");
        assert_eq!(&bytes[16..16 + name_len], "x".repeat(name_len).as_bytes());
    }
}
