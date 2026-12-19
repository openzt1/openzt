//! Live-zoo snapshot, restore, and structural digest harness for `BFWorldMgr` / `ZTWorldMgr`
//! reimplementation tests (`bfworldmgr-ztworldmgr-followup-plan.md`, stage 4).
//!
//! - [`capture`] captures the current live zoo's `ZTWorldMgr::save` byte stream via
//!   [`super::io_redirect`] alongside its [`WorldDigest`].
//! - [`restore`] reloads a [`Snapshot`] through the game's full load path (`ZTUI::gameopts::loadFile`) so every
//!   manager is reset along with the world, and restores the three static water timers (`0x006394d0`/`d4`/`d8`)
//!   that vanilla `ZTWorldMgr::save`/`load` do not serialize.
//! - [`digest`] walks the live `ZTWorldMgr` and its static registries into a pointer-free
//!   [`WorldDigest`] suitable for comparing world state across restores or between `.vanilla()` and
//!   `.hooked()` poles.
//!
//! Both [`capture`] and [`restore`] route through `.vanilla()` so restoring never depends on the
//! `ZTWorldMgr` code under test.

use std::collections::BTreeMap;

use openzt_detour::generated::{
    bfaimgr::SAVE as BFAIMGR_SAVE,
    bfentity::GET_TILE as BFENTITY_GET_TILE,
    bfmap::SAVE as BFMAP_SAVE,
    bfworldmgr::SAVE as BFWORLDMGR_SAVE,
    poolalloc::DEALLOCATE as POOL_DEALLOCATE,
    standalone::{FCLOSE, FOPEN},
    ztawardmgr::SAVE as ZTAWARDMGR_SAVE,
    ztcheat::SAVE as ZTCHEAT_SAVE,
    zthabitatmgr::SAVE as ZTHABITATMGR_SAVE,
    ztshowmgr::SAVE as ZTSHOWMGR_SAVE,
    ztui_gameopts::LOAD_FILE as ZTUI_GAMEOPTS_LOAD_FILE,
    ztworldmgr::SAVE as ZTWORLDMGR_SAVE,
};

use crate::globals::globals;
use crate::reimplementation_tests::io_redirect;
use crate::util::{function_at, get_from_memory, save_to_memory};
use crate::vanilla_list;
use crate::vanilla_rbtree;
use crate::vanilla_string::object_bytes;
use crate::ztworld::mgr::statics::{
    static_addr, BUILDING_MAP_RVA, COUNTER_MAP_RVA, GAME_RNG_RVA, GAWK_SCENERY_LIST_RVA, PARTICIPANT_LIST_HEAD_RVA,
    WATER_PLACE_TIMER_RVA, WATER_RECOUNT_TIMER_RVA, WATER_TILE_COUNT_RVA,
};

const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x0023_8ff8;
const GLOBAL_ZTAWARDMGR_RVA: u32 = 0x0023_90e8;
const BFWORLDMGR_BFMAP_OFFSET: u32 = 0x08;
const PARTICIPANT_VTABLE_SAVE: u32 = 0x3c;
const ZTSCENARIOMGR_VTABLE_SAVE: u32 = 0x24;
const ZTGAMEMGR_VTABLE_SAVE: u32 = 0x08;
const ZTTHOUGHTMGR_VTABLE_SAVE: u32 = 0x04;
const ZTRESEARCHMGR_VTABLE_SAVE: u32 = 0x08;
const ZTMARKETINGMGR_VTABLE_SAVE: u32 = 0x08;

/// Current Zoo Tycoon Complete Collection save-file format version (`0x6a`).
pub(crate) const SAVE_VERSION: u32 = 0x6a;

/// Deterministic game LCG seed (`DAT_00638060`) pinned before `ZTWorldMgr::load` so load-time RNG
/// draws (such as `ZTBuilding::initAfterLoad` -> `ZTSlot::addDrawUser(-1)` assigning building
/// occupants to draw slots) produce identical entity positions across repeated restores.
pub(crate) const DEFAULT_LOAD_RNG_SEED: u32 = 0x00c0_ffee;

// Entity / entity-type / tile layout offsets (matching `ztworld/mgr/*`).
const BFENTITY_POS_X_OFFSET: u32 = 0x114;
const BFENTITY_POS_Y_OFFSET: u32 = 0x118;
const BFENTITY_POS_Z_OFFSET: u32 = 0x11c;
const BFENTITY_ID_OFFSET: u32 = 0x124;
const BFENTITY_TYPE_OFFSET: u32 = 0x128;

const BFENTITYTYPE_VTABLE_GET_CLASS: u32 = 0x14;
const BFENTITYTYPE_VTABLE_GET_NAME_ID: u32 = 0x20;
const BFENTITYTYPE_IS_TRANSIENT_OFFSET: u32 = 0x6d;
const BFENTITYTYPE_TYPE_NAME_OFFSET: u32 = 0x98;
const BFENTITYTYPE_SUBTYPE_NAME_OFFSET: u32 = 0xa4;

const BFTILE_POS_X_OFFSET: u32 = 0x34;
const BFTILE_POS_Y_OFFSET: u32 = 0x38;

const STRING_MAP_KEY_OFFSET: u32 = 0x10;
const STRING_MAP_VALUE_OFFSET: u32 = 0x1c;
const WATER_EFFECT_ENTRY_SIZE: u32 = 8;

/// Pointer-free identity and spatial summary of a single live `BFEntity`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EntityDigest {
    pub class_name: Vec<u8>,
    pub type_name: Vec<u8>,
    pub subtype_name: Vec<u8>,
    pub id: u32,
    pub tile_x: Option<i32>,
    pub tile_y: Option<i32>,
    pub position: (i32, i32, i32),
}

