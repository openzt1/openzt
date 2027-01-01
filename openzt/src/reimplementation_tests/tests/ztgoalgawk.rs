//! Live reimplementation-comparison tests for `ztgoalgawk.rs` (`ZTGoalGawk`).
//!
//! Runs the real vanilla bodies (`live_support::real_*`) and the Rust port (`GawkGoal::*`) against identical
//! standalone fixtures with recording vtables, fake map tiles, and test intercepts, comparing return values,
//! call logs, and memory state across all 13 `ZTGoalGawk` methods.

use crate::reimplementation_tests::fake_object::{class, global, FakeObject, GlobalOverride};
use std::sync::Mutex;

use glam::IVec3;
use windows::Win32::Foundation::FILETIME;

use openzt_detour::generated::ztgamemgr::GET_DATE as ZTGAMEMGR_GET_DATE;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    pool_vec::PoolVec,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    ztgoalgawk::{goal_offsets, live_support, GawkGoal, GAWK_GOAL_SIZE, GAWK_GOAL_TYPE, GAWK_VTABLE_RVA},
    ztguest::{check_overrides as ztguest_check_overrides, live_support::intercept as ztguest_intercept},
    ztworld::mgr::sweeps_and_placement::test_intercept as ztworldmgr_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTGAMEMGR: u32 = 0x0023_8048;
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_DOUBLE_DONATION_FLAG: u32 = 0x0023_c54e;
const RVA_TAG_ZTFENCE: u32 = 0x0023_8660;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_TAG_TANKWALL: u32 = 0x0023_8720;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const GUEST_VTABLE_SLOTS: usize = 0x250 / 4;
const FENCE_VTABLE_SLOTS: usize = 0xf0 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const ENTITY_FACING_DIR: u32 = 0x12c;


const GUEST_TYPE_MIMIC_CHANCE: u32 = 0x2bc;
const GUEST_TYPE_TEST_FENCE_CHANCE: u32 = 0x2c0;
const GUEST_TYPE_TEST_FENCE_DELTA: u32 = 0x2c4;
const GUEST_TYPE_TAP_WALL_CHANCE: u32 = 0x2c8;

const TILE_FENCES: u32 = 0x14;
const TILE_GRID_POS: u32 = 0x34;
const TILE_Z: u32 = 0x3c;
const TILE_IN_ZOO_FLAG: u32 = 0x85;
const TILE_STRIDE: usize = 0x8c;

const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;


const HABITAT_IS_DEAD_2C: u32 = 0x2c;
const HABITAT_OWNED_TILES_40: u32 = 0x40;
const HABITAT_CURRENT_DONATIONS_FC: u32 = 0xfc;
const HABITAT_TOTAL_DONATIONS_104: u32 = 0x104;
const HABITAT_VIEW_TIME_128: u32 = 0x128;

const VIEWING_AREA_SPECIES_VEC: u32 = 0x28;
const VIEWING_AREA_DIRTY_4C: u32 = 0x4c;

const GAMEMGR_DONATION_RATE_1170: u32 = 0x1170;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: GawkGoal) -> Vec<u32> {
    (0..GAWK_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    check_duration_result: bool,
    set_bs_result: bool,
    guest_habitat: u32,
    viewing_area: u32,
    find_va_result: bool,
    seen_habitat_result: bool,
    gawk_time_result: i32,
    num_animals: u32,
    sick_animals: u32,
    crowd_density: i64,
    animal_happy: i32,
    tour_guide_bonus: u32,
    electric_fence_dir: u32,
    fence_height: i32,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    check_duration_result: false,
    set_bs_result: true,
    guest_habitat: 0,
    viewing_area: 0,
    find_va_result: false,
    seen_habitat_result: false,
    gawk_time_result: 15,
    num_animals: 0,
    sick_animals: 0,
    crowd_density: 0,
    animal_happy: 0,
    tour_guide_bonus: 0,
    electric_fence_dir: u32::MAX,
    fence_height: 2,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    *g = FakeState {
        set_bs_result: true,
        gawk_time_result: 15,
        electric_fence_dir: u32::MAX,
        fence_height: 2,
        ..FakeState::default()
    };
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording fake vtable slots ------------------------------------------------------------------------------------

unsafe extern "thiscall" fn fake_goal_set_duration(_this: u32, dur: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDuration({dur})"));
}

unsafe extern "thiscall" fn fake_goal_check_duration(_this: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.check_duration_result)
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: u8) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_clear(_this: u32) {
    FAKE.lock().unwrap().calls.push("goal.clear()".to_string());
}

unsafe extern "thiscall" fn fake_type_is_cast_class(this: u32, tag_ptr: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.cast_pairs.contains(&(this, tag_ptr)))
}

unsafe extern "thiscall" fn fake_guest_get_habitat(_this: u32) -> u32 {
    FAKE.lock().unwrap().guest_habitat
}

unsafe extern "thiscall" fn fake_fence_get_height(_this: u32) -> i32 {
    FAKE.lock().unwrap().fence_height
}

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn set_bs_hook(this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name = if begin != 0 && end >= begin {
        let len = (end - begin) as usize;
        let bytes = unsafe { std::slice::from_raw_parts(begin as *const u8, len) };
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        String::new()
    };
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("setBS({this:#x}, {name:?}, {call_flag}, {force}, {clear_mode})"));
    Some(g.set_bs_result)
}

fn find_va_hook(_guest: u32) -> Option<bool> {
    let g = FAKE.lock().unwrap();
    Some(g.find_va_result)
}

fn get_va_hook(_guest: u32) -> Option<u32> {
    let g = FAKE.lock().unwrap();
    Some(g.viewing_area)
}

fn seen_habitat_hook(_guest: u32, habitat: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    let res = g.seen_habitat_result;
    g.calls.push(format!("seenHabitat({habitat:#x})={res}"));
    Some(res)
}

fn get_gawk_time_hook(_guest: u32) -> Option<i32> {
    Some(FAKE.lock().unwrap().gawk_time_result)
}

fn num_animals_hook(_guest: u32) -> Option<u32> {
    Some(FAKE.lock().unwrap().num_animals)
}

fn sick_animals_hook(_guest: u32) -> Option<u32> {
    Some(FAKE.lock().unwrap().sick_animals)
}

fn crowd_density_hook(_guest: u32) -> Option<i64> {
    Some(FAKE.lock().unwrap().crowd_density)
}

