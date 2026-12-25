//! `ZTCheat`, vanilla's hidden cheats: names typed for an exhibit, the Halloween changes at the start of a game, the
//! sounds a cheat plays, and the set of names (`std::set<std::string>`) a saved game keeps.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        standalone::{
            ASSIGN_IF_POSITIVE, COLLOSEUM, DEALLOCATE, FLYINGOBJECT, GEORGE_W, HITCHCOCK, OPERATOR_NEW, PERMANENTFLYINGOBJECT, POO_ROCK,
            WRITE_BYTES_TO_FILE,
        },
        ztcheat::{ENTITY_REMOVED, GUEST_ENTERS, LOAD, RENAME_EXHIBIT, SAVE, START_OF_GAME, YOU_GET},
        ztmapview::{PREPARE_TO_DELETE_ENTITY, REMOVE_ENTITY as MAPVIEW_REMOVE_ENTITY},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    sound::{sndsound, Sound},
    type_setters::{class_name, for_each_entity, get_type, is_cast_class, set_available, type_id, world},
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_rbtree::{rb_string_set_clear, rb_string_set_insert, walk_nodes},
    vanilla_string::{object_bytes, VanillaString},
    ztgamemgr::ZTGameMgr,
    ztworldmgr::mgr::{registries_and_shows::remove_from_object_list, update_and_events::add_ambient_effect},
};

/// `generated.rs` declares only the first argument.
pub(crate) const PERMANENT_FLYING_OBJECT: FunctionDef<unsafe extern "cdecl" fn(i32, u32)> =
    FunctionDef::new(PERMANENTFLYINGOBJECT.address);

/// The saved names, `{head*, size}`.
pub(crate) const NAME_SET_RVA: u32 = 0x0064_1860 - 0x40_0000;
const GAME_MGR_RVA: u32 = 0x0063_8048 - 0x40_0000;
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
const FENCE_TAG_RVA: u32 = 0x0063_8660 - 0x40_0000;
const BUILDING_TAG_RVA: u32 = 0x0063_8680 - 0x40_0000;
const SCENERY_TAG_RVA: u32 = 0x0063_8670 - 0x40_0000;
const AMBIENT_TAG_RVA: u32 = 0x0063_8740 - 0x40_0000;
/// `DAT_0063b954`: set to `1` while `georgeW` removes foliage entities, cleared to `0` afterwards.
pub(crate) const GEORGE_W_DELETING_FLAG_RVA: u32 = 0x0063_b954 - 0x40_0000;
const SCENERY_IS_FOLIAGE: u32 = 0x12a;
const ENTITY_UPDATE_SLOT: u32 = 0x28;
const GUEST_HITCHCOCK_FLAG: u32 = 0x33b;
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
    pub(crate) use super::{
        BLUE_FANG_FLAG_RVA, BONUS_ASKED_RVA, BONUS_GIVEN_RVA, CHEAT_SOUND_RVAS, HALLOWEEN_OBJECT_RVA, HALLOWEEN_REWARD_GIVEN_RVA, HOLIDAY_REWARDS,
        MICROSOFT_FLAG_RVA, NAME_SET_RVA, START_FLAG_RVAS, WONDERLAND_FLAG_RVA,
    };

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}