/// Pointer-free structural digest of `BFWorldMgr` / `ZTWorldMgr` and its static registries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorldDigest {
    pub entity_count: usize,
    /// Per-entity digests sorted by `(id, slot_index)`.
    pub entities: Vec<EntityDigest>,
    /// `BFWorldMgr::entity_type_array` `getNameId()` values in vector order.
    pub type_name_ids: Vec<i32>,
    /// `BFWorldMgr::unit_map` (`+0x8c`) keys in in-order tree traversal order.
    pub unit_map_keys: Vec<u32>,
    /// `BFWorldMgr::unlocked_map` (`+0xa4`) entries.
    pub unlocked_map: BTreeMap<i32, i32>,
    /// Global per-codename counter map (`DAT_0063e260`).
    pub counter_map: BTreeMap<Vec<u8>, i32>,
    /// Global gawk scenery list (`DAT_00639098`) in list order, represented by entity digests.
    pub gawk_list: Vec<EntityDigest>,
    /// Global building lists by need/category name (`DAT_00639060`), preserving per-list order.
    pub building_lists: BTreeMap<Vec<u8>, Vec<EntityDigest>>,
    /// `ZTWorldMgr::play_time_seconds` (`+0x204`).
    pub play_time_seconds: u32,
    /// `ZTWorldMgr::play_time_ms` (`+0x208`).
    pub play_time_ms: u32,
    /// `ZTWorldMgr::water_effects` (`+0x1f8`) age fields in slot order.
    pub water_effect_ages: Vec<u32>,
    /// `ZTWorldMgr::water_effects` (`+0x1f8`) entity-pointer non-null flags in slot order.
    pub water_effect_present: Vec<bool>,
    /// `ZTWorldMgr::ambient_effects` (`+0x20c`) entry count.
    pub ambient_effect_count: usize,
    /// `DAT_006394d0`: water tile recount accumulator (`i32`, ms).
    pub water_recount_timer: i32,
    /// `DAT_006394d4`: water effect placement accumulator (`i32`, ms).
    pub water_place_timer: i32,
    /// `DAT_006394d8`: cached water tile count (`u32`).
    pub water_tile_count: u32,
}

/// Captured live-zoo save stream and its accompanying [`WorldDigest`].
#[derive(Debug, Clone)]
pub(crate) struct Snapshot {
    /// First 16 bytes of a real save (`TZFB`, format version, `DAT_00638614`, expansion id).
    pub header: [u8; 16],
    pub save_bytes: Vec<u8>,
    pub digest: WorldDigest,
    /// `DAT_00638060` seed written before the load in [`restore`].
    pub load_rng_seed: u32,
    /// `DAT_00638060` value captured at [`capture`] time and restored after [`restore`] completes.
    pub rng_state: u32,
}

/// Calls `BFEntityType::getClass()` (vtable `+0x14`) and copies the returned `std::string` bytes.
unsafe fn entity_type_class_bytes(entity_type: u32) -> Vec<u8> {
    if entity_type == 0 {
        return Vec::new();
    }
    let vtable: u32 = get_from_memory(entity_type);
    if vtable == 0 {
        return Vec::new();
    }
    let fn_addr: u32 = get_from_memory(vtable + BFENTITYTYPE_VTABLE_GET_CLASS);
    let get_class = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> u32>(fn_addr) };
    let str_addr = unsafe { get_class(entity_type as *const u32) };
    if str_addr == 0 {
        Vec::new()
    } else {
        object_bytes(str_addr)
    }
}

/// Calls `BFEntityType::getNameId()` (vtable `+0x20`).
unsafe fn entity_type_name_id(entity_type: u32) -> i32 {
    if entity_type == 0 {
        return 0;
    }
    let vtable: u32 = get_from_memory(entity_type);
    let fn_addr: u32 = get_from_memory(vtable + BFENTITYTYPE_VTABLE_GET_NAME_ID);
    let get_name_id = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32) -> i32>(fn_addr) };
    unsafe { get_name_id(entity_type as *const u32) }
}

/// Builds a pointer-free [`EntityDigest`] for the live `BFEntity` at `entity_ptr`.
///
/// Transient entities (`BFEntityType::is_transient != 0`, e.g. `tankripl`) are discarded by
/// `BFWorldMgr::load` and freshly regenerated during load with newly incremented IDs from
/// `ENTITY_ID_COUNTER` (`0x00638738`), so their `id` is normalized to `0` here while keeping their
/// type identity, tile, and world position in the digest.
pub(crate) fn digest_entity(entity_ptr: u32) -> EntityDigest {
    let entity_type: u32 = get_from_memory(entity_ptr + BFENTITY_TYPE_OFFSET);
    let class_name = unsafe { entity_type_class_bytes(entity_type) };
    let (type_name, subtype_name, is_transient) = if entity_type != 0 {
        (
            object_bytes(entity_type + BFENTITYTYPE_TYPE_NAME_OFFSET),
            object_bytes(entity_type + BFENTITYTYPE_SUBTYPE_NAME_OFFSET),
            get_from_memory::<u8>(entity_type + BFENTITYTYPE_IS_TRANSIENT_OFFSET) != 0,
        )
    } else {
        (Vec::new(), Vec::new(), false)
    };
    let id: u32 = if is_transient { 0 } else { get_from_memory(entity_ptr + BFENTITY_ID_OFFSET) };
    let pos_x: i32 = get_from_memory(entity_ptr + BFENTITY_POS_X_OFFSET);
    let pos_y: i32 = get_from_memory(entity_ptr + BFENTITY_POS_Y_OFFSET);
    let pos_z: i32 = get_from_memory(entity_ptr + BFENTITY_POS_Z_OFFSET);

    let tile_ptr = unsafe { BFENTITY_GET_TILE.hooked()(entity_ptr as *const u32) } as u32;
    let (tile_x, tile_y) = if tile_ptr != 0 {
        (
            Some(get_from_memory::<i32>(tile_ptr + BFTILE_POS_X_OFFSET)),
            Some(get_from_memory::<i32>(tile_ptr + BFTILE_POS_Y_OFFSET)),
        )
    } else {
        (None, None)
    };

    EntityDigest {
        class_name,
        type_name,
        subtype_name,
        id,
        tile_x,
        tile_y,
        position: (pos_x, pos_y, pos_z),
    }
}