fn animal_happy_hook(_guest: u32) -> Option<i32> {
    Some(FAKE.lock().unwrap().animal_happy)
}

fn tour_guide_bonus_hook(_guest: u32) -> Option<u32> {
    Some(FAKE.lock().unwrap().tour_guide_bonus)
}

fn add_visited_site_hook(_guest: u32, x: u32, y: u32, z: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("addVisitedSite({x}, {y}, {z})"));
    true
}

fn f_guest_thought_hook(_guest: u32, thought: u32, subject: u32, habitat: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("fGuestThought({thought:#x}, {subject:#x}, {habitat:#x})"));
    true
}

fn fake_find_adjacent_electric_fence(_world_mgr: *const u32, _pos: *const IVec3) -> u32 {
    FAKE.lock().unwrap().electric_fence_dir
}

struct InterceptGuard {
    hooked_electric_fence: bool,
}

impl InterceptGuard {
    fn install(hook_electric_fence: bool) -> Self {
        *set_bs_override::HOOK.lock().unwrap() = Some(set_bs_hook);
        *ztguest_check_overrides::FIND_VIEWING_AREA.lock().unwrap() = Some(find_va_hook);
        *ztguest_check_overrides::NUM_ANIMALS.lock().unwrap() = Some(num_animals_hook);
        *ztguest_check_overrides::SICK_ANIMALS.lock().unwrap() = Some(sick_animals_hook);
        *ztguest_check_overrides::CROWD_DENSITY.lock().unwrap() = Some(crowd_density_hook);
        *ztguest_check_overrides::ANIMAL_HAPPY.lock().unwrap() = Some(animal_happy_hook);
        *ztguest_intercept::GET_VIEWING_AREA.lock().unwrap() = Some(get_va_hook);
        *ztguest_intercept::SEEN_HABITAT.lock().unwrap() = Some(seen_habitat_hook);
        *ztguest_intercept::GET_GAWK_TIME.lock().unwrap() = Some(get_gawk_time_hook);
        *ztguest_intercept::F_TOUR_GUIDE_BONUS.lock().unwrap() = Some(tour_guide_bonus_hook);
        *ztguest_intercept::ADD_VISITED_SITE.lock().unwrap() = Some(add_visited_site_hook);
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(f_guest_thought_hook);

        if hook_electric_fence {
            *ztworldmgr_intercept::FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.lock().unwrap() = Some(fake_find_adjacent_electric_fence);
        }

        Self {
            hooked_electric_fence: hook_electric_fence,
        }
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        if self.hooked_electric_fence {
            *ztworldmgr_intercept::FIND_ADJACENT_ELECTRIC_FENCE_TO_SUBTILE.lock().unwrap() = None;
        }
        *set_bs_override::HOOK.lock().unwrap() = None;
        *ztguest_check_overrides::FIND_VIEWING_AREA.lock().unwrap() = None;
        *ztguest_check_overrides::NUM_ANIMALS.lock().unwrap() = None;
        *ztguest_check_overrides::SICK_ANIMALS.lock().unwrap() = None;
        *ztguest_check_overrides::CROWD_DENSITY.lock().unwrap() = None;
        *ztguest_check_overrides::ANIMAL_HAPPY.lock().unwrap() = None;
        *ztguest_intercept::GET_VIEWING_AREA.lock().unwrap() = None;
        *ztguest_intercept::SEEN_HABITAT.lock().unwrap() = None;
        *ztguest_intercept::GET_GAWK_TIME.lock().unwrap() = None;
        *ztguest_intercept::F_TOUR_GUIDE_BONUS.lock().unwrap() = None;
        *ztguest_intercept::ADD_VISITED_SITE.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
    }
}

// ---- WorldGuard (3x3 fake BFMap) ------------------------------------------------------------------------------------

struct WorldGuard {
    _installed: GlobalOverride,
    saved_rng: u32,
    _world: FakeObject<class::ZtWorldMgr>,
    tiles: Vec<u32>,
    width: i32,
    height: i32,
}

impl WorldGuard {
    fn new(width: i32, height: i32) -> Self {
        let count = (width * height) as usize;
        let mut tiles = vec![0u32; count * (TILE_STRIDE / 4)];
        for ty in 0..height {
            for tx in 0..width {
                let addr = tiles.as_mut_ptr() as u32 + ((ty * width + tx) as usize * TILE_STRIDE) as u32;
                save_to_memory(addr + TILE_GRID_POS, tx);
                save_to_memory(addr + TILE_GRID_POS + 4, ty);
                save_to_memory(addr + TILE_GRID_POS + 8, 0i32);
                save_to_memory(addr + TILE_IN_ZOO_FLAG, 0x10u8);
            }
        }
        let mut world = FakeObject::<class::ZtWorldMgr>::new();
        let world_addr = world.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, width);
        save_to_memory(map_addr + MAP_HEIGHT, height);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);

        let installed = GlobalOverride::install(global::ZT_WORLD_MGR, &world);
        let saved_rng = get_from_memory::<u32>(base() + RVA_RNG_STATE);

        Self { _installed: installed, saved_rng, _world: world, tiles, width, height }
    }

    fn tile_addr(&self, tx: i32, ty: i32) -> u32 {
        assert!(tx >= 0 && ty >= 0 && tx < self.width && ty < self.height);
        self.tiles.as_ptr() as u32 + ((ty * self.width + tx) as usize * TILE_STRIDE) as u32
    }

    fn set_tile_z(&self, tx: i32, ty: i32, z: i32) {
        save_to_memory(self.tile_addr(tx, ty) + TILE_Z, z);
    }

    fn set_tile_fence(&self, tx: i32, ty: i32, dir: u32, fence_addr: u32) {
        let edge_idx = ((dir as i32) / 2) as u32;
        save_to_memory(self.tile_addr(tx, ty) + TILE_FENCES + edge_idx * 4, fence_addr);
    }
}

impl Drop for WorldGuard {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_RNG_STATE, self.saved_rng);
    }
}

// ---- Fixture builder ------------------------------------------------------------------------------------------------

