//! `ZTCheat`, vanilla's hidden cheats: names typed for an exhibit, the Halloween changes at the start of a game, the
//! sounds a cheat plays, and the set of names (`std::set<std::string>`) a saved game keeps.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{LazyLock, Mutex},
};

use openzt_detour::{
    generated::{
        standalone::{
            ASSIGN_IF_POSITIVE, COLLOSEUM, DEALLOCATE, FLYINGOBJECT, GEORGE_W, HITCHCOCK, OPERATOR_NEW, PERMANENTFLYINGOBJECT, POO_ROCK,
            WRITE_BYTES_TO_FILE,
        },
        ztcheat::{CLEAR, ENTITY_REMOVED, GUEST_ENTERS, INIT, LOAD, RENAME_ENTITY, RENAME_EXHIBIT, SAVE, START_OF_GAME, YOU_GET},
        ztmapview::{PREPARE_TO_DELETE_ENTITY, REMOVE_ENTITY as MAPVIEW_REMOVE_ENTITY},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfconfigfile,
    globals::get_module_base,
    pool_vec::PoolVec,
    resource_manager::vanilla_lookup,
    sound::{sndsound, Sound},
    type_setters::{class_name, for_each_entity, get_type, is_cast_class, set_available, type_id, world},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_rbtree::{rb_string_map_find, rb_string_set_clear, rb_string_set_insert, rb_tree_destroy, walk_nodes},
    vanilla_string::{c_string_bytes, object_bytes, VanillaString},
    ztgamemgr::ZTGameMgr,
    ztresearch::ZTResearchMgr,
    ztunit::ZTUnit,
    ztworldmgr::mgr::{
        registries_and_shows::remove_from_object_list,
        stores::building_map,
        sweeps_and_placement::rubble_all_cars,
        update_and_events::add_ambient_effect,
    },
};

/// `generated.rs` declares only the first argument.
pub(crate) const PERMANENT_FLYING_OBJECT: FunctionDef<unsafe extern "cdecl" fn(i32, u32)> =
    FunctionDef::new(PERMANENTFLYINGOBJECT.address);

/// The saved names, `{head*, size}`.
pub(crate) const NAME_SET_RVA: u32 = 0x0064_1860 - 0x40_0000;
/// `DAT_00639040`: vanilla's `std::map<std::string, CheatNameEntry>` loaded from `skeepr` `.cfg` resources.
/// Kept only for live tests comparing against vanilla; production code reads [`CHEAT_NAME_TABLE`].
pub(crate) const CHEAT_NAME_MAP_RVA: u32 = 0x0063_9040 - 0x40_0000;

/// One block loaded by `ZTCheat::init` (`0x00514554`) from a `skeepr` `.cfg` resource.
///
/// Vanilla's entry constructor (`0x00607c5e`) leaves `bonus_cash` and `color0`–`color2` uninitialized until a `.cfg`
/// key sets them; the port defaults them to `0`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CheatNameEntry {
    pub(crate) type_name: Vec<u8>,
    pub(crate) sub_type_name: Vec<u8>,
    pub(crate) bonus_cash: i32,
    pub(crate) color0: i32,
    pub(crate) color1: i32,
    pub(crate) color2: i32,
    pub(crate) add_research: Vec<i32>,
    pub(crate) one_time_bonus: bool,
}

static CHEAT_NAME_TABLE: LazyLock<Mutex<BTreeMap<Vec<u8>, CheatNameEntry>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// `ZTCheat::init` (`0x00514554`, with its body block at `0x005cba96`): clears the cheat-name table, finds every
/// `skeepr` `.cfg` resource via `BFResource::find`, and creates or updates one [`CheatNameEntry`] per block.
pub(crate) fn init_cheat_table() {
    const SET_NODE_SIZE: u32 = 20;
    CHEAT_NAME_TABLE.lock().unwrap().clear();

    let mut found_set = [0u32; 3];
    let set_addr = found_set.as_mut_ptr() as u32;
    vanilla_lookup::find(set_addr, Some(c"skeepr".as_ptr() as u32), c".cfg".as_ptr() as u32);
    let paths: Vec<u32> = walk_nodes(found_set[0]).map(|node| get_from_memory::<u32>(node + 0x10)).collect();

    for path_ptr in paths {
        let mut cfg = [0u32; 3];
        let cfg_addr = cfg.as_mut_ptr() as u32;
        bfconfigfile::construct(cfg_addr);
        if bfconfigfile::attempt(cfg_addr, path_ptr) {
            let mut blocks = PoolVec::sized(4);
            bfconfigfile::get_blocks(cfg_addr, blocks.out_pointer() as u32);
            let block_count = blocks.end().wrapping_sub(blocks.begin()) >> 2;
            for i in 0..block_count {
                let block_ptr: u32 = get_from_memory(blocks.begin() + i * 4);
                let block_name = c_string_bytes(block_ptr);

                let mut table = CHEAT_NAME_TABLE.lock().unwrap();
                let entry = table.entry(block_name).or_default();

                let mut out_str = 0u32;
                if bfconfigfile::get_string(cfg_addr, block_ptr, c"type".as_ptr() as u32, &mut out_str as *mut u32 as u32) {
                    entry.type_name = c_string_bytes(out_str);
                }
                if bfconfigfile::get_string(cfg_addr, block_ptr, c"subtype".as_ptr() as u32, &mut out_str as *mut u32 as u32) {
                    entry.sub_type_name = c_string_bytes(out_str);
                }

                let mut research_list = PoolVec::sized(4);
                bfconfigfile::get_int_list(cfg_addr, research_list.out_pointer() as u32, block_ptr, c"addresearch".as_ptr() as u32);
                let research_count = research_list.end().wrapping_sub(research_list.begin()) >> 2;
                for j in 0..research_count {
                    entry.add_research.push(get_from_memory(research_list.begin() + j * 4));
                }

                bfconfigfile::get_int(cfg_addr, block_ptr, c"bonuscash".as_ptr() as u32, &mut entry.bonus_cash as *mut i32 as u32);
                bfconfigfile::get_int(cfg_addr, block_ptr, c"color0".as_ptr() as u32, &mut entry.color0 as *mut i32 as u32);
                bfconfigfile::get_int(cfg_addr, block_ptr, c"color1".as_ptr() as u32, &mut entry.color1 as *mut i32 as u32);
                bfconfigfile::get_int(cfg_addr, block_ptr, c"color2".as_ptr() as u32, &mut entry.color2 as *mut i32 as u32);

                let mut one_time = 1i32;
                bfconfigfile::get_int(cfg_addr, block_ptr, c"oneTimeBonus".as_ptr() as u32, &mut one_time as *mut i32 as u32);
                entry.one_time_bonus = one_time == 1;
            }
        }
        bfconfigfile::destroy(cfg_addr);
    }

    rb_tree_destroy(set_addr, SET_NODE_SIZE);
}
const GAME_MGR_RVA: u32 = 0x0063_8048 - 0x40_0000;
const SCENARIO_MGR_RVA: u32 = 0x0063_8ff8 - 0x40_0000;
const RESEARCH_MGR_RVA: u32 = 0x0063_9010 - 0x40_0000;
/// `GLOBAL_ZTApp` handler pointer (`0x00638154`, lazily initialized to `0x00441880`) and loading flag (`0x00638589`).
const APP_HANDLER_RVA: u32 = 0x0063_8154 - 0x40_0000;
const APP_HANDLER_DEFAULT: u32 = 0x0044_1880;
pub(crate) const LOADING_FLAG_RVA: u32 = 0x0063_8589 - 0x40_0000;
/// Cheat flags set by `ZTCheat::renameEntity`.
pub(crate) const EGGMAN_FLAG_RVA: u32 = 0x0063_cfa1 - 0x40_0000;
pub(crate) const ROSALIE_FLAG_RVA: u32 = 0x0065_4ad8 - 0x40_0000;
pub(crate) const DEER_FLAG_RVA: u32 = 0x0065_4ad9 - 0x40_0000;
pub(crate) const DOLITTLE_FLAG_RVA: u32 = 0x0063_c2e3 - 0x40_0000;
pub(crate) const SCHOLL_FLAG_RVA: u32 = 0x0063_c2e4 - 0x40_0000;
pub(crate) const KEEPER_FLAG_RVA: u32 = 0x0063_92c1 - 0x40_0000;
pub(crate) const FRANKENSTEIN_FLAG_RVA: u32 = 0x0064_e83a - 0x40_0000;
/// Bytes `startOfGame` clears.
pub(crate) const START_FLAG_RVAS: [u32; 3] = [0x0063_e256 - 0x40_0000, 0x0064_1ad0 - 0x40_0000, 0x0063_e25c - 0x40_0000];
/// Set once the Halloween ambient object has been added.
pub(crate) const HALLOWEEN_OBJECT_RVA: u32 = 0x0063_cb37 - 0x40_0000;
pub(crate) const WONDERLAND_FLAG_RVA: u32 = 0x0063_92c0 - 0x40_0000;
pub(crate) const MICROSOFT_FLAG_RVA: u32 = 0x0063_c54e - 0x40_0000;
pub(crate) const BLUE_FANG_FLAG_RVA: u32 = 0x0063_aff0 - 0x40_0000;
/// Each cheat sound as `(the entity it belongs to, the sound handle)`.
pub(crate) const CHEAT_SOUND_RVAS: [(u32, u32); 2] =
    [(0x0063_8fac - 0x40_0000, 0x0063_e414 - 0x40_0000), (0x0063_8fa8 - 0x40_0000, 0x0063_e410 - 0x40_0000)];