/// Computes a pointer-free [`WorldDigest`] of the current live `ZTWorldMgr`.
pub(crate) fn digest() -> WorldDigest {
    let world = globals().ztworldmgr();

    // 1. Entities: collect with slot index, then sort by `(id, slot)`.
    let mut indexed_entities: Vec<(usize, EntityDigest)> = Vec::new();
    for (slot, entity_ptr) in world.entity_array().enumerate() {
        if entity_ptr != 0 {
            indexed_entities.push((slot, digest_entity(entity_ptr)));
        }
    }
    indexed_entities.sort_by_key(|(slot, d)| (d.id, *slot));
    let entity_count = indexed_entities.len();
    let entities: Vec<EntityDigest> = indexed_entities.into_iter().map(|(_, d)| d).collect();

    // 2. Entity type vector: name ids in vector order.
    let mut type_name_ids = Vec::new();
    let mut type_cursor = world.entity_type_array_start;
    let type_end = world.entity_type_array_end;
    while type_cursor < type_end {
        let type_ptr: u32 = get_from_memory(type_cursor);
        type_name_ids.push(unsafe { entity_type_name_id(type_ptr) });
        type_cursor += 4;
    }

    // 3. Unit map (`+0x8c`): keys in tree order.
    let unit_map_keys: Vec<u32> = if world.unit_map_head != 0 {
        vanilla_rbtree::set_members(world.unit_map_head).collect()
    } else {
        Vec::new()
    };

    // 4. Unlocked map (`+0xa4`): `(i32, i32)` entries.
    let mut unlocked_map = BTreeMap::new();
    if world.unlocked_map_head != 0 {
        for node in vanilla_rbtree::walk_nodes(world.unlocked_map_head) {
            let k: i32 = get_from_memory(node + 0x10);
            let v: i32 = get_from_memory(node + 0x14);
            unlocked_map.insert(k, v);
        }
    }

    // 5. Counter map (`DAT_0063e260`).
    let mut counter_map = BTreeMap::new();
    let counter_head: u32 = get_from_memory(static_addr(COUNTER_MAP_RVA));
    if counter_head != 0 {
        for node in vanilla_rbtree::walk_nodes(counter_head) {
            let key = object_bytes(node + STRING_MAP_KEY_OFFSET);
            let val: i32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            counter_map.insert(key, val);
        }
    }

    // 6. Gawk scenery list (`DAT_00639098`).
    let mut gawk_list = Vec::new();
    let gawk_head: u32 = get_from_memory(static_addr(GAWK_SCENERY_LIST_RVA));
    if gawk_head != 0 {
        for node in vanilla_list::nodes(gawk_head) {
            let entity_ptr = vanilla_list::value(node);
            if entity_ptr != 0 {
                gawk_list.push(digest_entity(entity_ptr));
            }
        }
    }

    // 7. Building lists by need/category name (`DAT_00639060`).
    let mut building_lists = BTreeMap::new();
    let building_map_head: u32 = get_from_memory(static_addr(BUILDING_MAP_RVA));
    if building_map_head != 0 {
        for node in vanilla_rbtree::walk_nodes(building_map_head) {
            let need = object_bytes(node + STRING_MAP_KEY_OFFSET);
            let sentinel: u32 = get_from_memory(node + STRING_MAP_VALUE_OFFSET);
            let mut list = Vec::new();
            if sentinel != 0 {
                for list_node in vanilla_list::nodes(sentinel) {
                    let bldg_ptr = vanilla_list::value(list_node);
                    if bldg_ptr != 0 {
                        list.push(digest_entity(bldg_ptr));
                    }
                }
            }
            building_lists.insert(need, list);
        }
    }

    // 8. Play-time fields.
    let play_time_seconds = world.play_time_seconds;
    let play_time_ms = world.play_time_ms;

    // 9. Water effect vector (`+0x1f8`, 8-byte entries `{u32 age_ms, BFEntity*}`) and ambient vector (`+0x20c`).
    let mut water_effect_ages = Vec::new();
    let mut water_effect_present = Vec::new();
    let mut water_cursor = world.water_effects_start;
    let water_end = world.water_effects_end;
    while water_cursor < water_end {
        water_effect_ages.push(get_from_memory::<u32>(water_cursor));
        water_effect_present.push(get_from_memory::<u32>(water_cursor + 4) != 0);
        water_cursor += WATER_EFFECT_ENTRY_SIZE;
    }
    let ambient_effect_count = (world.ambient_effects_end.wrapping_sub(world.ambient_effects_start) / 4) as usize;

    // 10. Static water timers (`0x006394d0`/`d4`/`d8`).
    let water_recount_timer: i32 = get_from_memory(static_addr(WATER_RECOUNT_TIMER_RVA));
    let water_place_timer: i32 = get_from_memory(static_addr(WATER_PLACE_TIMER_RVA));
    let water_tile_count: u32 = get_from_memory(static_addr(WATER_TILE_COUNT_RVA));

    WorldDigest {
        entity_count,
        entities,
        type_name_ids,
        unit_map_keys,
        unlocked_map,
        counter_map,
        gawk_list,
        building_lists,
        play_time_seconds,
        play_time_ms,
        water_effect_ages,
        water_effect_present,
        ambient_effect_count,
        water_recount_timer,
        water_place_timer,
        water_tile_count,
    }
}