struct GawkFixture {
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _guest_vt: Box<[u32; GUEST_VTABLE_SLOTS]>,
    _fence_vt: Box<[u32; FENCE_VTABLE_SLOTS]>,
    _goal_buf: Box<[u32; 8]>,
    _guest_buf: FakeObject<class::ZtGuest>,
    _guest_type_buf: FakeObject<class::AnyEntityType>,
    _habitat_buf: FakeObject<class::ZtHabitat>,
    _tile_sentinel: Box<[u32; 3]>,
    _tile_node: Box<[u32; 3]>,
    _target_list_sentinel: Box<[u32; 3]>,
    _tile_buf: FakeObject<class::BfTile>,
    _va_buf: FakeObject<class::ZtViewingArea>,
    _va_species: Vec<u32>,
    _fence_buf: FakeObject<class::ZtTankWall>,
    _fence_type_buf: FakeObject<class::AnyEntityType>,
    _bs_str: Option<VanillaString>,
    /// Rust-owned backing buffer for `guest + 0x278` when pre-populated by the test (not PoolAlloc).
    _rust_species_backing: Option<Vec<u32>>,
    /// If true, `guest + 0x278` buffer was allocated by vanilla's `PoolAlloc` and must be freed via `PoolVec`.
    species_is_pool: bool,
}

