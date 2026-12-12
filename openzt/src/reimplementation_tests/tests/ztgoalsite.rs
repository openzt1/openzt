//! Live reimplementation-comparison tests for `ztgoalsite.rs` (`ZTGoalSite`).

use std::{ffi::c_void, sync::Mutex};

use openzt_detour::generated::{
    poolalloc::ALLOCATE as POOL_ALLOCATE,
    standalone::{OPERATOR_NEW, PICK_ATTRACTIVE_ATTRACTION, PICK_ATTRACTIVE_HABITAT},
    ztworldmgr::{GET_NEED_INDEX as ZTWORLDMGR_GET_NEED_INDEX, GET_NUM_SITES as ZTWORLDMGR_GET_NUM_SITES},
};
use retour::GenericDetour;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    ztgoalsite::{goal_offsets, live_support, SiteGoal, SITE_GOAL_SIZE, SITE_GOAL_TYPE, SITE_VTABLE_RVA},
    ztguest::sites::overrides as ztguest_overrides,
    zthabitatmgr::intercept as zthabitat_intercept,
    ztscenery::live_support::intercept as ztscenery_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_MSVC_RNG_SEED: u32 = 0x0023_8060;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;
const RVA_ATTRACTIVE_ATTRACTION_FLAG: u32 = 0x0023_b088;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const GUEST_VTABLE_SLOTS: usize = 0x2ec / 4;

const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;

const ENTITY_NAME_108: u32 = 0x108;
const ENTITY_POS_114: u32 = 0x114;
const ENTITY_TYPE_128: u32 = 0x128;

const UNIT_COG_GOAL_ID_170: u32 = 0x170;
const UNIT_BUILDING_SUB_POS_214: u32 = 0x214;
const UNIT_SPEED_230: u32 = 0x230;
const UNIT_NEED_INDEX_24E: u32 = 0x24e;

const GUEST_VISITED_BEGIN_260: u32 = 0x260;
const GUEST_VISITED_END_264: u32 = 0x264;
const GUEST_FAV_SPECIES_31C: u32 = 0x31c;
const GUEST_NUM_VISITED_SITES_334: u32 = 0x334;
const GUEST_LEAVING_OR_BUSY_33F: u32 = 0x33f;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(addr: u32) -> Vec<u32> {
    (0..SITE_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(addr + i * 4)).collect()
}

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    goal_tile: u32,
    num_sites: i32,
    nonseen_habs: Vec<u32>,
    nonseen_attrs: Vec<u32>,
    num_scenery: i32,
    picked_hab: u32,
    picked_va: u32,
    picked_attr: u32,
    picked_scenery: u32,
    gawk_tile: u32,
    tile_info_ptr: u32,
    get_path_result: bool,
    go_to_dest_result: bool,
    need_index_result: i8,
    active_guest: u32,
    active_hab: u32,
    active_scenery: u32,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    goal_tile: 0,
    num_sites: 0,
    nonseen_habs: Vec::new(),
    nonseen_attrs: Vec::new(),
    num_scenery: 0,
    picked_hab: 0,
    picked_va: 0,
    picked_attr: 0,
    picked_scenery: 0,
    gawk_tile: 0,
    tile_info_ptr: 0,
    get_path_result: false,
    go_to_dest_result: false,
    need_index_result: -1,
    active_guest: 0,
    active_hab: 0,
    active_scenery: 0,
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g.goal_tile = 0;
    g.num_sites = 0;
    g.nonseen_habs.clear();
    g.nonseen_attrs.clear();
    g.num_scenery = 0;
    g.picked_hab = 0;
    g.picked_va = 0;
    g.picked_attr = 0;
    g.picked_scenery = 0;
    g.gawk_tile = 0;
    g.tile_info_ptr = 0;
    g.get_path_result = false;
    g.go_to_dest_result = false;
    g.need_index_result = -1;
    g.active_guest = 0;
    g.active_hab = 0;
    g.active_scenery = 0;
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Vtable & detour stubs ------------------------------------------------------------------------------------------

unsafe extern "thiscall" fn stub_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let matched = g.cast_pairs.contains(&(this, tag));
    if tag == base() + RVA_TAG_ZTUNIT {
        g.calls.push(format!("isCastUnit->{matched}"));
    }
    u32::from(matched)
}