/// Captures the live zoo's `ZTWorldMgr::save` stream (via `ZTWORLDMGR_SAVE.vanilla()` and
/// `io_redirect`) along with its [`WorldDigest`].
pub(crate) fn try_capture() -> Result<Snapshot, String> {
    let world_ptr = globals().ztworldmgr_ptr() as *const u32;
    let dummy_file_buf = [0u32; 16];
    let dummy_file = dummy_file_buf.as_ptr();

    let rng_state: u32 = get_from_memory(static_addr(GAME_RNG_RVA));
    let world_digest = digest();

    io_redirect::begin_capture_for(dummy_file as usize);
    let ok = unsafe { ZTWORLDMGR_SAVE.vanilla()(world_ptr, dummy_file) };
    let save_bytes = io_redirect::end_capture();

    if !ok || save_bytes.is_empty() {
        return Err(format!("world_snapshot::capture failed: save_ok={ok}, len={}", save_bytes.len()));
    }

    let header_bytes = std::fs::read(test_zoo_path()).map_err(|e| format!("world_snapshot::capture could not read the test zoo header: {e}"))?;
    let header: [u8; 16] = header_bytes.get(..16).and_then(|h| h.try_into().ok()).ok_or_else(|| "world_snapshot::capture: the test zoo is shorter than 16 bytes".to_string())?;

    Ok(Snapshot {
        header,
        save_bytes,
        digest: world_digest,
        load_rng_seed: DEFAULT_LOAD_RNG_SEED,
        rng_state,
    })
}

/// Convenience wrapper around [`try_capture`] that panics only if vanilla `ZTWorldMgr::save` fails.
pub(crate) fn capture() -> Snapshot {
    try_capture().expect("world_snapshot::capture failed")
}

/// Path of the save file whose first 16 bytes (`TZFB`, format version, `DAT_00638614`, expansion id) head every
/// snapshot file. Mirrors `run_load_live_zoo`.
fn test_zoo_path() -> String {
    std::env::var("OPENZT_TEST_ZOO")
        .unwrap_or_else(|_| r"C:\Program Files (x86)\Microsoft Games\Zoo Tycoon\Saved Games\reimplementation-test-zoo.zoo".to_string())
}

/// Reloads the live zoo from `snapshot` through the game's own full load path (`ZTUI::gameopts::loadFile`), the one
/// `run_load_live_zoo` uses, with `snapshot.header` and `snapshot.save_bytes` written to a temporary file.
///
/// Loading through `ZTWorldMgr::load` alone frees the old entities while the habitat, AI and other managers still hold
/// pointers to them; later tests then write through those pointers into recycled pool blocks and corrupt a freelist.
/// `loadFile` resets every manager first, so the whole game is consistent afterwards.
///
/// `DAT_00638060` is pinned to `snapshot.load_rng_seed` for the load and set back to `snapshot.rng_state` afterwards,
/// as are the three static water timers that `ZTWorldMgr::save`/`load` do not serialize.
///
/// Returns the number of bytes written to the temporary file on success.
/// Clears both the Rust-owned `ZTThoughtMgr` store and vanilla `ZTThoughtMgr`'s `0x2c`-byte
/// `PoolAlloc` intrusive list (`sentinel_ptr` at `+0x8`). Vanilla `ZTThoughtMgr::load` appends
/// without clearing, so callers reloading a save into an already-loaded process must clear first
/// to avoid duplicating thoughts across reloads.
pub(crate) fn clear_thought_mgr() {
    let thought_mgr = globals().ztthoughtmgr();
    thought_mgr.clear();
    let sentinel = thought_mgr.sentinel_ptr;
    if sentinel != 0 {
        let mut node: u32 = get_from_memory(sentinel);
        while node != sentinel && node != 0 {
            let next: u32 = get_from_memory(node);
            unsafe { POOL_DEALLOCATE.original()(node as *const u32, 0x2c) };
            node = next;
        }
        save_to_memory(sentinel, sentinel);
        save_to_memory(sentinel + 4, sentinel);
    }
}

pub(crate) fn restore(snapshot: &Snapshot) -> Result<usize, String> {
    let path = std::env::temp_dir().join("openzt-world-snapshot.zoo");
    let mut bytes = snapshot.header.to_vec();
    bytes.extend_from_slice(&snapshot.save_bytes);
    std::fs::write(&path, &bytes).map_err(|e| format!("world_snapshot::restore could not write {}: {e}", path.display()))?;
    let path_cstring = std::ffi::CString::new(path.to_string_lossy().as_bytes()).map_err(|e| format!("world_snapshot::restore: bad path: {e}"))?;

    clear_thought_mgr();
    save_to_memory(static_addr(GAME_RNG_RVA), snapshot.load_rng_seed);
    let file = unsafe { FOPEN.original()(path_cstring.as_ptr() as u32, c"rb".as_ptr()) };
    let loaded = if file.is_null() {
        Err(format!("world_snapshot::restore: fopen failed for {}", path.display()))
    } else {
        let result = unsafe { ZTUI_GAMEOPTS_LOAD_FILE.original()(file as *const u8) };
        unsafe { FCLOSE.original()(file) };
        Ok(result & 0xff != 0)
    };
    let _ = std::fs::remove_file(&path);

    save_to_memory(static_addr(GAME_RNG_RVA), snapshot.rng_state);
    save_to_memory(static_addr(WATER_RECOUNT_TIMER_RVA), snapshot.digest.water_recount_timer);
    save_to_memory(static_addr(WATER_PLACE_TIMER_RVA), snapshot.digest.water_place_timer);
    save_to_memory(static_addr(WATER_TILE_COUNT_RVA), snapshot.digest.water_tile_count);

    if !loaded? {
        return Err(format!("world_snapshot::restore failed: LOAD_FILE returned false ({} bytes)", bytes.len()));
    }
    Ok(bytes.len())
}