impl GawkFixture {
    fn new() -> Self {
        let mut goal_vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vt[0x40 / 4] = fake_goal_set_duration as *const () as usize as u32;
        goal_vt[0x44 / 4] = fake_goal_check_duration as *const () as usize as u32;
        goal_vt[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
        goal_vt[0x5c / 4] = fake_goal_clear as *const () as usize as u32;

        let mut type_vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vt[0x1c / 4] = fake_type_is_cast_class as *const () as usize as u32;

        let mut guest_vt = Box::new([0u32; GUEST_VTABLE_SLOTS]);
        guest_vt[0x240 / 4] = fake_guest_get_habitat as *const () as usize as u32;

        let mut fence_vt = Box::new([0u32; FENCE_VTABLE_SLOTS]);
        fence_vt[0xe4 / 4] = fake_fence_get_height as *const () as usize as u32;

        let mut goal_buf = Box::new([0u32; 8]);
        let mut guest_buf = FakeObject::<class::ZtGuest>::new();
        let mut guest_type_buf = FakeObject::<class::AnyEntityType>::new();
        let mut habitat_buf = FakeObject::<class::ZtHabitat>::new();
        let mut tile_sentinel = Box::new([0u32; 3]);
        let tile_node = Box::new([0u32; 3]);
        let mut target_list_sentinel = Box::new([0u32; 3]);
        let mut tile_buf = FakeObject::<class::BfTile>::new();
        let mut va_buf = FakeObject::<class::ZtViewingArea>::new();
        let mut fence_buf = FakeObject::<class::ZtTankWall>::new();
        let mut fence_type_buf = FakeObject::<class::AnyEntityType>::new();

        let goal_vt_addr = goal_vt.as_ptr() as u32;
        let type_vt_addr = type_vt.as_ptr() as u32;
        let guest_vt_addr = guest_vt.as_ptr() as u32;
        let fence_vt_addr = fence_vt.as_ptr() as u32;

        let guest_addr = guest_buf.as_ptr() as u32;
        let guest_type_addr = guest_type_buf.as_ptr() as u32;
        let habitat_addr = habitat_buf.as_ptr() as u32;
        let sentinel_addr = tile_sentinel.as_ptr() as u32;
        let target_sentinel_addr = target_list_sentinel.as_ptr() as u32;
        let fence_type_addr = fence_type_buf.as_ptr() as u32;

        guest_type_buf[0] = type_vt_addr;
        guest_buf[0] = guest_vt_addr;
        guest_buf[(ENTITY_TYPE / 4) as usize] = guest_type_addr;
        target_list_sentinel[0] = target_sentinel_addr;
        target_list_sentinel[1] = target_sentinel_addr;
        guest_buf[(0x154 / 4) as usize] = target_sentinel_addr;

        // Default empty sentinel list for habitat owned tiles.
        tile_sentinel[0] = sentinel_addr;
        tile_sentinel[1] = sentinel_addr;
        habitat_buf[(HABITAT_OWNED_TILES_40 / 4) as usize] = sentinel_addr;

        // Default tile coordinates (7, 9, 2).
        tile_buf[(TILE_GRID_POS / 4) as usize] = 7;
        tile_buf[(TILE_GRID_POS / 4) as usize + 1] = 9;
        tile_buf[(TILE_GRID_POS / 4) as usize + 2] = 2;

        // Viewing area points at habitat at +0x0.
        va_buf[0] = habitat_addr;

        // Fence setup.
        fence_type_buf[0] = type_vt_addr;
        fence_buf[0] = fence_vt_addr;
        fence_buf[(ENTITY_TYPE / 4) as usize] = fence_type_addr;

        // Goal setup.
        goal_buf[0] = goal_vt_addr;
        goal_buf[(goal_offsets::UNIT / 4) as usize] = guest_addr;
        goal_buf[(goal_offsets::COG_GOAL / 4) as usize] = guest_addr + 0x15c;
        goal_buf[(goal_offsets::ID / 4) as usize] = GAWK_GOAL_TYPE as u32;
        goal_buf[(goal_offsets::GUEST / 4) as usize] = guest_addr;

        Self {
            _goal_vt: goal_vt,
            _type_vt: type_vt,
            _guest_vt: guest_vt,
            _fence_vt: fence_vt,
            _goal_buf: goal_buf,
            _guest_buf: guest_buf,
            _guest_type_buf: guest_type_buf,
            _habitat_buf: habitat_buf,
            _tile_sentinel: tile_sentinel,
            _tile_node: tile_node,
            _target_list_sentinel: target_list_sentinel,
            _tile_buf: tile_buf,
            _va_buf: va_buf,
            _va_species: Vec::new(),
            _fence_buf: fence_buf,
            _fence_type_buf: fence_type_buf,
            _bs_str: None,
            _rust_species_backing: None,
            species_is_pool: false,
        }
    }

    fn goal(&self) -> GawkGoal {
        GawkGoal(self._goal_buf.as_ptr() as u32)
    }

    fn guest(&self) -> u32 {
        self._guest_buf.as_ptr() as u32
    }

    fn guest_type(&self) -> u32 {
        self._guest_type_buf.as_ptr() as u32
    }

    fn habitat(&self) -> u32 {
        self._habitat_buf.as_ptr() as u32
    }

    fn viewing_area(&self) -> u32 {
        self._va_buf.as_ptr() as u32
    }

    fn fence(&self) -> u32 {
        self._fence_buf.as_ptr() as u32
    }

    fn fence_type(&self) -> u32 {
        self._fence_type_buf.as_ptr() as u32
    }

    fn attach_habitat_tile(&mut self) {
        let sentinel_addr = self._tile_sentinel.as_ptr() as u32;
        let node_addr = self._tile_node.as_ptr() as u32;
        let tile_addr = self._tile_buf.as_ptr() as u32;
        self._tile_node[0] = sentinel_addr;
        self._tile_node[1] = sentinel_addr;
        self._tile_node[2] = tile_addr;
        self._tile_sentinel[0] = node_addr;
        self._tile_sentinel[1] = node_addr;
    }

    fn set_va_species(&mut self, ids: &[u32]) {
        self._va_species = ids.to_vec();
        let begin = if self._va_species.is_empty() { 0 } else { self._va_species.as_ptr() as u32 };
        let end = begin + (self._va_species.len() as u32) * 4;
        save_to_memory(self.viewing_area() + VIEWING_AREA_SPECIES_VEC, begin);
        save_to_memory(self.viewing_area() + VIEWING_AREA_SPECIES_VEC + 4, end);
        save_to_memory(self.viewing_area() + VIEWING_AREA_SPECIES_VEC + 8, end);
    }

    fn set_guest_species_rust(&mut self, ids: &[u32]) {
        // Capacity >= 8 so in-place push never triggers PoolAlloc reallocation on a Rust buffer.
        let mut buf = Vec::with_capacity(8.max(ids.len()));
        buf.extend_from_slice(ids);
        let begin = buf.as_ptr() as u32;
        let end = begin + (buf.len() as u32) * 4;
        let cap = begin + (buf.capacity() as u32) * 4;
        save_to_memory(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS, begin);
        save_to_memory(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS + 4, end);
        save_to_memory(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS + 8, cap);
        self._rust_species_backing = Some(buf);
        self.species_is_pool = false;
    }

    fn read_guest_species(&self) -> Vec<u32> {
        let begin = get_from_memory::<u32>(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS);
        let end = get_from_memory::<u32>(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS + 4);
        if begin == 0 || end <= begin {
            return Vec::new();
        }
        let count = ((end - begin) / 4) as usize;
        (0..count).map(|i| get_from_memory::<u32>(begin + (i as u32) * 4)).collect()
    }

    fn set_bs_name(&mut self, bytes: &[u8]) {
        let s = VanillaString::from_bytes(bytes);
        let words = s.words();
        let addr = self.guest() + ENTITY_BS_NAME;
        save_to_memory(addr, words[0]);
        save_to_memory(addr + 4, words[1]);
        save_to_memory(addr + 8, words[2]);
        self._bs_str = Some(s);
    }

    fn set_guest_pos(&self, x: i32, y: i32, z: i32) {
        save_to_memory(self.guest() + ENTITY_POS, x);
        save_to_memory(self.guest() + ENTITY_POS + 4, y);
        save_to_memory(self.guest() + ENTITY_POS + 8, z);
    }
}

impl Drop for GawkFixture {
    fn drop(&mut self) {
        if self.species_is_pool {
            let begin = get_from_memory::<u32>(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS);
            let end = get_from_memory::<u32>(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS + 4);
            let cap = get_from_memory::<u32>(self.guest() + crate::ztguest::guest_offsets::SAVED_IDS + 8);
            if begin != 0 {
                let _guard = PoolVec::adopt_sized([begin, end, cap], 4);
            }
        }
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalgawk_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let statuses = live_support::detour_status();
    if statuses.len() != 13 {
        failures.push(format!("expected 13 ZTGoalGawk detours, got {}", statuses.len()));
    }
    for (name, enabled) in statuses {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test("ZTGOALGAWK_DETOURS_ENABLED", failures, failure_log)
}

pub(crate) fn run_ztgoalgawk_lifecycle_and_mimic_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tag_guest = base() + RVA_TAG_ZTGUEST;

    // 1. Lifecycle: construct (null, non-guest, guest), getType, non-deleting destructor.
    for (label, use_unit, is_guest) in [
        ("null_unit", false, false),
        ("non_guest", true, false),
        ("guest", true, true),
    ] {
        let f_real = GawkFixture::new();
        let f_port = GawkFixture::new();

        {
            let mut g = reset_fake();
            if is_guest {
                g.cast_pairs.push((f_real.guest_type(), tag_guest));
                g.cast_pairs.push((f_port.guest_type(), tag_guest));
            }
        }

        let real_unit = if use_unit { f_real.guest() } else { 0 };
        let port_unit = if use_unit { f_port.guest() } else { 0 };

        let ret_real = live_support::real_construct(f_real.goal().0, real_unit, GAWK_GOAL_TYPE);
        let ret_port = GawkGoal::construct(f_port.goal().0, port_unit, GAWK_GOAL_TYPE);

        if ret_real != f_real.goal().0 || ret_port != f_port.goal().0 {
            failures.push(format!("construct/{label}: ret mismatch real={ret_real:#x} port={ret_port:#x}"));
        }

        let w_real = goal_words(f_real.goal());
        let w_port = goal_words(f_port.goal());
        if w_real[0] != base() + GAWK_VTABLE_RVA || w_port[0] != w_real[0] {
            failures.push(format!("construct/{label}: vtable real={:#x} port={:#x}", w_real[0], w_port[0]));
        }
        if w_real[3] != w_port[3] || (w_real[4] & 0xff) != (w_port[4] & 0xff) {
            failures.push(format!("construct/{label}: id/aborted real={w_real:?} port={w_port:?}"));
        }
        let exp_real = if use_unit && is_guest { f_real.guest() } else { 0 };
        let exp_port = if use_unit && is_guest { f_port.guest() } else { 0 };
        if w_real[5] != exp_real || w_port[5] != exp_port {
            failures.push(format!("construct/{label}: guest real={:#x} port={:#x}", w_real[5], w_port[5]));
        }

        let gt_real = live_support::real_get_type(f_real.goal().0);
        let gt_port = f_port.goal().get_type();
        if gt_real != GAWK_GOAL_TYPE || gt_port != gt_real {
            failures.push(format!("getType/{label}: real={gt_real} port={gt_port}"));
        }

        let d_real = live_support::real_destruct(f_real.goal().0, 0);
        let d_port = GawkGoal::destruct(f_port.goal().0, 0);
        if d_real != f_real.goal().0 || d_port != f_port.goal().0 {
            failures.push(format!("destruct/{label}: ret mismatch"));
        }
        let vt_real = get_from_memory::<u32>(f_real.goal().0);
        let vt_port = get_from_memory::<u32>(f_port.goal().0);
        if vt_real != base() + BFGOAL_VTABLE_RVA || vt_port != vt_real {
            failures.push(format!("destruct/{label}: vtable real={vt_real:#x} port={vt_port:#x}"));
        }
    }

    // 2. checkDone: checkDuration false vs true.
    for (label, expired) in [("not_expired", false), ("expired", true)] {
        let f_real = GawkFixture::new();
        let f_port = GawkFixture::new();

        let run_one = |f: &GawkFixture, call_port: bool| -> Vec<String> {
            reset_fake().check_duration_result = expired;
            if call_port {
                f.goal().check_done();
            } else {
                live_support::real_check_done(f.goal().0);
            }
            take_calls()
        };

        let c_real = run_one(&f_real, false);
        let c_port = run_one(&f_port, true);
        if c_real != c_port {
            failures.push(format!("checkDone/{label}: real={c_real:?} port={c_port:?}"));
        }
    }

    // 3. checkMimic: sweep boundary values.
    {
        let f = GawkFixture::new();
        let mut test_ids: Vec<u32> = vec![
            0, 1, 0x138a, 0x138b, 0x138c, 0x139c, 0x139d, 0x139e, 0x13dc, 0x13dd, 0x13de, 0x14cd, 0x14ce, 0x14cf,
            0x14d0, u32::MAX,
        ];
        test_ids.extend(0x13df..=0x13ed);
        for id in test_ids {
            let r = live_support::real_check_mimic(f.goal().0, id);
            let p = f.goal().check_mimic(id);
            if r != p {
                failures.push(format!("checkMimic({id:#x}): real={r} port={p}"));
            }
        }
    }

    // 4. doMimic and decide.
    {
        let _guard = InterceptGuard::install(false);
        let saved_rng = get_from_memory::<u32>(base() + RVA_RNG_STATE);

        for (label, species, chance, set_bs_ok) in [
            ("empty", &[][..], 100, true),
            ("no_mimic", &[0x1000, 0x13de][..], 100, true),
            ("mimic1_chance0", &[0x138b][..], 0, true),
            ("mimic1_chance100", &[0x138b][..], 100, true),
            ("mimic2_chance100", &[0x14ce][..], 100, true),
            ("reverse_scan_picks_last", &[0x138b, 0x13df][..], 100, true),
            ("set_bs_fails", &[0x139d][..], 100, false),
        ] {
            let mut f_real = GawkFixture::new();
            let mut f_port = GawkFixture::new();
            f_real.set_guest_species_rust(species);
            f_port.set_guest_species_rust(species);
            save_to_memory(f_real.guest_type() + GUEST_TYPE_MIMIC_CHANCE, chance);
            save_to_memory(f_port.guest_type() + GUEST_TYPE_MIMIC_CHANCE, chance);

            let run_one = |f: &GawkFixture, call_port: bool| -> (bool, u32, Vec<String>) {
                save_to_memory(base() + RVA_RNG_STATE, 0x1234_5678u32);
                {
                    let mut g = reset_fake();
                    g.cast_pairs.push((f.guest_type(), tag_guest));
                    g.set_bs_result = set_bs_ok;
                }
                let res = if call_port { f.goal().do_mimic() } else { live_support::real_do_mimic(f.goal().0) };
                let rng_after = get_from_memory::<u32>(base() + RVA_RNG_STATE);
                let calls = take_calls()
                    .into_iter()
                    .map(|c| c.replace(&format!("{:#x}", f.guest()), "<guest>"))
                    .collect();
                (res, rng_after, calls)
            };

            let (r_real, rng_real, c_real) = run_one(&f_real, false);
            let (r_port, rng_port, c_port) = run_one(&f_port, true);
            if r_real != r_port || rng_real != rng_port || c_real != c_port {
                failures.push(format!(
                    "doMimic/{label}: ret=({r_real},{r_port}) rng=({rng_real:#x},{rng_port:#x}) calls=({c_real:?},{c_port:?})"
                ));
            }
        }

        // decide: early return for each of the 4 active BS names, plus fallback to mimic and fallback to bGawk.
        for (label, bs_name, species, mimic_chance) in [
            ("already_bGawk", b"bGawk".as_slice(), &[0x138b][..], 100),
            ("already_bMimic", b"bMimic".as_slice(), &[0x138b][..], 100),
            ("already_bTapWall", b"bTapWall".as_slice(), &[0x138b][..], 100),
            ("already_bMimic2", b"bMimic2".as_slice(), &[0x138b][..], 100),
            ("other_triggers_mimic", b"bWalk".as_slice(), &[0x138b][..], 100),
            ("other_falls_back_to_gawk", b"bWalk".as_slice(), &[][..], 0),
        ] {
            let mut f_real = GawkFixture::new();
            let mut f_port = GawkFixture::new();
            f_real.set_bs_name(bs_name);
            f_port.set_bs_name(bs_name);
            f_real.set_guest_species_rust(species);
            f_port.set_guest_species_rust(species);
            save_to_memory(f_real.guest_type() + GUEST_TYPE_MIMIC_CHANCE, mimic_chance);
            save_to_memory(f_port.guest_type() + GUEST_TYPE_MIMIC_CHANCE, mimic_chance);
            save_to_memory(f_real.guest_type() + GUEST_TYPE_TEST_FENCE_CHANCE, 0i32);
            save_to_memory(f_port.guest_type() + GUEST_TYPE_TEST_FENCE_CHANCE, 0i32);
            save_to_memory(f_real.guest_type() + GUEST_TYPE_TAP_WALL_CHANCE, 0i32);
            save_to_memory(f_port.guest_type() + GUEST_TYPE_TAP_WALL_CHANCE, 0i32);

            let run_one = |f: &GawkFixture, call_port: bool| -> Vec<String> {
                save_to_memory(base() + RVA_RNG_STATE, 0x1234_5678u32);
                {
                    let mut g = reset_fake();
                    g.cast_pairs.push((f.guest_type(), tag_guest));
                    g.set_bs_result = true;
                }
                if call_port {
                    f.goal().decide();
                } else {
                    live_support::real_decide(f.goal().0);
                }
                take_calls()
                    .into_iter()
                    .map(|c| c.replace(&format!("{:#x}", f.guest()), "<guest>"))
                    .collect()
            };

            let c_real = run_one(&f_real, false);
            let c_port = run_one(&f_port, true);
            if c_real != c_port {
                failures.push(format!("decide/{label}: real={c_real:?} port={c_port:?}"));
            }
        }

        save_to_memory(base() + RVA_RNG_STATE, saved_rng);
    }

    finish_test("ZTGOALGAWK_LIFECYCLE_AND_MIMIC_LIVE", failures, failure_log)
}

pub(crate) fn run_ztgoalgawk_va_and_complete_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let game_mgr = get_from_memory::<u32>(base() + RVA_GLOBAL_ZTGAMEMGR);
    if game_mgr == 0 {
        failures.push("GLOBAL_ZTGameMgr is null".to_string());
        return finish_test("ZTGOALGAWK_VA_AND_COMPLETE_LIVE", failures, failure_log);
    }