const GUEST_TAG_RVA: u32 = 0x0063_8700 - 0x40_0000;
const GUIDE_TAG_RVA: u32 = 0x0063_8770 - 0x40_0000;
const MAINT_TAG_RVA: u32 = 0x0063_8780 - 0x40_0000;
const KEEPER_TAG_RVA: u32 = 0x0063_8760 - 0x40_0000;
const ANIMAL_TAG_RVA: u32 = 0x0063_8690 - 0x40_0000;
const UNIT_TAG_RVA: u32 = 0x0063_86b0 - 0x40_0000;
const FENCE_TAG_RVA: u32 = 0x0063_8660 - 0x40_0000;
const BUILDING_TAG_RVA: u32 = 0x0063_8680 - 0x40_0000;
const SCENERY_TAG_RVA: u32 = 0x0063_8670 - 0x40_0000;
const AMBIENT_TAG_RVA: u32 = 0x0063_8740 - 0x40_0000;
/// `DAT_0063b954`: set to `1` while `georgeW` removes foliage entities, cleared to `0` afterwards.
pub(crate) const GEORGE_W_DELETING_FLAG_RVA: u32 = 0x0063_b954 - 0x40_0000;
const SCENERY_IS_FOLIAGE: u32 = 0x12a;
const ENTITY_UPDATE_SLOT: u32 = 0x28;
const ENTITY_VTABLE_RESET_SLOT: u32 = 0x38;
const SCENERY_RUBBLE_SLOT: u32 = 0x124;
const UNIT_STOP_EVERYTHING_SLOT: u32 = 0x198;
const UNIT_SET_SPEED_SLOT: u32 = 0x1c0;
const ANIMAL_GET_HABITAT_SLOT: u32 = 0x24c;
const WORLD_FIND_TYPES_SLOT: u32 = 0x14;
const GUEST_ZETA_FLAG_A: u32 = 0x320;
const GUEST_ZETA_FLAG_B: u32 = 0x324;
const GUEST_SCARED_FLAG: u32 = 0x336;
const GUEST_HITCHCOCK_FLAG: u32 = 0x33b;
const GUEST_CHEAT_BITS: u32 = 0x340;
const UNIT_SPEED: u32 = 0x1f8;
const FENCE_STRENGTH: u32 = 0x160;
const FENCE_BROKEN: u32 = 0x164;
const FENCE_TYPE_MAX_STRENGTH: u32 = 0x170;
const BUILDING_TYPE_RUBBLABLE: u32 = 0x59;
const ENTITY_TYPE_FAMILY_ID: u32 = 0x54;
const ANIMAL_TYPE_GRIZZLY_FIELD: u32 = 0x3b4;
const TYPE_SUB_NAME: u32 = 0xa4;
const HITCHCOCK_BIRD_IDS: [i32; 2] = [0x13bc, 0x13bd];
const HITCHCOCK_WAVE_COUNT: usize = 15;

const ENTITY_TYPE: u32 = 0x128;
/// An entity's `vector<uint8_t>` of chosen colour replacements.
const COLOURS_BEGIN: u32 = 0xfc;
const COLOURS_END: u32 = 0x100;
const GUEST_ALTERNATE: u32 = 0x320;
const BUILDING_RECOLOURABLE: u32 = 0x5a;
const COLOUR_SETS_BEGIN: u32 = 0x28;
const COLOUR_SETS_END: u32 = 0x2c;
const COLOUR_SET_SIZE: i32 = 0xc;
const TYPE_NAME: u32 = 0x98;
const AMBIENT_VALUE: u32 = 0x10c;
/// The entity's virtual that changes its type.
const ENTITY_SET_TYPE_SLOT: u32 = 0x7c;