/// Returns concise human-readable descriptions of every field where `expected` and `actual` differ.
pub(crate) fn diff_digests(expected: &WorldDigest, actual: &WorldDigest) -> Vec<String> {
    let mut diffs = Vec::new();
    if expected.entity_count != actual.entity_count {
        diffs.push(format!("entity_count: expected {}, got {}", expected.entity_count, actual.entity_count));
    }
    if expected.entities != actual.entities {
        let first = expected
            .entities
            .iter()
            .zip(actual.entities.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| expected.entities.len().min(actual.entities.len()));
        diffs.push(format!(
            "entities differ (len {} vs {}, first diff at idx {first}: expected {:?}, got {:?})",
            expected.entities.len(),
            actual.entities.len(),
            expected.entities.get(first),
            actual.entities.get(first),
        ));
    }
    if expected.type_name_ids != actual.type_name_ids {
        diffs.push(format!(
            "type_name_ids differ (len {} vs {})",
            expected.type_name_ids.len(),
            actual.type_name_ids.len()
        ));
    }
    if expected.unit_map_keys != actual.unit_map_keys {
        diffs.push(format!(
            "unit_map_keys differ (len {} vs {})",
            expected.unit_map_keys.len(),
            actual.unit_map_keys.len()
        ));
    }
    if expected.unlocked_map != actual.unlocked_map {
        diffs.push(format!(
            "unlocked_map differs (len {} vs {})",
            expected.unlocked_map.len(),
            actual.unlocked_map.len()
        ));
    }
    if expected.counter_map != actual.counter_map {
        diffs.push(format!(
            "counter_map differs (len {} vs {})",
            expected.counter_map.len(),
            actual.counter_map.len()
        ));
    }
    if expected.gawk_list != actual.gawk_list {
        let first = expected
            .gawk_list
            .iter()
            .zip(actual.gawk_list.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| expected.gawk_list.len().min(actual.gawk_list.len()));
        diffs.push(format!(
            "gawk_list differs (len {} vs {}, first diff at idx {first}: expected {:?}, got {:?})",
            expected.gawk_list.len(),
            actual.gawk_list.len(),
            expected.gawk_list.get(first),
            actual.gawk_list.get(first),
        ));
    }
    if expected.building_lists != actual.building_lists {
        let keys_exp: Vec<_> = expected.building_lists.keys().collect();
        let keys_act: Vec<_> = actual.building_lists.keys().collect();
        if keys_exp != keys_act {
            diffs.push(format!("building_lists keys differ ({} vs {})", keys_exp.len(), keys_act.len()));
        } else {
            for (k, v_exp) in &expected.building_lists {
                let v_act = &actual.building_lists[k];
                if v_exp != v_act {
                    let key_str = String::from_utf8_lossy(k);
                    diffs.push(format!(
                        "building_lists[{key_str:?}] differs (len {} vs {})",
                        v_exp.len(),
                        v_act.len()
                    ));
                    break;
                }
            }
        }
    }
    if expected.play_time_seconds != actual.play_time_seconds {
        diffs.push(format!(
            "play_time_seconds: expected {}, got {}",
            expected.play_time_seconds, actual.play_time_seconds
        ));
    }
    if expected.play_time_ms != actual.play_time_ms {
        diffs.push(format!("play_time_ms: expected {}, got {}", expected.play_time_ms, actual.play_time_ms));
    }
    if expected.water_effect_ages != actual.water_effect_ages {
        diffs.push(format!(
            "water_effect_ages differ (len {} vs {})",
            expected.water_effect_ages.len(),
            actual.water_effect_ages.len()
        ));
    }
    if expected.water_effect_present != actual.water_effect_present {
        diffs.push(format!(
            "water_effect_present differ (len {} vs {})",
            expected.water_effect_present.len(),
            actual.water_effect_present.len()
        ));
    }
    if expected.ambient_effect_count != actual.ambient_effect_count {
        diffs.push(format!(
            "ambient_effect_count: expected {}, got {}",
            expected.ambient_effect_count, actual.ambient_effect_count
        ));
    }
    if expected.water_recount_timer != actual.water_recount_timer {
        diffs.push(format!(
            "water_recount_timer: expected {}, got {}",
            expected.water_recount_timer, actual.water_recount_timer
        ));
    }
    if expected.water_place_timer != actual.water_place_timer {
        diffs.push(format!(
            "water_place_timer: expected {}, got {}",
            expected.water_place_timer, actual.water_place_timer
        ));
    }
    if expected.water_tile_count != actual.water_tile_count {
        diffs.push(format!(
            "water_tile_count: expected {}, got {}",
            expected.water_tile_count, actual.water_tile_count
        ));
    }
    diffs
}

// ---------------------------------------------------------------------------
// Sectioned world save-stream capture & version-editing helpers (stages 5a / 5b)
// ---------------------------------------------------------------------------

