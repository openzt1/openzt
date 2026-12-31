//! Compares the ports of the app, global, category, config and site-pick functions against vanilla. Each case runs three
//! poles: vanilla's own body through `.vanilla()`, the Rust function called directly, and the address through `.hooked()`
//! (the detour glue). Queries already covered by a class's own tests (`okToTeleportTo`, the site picks and
//! `habitatFacing` scripted inside their goals) are compared here over the live zoo with no scripting.
//!
//! - `APP_CONFIG_DETOURS_ENABLED`: every detour is installed.
//! - `APP_CONFIG_FIXTURE`: `setNeedsOrderRecalculate`, `ZTApp::getApp` (lazy word clear and set),
//!   `ZTGameMgr::startMenuMusicFade`'s gates, `BFCategory::getValue`/`setFromIntList` over hand-built maps and the 20-byte
//!   element destructor.
//! - `APP_CONFIG_LOOKUPS_LIVE`: the `BFConfigFile` lookups over a synthetic config parsed by vanilla, `getValue` over live
//!   entity types, and `habitatFacing`, `okToTeleportTo` and the two site picks over the live zoo.
//! - `BFCONFIGFILE_GETTERS`: `getBlocks`, `getInt`, `getFloat`, `getIntList` and `getFloatList` over edge-case values and
//!   over shipped config files.

use std::collections::BTreeSet;
use std::ffi::CString;
use std::io::Write;

use openzt_detour::generated::{
    bfcategory::{GET_VALUE, SET_FROM_INT_LIST, SET_FROM_STRING_LIST},
    bfconfigfile::{GET_BLOCKS, GET_FLOAT, GET_FLOAT_LIST, GET_INT, GET_INT_LIST, GET_KEYS, GET_STRING, GET_STRING_LIST, GET_STRING_LIST_PTR},
    bfentitytype::{CONVERT_LIST_TO_INTS, CONVERT_STRING_TO_ID},
    poolalloc::{ALLOCATE, DEALLOCATE},
    standalone::{
        ELEM20_DESTROY_FLAG_0X500EB1, HABITAT_FACING, OK_TO_TELEPORT_TO, OPERATOR_NEW, PICK_ATTRACTIVE_ATTRACTION, PICK_ATTRACTIVE_HABITAT,
        SET_NEEDS_ORDER_RECALCULATE,
    },
    ztapp::GET_APP,
    ztgamemgr::START_MENU_MUSIC_FADE_2,
};
use tracing::error;

use crate::ztgamemgr_menumusichandler::live_support as menumusichandler_live_support;
use crate::{
    bfcategory, bfconfigfile,
    bfentity::geometry::{get_tile, world_map},
    bfmap,
    bfunittype::ScratchConfig,
    globals::{get_module_base, globals},
    leaf_queries,
    reimplementation_tests::{
        fake_object::{class, FakeObject},
        harness::{finish_test, with_ports_off, write_success_line},
        synthetic_config::SyntheticConfig,
    },
    std_trees, std_vectors,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_int_map_insert, rb_tree_destroy, rb_validate, set_members, walk_nodes, MAP_NODE_SIZE},
    vanilla_string::c_string_bytes,
    ztgame::mgr::ZTGameMgr,
    ztgoalsite, ztgoalwater,
    ztmegatilemgr::{entity_type_matches, RVA_SCENERY_TYPE_CHECK_ARG},
    ztguest::live_support::{habitat_facing, FACING_DIRECTION},
};

const MAX_FAILURES: usize = 40;
const RNG_SEED_RVA: u32 = 0x0023_8060;
const FREELIST_TABLE_RVA: u32 = 0x0023_8000;
const GAME_MGR_MENU_MUSIC_HANDLER: usize = 0x11a4;
const ENTITY_TYPE: u32 = 0x128;
const TYPE_ESTHETIC: u32 = 0x154;
const REGISTRY_KEY: u32 = 0x10;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

pub(crate) fn run_app_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "APP_CONFIG_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = bfcategory::live_support::detour_status()
        .into_iter()
        .chain(bfconfigfile::live_support::detour_status())
        .chain(crate::leaf_queries::live_support::detour_status())
        .chain(crate::ztgame::mgr::live_support::music_detour_status())
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = format!("detours not enabled: {disabled:?}");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {test_name}: {msg}\n").as_bytes());
        }
        true
    }
}

fn compare<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, vanilla: T, port: T, hooked: T) {
    if failures.len() >= MAX_FAILURES {
        return;
    }
    if vanilla != port {
        failures.push(format!("{label}: vanilla={vanilla:?} port={port:?}"));
    } else if vanilla != hooked {
        failures.push(format!("{label}: vanilla={vanilla:?} hooked={hooked:?}"));
    }
}

#[derive(Clone, Copy, Debug)]
enum Pole {
    Vanilla,
    Port,
    Hooked,
}

const POLES: [Pole; 3] = [Pole::Vanilla, Pole::Port, Pole::Hooked];

fn each_pole<T: PartialEq + std::fmt::Debug>(failures: &mut Vec<String>, label: &str, mut run: impl FnMut(Pole) -> T) -> T {
    let [vanilla, port, hooked] = POLES.map(&mut run);
    compare(failures, label, &vanilla, &port, &hooked);
    vanilla
}

fn check_order_flag(failures: &mut Vec<String>) -> usize {
    let address = base() + leaf_queries::NEEDS_ORDER_RECALCULATE_RVA;
    let saved: u32 = get_from_memory(address);
    let values = [0u8, 1, 2, 0x7f, 0x80, 0xff];
    for value in values {
        each_pole(failures, &format!("setNeedsOrderRecalculate({value:#x})"), |pole| {
            save_to_memory(address, 0x5a5a_5a5au32);
            match pole {
                Pole::Vanilla => unsafe { SET_NEEDS_ORDER_RECALCULATE.vanilla()(value) },
                Pole::Port => leaf_queries::set_needs_order_recalculate(value),
                Pole::Hooked => unsafe { SET_NEEDS_ORDER_RECALCULATE.hooked()(value) },
            }
            get_from_memory::<u32>(address)
        });
    }
    save_to_memory(address, saved);
    values.len()
}

fn check_app(failures: &mut Vec<String>) {
    let word = base() + leaf_queries::APP_RVA + leaf_queries::APP_LAZY_WORD_OFFSET;
    let saved: u32 = get_from_memory(word);
    for start in [0u32, 0x1234_5678, saved] {
        each_pole(failures, &format!("getApp(word {start:#x})"), |pole| {
            save_to_memory(word, start);
            let app = match pole {
                Pole::Vanilla => unsafe { GET_APP.vanilla()() as u32 },
                Pole::Port => leaf_queries::app(),
                Pole::Hooked => unsafe { GET_APP.hooked()() as u32 },
            };
            (app, get_from_memory::<u32>(word))
        });
    }
    save_to_memory(word, saved);
}

/// `isPlaying` of the fake sounds below.
unsafe extern "thiscall" fn fake_is_playing(_this: *const u32) -> bool {
    true
}

unsafe extern "thiscall" fn fake_is_stopped(_this: *const u32) -> bool {
    false
}