/// The entity type's `create(arg)`.
const TYPE_CREATE_SLOT: u32 = 0x24;
/// The world's `addEntity`.
const WORLD_ADD_ENTITY_SLOT: u32 = 0x18;
/// The entity's deleting destructor.
const ENTITY_DELETE_SLOT: u32 = 0x18;
const ENTITY_POSITION: u32 = 0xb4;
/// The sound's slot that plays it at a position.
const SOUND_PLAY_AT_SLOT: u32 = 0x34;
const SOUND_SIZE: u32 = 8;
/// `GLOBAL_DX8SndMgr`, a pointer-typed global.
const SOUND_MANAGER_RVA: u32 = 0x0063_80a8 - 0x40_0000;
pub(crate) const HALLOWEEN_REWARD_GIVEN_RVA: u32 = 0x0063_cb38 - 0x40_0000;
/// The two holiday rewards, each with the byte that says it is unlocked.
pub(crate) const HOLIDAY_REWARDS: [(i32, u32); 2] = [(0x1ba7, 0x0063_cb39 - 0x40_0000), (0x1ba5, 0x0063_cb3a - 0x40_0000)];
const BONUS_REWARD_ID: i32 = 0x2397;
pub(crate) const BONUS_ASKED_RVA: u32 = 0x0063_cb35 - 0x40_0000;
pub(crate) const BONUS_GIVEN_RVA: u32 = 0x0063_cb36 - 0x40_0000;

const POO_TYPE_IDS: [i32; 3] = [0x17ce, 0x17cf, 0x17d0];
const ROCK_TYPE_ID: i32 = 0x23f0;
const HALLOWEEN_AMBIENT_ID: i32 = 0x13dc;
const HALLOWEEN_AMBIENT_VALUE: u32 = 0x1e;
const HALLOWEEN_REWARD_ID: i32 = 0x1ba6;
const START_LOCKED_IDS: [i32; 4] = [0x1ba5, 0x1ba6, 0x1ba7, 0x2397];
/// Saved names are shorter than this.
const NAME_LIMIT: u32 = 0x1000;
/// The first save version that holds the names.
const NAMES_VERSION: u32 = 0x68;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// `ZTCheat::clear` (`0x004c6a3e`): clears both cheat sound flags (`0x0063e25c`, `0x0063e256`), stops and deletes
/// both active cheat sounds (`0x0063e414`, `0x0063e410`), and clears their owner entity pointers (`0x00638fac`,
/// `0x00638fa8`).
pub(crate) fn clear() {
    save_to_memory(base() + START_FLAG_RVAS[2], 0u8);
    save_to_memory(base() + START_FLAG_RVAS[0], 0u8);
    for (owner_rva, sound_rva) in CHEAT_SOUND_RVAS {
        let (owner, slot) = (base() + owner_rva, base() + sound_rva);
        let sound = || Sound(get_from_memory(slot));
        if sound().0 != 0 {
            if sound().valid() && sound().is_playing() {
                sound().stop();
            }
            if sound().0 != 0 {
                sound().delete();
            }
            save_to_memory(slot, 0u32);
        }
        save_to_memory(owner, 0u32);
    }
}

/// `ZTCheat::entityRemoved` (`0x0041e1fd`): stops and deletes the cheat sounds belonging to `entity`.
pub(crate) fn entity_removed(entity: u32) {
    for (owner_rva, sound_rva) in CHEAT_SOUND_RVAS {
        let (owner, slot) = (base() + owner_rva, base() + sound_rva);
        if get_from_memory::<u32>(owner) != entity {
            continue;
        }
        let sound = || Sound(get_from_memory(slot));
        if sound().0 != 0 {
            if sound().valid() && sound().is_playing() {
                sound().stop();
            }
            if sound().0 != 0 {
                sound().delete();
            }
            save_to_memory(slot, 0u32);
        }
        save_to_memory(owner, 0u32);
    }
}

fn colour_count(entity: u32) -> i32 {
    get_from_memory::<u32>(entity + COLOURS_END).wrapping_sub(get_from_memory(entity + COLOURS_BEGIN)) as i32
}

fn set_colour(entity: u32, index: u32, colour: u8) {
    save_to_memory(get_from_memory::<u32>(entity + COLOURS_BEGIN) + index, colour);
}

/// `assignIfPositive` (`0x0060875c`): sets `entity`'s colour replacement at `index` to `colour` when
/// `index < colour_count(entity)` (signed comparison matching vanilla `CMP EAX, EDX; JGE`).
pub(crate) fn assign_if_positive(entity: u32, index: i32, colour: u8) {
    if index < colour_count(entity) {
        save_to_memory(get_from_memory::<u32>(entity + COLOURS_BEGIN).wrapping_add(index as u32), colour);
    }
}

/// `setAllGuestColors` (`0x0060739a`): the first two colours of every guest; a guest with `+0x320` set takes
/// `alternate` as its second.
pub(crate) fn set_all_guest_colors(first: u8, second: u8, alternate: u8) {
    for_each_entity(|entity| {
        if !is_cast_class(get_from_memory(entity + ENTITY_TYPE), GUEST_TAG_RVA) {
            return;
        }
        if colour_count(entity) > 0 {
            set_colour(entity, 0, first);
        }
        let second = if get_from_memory::<u32>(entity + GUEST_ALTERNATE) == 0 { second } else { alternate };
        if colour_count(entity) > 1 {
            set_colour(entity, 1, second);
        }
    });
}

/// `setAllBuildingColors` (`0x006072e4`): the first colour of every recolourable building, and the second where its
/// type has more than one set of them.
pub(crate) fn set_all_building_colors(first: u8, second: u8) {
    for_each_entity(|entity| {
        let entity_type = || get_from_memory::<u32>(entity + ENTITY_TYPE);
        if !is_cast_class(entity_type(), BUILDING_TAG_RVA) || get_from_memory::<u8>(entity_type() + BUILDING_RECOLOURABLE) == 0 {
            return;
        }
        if colour_count(entity) > 0 {
            set_colour(entity, 0, first);
        }
        let sets = get_from_memory::<u32>(entity_type() + COLOUR_SETS_END)
            .wrapping_sub(get_from_memory(entity_type() + COLOUR_SETS_BEGIN)) as i32
            / COLOUR_SET_SIZE;
        if sets > 1 && colour_count(entity) > 1 {
            set_colour(entity, 1, second);
        }
    });
}