/// A single entity record parsed from `BFWorldMgr::save`'s entity array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavedEntityRecord {
    pub class_name: Vec<u8>,
    pub type_name: Vec<u8>,
    pub subtype_name: Vec<u8>,
    pub payload: Vec<u8>,
}

/// A `ZTWorldMgr::save` stream decomposed into its top-level manager sections and parsed entity
/// records so tests can edit older save-format versions (stage 5a) or locate exact truncation
/// boundaries (stage 5b).
#[derive(Debug, Clone)]
pub(crate) struct SectionedWorldStream {
    pub habitat_mgr: Vec<u8>,
    pub show_mgr: Vec<u8>,
    pub bf_tag: [u8; 4],
    pub bf_map: Vec<u8>,
    pub entities: Vec<SavedEntityRecord>,
    pub participants: Vec<u8>,
    pub scenario_mgr: Vec<u8>,
    pub counter_map: Vec<u8>,
    pub game_mgr: Vec<u8>,
    pub thought_mgr: Vec<u8>,
    pub ai_mgr: Vec<u8>,
    pub research_mgr: Vec<u8>,
    pub award_mgr: Vec<u8>,
    pub marketing_mgr: Vec<u8>,
    pub cheat: Vec<u8>,
    pub play_time_ms: u32,
    pub play_time_seconds: u32,
}

unsafe fn call_vtable_save(obj: u32, slot: u32, file: *const u32) -> bool {
    let vtable: u32 = get_from_memory(obj);
    let func_addr: u32 = get_from_memory(vtable + slot);
    let f = unsafe { function_at::<unsafe extern "thiscall" fn(*const u32, *const u32) -> u8>(func_addr) };
    unsafe { f(obj as *const u32, file) != 0 }
}

fn capture_section<F: FnOnce(*const u32) -> bool>(label: &str, f: F) -> Result<Vec<u8>, String> {
    let dummy_file_buf = [0u32; 16];
    let dummy_file = dummy_file_buf.as_ptr();
    io_redirect::begin_capture_for(dummy_file as usize);
    let ok = f(dummy_file);
    let bytes = io_redirect::end_capture();
    if !ok {
        return Err(format!("capture_section({label}) returned false (len={})", bytes.len()));
    }
    Ok(bytes)
}

fn read_u32_le(buf: &[u8], cursor: &mut usize) -> Result<u32, String> {
    let end = cursor.checked_add(4).ok_or_else(|| "u32 read overflow".to_string())?;
    let slice = buf.get(*cursor..end).ok_or_else(|| format!("unexpected EOF reading u32 at {cursor:#x}"))?;
    *cursor = end;
    Ok(u32::from_le_bytes(slice.try_into().unwrap()))
}

fn read_len_prefixed(buf: &[u8], cursor: &mut usize) -> Result<Vec<u8>, String> {
    let len = read_u32_le(buf, cursor)? as usize;
    let end = cursor.checked_add(len).ok_or_else(|| "string read overflow".to_string())?;
    let slice = buf
        .get(*cursor..end)
        .ok_or_else(|| format!("unexpected EOF reading {len}-byte string at {cursor:#x}"))?;
    *cursor = end;
    Ok(slice.to_vec())
}

