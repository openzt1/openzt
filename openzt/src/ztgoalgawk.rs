//! `ZTGoalGawk`: the guest exhibit-gawking main goal (`0x70`), a `BFGoal` subclass built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees this object through its
//! vtable, so the class keeps its layout (`0x18` bytes: `BFGoal` + `guest` at `+0x14`) and vtable (`0x00632ffc`) and
//! the Rust bodies run in place.

use std::ffi::c_void;

use glam::IVec3;
use windows::Win32::Foundation::FILETIME;

use openzt_detour::{
    generated::{
        bfmap::{GET_NEIGHBOR_0 as BFMAP_GET_NEIGHBOR, GET_TILE_AT as BFMAP_GET_TILE_AT, WORLD_TO_TILE as BFMAP_WORLD_TO_TILE},
        bfunit::STOP as BFUNIT_STOP,
        ztgamemgr::{GET_DATE as ZTGAMEMGR_GET_DATE, TIME_AGO as ZTGAMEMGR_TIME_AGO},
        ztgoalgawk::{
            CHECK_DONE as GAWK_CHECK_DONE, CHECK_MIMIC as GAWK_CHECK_MIMIC, COMPLETE as GAWK_COMPLETE,
            CONSTRUCTOR as GAWK_CONSTRUCTOR, DECIDE as GAWK_DECIDE, DO_MIMIC as GAWK_DO_MIMIC,
            DO_TAP_WALL as GAWK_DO_TAP_WALL, DO_TEST_FENCE as GAWK_DO_TEST_FENCE, ENTERED_VA as GAWK_ENTERED_VA,
            GET_TYPE as GAWK_GET_TYPE, INIT as GAWK_INIT, LEFT_VA as GAWK_LEFT_VA,
        },
        ztguest::{
            ADD_VISITED_SITE as ZTGUEST_ADD_VISITED_SITE, FIND_VIEWING_AREA as ZTGUEST_FIND_VIEWING_AREA,
            F_ANIMAL_HAPPY as ZTGUEST_F_ANIMAL_HAPPY, F_CROWD_DENSITY as ZTGUEST_F_CROWD_DENSITY,
            F_GUEST_THOUGHT as ZTGUEST_F_GUEST_THOUGHT, F_NUM_ANIMALS as ZTGUEST_F_NUM_ANIMALS,
            F_SICK_ANIMALS as ZTGUEST_F_SICK_ANIMALS, F_TOUR_GUIDE_BONUS as ZTGUEST_F_TOUR_GUIDE_BONUS,
            GET_GAWK_TIME as ZTGUEST_GET_GAWK_TIME, GET_VIEWING_AREA as ZTGUEST_GET_VIEWING_AREA,
            SEEN_HABITAT as ZTGUEST_SEEN_HABITAT,
        },
        zthabitat::{ACCEPT_DONATION as ZTHABITAT_ACCEPT_DONATION, GET_RANDOM_TILE as ZTHABITAT_GET_RANDOM_TILE},
        ztviewingarea::{
            GET_SPECIES_LIST as ZTVIEWINGAREA_GET_SPECIES_LIST,
            RECALCULATE_CHARACTERISTICS as ZTVIEWINGAREA_RECALCULATE_CHARACTERISTICS,
        },
        ztworldmgr::FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE as ZTWORLDMGR_FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE,
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfentity::{new_owned_name, set_bs_new},
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    pool_vec::PoolVec,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string,
};

/// `ZTGoalGawk` is `0x18` bytes (`BFGoal` + `ZTGuest*` at `+0x14`).
pub const GAWK_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// `ZTGoalGawk` vtable RVA (`0x00632ffc - 0x00400000`).
pub const GAWK_VTABLE_RVA: u32 = 0x0023_2ffc;

/// `ZTGoalGawk::getType` return value (main goal id 112).
pub const GAWK_GOAL_TYPE: i32 = 0x70;

/// Local `FunctionDef` override for `ztgoalgawk::DESTRUCTOR` (`0x004261cf`), which returns `this` in `EAX` via
/// `FUN_004261e6` but is typed as returning `()` in `generated.rs`. Retyped in Ghidra; remove once `generated.rs` is
/// regenerated.
const GAWK_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0042_61cf);

