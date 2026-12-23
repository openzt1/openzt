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

use std::collections::BTreeSet;
use std::ffi::CString;
use std::io::Write;

use openzt_detour::generated::{
    bfcategory::{GET_VALUE, SET_FROM_INT_LIST},
    bfconfigfile::{GET_KEYS, GET_STRING, GET_STRING_LIST, GET_STRING_LIST_PTR},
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
        harness::{finish_test, write_success_line},
        synthetic_config::SyntheticConfig,
    },
    std_vectors,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory},
    vanilla_pool,
    vanilla_rbtree::{rb_int_map_insert, rb_tree_destroy, rb_validate, walk_nodes, MAP_NODE_SIZE},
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

#[derive(Clone, Copy)]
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
            let search = bfconfigfile::SEARCH_CONFIG_METHOD_WITH_RESULT;
            let returned = match pole {
                Pole::Vanilla => unsafe { search.vanilla()(this as *const u32, out_address, key_address) as u32 },
                Pole::Port => bfconfigfile::search(this, out_address as u32, key_address as u32),
                Pole::Hooked => unsafe { search.hooked()(this as *const u32, out_address, key_address) as u32 },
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

/// `BFCONFIGFILE_CLEAR_SECTIONS`: `clear` and the destructor of a parsed config's section map release the same blocks in
/// the same order for vanilla's body, the port and the hooked address, and leave the same head. The subtree erase is
/// also run on its own over the root.
pub(crate) fn run_bfconfigfile_clear_sections_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{ai_cls_0x404fd6::TREE_CLEAR_0X401E85, msvc_std_tree32::ERASE_SUBTREE_0X40A959};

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
                        Pole::Vanilla => unsafe { bfconfigfile::SECTION_MAP_DESTRUCTOR.vanilla()(this as *const u32) },
                        Pole::Port => bfconfigfile::destroy_sections(this),
                        Pole::Hooked => unsafe { bfconfigfile::SECTION_MAP_DESTRUCTOR.hooked()(this as *const u32) },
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
                        Pole::Vanilla => unsafe { TREE_CLEAR_0X401E85.vanilla()(this as *const u32) },
                        Pole::Port => bfconfigfile::clear_sections(this),
                        Pole::Hooked => unsafe { TREE_CLEAR_0X401E85.hooked()(this as *const u32) },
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