pub(crate) fn append_len_prefixed(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

impl SectionedWorldStream {
    /// Captures every top-level section of the live zoo's `ZTWorldMgr::save` stream via vanilla
    /// save calls and parses `BFWorldMgr`'s entity records.
    pub(crate) fn try_capture_live() -> Result<Self, String> {
        let world_ptr = globals().ztworldmgr_ptr() as u32;
        let hab_mgr = globals().zthabitatmgr_ptr() as *const u32;
        let show_mgr = globals().ztshowmgr_ptr() as *const u32;
        let game_mgr = globals().ztgamemgr_ptr() as u32;
        let thought_mgr = globals().ztthoughtmgr_ptr() as u32;
        let ai_mgr = globals().ztaimgr_ptr();
        let research_mgr = globals().ztresearchmgr_ptr() as u32;
        let award_mgr = static_addr(GLOBAL_ZTAWARDMGR_RVA) as *const u32;
        let marketing_mgr = globals().ztmarketingmgr_ptr() as u32;
        let scen_mgr: u32 = get_from_memory(static_addr(GLOBAL_ZTSCENARIOMGR_RVA));

        let habitat_mgr = capture_section("ZTHabitatMgr::save", |f| unsafe { ZTHABITATMGR_SAVE.hooked()(hab_mgr, f as *const i8) })?;
        let show_mgr = capture_section("ZTShowMgr::save", |f| unsafe { ZTSHOWMGR_SAVE.hooked()(show_mgr, f as *const i8) })?;
        let bf_world = capture_section("BFWorldMgr::save", |f| unsafe { BFWORLDMGR_SAVE.hooked()(world_ptr as *const u32, f) })?;
        let bf_map = capture_section("BFMap::save", |f| unsafe { BFMAP_SAVE.hooked()((world_ptr + BFWORLDMGR_BFMAP_OFFSET) as *const u32, f) })?;
        let participants = capture_section("BFUIMgr participants::save", |f| {
            let mut ok = true;
            let part_head: u32 = get_from_memory(static_addr(PARTICIPANT_LIST_HEAD_RVA));
            if part_head != 0 {
                let mut node: u32 = get_from_memory(part_head);
                while node != part_head && node != 0 {
                    let obj: u32 = get_from_memory(node + 8);
                    ok &= unsafe { call_vtable_save(obj, PARTICIPANT_VTABLE_SAVE, f) };
                    node = get_from_memory(node);
                }
            }
            ok
        })?;
        let scenario_mgr = capture_section("ZTScenarioMgr::save", |f| unsafe { call_vtable_save(scen_mgr, ZTSCENARIOMGR_VTABLE_SAVE, f) })?;
        let game_mgr = capture_section("ZTGameMgr::save", |f| unsafe { call_vtable_save(game_mgr, ZTGAMEMGR_VTABLE_SAVE, f) })?;
        let thought_mgr = capture_section("ZTThoughtMgr::save", |f| unsafe { call_vtable_save(thought_mgr, ZTTHOUGHTMGR_VTABLE_SAVE, f) })?;
        let ai_mgr = capture_section("BFAIMgr::save", |f| unsafe { BFAIMGR_SAVE.hooked()(ai_mgr, f as *const i8) })?;
        let research_mgr = capture_section("ZTResearchMgr::save", |f| unsafe { call_vtable_save(research_mgr, ZTRESEARCHMGR_VTABLE_SAVE, f) })?;
        let award_mgr = capture_section("ZTAwardMgr::save", |f| unsafe { ZTAWARDMGR_SAVE.original()(award_mgr, f as *const i8) })?;
        let marketing_mgr = capture_section("ZTMarketingMgr::save", |f| unsafe { call_vtable_save(marketing_mgr, ZTMARKETINGMGR_VTABLE_SAVE, f) })?;
        let cheat = capture_section("ZTCheat::save", |f| unsafe { ZTCHEAT_SAVE.hooked()(f as *const i8) })?;

        let world = globals().ztworldmgr();
        let play_time_ms = world.play_time_ms;
        let play_time_seconds = world.play_time_seconds;

        // Parse BFWorldMgr::save: 4-byte tag + bf_map + entities + scenario_mgr + counter_map.
        if bf_world.len() < 4 + bf_map.len() {
            return Err("BFWorldMgr::save shorter than tag + map".to_string());
        }
        let bf_tag: [u8; 4] = bf_world[0..4].try_into().unwrap();
        if bf_world[4..4 + bf_map.len()] != bf_map[..] {
            return Err("BFWorldMgr::save map bytes do not match BFMap::save".to_string());
        }
        let mut cursor = 4 + bf_map.len();
        let entity_count = read_u32_le(&bf_world, &mut cursor)? as usize;
        let mut entities = Vec::with_capacity(entity_count);
        for idx in 0..entity_count {
            let class_name = read_len_prefixed(&bf_world, &mut cursor)?;
            let type_name = read_len_prefixed(&bf_world, &mut cursor)?;
            let subtype_name = read_len_prefixed(&bf_world, &mut cursor)?;
            let record_size = read_u32_le(&bf_world, &mut cursor)? as usize;
            let payload_end = cursor
                .checked_add(record_size)
                .ok_or_else(|| format!("entity {idx} payload overflow"))?;
            let payload = bf_world
                .get(cursor..payload_end)
                .ok_or_else(|| format!("entity {idx} payload EOF at {cursor:#x} (size {record_size})"))?
                .to_vec();
            cursor = payload_end;
            entities.push(SavedEntityRecord {
                class_name,
                type_name,
                subtype_name,
                payload,
            });
        }

        let part_end = cursor + participants.len();
        if bf_world.get(cursor..part_end) != Some(participants.as_slice()) {
            return Err(format!(
                "BFWorldMgr::save participant bytes at {cursor:#x} do not match participants::save (len {})",
                participants.len()
            ));
        }
        cursor = part_end;

        let scen_end = cursor + scenario_mgr.len();
        if bf_world.get(cursor..scen_end) != Some(scenario_mgr.as_slice()) {
            return Err(format!(
                "BFWorldMgr::save scenario bytes at {cursor:#x} do not match ZTScenarioMgr::save (len {})",
                scenario_mgr.len()
            ));
        }
        cursor = scen_end;
        let counter_map = bf_world[cursor..].to_vec();

        Ok(Self {
            habitat_mgr,
            show_mgr,
            bf_tag,
            bf_map,
            entities,
            participants,
            scenario_mgr,
            counter_map,
            game_mgr,
            thought_mgr,
            ai_mgr,
            research_mgr,
            award_mgr,
            marketing_mgr,
            cheat,
            play_time_ms,
            play_time_seconds,
        })
    }

    /// Encodes a 0-habitat `ZTHabitatMgr` section preserving this stream's `(map_size_x, map_size_y,
    /// entrance_x, entrance_y)` header, suitable for older format versions (`0x3a..=0x60`) where
    /// per-habitat fields changed.
    pub(crate) fn encode_empty_habitats(&self, version: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(24);
        out.extend_from_slice(&self.habitat_mgr[..16]);
        if version > 0xc {
            out.extend_from_slice(&0u32.to_le_bytes()); // habitat_count = 0
            if version > 0x3f {
                out.extend_from_slice(&1u32.to_le_bytes()); // field_0x68
            }
        }
        out
    }

    /// Re-encodes this stream for save format `version` (`>= 0x3a`).
    ///
    /// - When `use_empty_habitats` is true, emits a 0-habitat `ZTHabitatMgr` header (avoiding
    ///   per-habitat version gates below `0x6a`).
    /// - When `use_empty_scenario` is true, emits a 0-byte `ZTScenarioMgr` record (`0u32`).
    /// - `extra_tail_u32`: the discarded 3rd `u32` read by `ZTWorldMgr::load` when `0x3a <= version < 0x43`.
    pub(crate) fn encode_for_version(
        &self,
        version: u32,
        use_empty_habitats: bool,
        use_empty_scenario: bool,
        extra_tail_u32: Option<u32>,
    ) -> Vec<u8> {
        let mut out = Vec::new();

        // 1. ZTHabitatMgr
        if use_empty_habitats {
            out.extend_from_slice(&self.encode_empty_habitats(version));
        } else {
            out.extend_from_slice(&self.habitat_mgr);
        }

        // 2. ZTShowMgr (pre-BFWorldMgr slot when version > 0x60)
        if version > 0x60 {
            out.extend_from_slice(&self.show_mgr);
        }

        // 3. BFWorldMgr: tag + map + entities + scenario_mgr + counter_map
        out.extend_from_slice(&self.bf_tag);
        out.extend_from_slice(&self.bf_map);
        out.extend_from_slice(&(self.entities.len() as u32).to_le_bytes());
        for ent in &self.entities {
            append_len_prefixed(&mut out, &ent.class_name);
            append_len_prefixed(&mut out, &ent.type_name);
            append_len_prefixed(&mut out, &ent.subtype_name);
            if version > 0x45 {
                out.extend_from_slice(&(ent.payload.len() as u32).to_le_bytes());
            }
            out.extend_from_slice(&ent.payload);
        }
        out.extend_from_slice(&self.participants);
        if use_empty_scenario {
            out.extend_from_slice(&0u32.to_le_bytes());
        } else {
            out.extend_from_slice(&self.scenario_mgr);
        }
        out.extend_from_slice(&self.counter_map);

        // 4. ZTGameMgr (ZooStatus omits trailing 8 bytes when version < 0x47; BFGameMgr omits 4 bytes when version < 0x49)
        let gm_len = self.game_mgr.len();
        if version >= 0x49 {
            out.extend_from_slice(&self.game_mgr);
        } else if version >= 0x47 {
            out.extend_from_slice(&self.game_mgr[..gm_len - 4]);
        } else {
            out.extend_from_slice(&self.game_mgr[..gm_len - 32]);
            out.extend_from_slice(&self.game_mgr[gm_len - 24..gm_len - 4]);
        }

        // 5. ZTThoughtMgr (version >= 0x1e)
        out.extend_from_slice(&self.thought_mgr);

        // 6. BFAIMgr (version > 0x22; event manager only when version >= 0x61)
        if version > 0x22 {
            if version >= 0x61 {
                out.extend_from_slice(&self.ai_mgr);
            } else {
                out.extend_from_slice(&self.ai_mgr[..8]);
            }
        }

        // 7. ZTResearchMgr (version > 0x22)
        if version > 0x22 {
            out.extend_from_slice(&self.research_mgr);
        }

        // 8. ZTAwardMgr (version > 0x3a)
        if version > 0x3a {
            out.extend_from_slice(&self.award_mgr);
        }

        // 9. ZTMarketingMgr (version > 0x3b)
        if version > 0x3b {
            out.extend_from_slice(&self.marketing_mgr);
        }

        // 9b. ZTShowMgr (post-marketing slot when 0x59..=0x60): emit a 1-script, 0-item ZTShowScriptMgr
        //     record (no version>0x66 ShowScriptItem fields and no version>0x60 trailing 2+2 counters).
        if (0x59..=0x60).contains(&version) {
            out.extend_from_slice(&1u32.to_le_bytes()); // script_count = 1
            out.extend_from_slice(&42u16.to_le_bytes()); // script id
            out.extend_from_slice(&0xffff_ffffu32.to_le_bytes()); // sentinel
            out.extend_from_slice(&0u32.to_le_bytes()); // script_type
            out.extend_from_slice(&0u32.to_le_bytes()); // item_count = 0
        }

        // 10. ZTCheat (reads data only when version >= 0x68)
        if version >= 0x68 {
            out.extend_from_slice(&self.cheat);
        }

        // 11. Play-time timer tail (version >= 0x3a; extra discarded u32 when version < 0x43)
        if version >= 0x3a {
            out.extend_from_slice(&self.play_time_ms.to_le_bytes());
            out.extend_from_slice(&self.play_time_seconds.to_le_bytes());
            if version < 0x43 {
                out.extend_from_slice(&extra_tail_u32.unwrap_or(0).to_le_bytes());
            }
        }

        out
    }

    /// Computes the exact byte offsets of each top-level `BFWorldMgr` field boundary in a
    /// `SAVE_VERSION` (`0x6a`) stream produced by [`Self::encode_for_version`]:
    /// `bf_tag`, `bf_map`, `entity_count`, each of the first 5 entity records (`entity_0`..`entity_4`,
    /// plus `after_entity_4` if there are more than 5 entities), `scenario_mgr`, and `counters`
    /// (plus `counters_after_count` when the counter map is non-empty).
    pub(crate) fn truncation_boundaries_0x6a(&self) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        let mut pos = self.habitat_mgr.len() + self.show_mgr.len();

        out.push(("bf_tag".to_string(), pos));
        pos += self.bf_tag.len();

        out.push(("bf_map".to_string(), pos));
        pos += self.bf_map.len();

        out.push(("entity_count".to_string(), pos));
        pos += 4;

        for (idx, ent) in self.entities.iter().enumerate() {
            if idx < 5 {
                out.push((format!("entity_{idx}"), pos));
            }
            pos += 4 + ent.class_name.len() + 4 + ent.type_name.len() + 4 + ent.subtype_name.len() + 4 + ent.payload.len();
            if idx == 4 && self.entities.len() > 5 {
                out.push(("after_entity_4".to_string(), pos));
            }
        }

        pos += self.participants.len();
        out.push(("scenario_mgr".to_string(), pos));
        pos += self.scenario_mgr.len();

        out.push(("counters".to_string(), pos));
        if self.counter_map.len() > 4 {
            out.push(("counters_after_count".to_string(), pos + 4));
        }

        out
    }
}