unsafe extern "thiscall" fn stub_goal_reset(_this: u32, id: i32, arg: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("reset({id:#x},{arg},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_set_goal_tile(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("setGoalTile({tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_clear_target(_this: u32) {
    FAKE.lock().unwrap().calls.push("clearTarget".to_string());
}

unsafe extern "thiscall" fn stub_goal_get_goal_tile(_this: u32) -> u32 {
    FAKE.lock().unwrap().goal_tile
}

unsafe extern "thiscall" fn stub_guest_set_target_pos_1a4(_this: u32, pos: *const i32) {
    let x = get_from_memory::<i32>(pos as u32);
    let y = get_from_memory::<i32>(pos as u32 + 4);
    let z = get_from_memory::<i32>(pos as u32 + 8);
    FAKE.lock().unwrap().calls.push(format!("setTargetPos1a4({x},{y},{z})"));
}

unsafe extern "thiscall" fn stub_guest_get_tile_info_248(_this: u32, tile: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("getTileInfo248({tile:#x})"));
    g.tile_info_ptr
}

unsafe extern "thiscall" fn stub_guest_set_goal_tile_2d8(_this: u32, tile: u32, flag: u32) {
    FAKE.lock().unwrap().calls.push(format!("setGoalTile2d8({tile:#x},{flag})"));
}

unsafe extern "thiscall" fn stub_guest_set_building_tile_2e4(_this: u32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("setBuildingTile2e4({tile:#x})"));
}

unsafe extern "stdcall" fn stub_get_num_sites() -> i32 {
    let mut g = FAKE.lock().unwrap();
    let n = g.num_sites;
    g.calls.push(format!("getNumSites->{n}"));
    n
}

unsafe extern "cdecl" fn stub_get_need_index(_s: *const i8) -> i8 {
    let mut g = FAKE.lock().unwrap();
    let idx = g.need_index_result;
    g.calls.push(format!("getNeedIndex->{idx}"));
    idx
}

unsafe extern "cdecl" fn stub_pick_attractive_habitat(_tile: *const u32, fav: u32, _vec: *const i32) -> *const i32 {
    let mut g = FAKE.lock().unwrap();
    let h = g.picked_hab;
    g.calls.push(format!("pickAttractiveHabitat(fav={fav})->{}", h != 0));
    h as *const i32
}

unsafe extern "cdecl" fn stub_pick_attractive_attraction(_tile: *const u32, _list: *const c_void) -> *const u32 {
    let mut g = FAKE.lock().unwrap();
    let b = g.picked_attr;
    g.calls.push(format!("pickAttractiveAttraction->{}", b != 0));
    b as *const u32
}

fn hook_get_nonseen_habitats(guest: u32, out: u32) -> Option<u32> {
    let g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    let items = g.nonseen_habs.clone();
    drop(g);
    if items.is_empty() {
        save_to_memory(out, 0u32);
        save_to_memory(out + 4, 0u32);
        save_to_memory(out + 8, 0u32);
    } else {
        let bytes = (items.len() * 4) as u32;
        let buf = unsafe { POOL_ALLOCATE.hooked()(bytes) } as u32;
        for (i, &h) in items.iter().enumerate() {
            save_to_memory(buf + (i as u32) * 4, h);
        }
        save_to_memory(out, buf);
        save_to_memory(out + 4, buf + bytes);
        save_to_memory(out + 8, buf + bytes);
    }
    Some(out)
}

fn hook_get_nonseen_attractions(guest: u32, out: u32) -> Option<u32> {
    let g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    let items = g.nonseen_attrs.clone();
    drop(g);
    let head = unsafe { POOL_ALLOCATE.hooked()(12) } as u32;
    save_to_memory(head, head);
    save_to_memory(head + 4, head);
    save_to_memory(head + 8, 0u32);
    for val in items {
        let node = unsafe { POOL_ALLOCATE.hooked()(12) } as u32;
        let prev = get_from_memory::<u32>(head + 4);
        save_to_memory(node, head);
        save_to_memory(node + 4, prev);
        save_to_memory(node + 8, val);
        save_to_memory(prev, node);
        save_to_memory(head + 4, node);
    }
    save_to_memory(out, head);
    Some(out)
}

fn hook_get_num_nonseen_gawk_scenery(guest: u32, from_world: bool, scaled: bool) -> Option<i32> {
    let mut g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    let n = g.num_scenery;
    g.calls.push(format!("getNumNonseenGawkScenery({from_world},{scaled})->{n}"));
    Some(n)
}

fn hook_pick_gawk_scenery(guest: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    let s = g.picked_scenery;
    g.calls.push(format!("pickGawkScenery->{}", s != 0));
    Some(s)
}

fn hook_check_leave_zoo(guest: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if guest != g.active_guest {
        return None;
    }
    g.calls.push("checkLeaveZoo".to_string());
    Some(false)
}

fn hook_get_random_va(hab: u32, only_with_guests: bool) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if hab != g.active_hab {
        return None;
    }
    let va = g.picked_va;
    g.calls.push(format!("getRandomVA({only_with_guests})->{}", va != 0));
    Some(va)
}

fn hook_get_gawk_tile(scenery: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    if scenery != g.active_scenery {
        return None;
    }
    let tile = g.gawk_tile;
    g.calls.push(format!("getGawkTile->{}", tile != 0));
    Some(tile)
}

fn hook_get_path_to_tile(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return None;
    }
    let res = g.get_path_result;
    g.calls.push(format!("getPathTile({tile:#x},{flag})->{res}"));
    Some(res)
}