/// `flyingobject` (`0x005a58ff`): adds the ambient effect `id` and a new entity of that type to the world, and returns
/// the entity. `0` when the world, the type or the entity is missing, and when the world refuses the entity, which is
/// then deleted (vanilla returns the freed entity's pointer).
pub(crate) fn flying_object(id: i32) -> u32 {
    let world = world();
    if world == 0 {
        return 0;
    }
    add_ambient_effect(world, id);
    let entity_type = get_type(world, id);
    if entity_type == 0 {
        return 0;
    }
    let create = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, TYPE_CREATE_SLOT) };
    let entity = unsafe { create(entity_type, 0) };
    if entity == 0 {
        return 0;
    }
    let add = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(world, WORLD_ADD_ENTITY_SLOT) };
    if low_byte_bool(unsafe { add(world, entity) }) {
        return entity;
    }
    let delete = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, ENTITY_DELETE_SLOT) };
    unsafe { delete(entity, 1) };
    0
}

/// A sound that flies an object over the zoo on one day of the year.
struct DatedSound {
    day: u32,
    month: u32,
    ambient_id: i32,
    file_rva: u32,
    started_rva: u32,
    /// Index into [`CHEAT_SOUND_RVAS`].
    slot: usize,
    attenuation: i32,
}

const SLEIGH: DatedSound = DatedSound {
    day: 25,
    month: 12,
    ambient_id: 0x13db,
    file_rva: 0x0064_e9dc - 0x40_0000,
    started_rva: 0x0063_e256 - 0x40_0000,
    slot: 1,
    attenuation: 0,
};
const BIPLANE: DatedSound = DatedSound {
    day: 15,
    month: 9,
    ambient_id: 0x13da,
    file_rva: 0x0065_1f0c - 0x40_0000,
    started_rva: 0x0063_e25c - 0x40_0000,
    slot: 0,
    attenuation: 1000,
};

/// On the sound's day, once per visit to that day, flies its object and plays its file at it; the flag clears on any
/// other day.
fn play_dated_sound(game_mgr: &ZTGameMgr, dated: &DatedSound) {
    let started = base() + dated.started_rva;
    if !game_mgr.is_game_date(dated.day, dated.month) {
        save_to_memory(started, 0u8);
        return;
    }
    if get_from_memory::<u8>(started) != 0 {
        return;
    }
    save_to_memory(started, 1u8);
    let (owner_rva, sound_rva) = CHEAT_SOUND_RVAS[dated.slot];
    let (owner, slot) = (base() + owner_rva, base() + sound_rva);
    let entity = flying_object(dated.ambient_id);
    save_to_memory(owner, entity);
    if entity == 0 {
        return;
    }
    let manager: u32 = get_from_memory(base() + SOUND_MANAGER_RVA);
    let handle = unsafe { OPERATOR_NEW.original()(SOUND_SIZE) } as u32;
    if handle != 0 {
        sndsound::construct(handle);
    }
    save_to_memory(slot, handle);
    let sound = || Sound(get_from_memory(slot));
    if sound().0 == 0 || !sound().attempt(manager, (base() + dated.file_rva) as *const i8) {
        return;
    }
    sound().set_base_attenuation(dated.attenuation);
    let play_at = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(sound().0, SOUND_PLAY_AT_SLOT) };
    unsafe { play_at(sound().0, get_from_memory::<u32>(owner) + ENTITY_POSITION) };
}

/// Unlocks the reward `id` while the date is `day`/`month` and locks it again afterwards, once each way.
fn reward_on_date(game_mgr: &ZTGameMgr, day: u32, month: u32, id: i32, given_rva: u32) {
    let given = base() + given_rva;
    let was_given = get_from_memory::<u8>(given) != 0;
    if game_mgr.is_game_date(day, month) {
        if !was_given {
            set_available(id, 1);
            save_to_memory(given, 1u8);
        }
    } else if was_given {
        set_available(id, 0);
        save_to_memory(given, 0u8);
    }
}

/// `ZTCheat::guestEnters` (`0x004f7ebe`): the holiday sleigh, the Halloween object, the September biplane and the
/// dated rewards, run each time a guest arrives.
pub(crate) fn guest_enters() {
    let game_mgr: u32 = get_from_memory(base() + GAME_MGR_RVA);
    if game_mgr == 0 {
        return;
    }
    let game_mgr = unsafe { ref_from_memory::<ZTGameMgr>(game_mgr as *const u32) };
    play_dated_sound(game_mgr, &SLEIGH);
    if game_mgr.is_game_date(31, 10) {
        flying_object(HALLOWEEN_AMBIENT_ID);
    }
    play_dated_sound(game_mgr, &BIPLANE);
    if get_from_memory::<u8>(base() + HALLOWEEN_OBJECT_RVA) == 0 {
        reward_on_date(game_mgr, 31, 10, HALLOWEEN_REWARD_ID, HALLOWEEN_REWARD_GIVEN_RVA);
    }
    for (id, given_rva) in HOLIDAY_REWARDS {
        reward_on_date(game_mgr, 25, 12, id, given_rva);
    }
    let (asked, given) = (base() + BONUS_ASKED_RVA, base() + BONUS_GIVEN_RVA);
    if get_from_memory::<u8>(given) == 0 && get_from_memory::<u8>(asked) != 0 {
        set_available(BONUS_REWARD_ID, 1);
        save_to_memory(given, 1u8);
    }
}

/// `permanentflyingobject` (`0x00607a78`): adds the ambient effect `id` and stores `value` in its type.
pub(crate) fn permanent_flying_object(id: i32, value: u32) {
    let world = world();
    if world == 0 {
        return;
    }
    add_ambient_effect(world, id);
    let entity_type = get_type(world, id);
    if entity_type != 0 && is_cast_class(entity_type, AMBIENT_TAG_RVA) {
        save_to_memory(entity_type + AMBIENT_VALUE, value);
    }
}