    let saved_double_flag = get_from_memory::<u8>(base() + RVA_DOUBLE_DONATION_FLAG);
    let saved_donation_rate = get_from_memory::<f32>(game_mgr + GAMEMGR_DONATION_RATE_1170);

    // 1. enteredVA writes getDate into guest+0x298..+0x2a0.
    {
        let f_real = GawkFixture::new();
        let f_port = GawkFixture::new();
        live_support::real_entered_va(f_real.goal().0);
        f_port.goal().entered_va();

        let lo_r = get_from_memory::<u32>(f_real.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE);
        let hi_r = get_from_memory::<u32>(f_real.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE + 4);
        let lo_p = get_from_memory::<u32>(f_port.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE);
        let hi_p = get_from_memory::<u32>(f_port.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE + 4);
        if lo_r != lo_p || hi_r != hi_p {
            failures.push(format!("enteredVA: real=({lo_r:#x},{hi_r:#x}) port=({lo_p:#x},{hi_p:#x})"));
        }
    }

    // Read current game date so we can construct deterministic past/future enter times.
    let mut now_ft = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let now_ptr = unsafe { ZTGAMEMGR_GET_DATE.hooked()(game_mgr as *const u32, &mut now_ft as *mut FILETIME) };
    let now_u64 = unsafe { (((*now_ptr).dwHighDateTime as u64) << 32) | ((*now_ptr).dwLowDateTime as u64) };