/// `startMenuMusicFade`: its gates (no handler, already fading, no sound, a sound that is not playing) and the arming of
/// the fade. `startFade` calls slot `+0x50` of the sound's vtable, `SNDSound::isPlaying` (`0x004074a5`), which jumps to
/// slot `+0x50` of the vtable of the object at `+0x4`. A fake sound has the real method in its own slot and a fake object
/// behind it.
fn check_menu_music_fade(failures: &mut Vec<String>) {
    const IS_PLAYING_SLOT: usize = 0x50 / 4;
    const SND_SOUND_IS_PLAYING_RVA: u32 = 0x0000_74a5;
    let mut playing_vtable = [0u32; IS_PLAYING_SLOT + 1];
    playing_vtable[IS_PLAYING_SLOT] = fake_is_playing as *const () as u32;
    let mut stopped_vtable = [0u32; IS_PLAYING_SLOT + 1];
    stopped_vtable[IS_PLAYING_SLOT] = fake_is_stopped as *const () as u32;
    let playing_buffer = [playing_vtable.as_ptr() as u32];
    let stopped_buffer = [stopped_vtable.as_ptr() as u32];
    let mut sound_vtable = [0u32; IS_PLAYING_SLOT + 1];
    sound_vtable[IS_PLAYING_SLOT] = base() + SND_SOUND_IS_PLAYING_RVA;
    let sound_vtable = sound_vtable.as_ptr() as u32;
    let playing = [sound_vtable, playing_buffer.as_ptr() as u32];
    let stopped = [sound_vtable, stopped_buffer.as_ptr() as u32];
    let empty = [sound_vtable, 0];
    let [playing, stopped, empty] = [&playing, &stopped, &empty].map(|sound| sound.as_ptr() as u32);

    let mut manager = FakeObject::<class::ZtGameMgr>::new();
    for (label, handler_start, arms) in [
        ("no handler", None, false),
        ("fading", Some([playing, 1, 0x55, 0, 0]), false),
        ("no sound", Some([0, 0, 0x55, 0, 0]), false),
        ("sound without a buffer", Some([empty, 0, 0x55, 0, 0]), false),
        ("stopped", Some([stopped, 0, 0x55, 0, 0]), false),
        ("playing", Some([playing, 0, 0x55, 0, 0]), true),
    ] {
        let left = each_pole(failures, &format!("startMenuMusicFade({label})"), |pole| {
            let mut handler = handler_start.unwrap_or_default();
            let handler_address = if handler_start.is_some() { handler.as_mut_ptr() as u32 } else { 0 };
            manager.write::<u32>(GAME_MGR_MENU_MUSIC_HANDLER, handler_address);
            let this = manager.addr() as *const u32;
            match pole {
                Pole::Vanilla => unsafe { START_MENU_MUSIC_FADE_2.vanilla()(this) },
                Pole::Port => unsafe { ref_from_memory::<ZTGameMgr>(this) }.start_menu_music_fade(),
                Pole::Hooked => unsafe { START_MENU_MUSIC_FADE_2.hooked()(this) },
            }
            handler
        });
        // The detoured `startFade` is on the wrapper's path, so compare real vanilla's arming through its trampoline.
        if let Some(mut handler) = handler_start {
            menumusichandler_live_support::real_start_fade(handler.as_mut_ptr() as *const u32);
            if handler != left {
                failures.push(format!("startFade({label}): real vanilla left {handler:x?}, expected {left:x?}"));
            }
        }
        let untouched = handler_start.unwrap_or_default();
        let armed = (left[1] & 0xff, left[2]) == (1, 0);
        if (arms && !armed) || (!arms && left != untouched) {
            failures.push(format!("startMenuMusicFade({label}): handler left as {left:x?}"));
        }
    }
}

/// An empty vanilla `map<int, int>` whose head node comes from the pool.
struct CategoryMap(Box<[u32; 3]>);

impl CategoryMap {
    fn new(entries: &[(i32, u32)]) -> Self {
        let head = vanilla_pool::allocate_small(MAP_NODE_SIZE);
        save_to_memory(head, [0u32, 0, head, head, 0, 0]);
        let map = CategoryMap(Box::new([head, 0, 0]));
        for &(key, value) in entries {
            rb_int_map_insert(map.address(), key, value);
        }
        map
    }

    fn address(&self) -> u32 {
        self.0.as_ptr() as u32
    }

    /// Keys, values and colours in order, after checking the tree's structure.
    fn dump(&self) -> Result<Vec<(i32, u32, u8)>, String> {
        rb_validate(self.address())?;
        Ok(walk_nodes(get_from_memory(self.address()))
            .map(|node| (get_from_memory(node + 0x10), get_from_memory(node + 0x14), get_from_memory(node)))
            .collect())
    }
}

impl Drop for CategoryMap {
    fn drop(&mut self) {
        rb_tree_destroy(self.address(), MAP_NODE_SIZE);
    }
}

fn check_get_value(failures: &mut Vec<String>, map: u32, id: i32) {
    compare(
        failures,
        &format!("getValue({map:#x}, {id})"),
        unsafe { GET_VALUE.vanilla()(map as *const u32, id) },
        bfcategory::get_value(map, id),
        unsafe { GET_VALUE.hooked()(map as *const u32, id) },
    );
}

/// A vanilla pool buffer holding `words`, as the `vector<int>` `setFromIntList` takes by value.
fn pool_words(words: &[i32]) -> (u32, u32) {
    if words.is_empty() {
        return (0, 0);
    }
    let bytes = words.len() as u32 * 4;
    let buffer = unsafe { ALLOCATE.original()(bytes) } as u32;
    for (index, &word) in words.iter().enumerate() {
        save_to_memory(buffer + index as u32 * 4, word);
    }
    (buffer, buffer + bytes)
}

fn check_category(failures: &mut Vec<String>) -> usize {
    let entries: Vec<(i32, u32)> = [5, -3, 0, 9, 10, 100, i32::MIN, i32::MAX].iter().map(|&key| (key, (key as u32).wrapping_mul(3) ^ 0x55)).collect();
    let mut cases = 0;
    for map in [CategoryMap::new(&[]), CategoryMap::new(&entries)] {
        for id in [i32::MIN, i32::MIN + 1, -4, -3, -2, 0, 1, 4, 5, 6, 9, 10, 11, 99, 100, 101, i32::MAX - 1, i32::MAX] {
            check_get_value(failures, map.address(), id);
            cases += 1;
        }
    }

    let long: Vec<i32> = (0..80).flat_map(|index| [(index * 37) % 53 - 20, index]).collect();
    let lists: [&[i32]; 6] = [&[], &[7], &[7, 1], &[7, 1, 7, 2, -5, 3], &[9, 90, 2, 20, 0], &long];
    for list in lists {
        for start in [&entries[..0], &entries[..]] {
            let tree = each_pole(failures, &format!("setFromIntList({} words, {} entries)", list.len(), start.len()), |pole| {
                let map = CategoryMap::new(start);
                let (begin, end) = pool_words(list);
                let this = map.address() as *const u32;
                match pole {
                    Pole::Vanilla => unsafe { SET_FROM_INT_LIST.vanilla()(this, begin as *const i32, end as i32, end as i32) },
                    Pole::Port => bfcategory::set_from_int_list(map.address(), begin, end, end),
                    Pole::Hooked => unsafe { SET_FROM_INT_LIST.hooked()(this, begin as *const i32, end as i32, end as i32) },
                }
                map.dump()
            });
            if let Err(broken) = tree {
                failures.push(format!("setFromIntList({} words): vanilla left a broken tree: {broken}", list.len()));
            }
            cases += 1;
        }
    }
    cases
}

fn check_element_destructor(failures: &mut Vec<String>) -> usize {
    const BYTES: u32 = 0x18;
    let freelist = base() + FREELIST_TABLE_RVA + ((BYTES - 1) >> 3) * 4;
    let destroy = |pole: Pole, element: u32, flags: u8| match pole {
        Pole::Vanilla => unsafe { ELEM20_DESTROY_FLAG_0X500EB1.vanilla()(element as *const _, flags) },
        Pole::Port => std_vectors::destroy_element_20(element, flags),
        Pole::Hooked => unsafe { ELEM20_DESTROY_FLAG_0X500EB1.hooked()(element as *const _, flags) },
    };
    let mut cases = 0;
    for (bytes, has_buffer) in [(BYTES, true), (BYTES, false), (0x100, true)] {
        each_pole(failures, &format!("elem20 destroy(buffer {has_buffer}, {bytes:#x} bytes)"), |pole| {
            let buffer = if has_buffer { unsafe { ALLOCATE.original()(bytes) as u32 } } else { 0 };
            let element = [0u32, 0, buffer, buffer, buffer + if has_buffer { bytes } else { 0 }];
            let head_before: u32 = get_from_memory(freelist);
            let returned = destroy(pole, element.as_ptr() as u32, 0) == element.as_ptr() as u32;
            let head_after: u32 = get_from_memory(freelist);
            let freed_to_list = head_after != head_before && head_after == buffer;
            if freed_to_list {
                // Take the block back so each pole starts from the same list.
                unsafe { ALLOCATE.original()(bytes) };
            }
            (returned, freed_to_list)
        });
        cases += 1;
    }
    each_pole(failures, "elem20 destroy(delete element)", |pole| {
        let element = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
        save_to_memory(element, [0u32; 5]);
        destroy(pole, element, 1) == element
    });
    cases + 1
}

pub(crate) fn run_app_config_fixture_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "APP_CONFIG_FIXTURE";
    let mut failures = Vec::new();
    let order_cases = check_order_flag(&mut failures);
    check_app(&mut failures);
    check_menu_music_fade(&mut failures);
    let category_cases = check_category(&mut failures);
    let element_cases = check_element_destructor(&mut failures);
    finish_test(&format!("{test_name} ({order_cases} order flag, {category_cases} category, {element_cases} element cases)"), failures, failure_log)
}

const CONFIG_TEXT: &str = "[Alpha]\r\nname = first\r\nname = second\r\nname = third\r\nsingle = x\r\nempty =\r\n\
[beta]\r\nk1 = v1\r\nZ = z\r\na = a\r\nm = 1\r\nb = 2\r\ny = 3\r\n[hollow]\r\n[gamma]\r\nonly = one\r\n";