fn hook_go_to_dest(unit: u32, run: bool, force: u32) -> Option<bool> {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return None;
    }
    let res = g.go_to_dest_result;
    g.calls.push(format!("goToDest({run},{force})->{res}"));
    Some(res)
}

fn hook_stop(unit: u32, clear: u8, idle: u8) -> bool {
    let mut g = FAKE.lock().unwrap();
    if unit != g.active_guest {
        return false;
    }
    g.calls.push(format!("stop({clear},{idle})"));
    true
}

// ---- Environment & fixtures -----------------------------------------------------------------------------------------

struct SiteEnv {
    world_mgr: Box<[u32; 0x80 / 4]>,
    tiles: Box<[u8; 4 * 4 * TILE_STRIDE]>,
    saved_world_mgr: u32,
    saved_hab_mgr: u32,
    saved_rng: u32,
    saved_attr_flag: u32,
    saved_show_default: u32,
    d_num_sites: GenericDetour<unsafe extern "stdcall" fn() -> i32>,
    d_need_index: GenericDetour<unsafe extern "cdecl" fn(*const i8) -> i8>,
    d_pick_hab: GenericDetour<unsafe extern "cdecl" fn(*const u32, u32, *const i32) -> *const i32>,
    d_pick_attr: GenericDetour<unsafe extern "cdecl" fn(*const u32, *const c_void) -> *const u32>,
}