    // 2. leftVA across donation & habitat branches.
    {
        let _guard = InterceptGuard::install(false);
        save_to_memory(game_mgr + GAMEMGR_DONATION_RATE_1170, 0.001f32);

        struct LeftCase {
            label: &'static str,
            enter_time: u64,
            habitat_dead: u8,
            num_animals: u32,
            sick: u32,
            crowd: i64,
            happy: i32,
            guide_bonus: u32,
            double_flag: u8,
        }

        let cases = [
            LeftCase {
                label: "future_enter_clamped_zero",
                enter_time: now_u64.saturating_add(1000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 0,
                crowd: 10,
                happy: 80,
                guide_bonus: 10,
                double_flag: 0,
            },
            LeftCase {
                label: "normal_donation",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 0,
                crowd: 10,
                happy: 80,
                guide_bonus: 20,
                double_flag: 0,
            },
            LeftCase {
                label: "double_donation",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 0,
                crowd: 10,
                happy: 80,
                guide_bonus: 20,
                double_flag: 1,
            },
            LeftCase {
                label: "capped_at_10",
                enter_time: now_u64.saturating_sub(500_000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 0,
                crowd: 10,
                happy: 100,
                guide_bonus: 50,
                double_flag: 0,
            },
            LeftCase {
                label: "no_animals_skips_donation",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 0,
                num_animals: 0,
                sick: 0,
                crowd: 10,
                happy: 80,
                guide_bonus: 20,
                double_flag: 0,
            },
            LeftCase {
                label: "sick_skips_donation",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 1,
                crowd: 10,
                happy: 80,
                guide_bonus: 20,
                double_flag: 0,
            },
            LeftCase {
                label: "crowded_skips_donation",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 0,
                num_animals: 2,
                sick: 0,
                crowd: 0x32,
                happy: 80,
                guide_bonus: 20,
                double_flag: 0,
            },
            LeftCase {
                label: "dead_habitat_skips_all",
                enter_time: now_u64.saturating_sub(5000),
                habitat_dead: 1,
                num_animals: 2,
                sick: 0,
                crowd: 10,
                happy: 80,
                guide_bonus: 20,
                double_flag: 0,
            },
        ];

        for c in cases {
            let f_real = GawkFixture::new();
            let f_port = GawkFixture::new();

            let run_one = |f: &GawkFixture, call_port: bool| -> (u64, u32, u32, u32, u32) {
                save_to_memory(base() + RVA_DOUBLE_DONATION_FLAG, c.double_flag);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE, c.enter_time as u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE + 4, (c.enter_time >> 32) as u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA, 0x1234u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ID, 4u32);
                save_to_memory(f.habitat() + HABITAT_IS_DEAD_2C, c.habitat_dead);
                save_to_memory(f.habitat() + HABITAT_VIEW_TIME_128, 100u32);
                save_to_memory(f.habitat() + HABITAT_VIEW_TIME_128 + 4, 0u32);
                save_to_memory(f.habitat() + HABITAT_CURRENT_DONATIONS_FC, 0.0f32);
                save_to_memory(f.habitat() + HABITAT_TOTAL_DONATIONS_104, 0.0f32);

                {
                    let mut g = reset_fake();
                    g.guest_habitat = f.habitat();
                    g.num_animals = c.num_animals;
                    g.sick_animals = c.sick;
                    g.crowd_density = c.crowd;
                    g.animal_happy = c.happy;
                    g.tour_guide_bonus = c.guide_bonus;
                }

                if call_port {
                    f.goal().left_va();
                } else {
                    live_support::real_left_va(f.goal().0);
                }

                let vt_lo = get_from_memory::<u32>(f.habitat() + HABITAT_VIEW_TIME_128);
                let vt_hi = get_from_memory::<u32>(f.habitat() + HABITAT_VIEW_TIME_128 + 4);
                let view_time = ((vt_hi as u64) << 32) | (vt_lo as u64);
                let cur_don = get_from_memory::<f32>(f.habitat() + HABITAT_CURRENT_DONATIONS_FC).to_bits();
                let tot_don = get_from_memory::<f32>(f.habitat() + HABITAT_TOTAL_DONATIONS_104).to_bits();
                let f32c = get_from_memory::<u32>(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA);
                let f328 = get_from_memory::<u32>(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ID);
                (view_time, cur_don, tot_don, f32c, f328)
            };

            let r = run_one(&f_real, false);
            let p = run_one(&f_port, true);
            if r != p {
                failures.push(format!("leftVA/{}: real={r:?} port={p:?}", c.label));
            }
        }

        // 3. complete(): calls leftVA, goal.clear(), sets guest+0x33e = 1.
        {
            let f_real = GawkFixture::new();
            let f_port = GawkFixture::new();
            let run_one = |f: &GawkFixture, call_port: bool| -> (u8, u32, u32, Vec<String>) {
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE, now_u64 as u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ENTRY_DATE + 4, (now_u64 >> 32) as u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::STAND_DOWN, 0u8);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA, 99u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ID, 2u32);
                {
                    let mut g = reset_fake();
                    g.guest_habitat = f.habitat();
                }
                if call_port {
                    f.goal().complete();
                } else {
                    live_support::real_complete(f.goal().0);
                }
                let flag = get_from_memory::<u8>(f.guest() + crate::ztguest::guest_offsets::STAND_DOWN);
                let f32c = get_from_memory::<u32>(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA);
                let f328 = get_from_memory::<u32>(f.guest() + crate::ztguest::guest_offsets::VIEWING_AREA_ID);
                (flag, f32c, f328, take_calls())
            };

            let r = run_one(&f_real, false);
            let p = run_one(&f_port, true);
            if r != p || r.0 != 1 {
                failures.push(format!("complete: real={r:?} port={p:?}"));
            }
        }
    }