fn c_string(text: &str) -> CString {
    CString::new(text).expect("no interior NUL")
}

/// A vanilla-allocated `vector<char*>` result: checks it is exactly sized, returns its strings and releases it.
fn take_strings(header: [u32; 3]) -> (bool, Vec<Vec<u8>>) {
    let [begin, end, capacity_end] = header;
    let strings = (begin..end).step_by(4).map(|slot| c_string_bytes(get_from_memory(slot))).collect();
    if begin != 0 {
        unsafe { DEALLOCATE.original()(begin as *const u32, capacity_end - begin) };
    }
    (end == capacity_end, strings)
}

fn check_lookups(failures: &mut Vec<String>) -> usize {
    let synthetic = SyntheticConfig::new(CONFIG_TEXT);
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    if !unsafe { synthetic.attempt_into(config.address()) } {
        failures.push("BFConfigFile::attempt failed on the synthetic config".to_string());
        unsafe { config.tear_down() };
        return 0;
    }
    let this = config.address();
    let names = ["", "Alpha", "alpha", "ALPHA", "beta", "hollow", "gamma", "missing", "name", "single", "empty", "k1", "Z", "z", "a", "m", "only", "zzzz"];
    let names: Vec<CString> = names.iter().map(|name| c_string(name)).collect();
    let mut cases = 0;
    let mut found = 0;
    for section in &names {
        let section_address = section.as_ptr() as u32;
        let label = section.to_string_lossy();
        each_pole(failures, &format!("searchConfigMethod([{label}])"), |pole| {
            let key_slot = section_address;
            let mut out = 0u32;
            let (out_address, key_address) = (&raw mut out, &raw const key_slot);
            let search = bfconfigfile::SEARCH_CONFIG_METHOD;
            let returned = match pole {
                Pole::Vanilla => unsafe { search.vanilla()(this as *const std::ffi::c_void, out_address, key_address.cast()) as u32 },
                Pole::Port => bfconfigfile::search(this, out_address as u32, key_address as u32),
                Pole::Hooked => unsafe { search.hooked()(this as *const std::ffi::c_void, out_address, key_address.cast()) as u32 },
            };
            (returned == out_address as u32, unsafe { out_address.read_volatile() })
        });
        let keys = each_pole(failures, &format!("getKeys([{label}])"), |pole| {
            let mut header = [0xdead_beefu32; 3];
            let out = header.as_mut_ptr() as u32;
            let returned = match pole {
                Pole::Vanilla => unsafe { GET_KEYS.vanilla()(this as *const u32, out as *const u32, section_address as *const u8) as u32 },
                Pole::Port => bfconfigfile::get_keys(this, out, section_address),
                Pole::Hooked => unsafe { GET_KEYS.hooked()(this as *const u32, out as *const u32, section_address as *const u8) as u32 },
            };
            (returned == out, take_strings(unsafe { header.as_ptr().cast::<[u32; 3]>().read_volatile() }))
        });
        found += keys.1 .1.len();
        cases += 2;
        for key in &names {
            let key_address = key.as_ptr() as u32;
            let label = format!("[{label}] {}", key.to_string_lossy());
            each_pole(failures, &format!("getStringListPtr({label})"), |pole| match pole {
                Pole::Vanilla => unsafe { GET_STRING_LIST_PTR.vanilla()(this as *const u32, section_address as *const i8, key_address as *const i8) as u32 },
                Pole::Port => bfconfigfile::get_string_list_ptr(this, section_address, key_address),
                Pole::Hooked => unsafe { GET_STRING_LIST_PTR.hooked()(this as *const u32, section_address as *const i8, key_address as *const i8) as u32 },
            });
            each_pole(failures, &format!("getString({label})"), |pole| {
                let mut value = 0x1357_9bdfu32;
                let out = &raw mut value;
                let ok = match pole {
                    Pole::Vanilla => unsafe { GET_STRING.vanilla()(this as *const u32, section_address as *const u32, key_address as *const u32, out) },
                    Pole::Port => bfconfigfile::get_string(this, section_address, key_address, out as u32),
                    Pole::Hooked => unsafe { GET_STRING.hooked()(this as *const u32, section_address as *const u32, key_address as *const u32, out) },
                };
                (low_byte_bool(u32::from(ok)), unsafe { out.read_volatile() })
            });
            each_pole(failures, &format!("getStringList({label})"), |pole| {
                let mut header = [0xdead_beefu32; 3];
                let out = header.as_mut_ptr();
                let returned = match pole {
                    Pole::Vanilla => unsafe { GET_STRING_LIST.vanilla()(this as *const u32, out, section_address as *const i8, key_address as *const i8) as u32 },
                    Pole::Port => bfconfigfile::get_string_list(this, out as u32, section_address, key_address),
                    Pole::Hooked => unsafe { GET_STRING_LIST.hooked()(this as *const u32, out, section_address as *const i8, key_address as *const i8) as u32 },
                };
                (returned == out as u32, take_strings(unsafe { out.cast::<[u32; 3]>().read_volatile() }))
            });
            cases += 3;
        }
    }
    if found == 0 {
        failures.push("the synthetic config yielded no keys".to_string());
    }
    unsafe {
        config.release();
        config.tear_down();
    }
    cases
}

fn live_entities() -> Vec<u32> {
    let world = globals().ztworldmgr();
    (world.entity_array_start()..world.entity_array_end()).step_by(4).map(get_from_memory::<u32>).filter(|&entity| entity != 0).collect()
}

fn check_live_values(failures: &mut Vec<String>, entities: &[u32]) -> usize {
    // Only scenery types hold a category map at `+0x154`.
    let types: BTreeSet<u32> = entities
        .iter()
        .filter(|&&entity| unsafe { entity_type_matches(entity, RVA_SCENERY_TYPE_CHECK_ARG) })
        .map(|&entity| get_from_memory::<u32>(entity + ENTITY_TYPE))
        .collect();
    if types.is_empty() {
        failures.push("no scenery types in the live zoo".to_string());
    }
    let mut cases = 0;
    for &entity_type in types.iter().take(60) {
        let map = entity_type + TYPE_ESTHETIC;
        for id in -1..24 {
            check_get_value(failures, map, id);
            cases += 1;
        }
    }
    cases
}

/// The live map's tiles, and every habitat that owns one of them.
fn live_tiles_and_habitats() -> (Vec<u32>, Vec<u32>) {
    let Some(map) = world_map() else { return (Vec::new(), Vec::new()) };
    let (width, height): (i32, i32) = (get_from_memory(map + 0x2c), get_from_memory(map + 0x30));
    let manager = globals().zthabitatmgr();
    let mut tiles = Vec::new();
    let mut habitats = Vec::new();
    for y in 0..height {
        for x in 0..width {
            tiles.push(bfmap::get_tile_at(map, x, y));
            let habitat = manager.get_habitat_ptr(x, y);
            if habitat != 0 && !habitats.contains(&habitat) {
                habitats.push(habitat);
            }
        }
    }
    (tiles, habitats)
}

fn check_teleport_tile(failures: &mut Vec<String>, tile: u32) -> bool {
    each_pole(failures, &format!("okToTeleportTo({tile:#x})"), |pole| match pole {
        Pole::Vanilla => unsafe { OK_TO_TELEPORT_TO.vanilla()(tile as *const u32) },
        Pole::Port => ztgoalwater::ok_to_teleport_to(tile),
        Pole::Hooked => unsafe { OK_TO_TELEPORT_TO.hooked()(tile as *const u32) },
    })
}

fn check_teleport(failures: &mut Vec<String>, tiles: &[u32]) -> usize {
    check_teleport_tile(failures, 0);
    let manager = globals().zthabitatmgr();
    let mut allowed = Vec::new();
    let mut cases = 1;
    for &tile in tiles {
        // Vanilla faults on a tile without a habitat.
        if tile == 0 || manager.get_habitat_ptr(get_from_memory(tile + 0x34), get_from_memory(tile + 0x38)) == 0 {
            continue;
        }
        if check_teleport_tile(failures, tile) {
            allowed.push(tile);
        }
        cases += 1;
    }
    for &tile in allowed.iter().take(8) {
        for (offset, bit) in [(0x83, 1u8), (0x83, 2), (0x83, 4), (0x85, 0x20), (0x85, 0x40)] {
            let saved: u8 = get_from_memory(tile + offset);
            save_to_memory(tile + offset, saved | bit);
            check_teleport_tile(failures, tile);
            save_to_memory(tile + offset, saved);
            cases += 1;
        }
    }
    cases
}