impl SiteEnv {
    fn new() -> Self {
        let mut tiles = Box::new([0u8; 4 * 4 * TILE_STRIDE]);
        for y in 0..4usize {
            for x in 0..4usize {
                let addr = tiles.as_mut_ptr() as u32 + ((y * 4 + x) * TILE_STRIDE) as u32;
                save_to_memory(addr + 0x34, x as i32);
                save_to_memory(addr + 0x38, y as i32);
                save_to_memory(addr + 0x3c, 2i32);
            }
        }
        let mut world_mgr = Box::new([0u32; 0x80 / 4]);
        let wm_addr = world_mgr.as_mut_ptr() as u32;
        save_to_memory(wm_addr + MAP_OFFSET_IN_WORLDMGR + MAP_WIDTH, 4u32);
        save_to_memory(wm_addr + MAP_OFFSET_IN_WORLDMGR + MAP_HEIGHT, 4u32);
        save_to_memory(wm_addr + MAP_OFFSET_IN_WORLDMGR + MAP_TILES, tiles.as_ptr() as u32);

        let b = base();
        let saved_world_mgr = get_from_memory::<u32>(b + RVA_GLOBAL_ZTWORLDMGR);
        let saved_hab_mgr = get_from_memory::<u32>(b + RVA_GLOBAL_ZTHABITATMGR);
        let saved_rng = get_from_memory::<u32>(b + RVA_MSVC_RNG_SEED);
        let saved_attr_flag = get_from_memory::<u32>(b + RVA_ATTRACTIVE_ATTRACTION_FLAG);
        let saved_show_default = get_from_memory::<u32>(b + RVA_SHOW_DEFAULT);

        save_to_memory(b + RVA_GLOBAL_ZTWORLDMGR, wm_addr);
        save_to_memory(b + RVA_GLOBAL_ZTHABITATMGR, 0x0000_1234u32);
        save_to_memory(b + RVA_SHOW_DEFAULT, 0x3f80_0000u32);

        *ztguest_overrides::GET_NONSEEN_HABITATS.lock().unwrap() = Some(hook_get_nonseen_habitats);
        *ztguest_overrides::GET_NONSEEN_ATTRACTIONS.lock().unwrap() = Some(hook_get_nonseen_attractions);
        *ztguest_overrides::GET_NUM_NONSEEN_GAWK_SCENERY.lock().unwrap() = Some(hook_get_num_nonseen_gawk_scenery);
        *ztguest_overrides::PICK_GAWK_SCENERY.lock().unwrap() = Some(hook_pick_gawk_scenery);
        *ztguest_overrides::CHECK_LEAVE_ZOO.lock().unwrap() = Some(hook_check_leave_zoo);
        *zthabitat_intercept::GET_RANDOM_VIEWING_AREA.lock().unwrap() = Some(hook_get_random_va);
        *ztscenery_intercept::GET_GAWK_TILE.lock().unwrap() = Some(hook_get_gawk_tile);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(hook_get_path_to_tile);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(hook_go_to_dest);
        *bfunit_intercept::STOP.lock().unwrap() = Some(hook_stop);

        let d_num_sites = unsafe {
            let d = GenericDetour::new(ZTWORLDMGR_GET_NUM_SITES.original(), stub_get_num_sites).unwrap();
            d.enable().unwrap();
            d
        };
        let d_need_index = unsafe {
            let d = GenericDetour::new(ZTWORLDMGR_GET_NEED_INDEX.original(), stub_get_need_index).unwrap();
            d.enable().unwrap();
            d
        };
        let d_pick_hab = unsafe {
            let d = GenericDetour::new(PICK_ATTRACTIVE_HABITAT.original(), stub_pick_attractive_habitat).unwrap();
            d.enable().unwrap();
            d
        };
        let d_pick_attr = unsafe {
            let d = GenericDetour::new(PICK_ATTRACTIVE_ATTRACTION.original(), stub_pick_attractive_attraction).unwrap();
            d.enable().unwrap();
            d
        };

        Self {
            world_mgr,
            tiles,
            saved_world_mgr,
            saved_hab_mgr,
            saved_rng,
            saved_attr_flag,
            saved_show_default,
            d_num_sites,
            d_need_index,
            d_pick_hab,
            d_pick_attr,
        }
    }

    fn tile_addr(&self, x: usize, y: usize) -> u32 {
        self.tiles.as_ptr() as u32 + ((y * 4 + x) * TILE_STRIDE) as u32
    }
}

impl Drop for SiteEnv {
    fn drop(&mut self) {
        let _ = (&self.world_mgr, &self.tiles);
        let _ = unsafe { self.d_pick_attr.disable() };
        let _ = unsafe { self.d_pick_hab.disable() };
        let _ = unsafe { self.d_need_index.disable() };
        let _ = unsafe { self.d_num_sites.disable() };
        *ztguest_overrides::GET_NONSEEN_HABITATS.lock().unwrap() = None;
        *ztguest_overrides::GET_NONSEEN_ATTRACTIONS.lock().unwrap() = None;
        *ztguest_overrides::GET_NUM_NONSEEN_GAWK_SCENERY.lock().unwrap() = None;
        *ztguest_overrides::PICK_GAWK_SCENERY.lock().unwrap() = None;
        *ztguest_overrides::CHECK_LEAVE_ZOO.lock().unwrap() = None;
        *zthabitat_intercept::GET_RANDOM_VIEWING_AREA.lock().unwrap() = None;
        *ztscenery_intercept::GET_GAWK_TILE.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        *bfunit_intercept::STOP.lock().unwrap() = None;
        let b = base();
        save_to_memory(b + RVA_GLOBAL_ZTWORLDMGR, self.saved_world_mgr);
        save_to_memory(b + RVA_GLOBAL_ZTHABITATMGR, self.saved_hab_mgr);
        save_to_memory(b + RVA_MSVC_RNG_SEED, self.saved_rng);
        save_to_memory(b + RVA_ATTRACTIVE_ATTRACTION_FLAG, self.saved_attr_flag);
        save_to_memory(b + RVA_SHOW_DEFAULT, self.saved_show_default);
    }
}

