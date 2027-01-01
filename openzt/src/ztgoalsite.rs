//! `ZTGoalSite`: the guest "choose next site" main goal (`0x64` = 100), a `BFGoal` subclass built by
//! `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees this object through its
//! vtable, so the class keeps its layout (`0x18` bytes: `BFGoal` + `guest` at `+0x14`) and vtable (`0x0063354c`)
//! and the Rust bodies run in place.

use crate::game_rand::next as lcg_next;
use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfentity::GET_TILE as BFENTITY_GET_TILE,
        bfmap::TILE_TO_WORLD as BFMAP_TILE_TO_WORLD,
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_1 as BFUNIT_GO_TO_DEST, STOP as BFUNIT_STOP},
        standalone::{PICK_ATTRACTIVE_ATTRACTION, PICK_ATTRACTIVE_HABITAT},
        ztgoalsite::{CONSTRUCTOR as SITE_CONSTRUCTOR, DECIDE as SITE_DECIDE, GET_TYPE as SITE_GET_TYPE},
        ztguest::CHECK_LEAVE_ZOO as ZTGUEST_CHECK_LEAVE_ZOO,
        zthabitat::GET_RANDOM_VIEWING_AREA as ZTHABITAT_GET_RANDOM_VIEWING_AREA,
        ztscenery::GET_GAWK_TILE as ZTSCENERY_GET_GAWK_TILE,
        ztworldmgr::{GET_NEED_INDEX as ZTWORLDMGR_GET_NEED_INDEX, GET_NUM_SITES as ZTWORLDMGR_GET_NUM_SITES},
    },
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::geometry::get_tile,
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    ztanimaltype::type_from_id,
    zthabitat::habitat::ZTHabitat,
    ztguest::ZTGuest,
};

/// `ZTGoalSite` is `0x18` bytes (`BFGoal` + `ZTGuest*` at `+0x14`).
pub const SITE_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// `ZTGoalSite` vtable RVA (`0x0063354c - 0x00400000`).
pub const SITE_VTABLE_RVA: u32 = 0x0023_354c;

/// `ZTGoalSite::getType` return value (goal id 100).
pub const SITE_GOAL_TYPE: i32 = 0x64;

use openzt_detour::generated::ztgoalsite::{DESTRUCTOR as SITE_DESTRUCTOR, SET_SITE_GOAL as SITE_SET_SITE_GOAL};

/// Offsets of `ZTGoalSite` fields (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuest*`, or `0` if `unit` is null or not a `ZTGuest`.
    pub const GUEST: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;
const RVA_NEED_ATTRACTION_STRING: u32 = 0x0023_b078;
const RVA_ATTRACTIVE_ATTRACTION_FLAG: u32 = 0x0023_b088;

/// Goal IDs used by `ZTGoalSite`.
const GOAL_GUEST_HABITAT: i32 = 0x65; // 101
const GOAL_BUILDING: i32 = 0x66; // 102
const GOAL_BUILDING_ENTER: i32 = 0x68; // 104
const GOAL_BUILDING_EXIT: i32 = 0x69; // 105
const GOAL_BUILDING_DO: i32 = 0x6a; // 106
const GOAL_SCENERY: i32 = 0x80; // 128

/// Entity / tile / viewing-area / guest field offsets.
const WORLDMGR_MAP_OFFSET: u32 = 0x8;
const TILE_X_34: u32 = 0x34;
const TILE_Y_38: u32 = 0x38;
const TILE_Z_3C: u32 = 0x3c;
const TILE_INFO_PASSABLE_2C: u32 = 0x2c;
const VA_TILES_BEGIN_40: u32 = 0x40;
const VA_TILES_END_44: u32 = 0x44;
/// `ZTHabitat`'s species list (`vector<species type*>`).
const HABITAT_SPECIES_BEGIN_60: u32 = 0x60;
const HABITAT_SPECIES_END_64: u32 = 0x64;
/// What a habitat holding the guest's favourite species adds to its score.
const FAVOURITE_SPECIES_BONUS: i32 = 500;
/// The squared distance past which both site picks stop telling places apart.
const MAX_PICK_DISTANCE: i32 = 990;