fn check_facing(failures: &mut Vec<String>, entities: &[u32]) -> usize {
    let mut cases = 0;
    for &unit in entities.iter().filter(|&&entity| unsafe { get_tile(entity) } != 0).take(150) {
        let saved: u32 = get_from_memory(unit + FACING_DIRECTION);
        for direction in (0..9u32).chain([u32::MAX]) {
            save_to_memory(unit + FACING_DIRECTION, direction);
            each_pole(failures, &format!("habitatFacing({unit:#x}, {direction})"), |pole| match pole {
                Pole::Vanilla => unsafe { HABITAT_FACING.vanilla()(unit as *const u32) as u32 },
                Pole::Port => habitat_facing(unit),
                Pole::Hooked => unsafe { HABITAT_FACING.hooked()(unit as *const u32) as u32 },
            });
            cases += 1;
        }
        save_to_memory(unit + FACING_DIRECTION, saved);
    }
    cases
}

/// A `list<BFEntity*>` of `values`: a head node and one `{next, previous, value}` node each, behind the head pointer.
struct EntityList {
    // fake-size-ok: a list node is three dwords, which is all the pick reads.
    nodes: Vec<[u32; 3]>,
    head: Box<u32>,
}

impl EntityList {
    fn new(values: &[u32]) -> Self {
        let count = values.len() + 1;
        let mut nodes = vec![[0u32; 3]; count];
        let addresses: Vec<u32> = nodes.iter().map(|node| node.as_ptr() as u32).collect();
        for (index, node) in nodes.iter_mut().enumerate() {
            let value = if index == 0 { 0 } else { values[index - 1] };
            *node = [addresses[(index + 1) % count], addresses[(index + count - 1) % count], value];
        }
        EntityList { head: Box::new(addresses[0]), nodes }
    }

    fn address(&self) -> u32 {
        debug_assert_eq!(*self.head, self.nodes[0].as_ptr() as u32);
        std::ptr::from_ref::<u32>(&self.head) as u32
    }
}

fn check_attraction_pick(failures: &mut Vec<String>, tiles: &[u32], entities: &[u32]) -> usize {
    let placed: Vec<u32> = entities.iter().copied().filter(|&entity| unsafe { get_tile(entity) } != 0).collect();
    let lists: Vec<EntityList> = [0, 1, 2, 7, 40, placed.len()]
        .iter()
        .flat_map(|&length| [EntityList::new(&placed[..length.min(placed.len())]), EntityList::new(&placed[placed.len() - length.min(placed.len())..])])
        .collect();
    let mut cases = 0;
    for &tile in tiles.iter().filter(|&&tile| tile != 0).step_by(131) {
        for list in &lists {
            let list = list.address();
            each_pole(failures, &format!("pickAttractiveAttraction({tile:#x}, {list:#x})"), |pole| match pole {
                Pole::Vanilla => unsafe { PICK_ATTRACTIVE_ATTRACTION.vanilla()(tile as *const u32, list as *const _) as u32 },
                Pole::Port => ztgoalsite::pick_attractive_attraction(tile, list),
                Pole::Hooked => unsafe { PICK_ATTRACTIVE_ATTRACTION.hooked()(tile as *const u32, list as *const _) as u32 },
            });
            cases += 1;
        }
    }
    cases
}

fn check_habitat_pick(failures: &mut Vec<String>, tiles: &[u32], habitats: &[u32]) -> (usize, usize) {
    let seed_address = base() + RNG_SEED_RVA;
    let saved_seed: u32 = get_from_memory(seed_address);
    let species: Vec<u32> = walk_nodes(get_from_memory(crate::ztanimaltype::registry_container()))
        .map(|node| get_from_memory(node + REGISTRY_KEY))
        .collect();
    // The favourite of a species some habitat holds takes the bonus; `0` is no species.
    let held: BTreeSet<u32> = habitats
        .iter()
        .flat_map(|&habitat| (get_from_memory::<u32>(habitat + 0x60)..get_from_memory::<u32>(habitat + 0x64)).step_by(4))
        .map(|slot| get_from_memory::<u32>(get_from_memory::<u32>(slot) + 0x1ec))
        .collect();
    let favourites: Vec<u32> = held.into_iter().chain(species.into_iter().take(3)).chain([0]).collect();
    let mut cases = 0;
    let mut picked = 0;
    for count in [0, 1, habitats.len().min(3), habitats.len()] {
        let words = &habitats[..count];
        let begin = words.as_ptr() as u32;
        let header = [begin, begin + count as u32 * 4, begin + count as u32 * 4];
        let list = header.as_ptr() as u32;
        for &tile in tiles.iter().filter(|&&tile| tile != 0).step_by(211) {
            for &favourite in &favourites {
                for seed in [1u32, 0x1234_5678] {
                    // Settles any habitat still waiting for its lazy recalculation.
                    ztgoalsite::pick_attractive_habitat(tile, favourite, list);
                    let (habitat, _) = each_pole(failures, &format!("pickAttractiveHabitat({tile:#x}, {favourite}, {count} habitats, seed {seed:#x})"), |pole| {
                        save_to_memory(seed_address, seed);
                        let habitat = match pole {
                            Pole::Vanilla => unsafe { PICK_ATTRACTIVE_HABITAT.vanilla()(tile as *const u32, favourite, list as *const i32) as u32 },
                            Pole::Port => ztgoalsite::pick_attractive_habitat(tile, favourite, list),
                            Pole::Hooked => unsafe { PICK_ATTRACTIVE_HABITAT.hooked()(tile as *const u32, favourite, list as *const i32) as u32 },
                        };
                        (habitat, get_from_memory::<u32>(seed_address))
                    });
                    picked += usize::from(habitat != 0);
                    cases += 1;
                }
            }
        }
    }
    save_to_memory(seed_address, saved_seed);
    (cases, picked)
}

pub(crate) fn run_app_config_lookups_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "APP_CONFIG_LOOKUPS_LIVE";
    let mut failures = Vec::new();
    let lookup_cases = check_lookups(&mut failures);
    let entities = live_entities();
    let (tiles, habitats) = live_tiles_and_habitats();
    let value_cases = check_live_values(&mut failures, &entities);
    let teleport_cases = check_teleport(&mut failures, &tiles);
    let facing_cases = check_facing(&mut failures, &entities);
    let attraction_cases = check_attraction_pick(&mut failures, &tiles, &entities);
    let (habitat_cases, picked) = check_habitat_pick(&mut failures, &tiles, &habitats);
    if picked == 0 {
        failures.push(format!("pickAttractiveHabitat never chose among {} habitats", habitats.len()));
    }
    finish_test(
        &format!(
            "{test_name} ({lookup_cases} lookup, {value_cases} value, {teleport_cases} teleport, {facing_cases} facing, {attraction_cases} attraction, {habitat_cases} habitat pick cases ({picked} chosen))"
        ),
        failures,
        failure_log,
    )
}

/// The blocks of a parsed config that clearing its section map releases: each section node, its key map's head, each
/// key node and each pooled value buffer, in map order, with the size each goes back under.
fn config_blocks(config: u32) -> Vec<(u32, u32)> {
    let mut blocks = Vec::new();
    for section in walk_nodes(get_from_memory(config)) {
        let keys: u32 = get_from_memory(section + 0x14);
        blocks.push((section, bfconfigfile::TREE_NODE_SIZE));
        blocks.push((keys, bfconfigfile::TREE_NODE_SIZE));
        for key in walk_nodes(keys) {
            blocks.push((key, bfconfigfile::TREE_NODE_SIZE));
            let (begin, capacity_end): (u32, u32) = (get_from_memory(key + 0x14), get_from_memory(key + 0x1c));
            if begin != 0 && capacity_end - begin <= vanilla_pool::SMALL_BLOCK_LIMIT {
                blocks.push((begin, capacity_end - begin));
            }
        }
    }
    blocks
}