/// Vanilla `msvc_std::vector_pod<u32>::_Insert_n` (`0x004052d7`), used by `ZTGoalGawk::init` when appending to
/// `guest + 0x278` at capacity.
const VECTOR_U32_INSERT_N: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const u32, u32)> =
    FunctionDef::new(0x0040_52d7);

/// Offsets of `ZTGoalGawk` fields (`+0x00..+0x10` are `BFGoal`'s).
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
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_DOUBLE_DONATION_FLAG: u32 = 0x0023_c54e;
const RVA_TAG_ZTFENCE: u32 = 0x0023_8660;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_TANKWALL: u32 = 0x0023_8720;

/// Entity / guest / guest-type / tile / fence / habitat / viewing-area / game-mgr offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_FACING_DIR: u32 = 0x12c;

const GUEST_PATH_VEC: u32 = 0x260;
const GUEST_SPECIES_VEC: u32 = 0x278;
const GUEST_VA_ENTER_TIME: u32 = 0x298;
const GUEST_FIELD_2AC: u32 = 0x2ac;
const GUEST_VA_DIR: u32 = 0x328;
const GUEST_FIELD_32C: u32 = 0x32c;
const GUEST_FIELD_334: u32 = 0x334;
const GUEST_DONE_FLAG_33E: u32 = 0x33e;

const GUEST_TYPE_MIMIC_CHANCE: u32 = 0x2bc;
const GUEST_TYPE_TEST_FENCE_CHANCE: u32 = 0x2c0;
const GUEST_TYPE_TEST_FENCE_DELTA: u32 = 0x2c4;
const GUEST_TYPE_TAP_WALL_CHANCE: u32 = 0x2c8;

const WORLDMGR_MAP_OFFSET: u32 = 0x8;
const TILE_FENCES: u32 = 0x14;
const TILE_GRID_POS: u32 = 0x34;
const TILE_Z: u32 = 0x3c;

const FENCE_HEIGHT_454: u32 = 0x454;
const FENCE_TAPPABLE_464: u32 = 0x464;

const HABITAT_IS_DEAD_OR_INVALID_2C: u32 = 0x2c;
const HABITAT_VIEW_TIME_128: u32 = 0x128;

const VIEWING_AREA_SPECIES_SUBOBJ: u32 = 0x4;
const VIEWING_AREA_DIRTY_4C: u32 = 0x4c;

const GAMEMGR_DONATION_RATE_1170: u32 = 0x1170;

/// Virtual slots.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const FENCE_SLOT_GET_HEIGHT: u32 = 0xe4;
const GUEST_SLOT_GET_HABITAT: u32 = 0x240;

/// Behavior-set names and constants.
const BS_GAWK: &[u8] = b"bGawk";
const BS_MIMIC: &[u8] = b"bMimic";
const BS_MIMIC2: &[u8] = b"bMimic2";
const BS_TAP_WALL: &[u8] = b"bTapWall";
const BS_TAP_TANK: &[u8] = b"bTapTank";
const BS_TEST_FENCE: &[u8] = b"bTestFence";

const THOUGHT_TEST_FENCE: u32 = 0x2809;
const MAX_RECENT_SPECIES: i32 = 5;
const CROWD_DENSITY_DONATION_LIMIT: i32 = 0x32;
const DONATION_SCALE: f32 = 0.01;
const DONATION_CAP: f32 = 10.0;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Advances the vanilla MSVC LCG (`DAT_00638060`) by one step and returns `(state >> 16) & 0x7fff`.
fn lcg_next() -> u32 {
    let addr = base() + RVA_RNG_STATE;
    let state = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, state);
    (state >> 16) & 0x7fff
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

fn guest_type_if_guest(guest: u32) -> u32 {
    if entity_casts_to(guest, RVA_TAG_ZTGUEST) {
        get_from_memory::<u32>(guest + ENTITY_TYPE)
    } else {
        0
    }
}

fn guest_get_habitat(guest: u32) -> u32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(guest, GUEST_SLOT_GET_HABITAT) };
    unsafe { f(guest) }
}

fn fence_get_height(fence: u32) -> i32 {
    let f = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> i32>(fence, FENCE_SLOT_GET_HEIGHT) };
    unsafe { f(fence) }
}