/// `pooRock` (`0x00607871`): turns every pile of poo into a rock.
pub(crate) fn poo_rock() {
    let world = world();
    if world == 0 {
        return;
    }
    let rock = get_type(world, ROCK_TYPE_ID);
    if rock == 0 {
        return;
    }
    for_each_entity(|entity| {
        let entity_type = || get_from_memory::<u32>(entity + ENTITY_TYPE);
        if !is_cast_class(entity_type(), SCENERY_TAG_RVA) || !POO_TYPE_IDS.contains(&type_id(entity_type())) {
            return;
        }
        // The object list a pile is in is named after its type: class, type name, "poo".
        let mut list = object_bytes(class_name(entity_type()));
        list.extend(object_bytes(entity_type() + TYPE_NAME));
        list.extend_from_slice(b"poo");
        let list = VanillaString::from_bytes(&list);
        remove_from_object_list(list.as_ptr() as u32, entity as i32);
        let set_type = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(entity, ENTITY_SET_TYPE_SLOT) };
        unsafe { set_type(entity, rock, 1) };
    });
}

/// `georgeW` (`0x00607174`): removes every foliage scenery entity via `ZTMapView::prepareToDeleteEntity` +
/// `ZTMapView::removeEntity(entity, true)`, then refunds $300 construction and adds $300 cash.
pub(crate) fn george_w() {
    let mut foliage = Vec::new();
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if entity_type != 0 && is_cast_class(entity_type, SCENERY_TAG_RVA) && get_from_memory::<u8>(entity_type + SCENERY_IS_FOLIAGE) != 0 {
            foliage.push(entity);
        }
    });
    save_to_memory(base() + GEORGE_W_DELETING_FLAG_RVA, 1u8);
    let mapview = crate::bfuimgr::map_view() as *const u32;
    for entity in foliage {
        unsafe { PREPARE_TO_DELETE_ENTITY.original()(mapview, entity as *const u32) };
        unsafe { MAPVIEW_REMOVE_ENTITY.original()(mapview, entity as *const i32, 1) };
    }
    save_to_memory(base() + GEORGE_W_DELETING_FLAG_RVA, 0u8);
    let game_mgr_ptr: u32 = get_from_memory(base() + GAME_MGR_RVA);
    let game_mgr = unsafe { ref_from_memory::<ZTGameMgr>(game_mgr_ptr as *const u32) };
    let zoo_status = unsafe { ref_from_memory::<crate::zoostatus::ZooStatus>((game_mgr_ptr + 0x10) as *const u32) };
    zoo_status.refund_construction(300.0);
    game_mgr.add_cash(300.0);
}

/// `colloseum` (`0x006074ed`): breaks every deteriorating fence and updates it with `i32::MAX`.
pub(crate) fn colloseum() {
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if is_cast_class(entity_type, FENCE_TAG_RVA) && unsafe { crate::ztfence::can_deteriorate(entity) } {
            unsafe { crate::ztfence::set_broken(entity, false) };
            let update = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, i32)>(entity, ENTITY_UPDATE_SLOT) };
            unsafe { update(entity, i32::MAX) };
        }
    });
}

/// `hitchcock` (`0x00607552`): sets the Hitchcock flag (`+0x33b`) on every guest and spawns 15 pairs of bird
/// ambient effects (`0x13bc`, `0x13bd`).
pub(crate) fn hitchcock() {
    for_each_entity(|entity| {
        if is_cast_class(get_from_memory(entity + ENTITY_TYPE), GUEST_TAG_RVA) {
            save_to_memory(entity + GUEST_HITCHCOCK_FLAG, 1u8);
        }
    });
    for _ in 0..HITCHCOCK_WAVE_COUNT {
        for id in HITCHCOCK_BIRD_IDS {
            flying_object(id);
        }
    }
}

/// `researchCat` (`0x00607001`): completes every program in every research category matching `category_id`.
fn research_cat(category_id: i32) {
    let mgr_ptr: u32 = get_from_memory(base() + RESEARCH_MGR_RVA);
    if mgr_ptr == 0 {
        return;
    }
    let mgr = unsafe { ref_from_memory::<ZTResearchMgr>(mgr_ptr as *const u32) };
    for branch in mgr.branches() {
        for category in branch.categories() {
            if category.id == category_id {
                for program in category.programs() {
                    program.complete_by_cheat();
                }
            }
        }
    }
}

/// `fixAllFences` (`0x006070ef`): restores every broken fence, and every intact fence whose strength is at or below
/// its type's max strength (`+0x170`), via `ZTFence::setHealthy`.
fn fix_all_fences() {
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if !is_cast_class(entity_type, FENCE_TAG_RVA) {
            return;
        }
        let broken = get_from_memory::<u8>(entity + FENCE_BROKEN) != 0;
        if !broken {
            let strength: i32 = get_from_memory(entity + FENCE_STRENGTH);
            let max_strength: i32 = get_from_memory(entity_type + FENCE_TYPE_MAX_STRENGTH);
            if strength > max_strength {
                return;
            }
        }
        unsafe { crate::ztfence::set_healthy(entity) };
    });
}

/// `zetaPsi` (`0x00607434`): turns every adult/unflagged guest (`+0x320 == 0 && +0x324 == 0`) yellow-shirted,
/// and if not currently in a building-use goal, stops their current action, sets `+0x336`, and calls vtable `+0x38`.
fn zeta_psi() {
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if !is_cast_class(entity_type, GUEST_TAG_RVA)
            || get_from_memory::<u32>(entity + GUEST_ZETA_FLAG_A) != 0
            || get_from_memory::<u32>(entity + GUEST_ZETA_FLAG_B) != 0
        {
            return;
        }
        if colour_count(entity) > 0 {
            set_colour(entity, 0, 5);
        }
        if colour_count(entity) > 1 {
            set_colour(entity, 1, 6);
        }
        if !ZTUnit(entity).has_building_use_goal() {
            let stop = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32)>(entity, UNIT_STOP_EVERYTHING_SLOT) };
            unsafe { stop(entity, 1, 0, 1) };
            save_to_memory(entity + GUEST_SCARED_FLAG, 1u8);
            let reset = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(entity, ENTITY_VTABLE_RESET_SLOT) };
            unsafe { reset(entity) };
        }
    });
}