/// For each size class the blocks use, the order its freelist now hands them back in, as indices into `blocks`.
fn freed_order(blocks: &[(u32, u32)]) -> Vec<(u32, Vec<usize>)> {
    let classes: BTreeSet<u32> = blocks.iter().map(|&(_, size)| (size - 1) >> 3).collect();
    classes
        .into_iter()
        .map(|class| {
            let mut order = Vec::new();
            let mut node: u32 = get_from_memory(base() + FREELIST_TABLE_RVA + class * 4);
            while node != 0 && order.len() < blocks.len() {
                let Some(index) = blocks.iter().position(|&(block, size)| block == node && (size - 1) >> 3 == class) else {
                    break;
                };
                order.push(index);
                node = get_from_memory(node);
            }
            (class, order)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Teardown {
    EraseSubtree,
    Clear,
    Destroy,
}

/// Every entry of the config string table: the string and its reference count.
fn string_table_entries() -> Vec<(Vec<u8>, u32)> {
    let head: u32 = get_from_memory(bfconfigfile::string_table());
    crate::vanilla_rbtree::walk_nodes(head)
        .map(|node| {
            let (begin, end): (u32, u32) = (get_from_memory(node + 0x10), get_from_memory(node + 0x14));
            ((begin..end).map(get_from_memory::<u8>).collect(), get_from_memory(node + 0x1c))
        })
        .collect()
}

static SIM_CALLS: std::sync::Mutex<Vec<(u32, u32, u32)>> = std::sync::Mutex::new(Vec::new());

extern "thiscall" fn record_sim_update<const SLOT: u32>(this: u32, dt: u32) {
    SIM_CALLS.lock().unwrap().push((this, SLOT, dt));
}

/// `ZTAPP_UPDATE_SIM`: the managers ticked and their order, against vanilla's `ZTApp::updateSim`, with each manager
/// global pointing at a recording stand-in for the call.
pub(crate) fn run_ztapp_update_sim_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztapp::UPDATE_SIM;

    let test_name = "ZTAPP_UPDATE_SIM";
    let mut failures: Vec<String> = Vec::new();

    let mut vtable = [0u32; 0x60 / 4];
    vtable[0x4 / 4] = record_sim_update::<0x4> as *const () as u32;
    vtable[0x8 / 4] = record_sim_update::<0x8> as *const () as u32;
    vtable[0x14 / 4] = record_sim_update::<0x14> as *const () as u32;
    vtable[0x20 / 4] = record_sim_update::<0x20> as *const () as u32;
    vtable[0x50 / 4] = record_sim_update::<0x50> as *const () as u32;
    // Each manager is its vtable pointer and the game manager's running byte.
    let mut managers = [[vtable.as_ptr() as u32, 1u32]; 6];
    let mut app = vec![0u32; 0x500 / 4];
    let globals: Vec<u32> = crate::ztapp::SIM_MANAGERS.iter().map(|&(rva, _)| get_module_base("zoo.exe") as u32 + rva).collect();
    let saved: Vec<u32> = globals.iter().map(|&at| get_from_memory(at)).collect();

    for (held, running) in [(0u32, 1u32), (1, 1), (0, 0), (0, 0x100), (1, 0)] {
        app[0x440 / 4] = held;
        managers[0][1] = running;
        for (&at, manager) in globals.iter().zip(&managers) {
            save_to_memory(at, manager.as_ptr() as u32);
        }
        let run = |port: bool| {
            SIM_CALLS.lock().unwrap().clear();
            if port {
                unsafe { crate::ztapp::update_sim(app.as_ptr() as u32, 17) };
            } else {
                unsafe { UPDATE_SIM.vanilla()(app.as_ptr(), 17) };
            }
            SIM_CALLS.lock().unwrap().clone()
        };
        let (real, port) = (run(false), run(true));
        for (&at, &value) in globals.iter().zip(&saved) {
            save_to_memory(at, value);
        }
        let expected = if held == 0 && running & 0xff != 0 { 6 } else { 0 };
        if real != port || real.len() != expected {
            failures.push(format!("held {held} running {running:#x}: real {real:x?}, port {port:x?}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTHELICOPTERTYPE_SYMBOLS`: the three lazy symbol strings, their address and text, against vanilla's builders.
pub(crate) fn run_helicopter_symbols_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::zthelicoptertype::{GET_FLY_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL_AIR, GET_IDLE_ANIM_SYMBOL_GROUND};

    use crate::zthelicopter::{lazy_symbol, FLY_SYMBOL, IDLE_AIR_SYMBOL, IDLE_GROUND_SYMBOL};

    let test_name = "ZTHELICOPTERTYPE_SYMBOLS";
    let mut failures: Vec<String> = Vec::new();
    let mut built = 0;
    for (name, symbol, def) in [("ground", IDLE_GROUND_SYMBOL, GET_IDLE_ANIM_SYMBOL_GROUND), ("air", IDLE_AIR_SYMBOL, GET_IDLE_ANIM_SYMBOL_AIR), ("fly", FLY_SYMBOL, GET_FLY_ANIM_SYMBOL)] {
        let base = get_module_base("zoo.exe") as u32;
        // A symbol nothing has asked for yet is built by the port; vanilla then finds it built.
        built += u32::from(get_from_memory::<u8>(base + symbol.guard_rva) & 1 == 0);
        let port = lazy_symbol(symbol);
        let real = unsafe { def.vanilla()() } as u32;
        let hooked = unsafe { def.hooked()() } as u32;
        let text = crate::vanilla_string::c_string_bytes(base + symbol.text_rva);
        let (begin, end): (u32, u32) = (get_from_memory(port), get_from_memory(port + 4));
        let held: Vec<u8> = (begin..end).map(get_from_memory::<u8>).collect();
        if port != real || port != hooked || held != text || text.is_empty() || get_from_memory::<u8>(end) != 0 {
            failures.push(format!("{name}: port {port:#x} real {real:#x} hooked {hooked:#x}, holds {held:?}, text {text:?}"));
        }
    }
    finish_test(&format!("{test_name} ({built} built by the port)"), failures, failure_log)
}

/// `ZTADVTERRAINMGR_START_D3D`: the surface, device, surface description and channel masks vanilla and the port leave
/// in a blank terrain manager, on the first call and on a second that replaces them.
pub(crate) fn run_start_d3d_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztadvterrainmgr::START_D3D;

    let test_name = "ZTADVTERRAINMGR_START_D3D";
    let mut failures: Vec<String> = Vec::new();
    let mut managers = [[0u32; 0x100 / 4], [0u32; 0x100 / 4]];
    let [real, port] = &mut managers;
    let (real, port) = (real.as_ptr(), port.as_ptr());
    let mut successes = 0;
    for round in 0..2 {
        let results = [unsafe { START_D3D.vanilla()(real) }, unsafe { START_D3D.hooked()(port) }];
        successes += u32::from(results[0]);
        let state = |manager: *const u32| {
            let word = |offset: u32| get_from_memory::<u32>(manager as u32 + offset);
            // The description without its surface pointer (`+0x24` in it), then the masks.
            let desc: Vec<u32> = (0..31).filter(|&index| index != 9).map(|index| word(0x30 + index * 4)).collect();
            let masks: Vec<u32> = (0..5).map(|index| word(0x2c + 0x84 + index * 4)).collect();
            (word(0x28) != 0, word(0xac) != 0, desc, masks)
        };
        if results[0] != results[1] || state(real) != state(port) {
            failures.push(format!("round {round}: results {results:?}, real {:x?}, port {:x?}", state(real), state(port)));
        }
    }
    for manager in [real, port] {
        for offset in [0x28u32, 0xac] {
            let object: u32 = get_from_memory(manager as u32 + offset);
            if object != 0 {
                let release: unsafe extern "system" fn(u32) -> u32 = unsafe { crate::util::virtual_method(object, 0x8) };
                unsafe { release(object) };
            }
        }
    }
    finish_test(&format!("{test_name} ({successes} of 2 succeeded)"), failures, failure_log)
}

/// `BFCONFIGFILE_RELEASE`: releasing a parsed config puts the string table back as it was before the parse and empties
/// the section map, for vanilla's body, the port and the hooked address.
pub(crate) fn run_bfconfigfile_release_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::bfconfigfile::RELEASE;

    let test_name = "BFCONFIGFILE_RELEASE";
    let mut failures: Vec<String> = Vec::new();
    let texts = [
        "[only]
k = v
".to_string(),
        format!("{CONFIG_TEXT}[stage7]
shared = openztRelease
shared = openztRelease
other = openztRelease
openztRelease = x
"),
    ];
    let mut cases = 0;
    for (number, text) in texts.iter().enumerate() {
        let synthetic = SyntheticConfig::new(text);
        for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
            let config = unsafe { ScratchConfig::new_empty() };
            unsafe { config.release() };
            let before = string_table_entries();
            if !unsafe { synthetic.attempt_into(config.address()) } {
                failures.push(format!("config {number}: BFConfigFile::attempt failed"));
                unsafe { config.tear_down() };
                continue;
            }
            let this = config.address();
            if string_table_entries() == before {
                failures.push(format!("config {number}: the parse interned nothing, so the comparison is vacuous"));
            }
            match pole {
                Pole::Vanilla => unsafe { RELEASE.vanilla()(this as *const u32) },
                Pole::Port => bfconfigfile::release(this),
                Pole::Hooked => unsafe { RELEASE.hooked()(this as *const u32) },
            }
            let after = string_table_entries();
            if after != before {
                let differing = after.iter().filter(|entry| !before.contains(entry)).chain(before.iter().filter(|entry| !after.contains(entry))).take(4);
                failures.push(format!("config {number} {pole:?}: the string table differs, e.g. {:?}", differing.collect::<Vec<_>>()));
            }
            if get_from_memory::<u32>(this + 4) != 0 {
                failures.push(format!("config {number} {pole:?}: the section map is not empty"));
            }
            unsafe { config.tear_down() };
            cases += 1;
        }
    }
    finish_test(&format!("{test_name} ({cases} cases)"), failures, failure_log)
}

/// `BFCONFIGFILE_CLEAR_SECTIONS`: `clear` and the destructor of a parsed config's section map release the same blocks in
/// the same order for vanilla's body, the port and the hooked address, and leave the same head. The subtree erase is
/// also run on its own over the root.
pub(crate) fn run_bfconfigfile_clear_sections_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{msvc_std_mapbfconfigsection::CLEAR_0X401E85, msvc_std_tree32::ERASE_SUBTREE_0X40A959};

    let test_name = "BFCONFIGFILE_CLEAR_SECTIONS";
    let mut failures: Vec<String> = Vec::new();
    let long_list: String = (0..40).map(|index| format!("many = v{index}\r\n")).collect();
    let mut texts = vec!["[only]\r\nk = v\r\n".to_string(), format!("{CONFIG_TEXT}[long]\r\n{long_list}")];
    texts.push((0..12).map(|section| format!("[s{section}]\r\n{}", (0..section).map(|key| format!("k{key} = a\r\n").repeat(1 + key % 3)).collect::<String>())).collect());
    let mut cases = 0;
    for (number, text) in texts.iter().enumerate() {
        let synthetic = SyntheticConfig::new(text);
        for teardown in [Teardown::Clear, Teardown::EraseSubtree, Teardown::Destroy] {
            let mut outcomes = Vec::new();
            for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
                let config = unsafe { ScratchConfig::new_empty() };
                unsafe { config.release() };
                if !unsafe { synthetic.attempt_into(config.address()) } {
                    failures.push(format!("config {number}: BFConfigFile::attempt failed"));
                    unsafe { config.tear_down() };
                    continue;
                }
                let this = config.address();
                let mut blocks = config_blocks(this);
                let head: u32 = get_from_memory(this);
                if teardown == Teardown::Destroy {
                    blocks.push((head, bfconfigfile::TREE_NODE_SIZE));
                    match pole {
                        Pole::Vanilla => unsafe { bfconfigfile::DESTRUCTOR_0X4AB2F7.vanilla()(this as *const std::ffi::c_void) },
                        Pole::Port => bfconfigfile::destroy_sections(this),
                        Pole::Hooked => unsafe { bfconfigfile::DESTRUCTOR_0X4AB2F7.hooked()(this as *const std::ffi::c_void) },
                    }
                } else if teardown == Teardown::EraseSubtree {
                    let root: u32 = get_from_memory(head + 4);
                    match pole {
                        Pole::Vanilla => unsafe { ERASE_SUBTREE_0X40A959.vanilla()(this as *const u32, root as *const std::ffi::c_void) },
                        Pole::Port => bfconfigfile::erase_section_subtree(root),
                        Pole::Hooked => unsafe { ERASE_SUBTREE_0X40A959.hooked()(this as *const u32, root as *const std::ffi::c_void) },
                    }
                    save_to_memory(head + 4, 0u32);
                    save_to_memory(head + 8, head);
                    save_to_memory(head + 0xc, head);
                    save_to_memory(this + 4, 0u32);
                } else {
                    match pole {
                        Pole::Vanilla => unsafe { CLEAR_0X401E85.vanilla()(this as *const u32) },
                        Pole::Port => bfconfigfile::clear_sections(this),
                        Pole::Hooked => unsafe { CLEAR_0X401E85.hooked()(this as *const u32) },
                    }
                }
                let emptied = [get_from_memory::<u32>(head + 4) == 0, get_from_memory::<u32>(head + 8) == head, get_from_memory::<u32>(head + 0xc) == head];
                outcomes.push((freed_order(&blocks), emptied, get_from_memory::<u32>(this + 4), blocks.len()));
                // A destroyed map's head is already on the freelist.
                if teardown != Teardown::Destroy {
                    unsafe { config.tear_down() };
                }
            }
            if outcomes.len() == 3 {
                let released: usize = outcomes[0].0.iter().map(|(_, order)| order.len()).sum();
                if released != outcomes[0].3 || outcomes[0] != outcomes[1] || outcomes[0] != outcomes[2] {
                    failures.push(format!("config {number} {teardown:?}: real {:?}, port {:?}, hooked {:?}", outcomes[0], outcomes[1], outcomes[2]));
                }
                cases += 1;
            }
        }
    }
    failures.truncate(MAX_FAILURES);
    finish_test(&format!("{test_name} ({cases} cases)"), failures, failure_log)
}

/// One value per key, over the shapes the number conversions treat differently.
const GETTER_VALUES: &[&str] = &[
    "0", "7", "-7", "+5", "12abc", "abc", "-", "+", "1 2", "99999999999", "-2147483648", "0x1F", "0xff", "0xFFFFFFFF", "0x123456789", "0X1F", "0x",
    "0xZZ", "0x 1F", "0x-1", "0x+1F", "0x-", "0x0x1F", "0x0x", "0x0xZ", "0x-0x10", "-0x10", "0x00", "1.5", "-2.25e1xyz", ".5", "5.", "-.5", "1d3",
    "1D+2", "1.5d-1", "1e", "1e+", "2E2", "1.e5", "e5", ".", "inf", "-inf", "nan", "1.#INF", "1e40", "-1e40", "1e-50", "1e99999", "0e99999", "0.1",
    "3.14159265358979", "16777217", "0+5", "12+3", "1.0000000596046447753906251", "123456789012345678901234567890",
    "0.000000000000000000000000000001234567890123456789012345678", "\t9", "- 3",
];

const GETTER_UNSET: u32 = 0x5a5a_5a5a;

fn getter_config_text() -> String {
    let mut text = "[values]\r\n".to_string();
    for (index, value) in GETTER_VALUES.iter().enumerate() {
        text.push_str(&format!("v{index} = {value}\r\n"));
    }
    text.push_str("[lists]\r\nnone =\r\n");
    for value in GETTER_VALUES {
        text.push_str(&format!("all = {value}\r\n"));
    }
    for index in 0..40 {
        text.push_str(&format!("many = {index}.5\r\n"));
    }
    text.push_str("one = 3\r\nfirst = 4\r\nfirst = 5\r\n[hollow]\r\n[z]\r\nk = 1\r\n[A]\r\nk = 2\r\n");
    text
}

/// A vanilla-allocated `vector` of words: whether it is exactly sized, and its words. Releases it.
fn take_words(header: [u32; 3]) -> (bool, Vec<u32>) {
    let [begin, end, capacity_end] = header;
    let words = (begin..end).step_by(4).map(get_from_memory::<u32>).collect();
    if begin != 0 {
        unsafe { DEALLOCATE.original()(begin as *const u32, capacity_end - begin) };
    }
    (end == capacity_end, words)
}

/// Runs a vector-returning getter over a junk header: whether it returned the header, and what it built there.
fn vector_result(run: impl FnOnce(*mut u32) -> u32) -> (bool, (bool, Vec<u32>)) {
    let mut header = [0xdead_beefu32; 3];
    let out = header.as_mut_ptr();
    let returned = run(out);
    (returned == out as u32, take_words(unsafe { out.cast::<[u32; 3]>().read_volatile() }))
}

fn section_names(failures: &mut Vec<String>, this: u32, label: &str) -> Vec<u32> {
    let blocks = each_pole(failures, &format!("{label} getBlocks"), |pole| {
        vector_result(|out| match pole {
            Pole::Vanilla => unsafe { GET_BLOCKS.vanilla()(this as *const u32, out) as u32 },
            Pole::Port => bfconfigfile::get_blocks(this, out as u32),
            Pole::Hooked => unsafe { GET_BLOCKS.hooked()(this as *const u32, out) as u32 },
        })
    });
    blocks.1 .1
}

/// Compares the four number getters for one key, and returns how many values the key holds.
fn check_number_getters(failures: &mut Vec<String>, this: u32, section: u32, key: u32, label: &str) -> usize {
    each_pole(failures, &format!("{label} getInt"), |pole| {
        let mut value = GETTER_UNSET;
        let out = &raw mut value;
        let found = match pole {
            Pole::Vanilla => unsafe { GET_INT.vanilla()(this as *const u32, section, key, out) },
            Pole::Port => bfconfigfile::get_int(this, section, key, out as u32),
            Pole::Hooked => unsafe { GET_INT.hooked()(this as *const u32, section, key, out) },
        };
        (found, unsafe { out.read_volatile() })
    });
    each_pole(failures, &format!("{label} getFloat"), |pole| {
        let mut value = GETTER_UNSET;
        let out = &raw mut value;
        let found = match pole {
            Pole::Vanilla => unsafe { GET_FLOAT.vanilla()(this as *const u32, section, key, out as *const f32) },
            Pole::Port => bfconfigfile::get_float(this, section, key, out as u32),
            Pole::Hooked => unsafe { GET_FLOAT.hooked()(this as *const u32, section, key, out as *const f32) },
        };
        (found, unsafe { out.read_volatile() })
    });
    let ints = each_pole(failures, &format!("{label} getIntList"), |pole| {
        vector_result(|out| match pole {
            Pole::Vanilla => unsafe { GET_INT_LIST.vanilla()(this as *const u32, out, section as *const i8, key as *const i8) as u32 },
            Pole::Port => bfconfigfile::get_int_list(this, out as u32, section, key),
            Pole::Hooked => unsafe { GET_INT_LIST.hooked()(this as *const u32, out, section as *const i8, key as *const i8) as u32 },
        })
    });
    each_pole(failures, &format!("{label} getFloatList"), |pole| {
        vector_result(|out| match pole {
            Pole::Vanilla => unsafe { GET_FLOAT_LIST.vanilla()(this as *const u32, out, section as *const i8, key as *const i8) as u32 },
            Pole::Port => bfconfigfile::get_float_list(this, out as u32, section, key),
            Pole::Hooked => unsafe { GET_FLOAT_LIST.hooked()(this as *const u32, out, section as *const i8, key as *const i8) as u32 },
        })
    });
    ints.1 .1.len()
}

/// Every key of every section of the parsed config at `this`, plus a missing key and a missing section. Returns the
/// number of keys and of values compared.
fn check_config_getters(failures: &mut Vec<String>, this: u32, name: &str) -> (usize, usize) {
    let missing = c"openztMissing".as_ptr() as u32;
    let (mut keys_checked, mut values) = (0, 0);
    for section in section_names(failures, this, name) {
        let mut header = [0u32; 3];
        bfconfigfile::get_keys(this, header.as_mut_ptr() as u32, section);
        let keys = take_words(unsafe { header.as_ptr().cast::<[u32; 3]>().read_volatile() }).1;
        let section_name = String::from_utf8_lossy(&c_string_bytes(section)).into_owned();
        for &key in keys.iter().chain([&missing]) {
            let label = format!("{name} [{section_name}] {}", String::from_utf8_lossy(&c_string_bytes(key)));
            values += check_number_getters(failures, this, section, key, &label);
            keys_checked += 1;
        }
    }
    values += check_number_getters(failures, this, missing, missing, &format!("{name} missing section"));
    (keys_checked, values)
}

/// The shipped files the number getters are compared over: `economy.cfg` and a spread of each config suffix's listing.
pub(super) fn shipped_config_paths() -> Vec<Vec<u8>> {
    const ECONOMY_CFG_POINTER_RVA: u32 = 0x0024_1bf4;
    let mut paths = vec![c_string_bytes(get_from_memory(base() + ECONOMY_CFG_POINTER_RVA))];
    for suffix in [c".ai", c".cfg", c".scn"] {
        let mut set = Box::new([0u32; 3]);
        let out = set.as_mut_ptr() as u32;
        crate::resource_manager::vanilla_lookup::find(out, None, suffix.as_ptr() as u32);
        let names: Vec<Vec<u8>> = set_members(get_from_memory(out)).map(c_string_bytes).collect();
        rb_tree_destroy(out, crate::std_trees::TREE20_NODE_SIZE);
        let stride = (names.len() / 24).max(1);
        paths.extend(names.into_iter().step_by(stride).take(24));
    }
    paths
}

pub(crate) fn run_bfconfigfile_getters_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCONFIGFILE_GETTERS";
    let mut failures = Vec::new();
    let synthetic = SyntheticConfig::new(&getter_config_text());
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    // Nothing has been loaded yet, so this is the empty config.
    section_names(&mut failures, config.address(), "empty config");

    let (mut keys, mut values) = (0, 0);
    if unsafe { synthetic.attempt_into(config.address()) } {
        (keys, values) = check_config_getters(&mut failures, config.address(), "synthetic");
    } else {
        failures.push("BFConfigFile::attempt failed on the synthetic config".to_string());
    }
    unsafe { config.release() };

    let mut files = 0;
    let paths = shipped_config_paths();
    let available = paths.len();
    for mut path in paths {
        let name = String::from_utf8_lossy(&path).into_owned();
        path.push(0);
        if unsafe { config.attempt(&path) } {
            let (file_keys, file_values) = check_config_getters(&mut failures, config.address(), &name);
            keys += file_keys;
            values += file_values;
            files += 1;
        }
        unsafe { config.release() };
    }
    unsafe { config.tear_down() };
    if files < 10 {
        failures.push(format!("only {files} of {available} shipped configs loaded"));
    }
    failures.truncate(MAX_FAILURES);
    finish_test(&format!("{test_name} ({files} shipped files, {keys} keys, {values} list values)"), failures, failure_log)
}

/// RVA of `BFEntityType`'s global string-to-id map (`0x006435a0`).
const STRING_TO_ID_MAP_RVA: u32 = 0x0024_35a0;

/// Temporarily swaps a fresh `tree32` into `0x006435a0` and restores the game's real map on drop.
struct ScopedStringToIdMap {
    map_addr: u32,
    saved: [u32; 3],
}

impl ScopedStringToIdMap {
    fn new(seed: &[(&str, i32)]) -> Self {
        let map_addr = base() + STRING_TO_ID_MAP_RVA;
        let saved: [u32; 3] = get_from_memory(map_addr);
        std_trees::construct_tree32(map_addr, 0);
        for &(key, id) in seed {
            let s = crate::vanilla_string::VanillaString::new(key);
            let [b, e, c] = s.words();
            let pair = [b, e, c, id as u32];
            std_trees::string_word_map_insert_hint(map_addr, pair.as_ptr() as u32);
        }
        Self { map_addr, saved }
    }

    fn dump(&self) -> Result<Vec<(Vec<u8>, i32)>, String> {
        rb_validate(self.map_addr)?;
        let head: u32 = get_from_memory(self.map_addr);
        Ok(walk_nodes(head)
            .map(|node| (crate::vanilla_string::object_bytes(node + 0x10), get_from_memory::<i32>(node + 0x1c)))
            .collect())
    }
}

impl Drop for ScopedStringToIdMap {
    fn drop(&mut self) {
        crate::vanilla_rbtree::rb_string_map_clear(self.map_addr, &|node| crate::vanilla_string::free_buffer(node + 0x10));
        rb_tree_destroy(self.map_addr, crate::vanilla_rbtree::STRING_MAP_NODE_SIZE);
        save_to_memory(self.map_addr, self.saved);
    }
}

/// `BFENTITYTYPE_CONVERT_STRING_TO_ID_LIVE`: compares `BFEntityType::convertStringToID` (`0x0059779f`) and
/// `BFEntityType::convertListToInts` (`0x00597886`) across `.vanilla()` (with sibling detours off), the Rust port and
/// `.hooked()`, against both the live zoo's real `0x006435a0` map and isolated seeded maps.
pub(crate) fn run_bfentitytype_convert_string_to_id_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const PORTS: &[&str] = &["bfentitytype", "std_trees", "std_containers", "std_vectors"];
    let mut failures = Vec::new();

    // 1. Live read-only lookups against the real global string-to-id map (keys already present + numeric >= 100).
    let map_addr = base() + STRING_TO_ID_MAP_RVA;
    let head: u32 = get_from_memory(map_addr);
    let mut live_names: Vec<CString> = walk_nodes(head)
        .take(12)
        .flat_map(|node| {
            let bytes = crate::vanilla_string::object_bytes(node + 0x10);
            let upper: Vec<u8> = bytes.iter().map(u8::to_ascii_uppercase).collect();
            [CString::new(bytes).ok(), CString::new(upper).ok()].into_iter().flatten()
        })
        .collect();
    for num in ["100", "5000", "99999", "  123"] {
        live_names.push(CString::new(num).unwrap());
    }
    for name in &live_names {
        let ptr = name.as_ptr() as *const u8;
        let van = with_ports_off(PORTS, || unsafe { CONVERT_STRING_TO_ID.vanilla()(ptr) });
        let port = crate::bfentitytype::convert_string_to_id(ptr as u32);
        let hooked = unsafe { CONVERT_STRING_TO_ID.hooked()(ptr) };
        if port != van || hooked != van {
            failures.push(format!("live convertStringToID({name:?}): van={van} port={port} hooked={hooked}"));
        }
    }

    // 2. Isolated convertStringToID tests covering numeric <100, >=100, mixed-case, unknown inserts and empty string.
    let seed = [("lion", 5001), ("zebra", 5002), ("savannah", 7001)];
    let inputs: Vec<CString> = ["100", "99", "0", "-5", "  250", "Lion", "LION", "zebra", "NewKey", "NEWKEY", ""]
        .iter()
        .map(|s| CString::new(*s).unwrap())
        .collect();
    let run_str_pole = |pole: Pole| -> Result<(Vec<i32>, Vec<(Vec<u8>, i32)>), String> {
        let map = ScopedStringToIdMap::new(&seed);
        let mut out = Vec::with_capacity(inputs.len());
        for input in &inputs {
            let ptr = input.as_ptr() as *const u8;
            let id = match pole {
                Pole::Vanilla => with_ports_off(PORTS, || unsafe { CONVERT_STRING_TO_ID.vanilla()(ptr) }),
                Pole::Port => crate::bfentitytype::convert_string_to_id(ptr as u32),
                Pole::Hooked => unsafe { CONVERT_STRING_TO_ID.hooked()(ptr) },
            };
            out.push(id);
        }
        Ok((out, map.dump()?))
    };
    match (run_str_pole(Pole::Vanilla), run_str_pole(Pole::Port), run_str_pole(Pole::Hooked)) {
        (Ok(van), Ok(port), Ok(hooked)) => {
            if port != van {
                failures.push(format!("convertStringToID port != vanilla: {port:?} vs {van:?}"));
            }
            if hooked != van {
                failures.push(format!("convertStringToID hooked != vanilla: {hooked:?} vs {van:?}"));
            }
        }
        (a, b, c) => {
            for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                if let Err(err) = res {
                    failures.push(format!("convertStringToID {name}: {err}"));
                }
            }
        }
    }

    // 3. Isolated convertListToInts tests: null, empty, grow (0->4), shrink (5->2), same-size (3->3).
    let list_cases: &[(&str, Vec<i32>, Option<&[&str]>)] = &[
        ("null_list", vec![77, 88], None),
        ("empty_list", vec![77, 88], Some(&[])),
        ("grow_0_to_4", vec![], Some(&["Lion", "150", "unknown_a", "ZEBRA"])),
        ("shrink_5_to_2", vec![1, 2, 3, 4, 5], Some(&["savannah", "200"])),
        ("same_3_to_3", vec![9, 9, 9], Some(&["99", "100", "lion"])),
    ];
    for (label, initial_out, maybe_names) in list_cases {
        let cstrings: Vec<CString> = maybe_names
            .unwrap_or(&[])
            .iter()
            .map(|s| CString::new(*s).unwrap())
            .collect();
        let ptrs: Vec<u32> = cstrings.iter().map(|s| s.as_ptr() as u32).collect();
        let names_vec = [
            ptrs.as_ptr() as u32,
            ptrs.as_ptr() as u32 + ptrs.len() as u32 * 4,
            ptrs.as_ptr() as u32 + ptrs.len() as u32 * 4,
        ];
        let names_arg = if maybe_names.is_some() { names_vec.as_ptr() as u32 } else { 0 };

        let run_list_pole = |pole: Pole| -> Result<(Vec<i32>, Vec<(Vec<u8>, i32)>), String> {
            let map = ScopedStringToIdMap::new(&seed);
            let mut out_vec = [0u32; 3];
            if !initial_out.is_empty() {
                let bytes = initial_out.len() as u32 * 4;
                let buf = std_vectors::allocate(bytes);
                for (i, &w) in initial_out.iter().enumerate() {
                    save_to_memory(buf + i as u32 * 4, w);
                }
                out_vec = [buf, buf + bytes, buf + bytes];
            }
            let out_addr = out_vec.as_mut_ptr() as u32;
            match pole {
                Pole::Vanilla => with_ports_off(PORTS, || unsafe {
                    CONVERT_LIST_TO_INTS.vanilla()(names_arg as *const i32, out_addr as *const i32)
                }),
                Pole::Port => crate::bfentitytype::convert_list_to_ints(names_arg, out_addr),
                Pole::Hooked => unsafe { CONVERT_LIST_TO_INTS.hooked()(names_arg as *const i32, out_addr as *const i32) },
            }
            let [b, e, _]: [u32; 3] = get_from_memory(out_addr);
            let elems: Vec<i32> = (b..e).step_by(4).map(get_from_memory::<i32>).collect();
            std_vectors::free_buffer(out_addr, std_vectors::WORD_SIZE);
            Ok((elems, map.dump()?))
        };
        match (run_list_pole(Pole::Vanilla), run_list_pole(Pole::Port), run_list_pole(Pole::Hooked)) {
            (Ok(van), Ok(port), Ok(hooked)) => {
                if port != van {
                    failures.push(format!("convertListToInts({label}) port != vanilla: {port:?} vs {van:?}"));
                }
                if hooked != van {
                    failures.push(format!("convertListToInts({label}) hooked != vanilla: {hooked:?} vs {van:?}"));
                }
            }
            (a, b, c) => {
                for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                    if let Err(err) = res {
                        failures.push(format!("convertListToInts({label}) {name}: {err}"));
                    }
                }
            }
        }
    }

    finish_test("BFENTITYTYPE_CONVERT_STRING_TO_ID_LIVE", failures, failure_log)
}