const ENTITY_POS_X_114: u32 = crate::bfentity::POSITION;
const ENTITY_POS_Y_118: u32 = 0x118;
const ENTITY_POS_Z_11C: u32 = 0x11c;
const ENTITY_TYPE_128: u32 = 0x128;

const UNIT_COG_GOAL_ID_170: u32 = crate::ztunit::unit_offsets::GOAL_ID;
const UNIT_BUILDING_SUB_POS_214: u32 = crate::ztunit::unit_offsets::BUILDING_OFFSET;
const UNIT_SPEED_230: u32 = crate::ztunit::unit_offsets::NON_PATH_COST;
const UNIT_NEED_INDEX_24E: u32 = crate::ztunit::unit_offsets::NEED_INDEX;


/// Vtable slot offsets.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_SET_TARGET_POS_1A4: u32 = 0x1a4;
const UNIT_SLOT_GET_TILE_INFO_248: u32 = 0x248;
const UNIT_SLOT_SET_GOAL_TILE_2D8: u32 = 0x2d8;
const GUEST_SLOT_SET_BUILDING_TILE_2E4: u32 = 0x2e4;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE_128);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

/// Vanilla signed sub-tile remainder: `(x % 64, y % 64, if z < 0 { (z % 16) + 16 } else { z % 16 })`.
fn sub_tile_pos(entity: u32) -> (i32, i32, i32) {
    let x = get_from_memory::<i32>(entity + ENTITY_POS_X_114);
    let y = get_from_memory::<i32>(entity + ENTITY_POS_Y_118);
    let z = get_from_memory::<i32>(entity + ENTITY_POS_Z_11C);
    let sub_x = x % 64;
    let sub_y = y % 64;
    let sub_z = if z < 0 { (z % 16) + 16 } else { z % 16 };
    (sub_x, sub_y, sub_z)
}

/// View over a live `ZTGoalSite` (`0x18` bytes).
#[derive(Clone, Copy)]
pub struct SiteGoal(pub u32);