/// `deerBear` (`0x006075ea`): updates grizzly animal types' `+0x3b4` field to `0x1f5` when type `0x1398` exists,
/// and sets `+0x30 = 1` on the habitat/object returned by vtable `+0x24c` for every `0x1398` animal with `+0x2c == 0`.
fn deer_bear() {
    let world = world();
    if get_type(world, 0x1398) != 0 {
        let animals = VanillaString::from_bytes(b"animals");
        let grizzly = VanillaString::from_bytes(b"grizzly");
        let mut types_vec = [0u32; 3];
        let find_types = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32, u32, u32)>(world, WORLD_FIND_TYPES_SLOT)
        };
        unsafe {
            find_types(world, types_vec.as_mut_ptr() as u32, animals.as_ptr() as u32, grizzly.as_ptr() as u32, 0);
        }
        let mut cursor = types_vec[0];
        while cursor != types_vec[1] {
            let entity_type: u32 = get_from_memory(cursor);
            if entity_type != 0 && is_cast_class(entity_type, ANIMAL_TAG_RVA) {
                save_to_memory(entity_type + ANIMAL_TYPE_GRIZZLY_FIELD, 0x1f5u32);
            }
            cursor = cursor.wrapping_add(4);
        }
        crate::std_vectors::free_buffer(types_vec.as_ptr() as u32, 4);
    }
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if is_cast_class(entity_type, ANIMAL_TAG_RVA) && type_id(entity_type) == 0x1398 {
            let get_habitat = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(entity, ANIMAL_GET_HABITAT_SLOT) };
            let habitat = unsafe { get_habitat(entity) };
            if habitat != 0 && get_from_memory::<u8>(habitat + 0x2c) == 0 {
                save_to_memory(habitat + 0x30, 1u8);
            }
        }
    });
}

/// `killDinos` (`0x00607757`): removes every dinosaur animal (`family_id == 1`) via `ZTMapView::prepareToDeleteEntity`
/// + `ZTMapView::removeEntity(entity, true)` while `DAT_0063b954` is set.
fn kill_dinos() {
    let mut dinos = Vec::new();
    for_each_entity(|entity| {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if entity_type != 0 && is_cast_class(entity_type, ANIMAL_TAG_RVA) && get_from_memory::<u8>(entity_type + ENTITY_TYPE_FAMILY_ID) == 1 {
            dinos.push(entity);
        }
    });
    save_to_memory(base() + GEORGE_W_DELETING_FLAG_RVA, 1u8);
    let mapview = crate::bfuimgr::map_view() as *const u32;
    for entity in dinos {
        unsafe { PREPARE_TO_DELETE_ENTITY.original()(mapview, entity as *const u32) };
        unsafe { MAPVIEW_REMOVE_ENTITY.original()(mapview, entity as *const i32, 1) };
    }
    save_to_memory(base() + GEORGE_W_DELETING_FLAG_RVA, 0u8);
}

/// `ZTWorldMgr::rubbleAllBuildings` (`0x0060d694`): collects every distinct building from the building map in
/// ascending pointer order and calls its `rubble` virtual (`+0x124`) when its type's `+0x59` byte is non-zero.
fn rubble_all_buildings() {
    for building in building_map::all_unique_buildings_sorted() {
        let entity_type: u32 = get_from_memory(building + ENTITY_TYPE);
        if get_from_memory::<u8>(entity_type + BUILDING_TYPE_RUBBLABLE) != 0 {
            let rubble = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(building, SCENERY_RUBBLE_SLOT) };
            unsafe { rubble(building) };
        }
    }
}

/// `ZTGameMgr::addDonation_0x6089e8` (`0x006089e8`): records a donation and adds the same cash to `ZTGameMgr`.
fn add_donation(game_mgr_ptr: u32, amount: f32) {
    let zoo_status = unsafe { ref_from_memory::<crate::zoostatus::ZooStatus>((game_mgr_ptr + 0x10) as *const u32) };
    let game_mgr = unsafe { ref_from_memory::<ZTGameMgr>(game_mgr_ptr as *const u32) };
    zoo_status.increase_donations(amount);
    game_mgr.add_cash(amount);
}

fn set_guest_cheat_bit(entity: u32, bit: u8) {
    let bits: u8 = get_from_memory(entity + GUEST_CHEAT_BITS);
    save_to_memory(entity + GUEST_CHEAT_BITS, bits | bit);
}