/// `BFCATEGORY_SET_FROM_STRING_LIST_LIVE`: compares `BFCategory::setFromStringList` (`0x005977c4`) across `.vanilla()`
/// (with sibling detours off), the Rust port and `.hooked()`, over empty, odd-length, numeric, mixed-case, duplicate
/// and negative-value pairs on both empty and pre-populated category maps.
pub(crate) fn run_bfcategory_set_from_string_list_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const PORTS: &[&str] = &["bfcategory", "bfentitytype", "std_trees", "std_containers"];
    let mut failures = Vec::new();
    let seed = [("lion", 5001), ("zebra", 5002), ("rock", 6010)];
    let initial_entries: &[(i32, u32)] = &[(5001, 1), (100, 7)];
    let cases: &[(&str, &[&str])] = &[
        ("empty", &[]),
        ("odd_single", &["lion"]),
        ("basic_pairs", &["Lion", "15", "200", "-4", "ZEBRA", "8"]),
        ("duplicate_and_odd_tail", &["lion", "10", "LION", "25", "rock", "-3", "unpaired"]),
        ("unknown_name", &["new_cat", "42", "100", "99"]),
    ];

    for &(label, strings) in cases {
        let cstrings: Vec<CString> = strings.iter().map(|s| CString::new(*s).unwrap()).collect();
        let ptrs: Vec<u32> = cstrings.iter().map(|s| s.as_ptr() as u32).collect();
        let list_vec = [
            ptrs.as_ptr() as u32,
            ptrs.as_ptr() as u32 + ptrs.len() as u32 * 4,
            ptrs.as_ptr() as u32 + ptrs.len() as u32 * 4,
        ];
        for start in [&initial_entries[..0], initial_entries] {
            let run_pole = |pole: Pole| -> Result<(Vec<(i32, u32, u8)>, Vec<(Vec<u8>, i32)>), String> {
                let global_map = ScopedStringToIdMap::new(&seed);
                let cat = CategoryMap::new(start);
                match pole {
                    Pole::Vanilla => with_ports_off(PORTS, || unsafe {
                        SET_FROM_STRING_LIST.vanilla()(cat.address() as *const u32, list_vec.as_ptr() as *const i32)
                    }),
                    Pole::Port => bfcategory::set_from_string_list(cat.address(), list_vec.as_ptr() as u32),
                    Pole::Hooked => unsafe {
                        SET_FROM_STRING_LIST.hooked()(cat.address() as *const u32, list_vec.as_ptr() as *const i32)
                    },
                }
                Ok((cat.dump()?, global_map.dump()?))
            };
            match (run_pole(Pole::Vanilla), run_pole(Pole::Port), run_pole(Pole::Hooked)) {
                (Ok(van), Ok(port), Ok(hooked)) => {
                    if port != van {
                        failures.push(format!("{label} (start={}): port != vanilla: {port:?} vs {van:?}", start.len()));
                    }
                    if hooked != van {
                        failures.push(format!("{label} (start={}): hooked != vanilla: {hooked:?} vs {van:?}", start.len()));
                    }
                }
                (a, b, c) => {
                    for (name, res) in [("vanilla", a), ("port", b), ("hooked", c)] {
                        if let Err(err) = res {
                            failures.push(format!("{label} (start={}) {name}: {err}", start.len()));
                        }
                    }
                }
            }
        }
    }

    finish_test("BFCATEGORY_SET_FROM_STRING_LIST_LIVE", failures, failure_log)
}