    save_to_memory(base() + RVA_DOUBLE_DONATION_FLAG, saved_double_flag);
    save_to_memory(game_mgr + GAMEMGR_DONATION_RATE_1170, saved_donation_rate);

    finish_test("ZTGOALGAWK_VA_AND_COMPLETE_LIVE", failures, failure_log)
}

pub(crate) fn run_ztgoalgawk_init_and_interact_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tag_guest = base() + RVA_TAG_ZTGUEST;
    let tag_fence = base() + RVA_TAG_ZTFENCE;
    let tag_tankwall = base() + RVA_TAG_TANKWALL;

    // 1. init() across failure, early-return, seenHabitat, and full success (with species eviction).
    {
        let _guard = InterceptGuard::install(false);

        for (label, find_va, bs_name, has_hab, has_va, seen, has_tile, set_bs_ok, cur_sp, va_sp) in [
            ("find_va_false", false, b"".as_slice(), true, true, false, true, true, &[][..], &[][..]),
            ("already_bGawk", true, b"bGawk".as_slice(), true, true, false, true, true, &[][..], &[][..]),
            ("seen_habitat", true, b"bWalk".as_slice(), true, true, true, true, true, &[][..], &[][..]),
            ("null_habitat", true, b"bWalk".as_slice(), false, true, false, true, true, &[][..], &[][..]),
            ("null_va", true, b"bWalk".as_slice(), true, false, false, true, true, &[][..], &[][..]),
            ("no_random_tile", true, b"bWalk".as_slice(), true, true, false, false, true, &[][..], &[][..]),
            ("set_bs_fails", true, b"bWalk".as_slice(), true, true, false, true, false, &[][..], &[][..]),
            (
                "success_append",
                true,
                b"bWalk".as_slice(),
                true,
                true,
                false,
                true,
                true,
                &[10, 20][..],
                &[30, 40][..],
            ),
            (
                "success_evict_to_5",
                true,
                b"bWalk".as_slice(),
                true,
                true,
                false,
                true,
                true,
                &[1, 2, 3, 4][..],
                &[5, 6, 7][..],
            ),
            (
                "success_evict_all_and_cap_5",
                true,
                b"bWalk".as_slice(),
                true,
                true,
                false,
                true,
                true,
                &[1, 2][..],
                &[10, 20, 30, 40, 50, 60][..],
            ),
        ] {
            let mut f_real = GawkFixture::new();
            let mut f_port = GawkFixture::new();

            let run_one = |f: &mut GawkFixture, call_port: bool| -> (bool, u32, u32, u16, Vec<u32>, Vec<String>) {
                f.set_bs_name(bs_name);
                if has_tile {
                    f.attach_habitat_tile();
                }
                f.set_va_species(va_sp);
                f.set_guest_species_rust(cur_sp);
                // Keep VA dirty byte 0 so recalculateCharacteristics isn't invoked on a fake VA.
                save_to_memory(f.viewing_area() + VIEWING_AREA_DIRTY_4C, 0u8);
                // Seed path vector begin/end & guest+0x334 to verify seenHabitat clears them.
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VISITED_SITES, 0x1000u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::VISITED_SITES + 4, 0x1018u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::SITES_VISITED, 0x1234u16);

                {
                    let mut g = reset_fake();
                    g.find_va_result = find_va;
                    g.guest_habitat = if has_hab { f.habitat() } else { 0 };
                    g.viewing_area = if has_va { f.viewing_area() } else { 0 };
                    g.seen_habitat_result = seen;
                    g.set_bs_result = set_bs_ok;
                    g.gawk_time_result = 25;
                }

                let res = if call_port { f.goal().init() } else { live_support::real_init(f.goal().0) };
                let facing = get_from_memory::<u32>(f.guest() + ENTITY_FACING_DIR);
                let path_end = get_from_memory::<u32>(f.guest() + crate::ztguest::guest_offsets::VISITED_SITES + 4);
                let f334 = get_from_memory::<u16>(f.guest() + crate::ztguest::guest_offsets::SITES_VISITED);
                let species = f.read_guest_species();
                let calls = take_calls()
                    .into_iter()
                    .map(|c| {
                        c.replace(&format!("{:#x}", f.guest()), "<guest>")
                            .replace(&format!("{:#x}", f.habitat()), "<hab>")
                    })
                    .collect();
                (res, facing, path_end, f334, species, calls)
            };

            let r = run_one(&mut f_real, false);
            let p = run_one(&mut f_port, true);
            if r != p {
                failures.push(format!("init/{label}: real={r:?} port={p:?}"));
            }
        }
    }

    // 2. doTapWall across chance, current-tile wall, neighbor-tile wall, and height checks.
    {
        let _guard = InterceptGuard::install(false);
        let world = WorldGuard::new(3, 3);

        for (label, chance, on_current, tappable, tile_z, wall_tile_z, wall_height) in [
            ("chance_zero", 0, true, 1, 0, 0, 2),
            ("current_tile_hit", 100, true, 1, 0, 0, 2),
            ("current_tile_not_tappable", 100, true, 0, 0, 0, 2),
            ("neighbor_tile_hit", 100, false, 1, 0, 0, 2),
            ("neighbor_too_high", 100, false, 1, 0, 2, 2),
            ("neighbor_too_short", 100, false, 1, 3, 1, 2),
        ] {
            let f_real = GawkFixture::new();
            let f_port = GawkFixture::new();

            let run_one = |f: &GawkFixture, call_port: bool| -> (bool, u32, u32, Vec<String>) {
                // Reset center (1,1) and north (1,0) tiles.
                for (tx, ty) in [(1, 1), (1, 0)] {
                    for d in [0u32, 2, 4, 6] {
                        world.set_tile_fence(tx, ty, d, 0);
                    }
                    world.set_tile_z(tx, ty, 0);
                }
                world.set_tile_z(1, 1, tile_z);
                world.set_tile_z(1, 0, wall_tile_z);
                if on_current {
                    world.set_tile_fence(1, 1, 0, f.fence());
                } else {
                    // Direction 0 neighbor of (1,1) is (1,0); opposite edge is (0 - 4) & 7 = 4.
                    world.set_tile_fence(1, 0, 4, f.fence());
                }
                save_to_memory(f.fence() + crate::zttankwall::HAS_HEIGHT, tappable);
                save_to_memory(f.fence() + crate::zttankwall::WALL_HEIGHT, wall_height);
                f.set_guest_pos(1 * 64 + 32, 1 * 64 + 32, 0);
                save_to_memory(f.guest() + ENTITY_FACING_DIR, 99u32);
                save_to_memory(f.guest_type() + GUEST_TYPE_TAP_WALL_CHANCE, chance);
                save_to_memory(base() + RVA_RNG_STATE, 0x1234_5678u32);

                {
                    let mut g = reset_fake();
                    g.cast_pairs.push((f.guest_type(), tag_guest));
                    g.cast_pairs.push((f.fence_type(), tag_fence));
                    g.cast_pairs.push((f.fence_type(), tag_tankwall));
                    g.set_bs_result = true;
                }

                let res = if call_port { f.goal().do_tap_wall() } else { live_support::real_do_tap_wall(f.goal().0) };
                let facing = get_from_memory::<u32>(f.guest() + ENTITY_FACING_DIR);
                let rng_after = get_from_memory::<u32>(base() + RVA_RNG_STATE);
                let calls = take_calls()
                    .into_iter()
                    .map(|c| c.replace(&format!("{:#x}", f.guest()), "<guest>"))
                    .collect();
                (res, facing, rng_after, calls)
            };

            let r = run_one(&f_real, false);
            let p = run_one(&f_port, true);
            if r != p {
                failures.push(format!("doTapWall/{label}: real={r:?} port={p:?}"));
            }
        }
    }

    // 3. doTestFence across chance, no-fence, current-tile fence, and neighbor-tile fence height checks.
    {
        let _guard = InterceptGuard::install(true);
        let world = WorldGuard::new(3, 3);

        for (label, chance, dir, on_current, tile_z, nbr_z, fence_h) in [
            ("chance_zero", 0, 0u32, true, 0, 0, 2),
            ("no_electric_fence", 100, u32::MAX, true, 0, 0, 2),
            ("current_tile_fence", 100, 0u32, true, 0, 0, 2),
            ("neighbor_tile_fence_ok", 100, 0u32, false, 0, 0, 2),
            ("neighbor_too_high", 100, 0u32, false, 0, 2, 2),
            ("neighbor_too_short", 100, 0u32, false, 3, 1, 2),
        ] {
            let f_real = GawkFixture::new();
            let f_port = GawkFixture::new();

            let run_one = |f: &GawkFixture, call_port: bool| -> (bool, u32, i32, u32, Vec<String>) {
                for (tx, ty) in [(1, 1), (1, 0)] {
                    for d in [0u32, 2, 4, 6] {
                        world.set_tile_fence(tx, ty, d, 0);
                    }
                    world.set_tile_z(tx, ty, 0);
                }
                world.set_tile_z(1, 1, tile_z);
                world.set_tile_z(1, 0, nbr_z);
                if on_current {
                    world.set_tile_fence(1, 1, 0, f.fence());
                } else {
                    world.set_tile_fence(1, 0, 4, f.fence());
                }
                f.set_guest_pos(1 * 64 + 32, 1 * 64 + 32, 0);
                save_to_memory(f.guest() + ENTITY_FACING_DIR, 99u32);
                save_to_memory(f.guest() + crate::ztguest::guest_offsets::HAPPINESS_DELTA, 50i32);
                save_to_memory(f.guest_type() + GUEST_TYPE_TEST_FENCE_CHANCE, chance);
                save_to_memory(f.guest_type() + GUEST_TYPE_TEST_FENCE_DELTA, -15i32);
                save_to_memory(base() + RVA_RNG_STATE, 0x1234_5678u32);

                {
                    let mut g = reset_fake();
                    g.cast_pairs.push((f.guest_type(), tag_guest));
                    g.cast_pairs.push((f.fence_type(), tag_fence));
                    g.electric_fence_dir = dir;
                    g.fence_height = fence_h;
                    g.viewing_area = f.viewing_area();
                    g.set_bs_result = true;
                }

                let res = if call_port {
                    f.goal().do_test_fence()
                } else {
                    live_support::real_do_test_fence(f.goal().0)
                };
                let facing = get_from_memory::<u32>(f.guest() + ENTITY_FACING_DIR);
                let val_2ac = get_from_memory::<i32>(f.guest() + crate::ztguest::guest_offsets::HAPPINESS_DELTA);
                let rng_after = get_from_memory::<u32>(base() + RVA_RNG_STATE);
                let calls = take_calls()
                    .into_iter()
                    .map(|c| {
                        c.replace(&format!("{:#x}", f.guest()), "<guest>")
                            .replace(&format!("{:#x}", f.habitat()), "<hab>")
                    })
                    .collect();
                (res, facing, val_2ac, rng_after, calls)
            };

            let r = run_one(&f_real, false);
            let p = run_one(&f_port, true);
            if r != p {
                failures.push(format!("doTestFence/{label}: real={r:?} port={p:?}"));
            }
        }
    }

    finish_test("ZTGOALGAWK_INIT_AND_INTERACT_LIVE", failures, failure_log)
}