/// `ZTCheat::renameEntity` (`0x0044940b`): runs any hardcoded entity-rename cheat matching `entity` and `new_name`,
/// then (when not loading) checks the `skeepr` `.cfg` name table ([`CHEAT_NAME_TABLE`]) and applies its donation,
/// colour replacements, research completions, and one-time name-set registration (`DAT_00641860`).
pub(crate) fn rename_entity(entity: u32, _old_name: u32, new_name: u32) {
    let name = object_bytes(new_name);
    if entity != 0 {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if is_cast_class(entity_type, GUEST_TAG_RVA) {
            match name.as_slice() {
                b"Alfred H" => hitchcock(),
                b"Russell C" => colloseum(),
                b"Mr. Pink" => {
                    set_all_guest_colors(8, 0, 0);
                    set_all_building_colors(0x15, 0x10);
                }
                b"Mr. Orange" => {
                    set_all_guest_colors(10, 1, 0);
                    set_all_building_colors(7, 0xb);
                }
                b"Mr. Brown" => {
                    set_all_guest_colors(0xe, 5, 0);
                    set_all_building_colors(0xe, 0x13);
                }
                b"Mr. White" => {
                    set_all_guest_colors(0, 6, 1);
                    set_all_building_colors(0x17, 4);
                }
                b"Mr. Blue" => {
                    set_all_guest_colors(0xf, 0, 3);
                    set_all_building_colors(0, 0x16);
                }
                b"Mr. Blonde" => {
                    set_all_guest_colors(9, 1, 4);
                    set_all_building_colors(0xf, 0xc);
                }
                b"Steve Serafino" => research_cat(0x5aa1),
                b"Charlie Peterson" => research_cat(0x5aa2),
                b"John Wheeler" => research_cat(0x5aa3),
                b"Andrew Binder" => research_cat(0x5aa4),
                b"Hank Howie" => research_cat(0x5aa5),
                b"Adam Levesque" => research_cat(0x5aa6),
                b"Lou Catanzaro" => research_cat(0x5aa7),
                b"Zeta Psi" => zeta_psi(),
                b"Akiyama" => {
                    let scenario_mgr: u32 = get_from_memory(base() + SCENARIO_MGR_RVA);
                    unsafe { crate::ztscenario::manager::unlock_all_scenarios(scenario_mgr) };
                }
                b"Eggman" => save_to_memory(base() + EGGMAN_FLAG_RVA, 1u8),
                b"Dinoman" => research_cat(0x5aad),
                b"Ron Propst" => research_cat(0x5aae),
                b"Marwan Jubran" => unsafe { rubble_all_cars(world()) },
                b"Stinky" => set_guest_cheat_bit(entity, 0x02),
                b"rpro" if object_bytes(entity_type + TYPE_NAME).first() == Some(&b'm') => set_guest_cheat_bit(entity, 0x04),
                b"Boogyman" if object_bytes(entity_type + TYPE_NAME).first() == Some(&b'm') => set_guest_cheat_bit(entity, 0x08),
                b"Yellowman" if object_bytes(entity_type + TYPE_NAME).first() == Some(&b'm') => {
                    set_guest_cheat_bit(entity, 0x10);
                    if colour_count(entity) > 0 {
                        set_colour(entity, 0, 9);
                    }
                }
                b"Redman" if object_bytes(entity_type + TYPE_NAME).first() == Some(&b'm') => {
                    set_guest_cheat_bit(entity, 0x20);
                    if colour_count(entity) > 0 {
                        set_colour(entity, 0, 1);
                    }
                }
                _ => {}
            }
        } else if is_cast_class(entity_type, GUIDE_TAG_RVA) {
            if name.as_slice() == b"Rosalie" && object_bytes(entity_type + TYPE_SUB_NAME).as_slice() == b"f" {
                save_to_memory(base() + ROSALIE_FLAG_RVA, 1u8);
            }
        } else if is_cast_class(entity_type, MAINT_TAG_RVA) {
            if object_bytes(entity_type + TYPE_SUB_NAME).as_slice() == b"m" {
                match name.as_slice() {
                    b"George W" => george_w(),
                    b"Bob V" => fix_all_fences(),
                    b"The Rock" => rubble_all_buildings(),
                    _ => {}
                }
            }
        } else if is_cast_class(entity_type, KEEPER_TAG_RVA) {
            let sub_name = object_bytes(entity_type + TYPE_SUB_NAME);
            if name.as_slice() == b"Dr. Dolittle" && sub_name.as_slice() == b"m" {
                save_to_memory(base() + DOLITTLE_FLAG_RVA, 1u8);
            } else if type_id(entity_type) == 0x254f && name.as_slice() == b"Dr. Scholl" {
                if is_cast_class(entity_type, UNIT_TAG_RVA) {
                    save_to_memory(base() + SCHOLL_FLAG_RVA, 1u8);
                    let speed: u32 = get_from_memory(entity + UNIT_SPEED);
                    let set_speed = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(entity, UNIT_SET_SPEED_SLOT) };
                    unsafe { set_speed(entity, speed.wrapping_shl(1)) };
                }
            } else if (sub_name.as_slice() == b"f" && name.as_slice() == b"Susan Kittleson")
                || (sub_name.as_slice() == b"m" && name.as_slice() == b"Chuck Frizelle")
            {
                save_to_memory(base() + KEEPER_FLAG_RVA, 1u8);
            } else if type_id(entity_type) == 0x254f && name.as_slice() == b"Dr. Frankenstein" {
                save_to_memory(base() + FRANKENSTEIN_FLAG_RVA, 1u8);
            }
        } else if is_cast_class(entity_type, ANIMAL_TAG_RVA) {
            if type_id(entity_type) == 0x1398 && name.as_slice() == b"Deer" {
                save_to_memory(base() + DEER_FLAG_RVA, 1u8);
                deer_bear();
            } else if type_id(entity_type) == 0x14b4 && name.as_slice() == b"Comet" {
                kill_dinos();
            }
        }
    }

    if get_from_memory::<u32>(base() + APP_HANDLER_RVA) == 0 {
        save_to_memory(base() + APP_HANDLER_RVA, APP_HANDLER_DEFAULT);
    }
    if get_from_memory::<u8>(base() + LOADING_FLAG_RVA) != 0 {
        return;
    }

    let Some(entry) = CHEAT_NAME_TABLE.lock().unwrap().get(&name).cloned() else {
        return;
    };
    let name_set = base() + NAME_SET_RVA;
    if entry.one_time_bonus && rb_string_map_find(name_set, &name).is_some() {
        return;
    }

    // Vanilla gates both the `type_name` and `sub_type_name` checks on `entry.type_name` being non-empty.
    if !entry.type_name.is_empty() {
        let entity_type: u32 = get_from_memory(entity + ENTITY_TYPE);
        if entry.type_name != object_bytes(entity_type + TYPE_NAME)
            || entry.sub_type_name != object_bytes(entity_type + TYPE_SUB_NAME)
        {
            return;
        }
    }

    add_donation(get_from_memory(base() + GAME_MGR_RVA), entry.bonus_cash as f32);
    assign_if_positive(entity, 0, entry.color0 as u8);
    assign_if_positive(entity, 1, entry.color1 as u8);
    assign_if_positive(entity, 2, entry.color2 as u8);

    let research_mgr_ptr: u32 = get_from_memory(base() + RESEARCH_MGR_RVA);
    if research_mgr_ptr != 0 {
        let research_mgr = unsafe { ref_from_memory::<ZTResearchMgr>(research_mgr_ptr as *const u32) };
        for &program_id in &entry.add_research {
            if let Some(program) = research_mgr.get_program(program_id) {
                program.complete_by_cheat();
            }
        }
    }
    rb_string_set_insert(name_set, &name);
}

/// `ZTCheat::startOfGame` (`0x00591426`): locks the reward types again, and dresses the zoo up on Halloween.
pub(crate) fn start_of_game() {
    for rva in START_FLAG_RVAS {
        save_to_memory(base() + rva, 0u8);
    }
    if get_from_memory::<u32>(base() + GAME_MGR_RVA) == 0 {
        return;
    }
    for id in START_LOCKED_IDS {
        set_available(id, 0);
    }
    if !ZTGameMgr::is_real_world_date(31, 10) {
        return;
    }
    if get_from_memory::<u8>(base() + HALLOWEEN_OBJECT_RVA) == 0 {
        save_to_memory(base() + HALLOWEEN_OBJECT_RVA, 1u8);
        permanent_flying_object(HALLOWEEN_AMBIENT_ID, HALLOWEEN_AMBIENT_VALUE);
    }
    set_all_guest_colors(10, 2, 0xb);
    set_all_building_colors(7, 5);
    set_available(HALLOWEEN_REWARD_ID, 1);
}

/// `ZTCheat::renameExhibit` (`0x005aee66`): runs the cheat the exhibit name in the string object at `name` spells.
pub(crate) fn rename_exhibit(name: u32) {
    match object_bytes(name).as_slice() {
        b"wonderland" => save_to_memory(base() + WONDERLAND_FLAG_RVA, 1u8),
        b"Microsoft" => save_to_memory(base() + MICROSOFT_FLAG_RVA, 1u8),
        b"Blue Fang" => save_to_memory(base() + BLUE_FANG_FLAG_RVA, 1u8),
        b"Xanadu" => set_available(0x13b9, 1),
        b"Cretaceous Corral" => set_available(0x13b6, 1),
        b"Kathmandu" => set_available(0x13b7, 1),
        b"Copralite Corner" => poo_rock(),
        b"Super Croc" => set_available(0x14d4, 1),
        _ => {}
    }
}