impl SiteGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalSite::ZTGoalSite(unit, id)` (`0x00440fb9`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(SITE_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let guest = if entity_casts_to(stored_unit, RVA_TAG_ZTGUEST) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::GUEST, guest);
        this
    }

    /// `ZTGoalSite::~ZTGoalSite(flags)` (`0x00422886`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalSite::getType()` (`0x004281f7`).
    pub fn get_type(self) -> i32 {
        SITE_GOAL_TYPE
    }

    /// `ZTGoalSite::decide()` (`0x004281be`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let num_sites = unsafe { ZTWORLDMGR_GET_NUM_SITES.hooked()() };
        let guest = self.guest();
        let visited_count = get_from_memory::<u16>(guest + crate::ztguest::guest_offsets::SITES_VISITED) as i32;
        if num_sites <= visited_count {
            let begin = get_from_memory::<u32>(guest + crate::ztguest::guest_offsets::VISITED_SITES);
            save_to_memory(guest + (crate::ztguest::guest_offsets::VISITED_SITES + 4), begin);
            save_to_memory(self.guest() + crate::ztguest::guest_offsets::SITES_VISITED, 0u16);
            unsafe { BFUNIT_STOP.hooked()(self.guest() as *const u32, 1, 1) };
            self.as_bf_goal().virtual_clear_target();
            let _ = unsafe { ZTGUEST_CHECK_LEAVE_ZOO.hooked()(self.guest() as *const u32) };
            return;
        }
        if num_sites > 0 {
            let _ = self.set_site_goal();
        }
    }

    /// `ZTGoalSite::setSiteGoal()` (`0x004282e1`).
    pub fn set_site_goal(self) -> bool {
        let guest = self.guest();
        let cur_goal_id = get_from_memory::<i32>(guest + UNIT_COG_GOAL_ID_170);
        if matches!(cur_goal_id, GOAL_BUILDING_ENTER | GOAL_BUILDING_EXIT | GOAL_BUILDING_DO) {
            return false;
        }
        if get_from_memory::<u8>(self.guest() + crate::ztguest::guest_offsets::JUST_ATE) != 0 {
            return false;
        }

        let habitats = ZTGuest(self.guest()).nonseen_habitats();
        let num_habs = habitats.len() as i32;
        let attractions = ZTGuest(self.guest()).nonseen_attractions();
        let num_attrs = attractions.len() as i32;
        let num_scenery = ZTGuest(self.guest()).get_num_nonseen_gawk_scenery(true, true);
        let total = num_scenery.wrapping_add(num_attrs).wrapping_add(num_habs);

        let mut ok = false;
        if total > 0 {
            let pick = (lcg_next() as i32) % total;
            if pick < num_habs {
                if get_from_memory::<u32>(base() + RVA_GLOBAL_ZTHABITATMGR) != 0 {
                    let guest = self.guest();
                    let fav_species = get_from_memory::<u32>(guest + crate::ztguest::guest_offsets::FAVOURITE_SPECIES);
                    let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(guest as *const u32) } as u32;
                    // `pickAttractiveHabitat` only reads the `vector<int>`, so a header over the `Vec` serves.
                    let end = habitats.as_ptr_range().end as u32;
                    let header = [habitats.as_ptr() as u32, end, end];
                    let hab = pick_attractive_habitat(cur_tile, fav_species, header.as_ptr() as u32);
                    if hab != 0 {
                        let va = unsafe { ZTHABITAT_GET_RANDOM_VIEWING_AREA.hooked()(hab as *const u32, false) } as u32;
                        if va != 0 {
                            let va_begin = get_from_memory::<u32>(va + VA_TILES_BEGIN_40);
                            let va_end = get_from_memory::<u32>(va + VA_TILES_END_44);
                            let va_count = ((va_end.wrapping_sub(va_begin) as i32) >> 2) as u32;
                            if va_count > 0 {
                                let va_idx = lcg_next() % va_count;
                                let va_tile = get_from_memory::<u32>(va_begin + va_idx * 4);
                                if va_tile != 0 {
                                    let guest = self.guest();
                                    let get_tile_info = unsafe {
                                        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(
                                            guest,
                                            UNIT_SLOT_GET_TILE_INFO_248,
                                        )
                                    };
                                    let tile_info = unsafe { get_tile_info(guest, va_tile) };
                                    if get_from_memory::<u8>(tile_info + TILE_INFO_PASSABLE_2C) != 0 {
                                        ok = unsafe {
                                            BFUNIT_GET_PATH_TILE.hooked()(
                                                self.guest() as *const u32,
                                                va_tile as *const u32,
                                                false,
                                            )
                                        };
                                        if ok {
                                            ok = unsafe {
                                                BFUNIT_GO_TO_DEST.hooked()(self.guest() as *const u32, false, 0)
                                            };
                                            if ok {
                                                self.as_bf_goal().virtual_reset(GOAL_GUEST_HABITAT, 0, 0);
                                                self.as_bf_goal().virtual_set_goal_tile(va_tile);
                                                // Vanilla builds and discards "Going to habitat " + hab_name; omitted.
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if pick < num_habs.wrapping_add(num_attrs) {
                let building = if get_from_memory::<u32>(base() + RVA_ATTRACTIVE_ATTRACTION_FLAG) == 0 {
                    attractions[pick.wrapping_sub(num_habs) as usize]
                } else {
                    let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(self.guest() as *const u32) } as u32;
                    let list = BorrowedList::new(&attractions);
                    pick_attractive_attraction(cur_tile, list.handle() as u32)
                };

                if building != 0 && get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR).wrapping_add(WORLDMGR_MAP_OFFSET) != 0 {
                    let b_tile = unsafe { BFENTITY_GET_TILE.hooked()(building as *const u32) } as u32;
                    if b_tile != 0 {
                        let guest = self.guest();
                        let set_b_tile = unsafe {
                            virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(
                                guest,
                                GUEST_SLOT_SET_BUILDING_TILE_2E4,
                            )
                        };
                        unsafe { set_b_tile(guest, b_tile) };

                        let (sub_x, sub_y, sub_z) = sub_tile_pos(building);
                        let guest = self.guest();
                        save_to_memory(guest + UNIT_BUILDING_SUB_POS_214, sub_x);
                        save_to_memory(guest + UNIT_BUILDING_SUB_POS_214 + 4, sub_y);
                        save_to_memory(guest + UNIT_BUILDING_SUB_POS_214 + 8, sub_z);

                        let need_idx = unsafe {
                            ZTWORLDMGR_GET_NEED_INDEX.hooked()((base() + RVA_NEED_ATTRACTION_STRING) as *const i8)
                        };
                        if need_idx != -1 {
                            save_to_memory(self.guest() + UNIT_NEED_INDEX_24E, need_idx as u8);
                        }
                        self.as_bf_goal().virtual_reset(GOAL_BUILDING, 0, 0);

                        let entity_type = get_from_memory::<u32>(self.guest() + ENTITY_TYPE_128);
                        if entity_type != 0 {
                            let is_cast = unsafe {
                                virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(
                                    entity_type,
                                    ENTITY_TYPE_SLOT_IS_CAST_CLASS,
                                )
                            };
                            let _ = unsafe { is_cast(entity_type, base() + RVA_TAG_ZTUNIT) };
                        }
                        let default_speed = get_from_memory::<u32>(base() + RVA_SHOW_DEFAULT);
                        save_to_memory(self.guest() + UNIT_SPEED_230, default_speed);
                        // Vanilla builds and discards "Going to attraction " + building_name; omitted.
                        ok = true;
                    }
                }
            } else {
                let scenery = ZTGuest(self.guest()).pick_gawk_scenery();
                if scenery != 0 {
                    let gawk_tile = unsafe { ZTSCENERY_GET_GAWK_TILE.hooked()(scenery as *const c_void) } as u32;
                    if gawk_tile != 0 {
                        ok = unsafe {
                            BFUNIT_GET_PATH_TILE.hooked()(self.guest() as *const u32, gawk_tile as *const u32, false)
                        };
                        if ok {
                            ok = unsafe { BFUNIT_GO_TO_DEST.hooked()(self.guest() as *const u32, false, 0) };
                            if ok {
                                let scenery_tile = unsafe { BFENTITY_GET_TILE.hooked()(scenery as *const u32) } as u32;
                                let guest = self.guest();
                                let set_goal_tile = unsafe {
                                    virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(
                                        guest,
                                        UNIT_SLOT_SET_GOAL_TILE_2D8,
                                    )
                                };
                                unsafe { set_goal_tile(guest, scenery_tile, 1) };

                                let (sub_x, sub_y, sub_z) = sub_tile_pos(scenery);
                                let guest = self.guest();
                                save_to_memory(guest + UNIT_BUILDING_SUB_POS_214, sub_x);
                                save_to_memory(guest + UNIT_BUILDING_SUB_POS_214 + 4, sub_y);
                                save_to_memory(guest + UNIT_BUILDING_SUB_POS_214 + 8, sub_z);

                                let tile_grid = [
                                    get_from_memory::<i32>(gawk_tile + TILE_X_34),
                                    get_from_memory::<i32>(gawk_tile + TILE_Y_38),
                                    get_from_memory::<i32>(gawk_tile + TILE_Z_3C),
                                ];
                                let sub_pos = [sub_x, sub_y, sub_z];
                                let mut world_pos = [0i32; 3];
                                let map =
                                    get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR).wrapping_add(WORLDMGR_MAP_OFFSET);
                                let wp_ptr = unsafe {
                                    BFMAP_TILE_TO_WORLD.hooked()(
                                        map as *const u32,
                                        world_pos.as_mut_ptr(),
                                        tile_grid.as_ptr(),
                                        sub_pos.as_ptr(),
                                    )
                                };
                                let guest = self.guest();
                                let set_target_pos = unsafe {
                                    virtual_method::<unsafe extern "thiscall" fn(u32, *const i32)>(
                                        guest,
                                        UNIT_SLOT_SET_TARGET_POS_1A4,
                                    )
                                };
                                unsafe { set_target_pos(guest, wp_ptr) };

                                self.as_bf_goal().virtual_reset(GOAL_SCENERY, 0, 0);
                                self.as_bf_goal().virtual_set_goal_tile(gawk_tile);
                                // Vanilla builds and discards "Going to scenery " + scenery_name; omitted.
                            }
                        }
                    }
                }
            }
        }

        ok
    }
}

/// A `list<uint>` built in Rust memory, for a vanilla function that only walks it. The first node is the head.
struct BorrowedList {
    nodes: Vec<[u32; 3]>,
    head: u32,
}

impl BorrowedList {
    fn new(values: &[u32]) -> Self {
        let count = values.len() + 1;
        let mut nodes = vec![[0u32; 3]; count];
        let base = nodes.as_ptr() as u32;
        let address = |index: usize| base + (index % count * std::mem::size_of::<[u32; 3]>()) as u32;
        for (index, node) in nodes.iter_mut().enumerate() {
            let value = if index == 0 { 0 } else { values[index - 1] };
            *node = [address(index + 1), address(index + count - 1), value];
        }
        Self { nodes, head: base }
    }

    /// The `list<uint>` object: a pointer to the word holding the head node's address.
    fn handle(&self) -> *const c_void {
        debug_assert_eq!(self.head, self.nodes.as_ptr() as u32);
        std::ptr::from_ref(&self.head).cast()
    }
}

/// Replaces the two site picks in the live tests, for the real and the ported goal alike.
#[cfg(feature = "reimplementation-tests")]
pub(crate) mod pick_overrides {
    use std::sync::Mutex;

    pub(crate) static HABITAT: Mutex<Option<fn(u32, u32, u32) -> u32>> = Mutex::new(None);
    pub(crate) static ATTRACTION: Mutex<Option<fn(u32, u32) -> u32>> = Mutex::new(None);
}

/// The score penalty both site picks share: a tenth of `1000` less the squared distance from the tile `(x, y)` to `tile`,
/// capped at [`MAX_PICK_DISTANCE`], so nearer places cost more.
fn proximity_penalty(x: i32, y: i32, tile: u32) -> i32 {
    let dx = get_from_memory::<i32>(tile + TILE_X_34).wrapping_sub(x);
    let dy = get_from_memory::<i32>(tile + TILE_Y_38).wrapping_sub(y);
    let distance = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)).min(MAX_PICK_DISTANCE);
    1000i32.wrapping_sub(distance) / 10
}

/// `pickAttractiveAttraction` (`0x0060b086`): the entity of the `list<BFEntity*>` whose tile is farthest from `tile`
/// (the first of equals), or `0` for an empty list. `list` points at the list's head pointer.
pub(crate) fn pick_attractive_attraction(tile: u32, list: u32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(hook) = pick_overrides::ATTRACTION.lock().ok().and_then(|hook| *hook) {
        return hook(tile, list);
    }
    let (x, y): (i32, i32) = (get_from_memory(tile + TILE_X_34), get_from_memory(tile + TILE_Y_38));
    let mut best = 0;
    let mut best_score = -1;
    let mut node: u32 = get_from_memory(get_from_memory::<u32>(list));
    while node != get_from_memory::<u32>(list) {
        let entity: u32 = get_from_memory(node + 8);
        node = get_from_memory(node);
        let entity_tile = unsafe { get_tile(entity) };
        // Vanilla faults on an entity outside the map.
        if entity_tile == 0 {
            continue;
        }
        let score = 100i32.wrapping_sub(proximity_penalty(x, y, entity_tile));
        if score > best_score {
            best = entity;
            best_score = score;
        }
    }
    best
}

/// `pickAttractiveHabitat` (`0x00428917`): of the `vector<ZTHabitat*>` at `habitats`, the habitat with the best score
/// for a guest at `tile` favouring species `species_id`, or `0`. A habitat without a viewing area is skipped. The others
/// score their attractiveness, [`FAVOURITE_SPECIES_BONUS`] more when they hold the species, plus `100`, less the
/// proximity penalty of one randomly drawn viewing tile.
pub(crate) fn pick_attractive_habitat(tile: u32, species_id: u32, habitats: u32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(hook) = pick_overrides::HABITAT.lock().ok().and_then(|hook| *hook) {
        return hook(tile, species_id, habitats);
    }
    let species = type_from_id(species_id);
    let (x, y): (i32, i32) = (get_from_memory(tile + TILE_X_34), get_from_memory(tile + TILE_Y_38));
    let mut best = 0;
    let mut best_score = -1;
    let mut slot: u32 = get_from_memory(habitats);
    while slot != get_from_memory::<u32>(habitats + 4) {
        let address: u32 = get_from_memory(slot);
        slot += 4;
        let habitat = unsafe { ref_from_memory::<ZTHabitat>(address as *const u32) };
        let area = habitat.get_random_viewing_area(false);
        if area == 0 {
            continue;
        }
        let tiles_begin: u32 = get_from_memory(area + VA_TILES_BEGIN_40);
        let tiles_end: u32 = get_from_memory(area + VA_TILES_END_44);
        let count = (tiles_end.wrapping_sub(tiles_begin) as i32 >> 2) as u32;
        // Vanilla divides by zero on an area without tiles.
        let Some(index) = lcg_next().checked_rem(count) else {
            continue;
        };
        let penalty = proximity_penalty(x, y, get_from_memory(tiles_begin + index * 4));
        let mut score = habitat.get_attractiveness();
        let species_begin: u32 = get_from_memory(address + HABITAT_SPECIES_BEGIN_60);
        let species_end: u32 = get_from_memory(address + HABITAT_SPECIES_END_64);
        if (species_begin..species_end).step_by(4).any(|entry| get_from_memory::<u32>(entry) == species) {
            score = score.wrapping_add(FAVOURITE_SPECIES_BONUS);
        }
        let score = score.wrapping_sub(penalty).wrapping_add(100);
        if score > best_score {
            best = address;
            best_score = score;
        }
    }
    best
}

#[detour_mod]
mod pick_detours {
    use super::*;

    #[detour(PICK_ATTRACTIVE_ATTRACTION)]
    unsafe extern "cdecl" fn pick_attraction_detour(tile: *const u32, list: *const c_void) -> *const u32 {
        pick_attractive_attraction(tile as u32, list as u32) as *const u32
    }

    #[detour(PICK_ATTRACTIVE_HABITAT)]
    unsafe extern "cdecl" fn pick_habitat_detour(tile: *const u32, species_id: u32, habitats: *const i32) -> *const i32 {
        pick_attractive_habitat(tile as u32, species_id, habitats as u32) as *const i32
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        status()
    }
}

#[detour_mod]
mod site_goal_detours {
    use super::*;

    #[detour(SITE_CONSTRUCTOR)]
    unsafe extern "thiscall" fn site_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        SiteGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(SITE_DESTRUCTOR)]
    unsafe extern "thiscall" fn site_destruct(this: *const u32, flags: u8) -> *const u32 {
        SiteGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(SITE_GET_TYPE)]
    unsafe extern "thiscall" fn site_get_type(this: *const u32) -> i32 {
        SiteGoal(this as u32).get_type()
    }

    #[detour(SITE_DECIDE)]
    unsafe extern "thiscall" fn site_decide(this: *const u32) {
        SiteGoal(this as u32).decide();
    }

    #[detour(SITE_SET_SITE_GOAL)]
    unsafe extern "thiscall" fn site_set_site_goal(this: *const u32) -> bool {
        SiteGoal(this as u32).set_site_goal()
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            let mut out = super::super::pick_detours::detour_status();
            out.extend([
                ("ZTGoalSite::ZTGoalSite", SITE_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSite::~ZTGoalSite", SITE_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalSite::getType", SITE_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalSite::decide", SITE_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalSite::setSiteGoal", SITE_SET_SITE_GOAL_DETOUR.is_enabled()),
            ]);
            out
        }

        pub(crate) fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { SITE_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_destruct(this: u32, flags: u8) -> u32 {
            unsafe { SITE_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_get_type(this: u32) -> i32 {
            unsafe { SITE_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_decide(this: u32) {
            unsafe { SITE_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_set_site_goal(this: u32) -> bool {
            unsafe { SITE_SET_SITE_GOAL_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { pick_detours::init_detours() } {
        error!("Failed to initialise site pick detours: {e:?}");
    }
    if let Err(e) = unsafe { site_goal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalSite detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use site_goal_detours::live_support;