/// `FLD rate; FILD qword elapsed; FMULP; FIMUL dword appeal; FMUL 0.01f; FSTP dword`: each product rounds to the FPU's
/// 24-bit precision.
fn donation_amount(rate: f32, elapsed: i64, appeal: i32) -> f32 {
    let scale = DONATION_SCALE;
    let mut amount = 0f32;
    unsafe {
        std::arch::asm!(
            "fld dword ptr [{rate}]",
            "fild qword ptr [{elapsed}]",
            "fmulp",
            "fimul dword ptr [{appeal}]",
            "fmul dword ptr [{scale}]",
            "fstp dword ptr [{amount}]",
            rate = in(reg) &rate,
            elapsed = in(reg) &elapsed,
            appeal = in(reg) &appeal,
            scale = in(reg) &scale,
            amount = in(reg) &mut amount,
            out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
            out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
            options(nostack),
        );
    }
    amount
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Thin live-memory handle over a vanilla `ZTGoalGawk` instance.
#[derive(Clone, Copy, Debug)]
pub struct GawkGoal(pub u32);

impl GawkGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guest(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUEST)
    }

    /// `ZTGoalGawk::ZTGoalGawk(unit, goal_id)` (`0x004a837b`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.construct_subclass(GAWK_VTABLE_RVA, unit, goal_id);
        let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
        let guest = if entity_casts_to(stored_unit, RVA_TAG_ZTGUEST) { stored_unit } else { 0 };
        save_to_memory(this + goal_offsets::GUEST, guest);
        this
    }

    /// Scalar-deleting destructor `ZTGoalGawk::~ZTGoalGawk(flags)` (`0x004261cf`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
        goal.scalar_deleting_destruct(flags) as u32
    }

    /// `ZTGoalGawk::getType()` (`0x00423214`).
    pub fn get_type(self) -> i32 {
        GAWK_GOAL_TYPE
    }

    /// `ZTGoalGawk::checkDone()` (`0x0042321a`).
    pub fn check_done(self) {
        if self.as_bf_goal().virtual_check_duration() {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalGawk::enteredVA()` (`0x0042e8ce`).
    pub fn entered_va(self) {
        let guest = self.guest();
        if guest == 0 {
            return;
        }
        let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        if game_mgr == 0 {
            return;
        }
        let mut date = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let out_ptr = unsafe { ZTGAMEMGR_GET_DATE.hooked()(game_mgr as *const u32, &mut date as *mut FILETIME) };
        let dt = unsafe { *out_ptr };
        save_to_memory(guest + GUEST_VA_ENTER_TIME, dt.dwLowDateTime);
        save_to_memory(guest + GUEST_VA_ENTER_TIME + 4, dt.dwHighDateTime);
    }

    /// `ZTGoalGawk::leftVA()` (`0x0042ea14`).
    pub fn left_va(self) {
        let guest = self.guest();
        if guest == 0 {
            return;
        }
        let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
        if game_mgr != 0 {
            let enter_time = FILETIME {
                dwLowDateTime: get_from_memory::<u32>(guest + GUEST_VA_ENTER_TIME),
                dwHighDateTime: get_from_memory::<u32>(guest + GUEST_VA_ENTER_TIME + 4),
            };
            let mut ago_buf = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let ago_ptr =
                unsafe { ZTGAMEMGR_TIME_AGO.hooked()(game_mgr as *const u32, &mut ago_buf as *mut FILETIME, enter_time) };
            let mut elapsed = filetime_to_u64(unsafe { *ago_ptr });

            let mut now_buf = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
            let now_ptr = unsafe { ZTGAMEMGR_GET_DATE.hooked()(game_mgr as *const u32, &mut now_buf as *mut FILETIME) };
            let now = filetime_to_u64(unsafe { *now_ptr });
            let enter_u64 = filetime_to_u64(enter_time);
            if now < enter_u64 {
                elapsed = 0;
            }

            let habitat = guest_get_habitat(guest);
            if habitat != 0 && get_from_memory::<u8>(habitat + HABITAT_IS_DEAD_OR_INVALID_2C) == 0 {
                let lo = get_from_memory::<u32>(habitat + HABITAT_VIEW_TIME_128);
                let hi = get_from_memory::<u32>(habitat + HABITAT_VIEW_TIME_128 + 4);
                let cur = ((hi as u64) << 32) | (lo as u64);
                let updated = cur.wrapping_add(elapsed);
                save_to_memory(habitat + HABITAT_VIEW_TIME_128, updated as u32);
                save_to_memory(habitat + HABITAT_VIEW_TIME_128 + 4, (updated >> 32) as u32);
            }

            let num_animals = unsafe { ZTGUEST_F_NUM_ANIMALS.hooked()(guest as *const c_void) as i32 };
            if num_animals > 0 {
                let sick = low_byte_bool(unsafe { ZTGUEST_F_SICK_ANIMALS.hooked()(guest as *const c_void) });
                if !sick {
                    let crowd = unsafe { ZTGUEST_F_CROWD_DENSITY.hooked()(guest as *const c_void) as i32 };
                    if crowd < CROWD_DENSITY_DONATION_LIMIT {
                        let happy = unsafe { ZTGUEST_F_ANIMAL_HAPPY.hooked()(guest as *const c_void) };
                        let guide_bonus = unsafe { ZTGUEST_F_TOUR_GUIDE_BONUS.hooked()(guest as *const c_void) as i32 };
                        let rate = get_from_memory::<f32>(game_mgr + GAMEMGR_DONATION_RATE_1170);
                        let double_flag = get_from_memory::<u8>(base() + RVA_DOUBLE_DONATION_FLAG);

                        let mut amount = donation_amount(rate, elapsed as i64, happy.wrapping_add(guide_bonus));
                        if double_flag != 0 {
                            amount += amount;
                        }
                        let should_donate = if amount > DONATION_CAP {
                            amount = DONATION_CAP;
                            true
                        } else {
                            amount > 0.0f32
                        };
                        if should_donate
                            && habitat != 0
                            && get_from_memory::<u8>(habitat + HABITAT_IS_DEAD_OR_INVALID_2C) == 0
                        {
                            unsafe { ZTHABITAT_ACCEPT_DONATION.hooked()(habitat as *const u32, amount) };
                        }
                    }
                }
            }
        }

        save_to_memory(guest + GUEST_FIELD_32C, 0u32);
        save_to_memory(guest + GUEST_VA_DIR, u32::MAX);
    }

    /// `ZTGoalGawk::complete()` (`0x0042e9f9`).
    pub fn complete(self) {
        self.left_va();
        self.as_bf_goal().virtual_clear();
        let guest = self.guest();
        if guest != 0 {
            save_to_memory(guest + GUEST_DONE_FLAG_33E, 1u8);
        }
    }

    /// `ZTGoalGawk::checkMimic(entityType)` (`0x00425b6d`).
    pub fn check_mimic(self, entity_type: u32) -> i32 {
        match entity_type {
            0x138b | 0x139d => 1,
            0x13dd | 0x13df..=0x13e7 | 0x13e9..=0x13eb | 0x14ce | 0x14cf => 2,
            _ => 0,
        }
    }

    /// `ZTGoalGawk::doMimic()` (`0x00425a15`).
    pub fn do_mimic(self) -> bool {
        let guest = self.guest();
        if guest == 0 {
            return false;
        }
        let guest_type = guest_type_if_guest(guest);
        let vec_begin = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC);
        let vec_end = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC + 4);
        let mut idx = (vec_end.wrapping_sub(vec_begin) as i32) >> 2;
        let mimic_kind = loop {
            idx -= 1;
            if idx < 0 {
                return false;
            }
            let species_id = get_from_memory::<u32>(vec_begin.wrapping_add((idx as u32) * 4));
            let kind = self.check_mimic(species_id);
            if kind != 0 {
                break kind;
            }
        };

        if guest_type == 0 {
            return false;
        }
        let chance = get_from_memory::<i32>(guest_type + GUEST_TYPE_MIMIC_CHANCE);
        let roll = (lcg_next() % 100) as i32;
        if chance <= roll {
            return false;
        }

        let bs = if mimic_kind == 1 { BS_MIMIC } else { BS_MIMIC2 };
        unsafe { set_bs_new(guest, new_owned_name(bs), 0, 0, 2) }
    }

    /// `ZTGoalGawk::doTapWall()` (`0x00425a85`).
    pub fn do_tap_wall(self) -> bool {
        let guest = self.guest();
        if guest == 0 {
            return false;
        }
        let guest_type = guest_type_if_guest(guest);
        if guest_type == 0 {
            return false;
        }
        let chance = get_from_memory::<i32>(guest_type + GUEST_TYPE_TAP_WALL_CHANCE);
        let roll = (lcg_next() % 100) as i32;
        if chance <= roll {
            return false;
        }

        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        if world_mgr == 0 {
            return false;
        }
        let map = world_mgr + WORLDMGR_MAP_OFFSET;
        let mut tile_coords = [0i32; 3];
        let tile_ptr = unsafe {
            BFMAP_WORLD_TO_TILE.hooked()(tile_coords.as_mut_ptr(), (guest + ENTITY_POS) as *const i32)
        };
        let (tx, ty) = unsafe { (*tile_ptr, *tile_ptr.add(1)) };
        let tile = unsafe { BFMAP_GET_TILE_AT.hooked()(map as *const u32, tx, ty) as u32 };
        if tile == 0 {
            return false;
        }

        let mut dir: u32 = 0;
        let found: Option<(u32, u32, u32)> = loop {
            if (dir as i32) > 6 {
                break None;
            }
            let edge_idx = ((dir as i32) / 2) as u32;
            let fence = get_from_memory::<u32>(tile + TILE_FENCES + edge_idx * 4);
            if fence != 0 && entity_casts_to(fence, RVA_TAG_ZTFENCE) {
                if entity_casts_to(fence, RVA_TAG_TANKWALL) && get_from_memory::<u8>(fence + FENCE_TAPPABLE_464) != 0 {
                    break Some((dir, tile, fence));
                }
            } else {
                let neighbor = unsafe { BFMAP_GET_NEIGHBOR.hooked()(map as *const u32, tile as *const u32, dir) };
                if neighbor != 0 {
                    let opp_dir = dir.wrapping_sub(4) & 7;
                    let n_edge_idx = ((opp_dir as i32) / 2) as u32;
                    let n_fence = get_from_memory::<u32>(neighbor + TILE_FENCES + n_edge_idx * 4);
                    if n_fence != 0
                        && entity_casts_to(n_fence, RVA_TAG_ZTFENCE)
                        && entity_casts_to(n_fence, RVA_TAG_TANKWALL)
                        && get_from_memory::<u8>(n_fence + FENCE_TAPPABLE_464) != 0
                    {
                        break Some((dir, neighbor, n_fence));
                    }
                }
            }
            dir += 2;
        };

        let Some((wall_dir, wall_tile, wall)) = found else {
            return false;
        };

        let tile_z = get_from_memory::<i32>(tile + TILE_Z);
        let wall_tile_z = get_from_memory::<i32>(wall_tile + TILE_Z);
        if wall_tile_z > tile_z.wrapping_add(1) {
            return false;
        }
        let wall_height = get_from_memory::<i32>(wall + FENCE_HEIGHT_454);
        if wall_height.wrapping_add(wall_tile_z) <= tile_z {
            return false;
        }

        save_to_memory(guest + ENTITY_FACING_DIR, wall_dir);
        unsafe { set_bs_new(guest, new_owned_name(BS_TAP_TANK), 0, 0, 2) }
    }

    /// `ZTGoalGawk::doTestFence()` (`0x00425af4`).
    pub fn do_test_fence(self) -> bool {
        let guest = self.guest();
        if guest == 0 {
            return false;
        }
        let guest_type = guest_type_if_guest(guest);
        if guest_type == 0 {
            return false;
        }
        let world_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTWORLDMGR);
        let chance = get_from_memory::<i32>(guest_type + GUEST_TYPE_TEST_FENCE_CHANCE);
        let roll = (lcg_next() % 100) as i32;
        if chance <= roll {
            return false;
        }
        if world_mgr == 0 {
            return false;
        }

        let dir = unsafe {
            ZTWORLDMGR_FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.hooked()(
                world_mgr as *const u32,
                (guest + ENTITY_POS) as *const IVec3,
            )
        };
        if dir == u32::MAX {
            return false;
        }

        let map = world_mgr + WORLDMGR_MAP_OFFSET;
        let mut tile_coords = [0i32; 3];
        let tile_ptr = unsafe {
            BFMAP_WORLD_TO_TILE.hooked()(tile_coords.as_mut_ptr(), (guest + ENTITY_POS) as *const i32)
        };
        let (tx, ty) = unsafe { (*tile_ptr, *tile_ptr.add(1)) };
        let tile = unsafe { BFMAP_GET_TILE_AT.hooked()(map as *const u32, tx, ty) as u32 };
        if tile == 0 {
            return false;
        }

        let edge_idx = ((dir as i32) / 2) as u32;
        let fence = get_from_memory::<u32>(tile + TILE_FENCES + edge_idx * 4);
        if fence == 0 || !entity_casts_to(fence, RVA_TAG_ZTFENCE) {
            let neighbor = unsafe { BFMAP_GET_NEIGHBOR.hooked()(map as *const u32, tile as *const u32, dir) };
            if neighbor != 0 {
                let opp_dir = dir.wrapping_sub(4) & 7;
                let n_edge_idx = ((opp_dir as i32) / 2) as u32;
                let n_fence = get_from_memory::<u32>(neighbor + TILE_FENCES + n_edge_idx * 4);
                if n_fence == 0 || !entity_casts_to(n_fence, RVA_TAG_ZTFENCE) {
                    return false;
                }
                let tile_z = get_from_memory::<i32>(tile + TILE_Z);
                let neighbor_z = get_from_memory::<i32>(neighbor + TILE_Z);
                if neighbor_z > tile_z.wrapping_add(1) {
                    return false;
                }
                let fence_height = fence_get_height(n_fence);
                if fence_height.wrapping_add(neighbor_z) <= tile_z {
                    return false;
                }
            }
        }

        save_to_memory(guest + ENTITY_FACING_DIR, dir);
        let ok = unsafe { set_bs_new(guest, new_owned_name(BS_TEST_FENCE), 0, 0, 2) };
        let delta = get_from_memory::<i32>(guest_type + GUEST_TYPE_TEST_FENCE_DELTA);
        let cur = get_from_memory::<i32>(guest + GUEST_FIELD_2AC);
        save_to_memory(guest + GUEST_FIELD_2AC, cur.wrapping_add(delta));

        let va = unsafe { ZTGUEST_GET_VIEWING_AREA.hooked()(guest as *const u32) };
        if va != 0 {
            let habitat = get_from_memory::<u32>(va);
            unsafe {
                ZTGUEST_F_GUEST_THOUGHT.hooked()(
                    guest as *const u32,
                    THOUGHT_TEST_FENCE,
                    std::ptr::null(),
                    habitat as *const i32,
                );
            }
        }
        self.as_bf_goal().virtual_set_done(true);
        ok
    }

    /// `ZTGoalGawk::decide()` (`0x0042325d`).
    pub fn decide(self) {
        let guest = self.guest();
        if guest == 0 {
            return;
        }
        let bs = vanilla_string::object_bytes(guest + ENTITY_BS_NAME);
        let bs_slice = bs.as_slice();
        if bs_slice == BS_GAWK || bs_slice == BS_MIMIC || bs_slice == BS_TAP_WALL || bs_slice == BS_MIMIC2 {
            return;
        }
        if !self.do_mimic() && !self.do_test_fence() && !self.do_tap_wall() {
            unsafe { set_bs_new(guest, new_owned_name(BS_GAWK), 0, 0, 2) };
        }
    }

    /// `ZTGoalGawk::init()` (`0x0042e527`).
    pub fn init(self) -> bool {
        let guest = self.guest();
        if guest == 0 {
            return false;
        }
        save_to_memory(guest + GUEST_FIELD_32C, 0u32);
        save_to_memory(guest + GUEST_VA_DIR, u32::MAX);

        if !unsafe { ZTGUEST_FIND_VIEWING_AREA.hooked()(guest as *const u32) } {
            return false;
        }

        if vanilla_string::object_bytes(guest + ENTITY_BS_NAME).as_slice() == BS_GAWK {
            return true;
        }

        let va_dir = get_from_memory::<u32>(guest + GUEST_VA_DIR);
        save_to_memory(guest + ENTITY_FACING_DIR, va_dir);

        let habitat = guest_get_habitat(guest);
        let va = unsafe { ZTGUEST_GET_VIEWING_AREA.hooked()(guest as *const u32) };
        if habitat == 0 || va == 0 || unsafe { ZTGUEST_SEEN_HABITAT.hooked()(guest as *const u32, habitat as *const u32) } {
            if unsafe { ZTGUEST_SEEN_HABITAT.hooked()(guest as *const u32, habitat as *const u32) } {
                let path_begin = get_from_memory::<u32>(guest + GUEST_PATH_VEC);
                save_to_memory(guest + GUEST_PATH_VEC + 4, path_begin);
                save_to_memory(guest + GUEST_FIELD_334, 0u16);
            }
            return false;
        }

        let tile = unsafe { ZTHABITAT_GET_RANDOM_TILE.hooked()(habitat as *const u32) };
        if tile == 0 {
            return false;
        }

        let ok = unsafe { set_bs_new(guest, new_owned_name(BS_GAWK), 0, 0, 2) };
        if !ok {
            return false;
        }

        let gawk_time = unsafe { ZTGUEST_GET_GAWK_TIME.hooked()(guest as *const u32) as u32 };
        self.as_bf_goal().virtual_set_duration(gawk_time);
        self.entered_va();

        let gx = get_from_memory::<u32>(tile + TILE_GRID_POS);
        let gy = get_from_memory::<u32>(tile + TILE_GRID_POS + 4);
        let gz = get_from_memory::<u32>(tile + TILE_GRID_POS + 8);
        unsafe { ZTGUEST_ADD_VISITED_SITE.hooked()(guest as *const u32, gx, gy, gz) };

        // Vanilla constructs and immediately destroys a stripped debug string `"Viewing animals"` here.
        unsafe { BFUNIT_STOP.hooked()(guest as *const u32, 0, 0) };

        if get_from_memory::<u8>(va + VIEWING_AREA_DIRTY_4C) != 0 {
            unsafe { ZTVIEWINGAREA_RECALCULATE_CHARACTERISTICS.hooked()(va as *const u32) };
        }

        let mut species_vec = PoolVec::sized(4);
        unsafe {
            ZTVIEWINGAREA_GET_SPECIES_LIST.hooked()(
                (va + VIEWING_AREA_SPECIES_SUBOBJ) as *const u32,
                species_vec.out_pointer().cast(),
            );
        }

        let mut new_count = (species_vec.end().wrapping_sub(species_vec.begin()) as i32) >> 2;
        let cur_begin = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC);
        let cur_end = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC + 4);
        let cur_count = (cur_end.wrapping_sub(cur_begin) as i32) >> 2;

        if cur_count + new_count > MAX_RECENT_SPECIES {
            let to_drop = cur_count + new_count - MAX_RECENT_SPECIES;
            if to_drop > cur_count {
                save_to_memory(guest + GUEST_SPECIES_VEC + 4, cur_begin);
            } else if to_drop > 0 {
                let remaining = cur_count - to_drop;
                for i in 0..remaining {
                    let v = get_from_memory::<u32>(cur_begin + ((i + to_drop) as u32) * 4);
                    save_to_memory(cur_begin + (i as u32) * 4, v);
                }
                save_to_memory(guest + GUEST_SPECIES_VEC + 4, cur_begin + (remaining as u32) * 4);
            }
            let after_begin = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC);
            let after_end = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC + 4);
            let after_count = (after_end.wrapping_sub(after_begin) as i32) >> 2;
            if new_count + after_count > MAX_RECENT_SPECIES {
                new_count = MAX_RECENT_SPECIES - after_count;
            }
        }

        for i in 0..new_count {
            let val = get_from_memory::<u32>(species_vec.begin() + (i as u32) * 4);
            let vec_end = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC + 4);
            let vec_cap = get_from_memory::<u32>(guest + GUEST_SPECIES_VEC + 8);
            if vec_end == vec_cap {
                unsafe {
                    VECTOR_U32_INSERT_N.original()(
                        (guest + GUEST_SPECIES_VEC) as *const u32,
                        vec_end as *const u32,
                        &val as *const u32,
                        1,
                    );
                }
            } else {
                if vec_end != 0 {
                    save_to_memory(vec_end, val);
                }
                save_to_memory(guest + GUEST_SPECIES_VEC + 4, vec_end + 4);
            }
        }

        drop(species_vec);
        true
    }
}

#[detour_mod]
mod gawk_detours {
    use super::*;

    #[detour(GAWK_CONSTRUCTOR)]
    unsafe extern "thiscall" fn gawk_constructor(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GawkGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GAWK_DESTRUCTOR)]
    unsafe extern "thiscall" fn gawk_destructor(this: *const u32, flags: u8) -> *const u32 {
        GawkGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GAWK_GET_TYPE)]
    unsafe extern "thiscall" fn gawk_get_type(this: *const u32) -> i32 {
        GawkGoal(this as u32).get_type()
    }

    #[detour(GAWK_INIT)]
    unsafe extern "thiscall" fn gawk_init(this: *const u32) -> bool {
        GawkGoal(this as u32).init()
    }

    #[detour(GAWK_CHECK_DONE)]
    unsafe extern "thiscall" fn gawk_check_done(this: *const u32) {
        GawkGoal(this as u32).check_done()
    }

    #[detour(GAWK_DECIDE)]
    unsafe extern "thiscall" fn gawk_decide(this: *const u32) {
        GawkGoal(this as u32).decide()
    }

    #[detour(GAWK_COMPLETE)]
    unsafe extern "thiscall" fn gawk_complete(this: *const u32) {
        GawkGoal(this as u32).complete()
    }

    #[detour(GAWK_ENTERED_VA)]
    unsafe extern "thiscall" fn gawk_entered_va(this: *const u32) {
        GawkGoal(this as u32).entered_va()
    }

    #[detour(GAWK_LEFT_VA)]
    unsafe extern "thiscall" fn gawk_left_va(this: *const u32) {
        GawkGoal(this as u32).left_va()
    }

    #[detour(GAWK_DO_MIMIC)]
    unsafe extern "thiscall" fn gawk_do_mimic(this: *const u32) -> bool {
        GawkGoal(this as u32).do_mimic()
    }

    #[detour(GAWK_DO_TAP_WALL)]
    unsafe extern "thiscall" fn gawk_do_tap_wall(this: *const u32) -> bool {
        GawkGoal(this as u32).do_tap_wall()
    }

    #[detour(GAWK_DO_TEST_FENCE)]
    unsafe extern "thiscall" fn gawk_do_test_fence(this: *const u32) -> bool {
        GawkGoal(this as u32).do_test_fence()
    }

    #[detour(GAWK_CHECK_MIMIC)]
    unsafe extern "thiscall" fn gawk_check_mimic(this: *const u32, entity_type: u32) -> i32 {
        GawkGoal(this as u32).check_mimic(entity_type)
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalGawk::ZTGoalGawk", GAWK_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGawk::~ZTGoalGawk", GAWK_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGawk::getType", GAWK_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalGawk::init", GAWK_INIT_DETOUR.is_enabled()),
                ("ZTGoalGawk::checkDone", GAWK_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalGawk::decide", GAWK_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalGawk::complete", GAWK_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalGawk::enteredVA", GAWK_ENTERED_VA_DETOUR.is_enabled()),
                ("ZTGoalGawk::leftVA", GAWK_LEFT_VA_DETOUR.is_enabled()),
                ("ZTGoalGawk::doMimic", GAWK_DO_MIMIC_DETOUR.is_enabled()),
                ("ZTGoalGawk::doTapWall", GAWK_DO_TAP_WALL_DETOUR.is_enabled()),
                ("ZTGoalGawk::doTestFence", GAWK_DO_TEST_FENCE_DETOUR.is_enabled()),
                ("ZTGoalGawk::checkMimic", GAWK_CHECK_MIMIC_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GAWK_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GAWK_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_get_type(this: u32) -> i32 {
            unsafe { GAWK_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_init(this: u32) -> bool {
            unsafe { GAWK_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_check_done(this: u32) {
            unsafe { GAWK_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_decide(this: u32) {
            unsafe { GAWK_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_complete(this: u32) {
            unsafe { GAWK_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_entered_va(this: u32) {
            unsafe { GAWK_ENTERED_VA_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_left_va(this: u32) {
            unsafe { GAWK_LEFT_VA_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_do_mimic(this: u32) -> bool {
            unsafe { GAWK_DO_MIMIC_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_do_tap_wall(this: u32) -> bool {
            unsafe { GAWK_DO_TAP_WALL_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_do_test_fence(this: u32) -> bool {
            unsafe { GAWK_DO_TEST_FENCE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_check_mimic(this: u32, entity_type: u32) -> i32 {
            unsafe { GAWK_CHECK_MIMIC_DETOUR.call(this as *const u32, entity_type) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { gawk_detours::init_detours() } {
        error!("Failed to initialise ZTGoalGawk detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use gawk_detours::live_support;