fn write(source: u32, size: u32, file: *const i8) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(source as *const u32, size, 1, file) == 1 }
}

fn read(destination: *mut u8, size: u32, file: *const u8) -> bool {
    unsafe { DEALLOCATE.hooked()(destination as *const u32, size, 1, file) == 1 }
}

/// `ZTCheat::save` (`0x0047a10c`): the count of names, then each as a length and its bytes. Fails on a name of
/// 4096 bytes or more.
pub(crate) fn save(file: *const i8) -> bool {
    let set = base() + NAME_SET_RVA;
    let count: u32 = get_from_memory(set + 4);
    if !write(&count as *const u32 as u32, 4, file) {
        return false;
    }
    for node in walk_nodes(get_from_memory(set)) {
        let (begin, end): (u32, u32) = (get_from_memory(node + 0x10), get_from_memory(node + 0x14));
        let length = end.wrapping_sub(begin);
        if length >= NAME_LIMIT {
            return false;
        }
        let mut written = write(&length as *const u32 as u32, 4, file);
        if length != 0 {
            written &= write(begin, length, file);
        }
        if !written {
            return false;
        }
    }
    true
}

/// `ZTCheat::load` (`0x00594197`): replaces the names with those `save` wrote. Saves from before version 0x68 hold
/// none.
pub(crate) fn load(file: *const u8, version: u32) -> bool {
    let set = base() + NAME_SET_RVA;
    rb_string_set_clear(set);
    if version < NAMES_VERSION {
        return true;
    }
    let mut count = 0i32;
    if !read(&mut count as *mut i32 as *mut u8, 4, file) {
        return false;
    }
    for _ in 0..count.max(0) {
        let mut length = 0u32;
        if !read(&mut length as *mut u32 as *mut u8, 4, file) || length >= NAME_LIMIT {
            return false;
        }
        let mut name = vec![0u8; length as usize];
        if length != 0 && !read(name.as_mut_ptr(), length, file) {
            return false;
        }
        rb_string_set_insert(set, &name);
    }
    true
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(YOU_GET)]
    unsafe extern "cdecl" fn you_get_detour(id: i32, available: bool) {
        set_available(id, u32::from(available));
    }

    #[detour(GUEST_ENTERS)]
    unsafe extern "stdcall" fn guest_enters_detour() {
        guest_enters();
    }

    #[detour(FLYINGOBJECT)]
    unsafe extern "cdecl" fn flying_object_detour(id: u32) -> *const i32 {
        flying_object(id as i32) as *const i32
    }

    #[detour(CLEAR)]
    unsafe extern "stdcall" fn clear_detour() {
        clear();
    }

    #[detour(INIT)]
    unsafe extern "stdcall" fn init_detour() {
        init_cheat_table();
    }

    #[detour(START_OF_GAME)]
    unsafe extern "stdcall" fn start_of_game_detour() {
        start_of_game();
    }

    #[detour(ENTITY_REMOVED)]
    unsafe extern "cdecl" fn entity_removed_detour(entity: i32) {
        entity_removed(entity as u32);
    }

    #[detour(SAVE)]
    unsafe extern "cdecl" fn save_detour(file: *const i8) -> bool {
        save(file)
    }

    #[detour(LOAD)]
    unsafe extern "cdecl" fn load_detour(file: *const u8, version: u32) -> u32 {
        u32::from(load(file, version))
    }

    #[detour(RENAME_ENTITY)]
    unsafe extern "cdecl" fn rename_entity_detour(entity: *const i32, old_name: u32, new_name: *const u8) {
        rename_entity(entity as u32, old_name, new_name as u32);
    }

    #[detour(RENAME_EXHIBIT)]
    unsafe extern "cdecl" fn rename_exhibit_detour(_habitat: u32, _old_name: u32, new_name: *const i8) {
        rename_exhibit(new_name as u32);
    }

    #[detour(POO_ROCK)]
    unsafe extern "stdcall" fn poo_rock_detour() {
        poo_rock();
    }

    #[detour(PERMANENT_FLYING_OBJECT)]
    unsafe extern "cdecl" fn permanent_flying_object_detour(id: i32, value: u32) {
        permanent_flying_object(id, value);
    }

    #[detour(GEORGE_W)]
    unsafe extern "stdcall" fn george_w_detour() {
        george_w();
    }

    #[detour(COLLOSEUM)]
    unsafe extern "stdcall" fn colloseum_detour() {
        colloseum();
    }

    #[detour(HITCHCOCK)]
    unsafe extern "stdcall" fn hitchcock_detour() {
        hitchcock();
    }

    #[detour(ASSIGN_IF_POSITIVE)]
    unsafe extern "thiscall" fn assign_if_positive_detour(this: *const c_void, index: i32, colour: u8) {
        assign_if_positive(this as u32, index, colour);
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise ztcheat detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::collections::BTreeMap;

    pub(crate) use super::{
        CheatNameEntry, BLUE_FANG_FLAG_RVA, BONUS_ASKED_RVA, BONUS_GIVEN_RVA, CHEAT_NAME_MAP_RVA, CHEAT_SOUND_RVAS, DEER_FLAG_RVA,
        DOLITTLE_FLAG_RVA, EGGMAN_FLAG_RVA, FRANKENSTEIN_FLAG_RVA, HALLOWEEN_OBJECT_RVA, HALLOWEEN_REWARD_GIVEN_RVA, HOLIDAY_REWARDS,
        KEEPER_FLAG_RVA, LOADING_FLAG_RVA, MICROSOFT_FLAG_RVA, NAME_SET_RVA, ROSALIE_FLAG_RVA, SCHOLL_FLAG_RVA, START_FLAG_RVAS,
        WONDERLAND_FLAG_RVA,
    };

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }

    pub(crate) fn dump_cheat_table() -> BTreeMap<Vec<u8>, CheatNameEntry> {
        super::CHEAT_NAME_TABLE.lock().unwrap().clone()
    }

    pub(crate) fn replace_cheat_table(table: BTreeMap<Vec<u8>, CheatNameEntry>) -> BTreeMap<Vec<u8>, CheatNameEntry> {
        let mut guard = super::CHEAT_NAME_TABLE.lock().unwrap();
        std::mem::replace(&mut *guard, table)
    }
}