struct GuestFixture {
    goal_vtable: Box<[u32; GOAL_VTABLE_SLOTS]>,
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    guest_vtable: Box<[u32; GUEST_VTABLE_SLOTS]>,
    goal: Box<[u32; SITE_GOAL_SIZE as usize / 4]>,
    entity_type: Box<[u32; 8]>,
    guest: Box<[u32; 0x350 / 4]>,
}

impl GuestFixture {
    fn new() -> Self {
        let mut goal_vtable = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vtable[0x2c / 4] = stub_goal_reset as *const () as u32;
        goal_vtable[0x4c / 4] = stub_goal_set_goal_tile as *const () as u32;
        goal_vtable[0x60 / 4] = stub_goal_clear_target as *const () as u32;
        goal_vtable[0x6c / 4] = stub_goal_get_goal_tile as *const () as u32;

        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as u32;

        let mut guest_vtable = Box::new([0u32; GUEST_VTABLE_SLOTS]);
        guest_vtable[0x1a4 / 4] = stub_guest_set_target_pos_1a4 as *const () as u32;
        guest_vtable[0x248 / 4] = stub_guest_get_tile_info_248 as *const () as u32;
        guest_vtable[0x2d8 / 4] = stub_guest_set_goal_tile_2d8 as *const () as u32;
        guest_vtable[0x2e4 / 4] = stub_guest_set_building_tile_2e4 as *const () as u32;

        let mut entity_type = Box::new([0u32; 8]);
        entity_type[0] = type_vtable.as_ptr() as u32;

        let mut guest = Box::new([0u32; 0x350 / 4]);
        guest[0] = guest_vtable.as_ptr() as u32;
        let u_addr = guest.as_mut_ptr() as u32;
        save_to_memory(u_addr + ENTITY_POS_114, 96i32);
        save_to_memory(u_addr + ENTITY_POS_114 + 4, 96i32);
        save_to_memory(u_addr + ENTITY_POS_114 + 8, 32i32);
        save_to_memory(u_addr + ENTITY_TYPE_128, entity_type.as_ptr() as u32);
        save_to_memory(u_addr + GUEST_FAV_SPECIES_31C, 0x1234u32);

        let mut goal = Box::new([0u32; SITE_GOAL_SIZE as usize / 4]);
        goal[0] = goal_vtable.as_ptr() as u32;
        let g_addr = goal.as_mut_ptr() as u32;
        save_to_memory(g_addr + goal_offsets::UNIT, u_addr);
        save_to_memory(g_addr + goal_offsets::COG_GOAL, u_addr + 0x15c);
        save_to_memory(g_addr + goal_offsets::GUEST, u_addr);

        Self {
            goal_vtable,
            type_vtable,
            guest_vtable,
            goal,
            entity_type,
            guest,
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal.as_ptr() as u32
    }

    fn guest_addr(&self) -> u32 {
        self.guest.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.entity_type.as_ptr() as u32
    }
}

pub fn run_ztgoalsite_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 5 {
        failures.push(format!("expected 5 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test("ZTGOALSITE_DETOURS_ENABLED", failures, failure_log)
}

pub fn run_ztgoalsite_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let guest_tag = base() + RVA_TAG_ZTGUEST;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    // 1) Lifecycle: construct / getType / destruct (flags 0 and 1)
    for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
        let fx = GuestFixture::new();
        {
            let mut g = reset_fake();
            if matches_tag {
                g.cast_pairs.push((fx.type_addr(), guest_tag));
            }
        }
        let unit_arg = if use_unit { fx.guest_addr() } else { 0 };
        let mut real_buf = Box::new([0xaa55_aa55u32; SITE_GOAL_SIZE as usize / 4]);
        let mut port_buf = Box::new([0xaa55_aa55u32; SITE_GOAL_SIZE as usize / 4]);
        let r_addr = real_buf.as_mut_ptr() as u32;
        let p_addr = port_buf.as_mut_ptr() as u32;

        let r_ret = live_support::real_construct(r_addr, unit_arg, SITE_GOAL_TYPE);
        let p_ret = SiteGoal::construct(p_addr, unit_arg, SITE_GOAL_TYPE);
        let r_ty = live_support::real_get_type(r_addr);
        let p_ty = SiteGoal(p_addr).get_type();
        if goal_words(r_addr) != goal_words(p_addr) || get_from_memory::<u32>(p_addr) != base() + SITE_VTABLE_RVA {
            failures.push(format!("ctor::{case} bytes mismatch"));
        }
        let r_d0 = live_support::real_destruct(r_addr, 0);
        let p_d0 = SiteGoal::destruct(p_addr, 0);
        if r_ret != r_addr
            || p_ret != p_addr
            || r_ty != p_ty
            || p_ty != SITE_GOAL_TYPE
            || r_d0 != r_addr
            || p_d0 != p_addr
            || get_from_memory::<u32>(r_addr) != bfgoal_vtable
            || get_from_memory::<u32>(p_addr) != bfgoal_vtable
        {
            failures.push(format!("lifecycle::{case} mismatch"));
        }
    }
    {
        let r_mem = unsafe { OPERATOR_NEW.original()(SITE_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(SITE_GOAL_SIZE) } as u32;
        drop(reset_fake());
        live_support::real_construct(r_mem, 0, SITE_GOAL_TYPE);
        SiteGoal::construct(p_mem, 0, SITE_GOAL_TYPE);
        if live_support::real_destruct(r_mem, 1) != r_mem || SiteGoal::destruct(p_mem, 1) != p_mem {
            failures.push("dtor(1) return mismatch".to_string());
        }
    }

    let env = SiteEnv::new();

    // 2) decide: has goal_tile, visited >= num_sites, visited < num_sites (calls setSiteGoal)
    for (case, has_tile, num_sites, visited) in [
        ("has_tile", true, 5, 0u16),
        ("all_visited", false, 3, 3u16),
        ("zero_sites", false, 0, 0u16),
        ("needs_site", false, 4, 1u16),
    ] {
        let r = GuestFixture::new();
        let p = GuestFixture::new();
        for addr in [r.guest_addr(), p.guest_addr()] {
            save_to_memory(addr + GUEST_VISITED_BEGIN_260, 0x1000u32);
            save_to_memory(addr + GUEST_VISITED_END_264, 0x1018u32);
            save_to_memory(addr + GUEST_NUM_VISITED_SITES_334, visited);
        }
        let setup = |guest_addr: u32| {
            let mut g = reset_fake();
            g.goal_tile = if has_tile { env.tile_addr(1, 1) } else { 0 };
            g.num_sites = num_sites;
            g.active_guest = guest_addr;
        };

        setup(r.guest_addr());
        live_support::real_decide(r.goal_addr());
        let r_calls = take_calls();

        setup(p.guest_addr());
        SiteGoal(p.goal_addr()).decide();
        let p_calls = take_calls();

        let r_state = (
            get_from_memory::<u32>(r.guest_addr() + GUEST_VISITED_END_264),
            get_from_memory::<u16>(r.guest_addr() + GUEST_NUM_VISITED_SITES_334),
        );
        let p_state = (
            get_from_memory::<u32>(p.guest_addr() + GUEST_VISITED_END_264),
            get_from_memory::<u16>(p.guest_addr() + GUEST_NUM_VISITED_SITES_334),
        );
        if r_calls != p_calls || r_state != p_state {
            failures.push(format!(
                "decide::{case} mismatch: state {r_state:?} vs {p_state:?}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 3) setSiteGoal: early guards (goal_id 0x68..=0x6a, busy flag 0x33f, empty total)
    for (case, goal_id, busy) in [
        ("in_building_enter", 0x68, 0u8),
        ("in_building_exit", 0x69, 0u8),
        ("in_building_do", 0x6a, 0u8),
        ("busy_33f", 0x64, 1u8),
        ("empty_sites", 0x64, 0u8),
    ] {
        let r = GuestFixture::new();
        let p = GuestFixture::new();
        for addr in [r.guest_addr(), p.guest_addr()] {
            save_to_memory(addr + UNIT_COG_GOAL_ID_170, goal_id);
            save_to_memory(addr + GUEST_LEAVING_OR_BUSY_33F, busy);
        }
        {
            let mut g = reset_fake();
            g.active_guest = r.guest_addr();
        }
        let r_ok = live_support::real_set_site_goal(r.goal_addr());
        let r_calls = take_calls();

        {
            let mut g = reset_fake();
            g.active_guest = p.guest_addr();
        }
        let p_ok = SiteGoal(p.goal_addr()).set_site_goal();
        let p_calls = take_calls();

        if r_ok != p_ok || r_ok || r_calls != p_calls {
            failures.push(format!(
                "setSiteGoal::{case} mismatch: ok {r_ok} vs {p_ok}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 4) setSiteGoal: habitat branch (passable+path+dest ok, not passable, path fail, dest fail)
    let hab_name = b"LionDen\0";
    let mut hab = Box::new([0u32; 0x160 / 4]);
    let hab_addr = hab.as_mut_ptr() as u32;
    save_to_memory(hab_addr + 0x154, hab_name.as_ptr() as u32);
    save_to_memory(hab_addr + 0x158, hab_name.as_ptr() as u32 + (hab_name.len() as u32 - 1));
    let va_tiles = Box::new([env.tile_addr(1, 2), env.tile_addr(2, 1)]);
    let mut va = Box::new([0u32; 0x50 / 4]);
    let va_addr = va.as_mut_ptr() as u32;
    save_to_memory(va_addr + 0x40, va_tiles.as_ptr() as u32);
    save_to_memory(va_addr + 0x44, va_tiles.as_ptr() as u32 + 8);
    let mut tile_info = Box::new([0u8; 0x40]);
    let tile_info_addr = tile_info.as_mut_ptr() as u32;

    for (case, passable, path_ok, dest_ok) in [
        ("hab_ok", 1u8, true, true),
        ("hab_blocked", 0u8, true, true),
        ("hab_path_fail", 1u8, false, true),
        ("hab_dest_fail", 1u8, true, false),
    ] {
        save_to_memory(tile_info_addr + 0x2c, passable);
        let r = GuestFixture::new();
        let p = GuestFixture::new();
        let setup = |guest_addr: u32| {
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x1234_5678u32);
            let mut g = reset_fake();
            g.nonseen_habs = vec![hab_addr];
            g.picked_hab = hab_addr;
            g.picked_va = va_addr;
            g.tile_info_ptr = tile_info_addr;
            g.get_path_result = path_ok;
            g.go_to_dest_result = dest_ok;
            g.active_guest = guest_addr;
            g.active_hab = hab_addr;
        };

        setup(r.guest_addr());
        let r_ok = live_support::real_set_site_goal(r.goal_addr());
        let r_calls = take_calls();
        let r_rng = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);

        setup(p.guest_addr());
        let p_ok = SiteGoal(p.goal_addr()).set_site_goal();
        let p_calls = take_calls();
        let p_rng = get_from_memory::<u32>(base() + RVA_MSVC_RNG_SEED);

        if r_ok != p_ok || r_calls != p_calls || r_rng != p_rng {
            failures.push(format!(
                "setSiteGoal::{case} mismatch: ok {r_ok} vs {p_ok}, rng {r_rng:#x} vs {p_rng:#x}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    // 5) setSiteGoal: attraction branch (DAT_0063b088 == 0 vs != 0, valid need vs -1, negative z)
    let bldg_name = b"Carousel\0";
    let mut bldg = Box::new([0u32; 0x130 / 4]);
    let bldg_addr = bldg.as_mut_ptr() as u32;
    save_to_memory(bldg_addr + ENTITY_NAME_108, bldg_name.as_ptr() as u32);
    save_to_memory(bldg_addr + ENTITY_NAME_108 + 4, bldg_name.as_ptr() as u32 + (bldg_name.len() as u32 - 1));
    save_to_memory(bldg_addr + ENTITY_POS_114, 150i32); // 150 % 64 = 22
    save_to_memory(bldg_addr + ENTITY_POS_114 + 4, 200i32); // 200 % 64 = 8
    save_to_memory(bldg_addr + ENTITY_POS_114 + 8, -5i32); // (-5 % 16) + 16 = 11

    for (case, attr_flag, need_idx) in [("attr_list_walk", 0u32, 4i8), ("attr_pick_fn", 1u32, -1i8)] {
        save_to_memory(base() + RVA_ATTRACTIVE_ATTRACTION_FLAG, attr_flag);
        let r = GuestFixture::new();
        let p = GuestFixture::new();
        save_to_memory(r.guest_addr() + UNIT_NEED_INDEX_24E, 99u8);
        save_to_memory(p.guest_addr() + UNIT_NEED_INDEX_24E, 99u8);

        let setup = |guest_addr: u32| {
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x0000_0001u32);
            let mut g = reset_fake();
            g.nonseen_attrs = vec![bldg_addr, bldg_addr];
            g.picked_attr = bldg_addr;
            g.need_index_result = need_idx;
            g.active_guest = guest_addr;
        };

        setup(r.guest_addr());
        let r_ok = live_support::real_set_site_goal(r.goal_addr());
        let r_calls = take_calls();

        setup(p.guest_addr());
        let p_ok = SiteGoal(p.goal_addr()).set_site_goal();
        let p_calls = take_calls();

        let snap = |g_addr: u32| {
            (
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214),
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214 + 4),
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214 + 8),
                get_from_memory::<u8>(g_addr + UNIT_NEED_INDEX_24E),
                get_from_memory::<u32>(g_addr + UNIT_SPEED_230),
            )
        };
        if r_ok != p_ok || !p_ok || snap(r.guest_addr()) != snap(p.guest_addr()) || r_calls != p_calls {
            failures.push(format!(
                "setSiteGoal::{case} mismatch: ok {r_ok} vs {p_ok}, snap {:?} vs {:?}, calls {r_calls:?} vs {p_calls:?}",
                snap(r.guest_addr()),
                snap(p.guest_addr())
            ));
        }
    }

    // 6) setSiteGoal: scenery branch
    let scen_name = b"Fountain\0";
    let mut scen = Box::new([0u32; 0x130 / 4]);
    let scen_addr = scen.as_mut_ptr() as u32;
    save_to_memory(scen_addr + ENTITY_NAME_108, scen_name.as_ptr() as u32);
    save_to_memory(scen_addr + ENTITY_NAME_108 + 4, scen_name.as_ptr() as u32 + (scen_name.len() as u32 - 1));
    save_to_memory(scen_addr + ENTITY_POS_114, 140i32); // 140 % 64 = 12
    save_to_memory(scen_addr + ENTITY_POS_114 + 4, 80i32); // 80 % 64 = 16
    save_to_memory(scen_addr + ENTITY_POS_114 + 8, 20i32); // 20 % 16 = 4

    {
        let r = GuestFixture::new();
        let p = GuestFixture::new();
        let gawk_tile = env.tile_addr(2, 2);

        let setup = |guest_addr: u32| {
            save_to_memory(base() + RVA_MSVC_RNG_SEED, 0x0000_0001u32);
            let mut g = reset_fake();
            g.num_scenery = 1;
            g.picked_scenery = scen_addr;
            g.gawk_tile = gawk_tile;
            g.get_path_result = true;
            g.go_to_dest_result = true;
            g.active_guest = guest_addr;
            g.active_scenery = scen_addr;
        };

        setup(r.guest_addr());
        let r_ok = live_support::real_set_site_goal(r.goal_addr());
        let r_calls = take_calls();

        setup(p.guest_addr());
        let p_ok = SiteGoal(p.goal_addr()).set_site_goal();
        let p_calls = take_calls();

        let snap = |g_addr: u32| {
            (
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214),
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214 + 4),
                get_from_memory::<i32>(g_addr + UNIT_BUILDING_SUB_POS_214 + 8),
            )
        };
        if r_ok != p_ok || !p_ok || snap(r.guest_addr()) != snap(p.guest_addr()) || r_calls != p_calls {
            failures.push(format!(
                "setSiteGoal::scenery mismatch: ok {r_ok} vs {p_ok}, snap {:?} vs {:?}, calls {r_calls:?} vs {p_calls:?}",
                snap(r.guest_addr()),
                snap(p.guest_addr())
            ));
        }
    }

    finish_test("ZTGOALSITE_LIVE", failures, failure_log)
}
