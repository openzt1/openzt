//! Live reimplementation-comparison tests for `ztgoalscenery.rs` (`ZTGoalScenery`, `ZTGoalSceneryDo`).
//!
//! Each test runs the real vanilla body (`live_support::real_*`) and the Rust port (`SceneryGoal::*`) against
//! identical standalone fixtures with recording vtables and temporary stubs, comparing return values, call logs,
//! and memory state.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::ztguest::GET_GAWK_OBJECT_STRING as ZTGUEST_GET_GAWK_OBJECT_STRING;
use retour::GenericDetour;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::{self, VanillaString},
    ztgoalscenery::{goal_offsets, live_support, SceneryGoal, SceneryGoalClass, SCENERY_GOAL_SIZE},
    ztguest::live_support::intercept as ztguest_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_TAG_ZTSCENERYTYPE: u32 = 0x0023_8670;
const RVA_TAG_ZTUNIT: u32 = 0x0023_86b0;
const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
const RVA_SHOW_DEFAULT: u32 = 0x0023_93ec;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x60 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_POS: u32 = 0x114;
const ENTITY_TYPE: u32 = 0x128;
const TILE_GRID_POS: u32 = 0x34;
const TILE_STRIDE: usize = 0x8c;
const MAP_OFFSET_IN_WORLDMGR: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const UNIT_FIELD_230: u32 = 0x230;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: SceneryGoal) -> Vec<u32> {
    (0..SCENERY_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

// ---- Shared recording state -----------------------------------------------------------------------------------------

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    reached_target: bool,
    scenery_ptr: u32,
    scenery_tile_ptr: u32,
    gawk_string: String,
    set_bs_result: bool,
    scenery_thought_id: u32,
    guest_cast_tags: Vec<u32>,
    scenery_cast_tags: Vec<u32>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    reached_target: false,
    scenery_ptr: 0,
    scenery_tile_ptr: 0,
    gawk_string: String::new(),
    set_bs_result: false,
    scenery_thought_id: 0,
    guest_cast_tags: Vec::new(),
    scenery_cast_tags: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    *g = FakeState::default();
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

// ---- Recording fake vtable slots ------------------------------------------------------------------------------------

unsafe extern "thiscall" fn fake_goal_reset(_this: u32, goal_id: i32, target_id: i32, tile: u32) {
    FAKE.lock().unwrap().calls.push(format!("goal.reset({goal_id:#x}, {target_id}, {tile:#x})"));
}

unsafe extern "thiscall" fn fake_goal_set_done(_this: u32, done: bool) {
    FAKE.lock().unwrap().calls.push(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn fake_goal_reached_target(_this: u32) -> u32 {
    u32::from(FAKE.lock().unwrap().reached_target)
}

unsafe extern "thiscall" fn fake_guest_type_is_cast_class(_this: u32, tag_ptr: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let matched = g.guest_cast_tags.contains(&tag_ptr);
    if tag_ptr == base() + RVA_TAG_ZTUNIT {
        g.calls.push(format!("guestType.isCastClass(ZTUnit)={matched}"));
    }
    u32::from(matched)
}

unsafe extern "thiscall" fn fake_scenery_type_is_cast_class(_this: u32, tag_ptr: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.scenery_cast_tags.contains(&tag_ptr))
}

unsafe extern "thiscall" fn fake_scenery_type_get_thought(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let id = g.scenery_thought_id;
    g.calls.push(format!("sceneryType.getThought()={id}"));
    id
}

fn make_goal_vtable() -> Box<[u32; GOAL_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
    vt[0x2c / 4] = fake_goal_reset as *const () as u32;
    vt[0x48 / 4] = fake_goal_set_done as *const () as u32;
    vt[0x84 / 4] = fake_goal_reached_target as *const () as u32;
    vt
}

fn make_guest_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_guest_type_is_cast_class as *const () as u32;
    vt
}

fn make_scenery_type_vtable() -> Box<[u32; TYPE_VTABLE_SLOTS]> {
    let mut vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
    vt[0x1c / 4] = fake_scenery_type_is_cast_class as *const () as u32;
    vt[0x54 / 4] = fake_scenery_type_get_thought as *const () as u32;
    vt
}

// ---- Intercepts & temporary stubs -----------------------------------------------------------------------------------

fn intercept_get_scenery(_guest: u32) -> Option<u32> {
    let mut g = FAKE.lock().unwrap();
    let ptr = g.scenery_ptr;
    g.calls.push(format!("guest.getScenery()={ptr:#x}"));
    Some(ptr)
}

fn intercept_add_visited_site(_guest: u32, x: u32, y: u32, z: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("guest.addVisitedSite({x}, {y}, {z})"));
    true
}

fn intercept_f_guest_thought(_guest: u32, thought_id: u32, a: u32, b: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("guest.fGuestThought({thought_id}, {a:#x}, {b:#x})"));
    true
}

unsafe extern "thiscall" fn stub_get_gawk_object_string(_guest: *const u32, out_str: *const u32) -> *const u32 {
    let text = {
        let mut g = FAKE.lock().unwrap();
        let text = g.gawk_string.clone();
        g.calls.push(format!("guest.getGawkObjectString()={text:?}"));
        text
    };
    let s = VanillaString::new(&text);
    let words = s.release();
    save_to_memory(out_str as u32, words[0]);
    save_to_memory(out_str as u32 + 4, words[1]);
    save_to_memory(out_str as u32 + 8, words[2]);
    out_str
}

fn override_set_bs(_entity: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    let name = String::from_utf8_lossy(&vanilla_string::range_bytes(begin, end)).into_owned();
    let mut g = FAKE.lock().unwrap();
    let res = g.set_bs_result;
    g.calls.push(format!("entity.setBS({name:?}, {call_flag}, {force}, {clear_mode})={res}"));
    Some(res)
}

struct StubGuard {
    _get_gawk: GenericDetour<unsafe extern "thiscall" fn(*const u32, *const u32) -> *const u32>,
}

impl StubGuard {
    fn install() -> Self {
        *ztguest_intercept::GET_SCENERY.lock().unwrap() = Some(intercept_get_scenery);
        *ztguest_intercept::ADD_VISITED_SITE.lock().unwrap() = Some(intercept_add_visited_site);
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(intercept_f_guest_thought);
        *set_bs_override::HOOK.lock().unwrap() = Some(override_set_bs);
        unsafe {
            let get_gawk = GenericDetour::new(ZTGUEST_GET_GAWK_OBJECT_STRING.original(), stub_get_gawk_object_string).unwrap();
            get_gawk.enable().unwrap();
            Self { _get_gawk: get_gawk }
        }
    }
}

impl Drop for StubGuard {
    fn drop(&mut self) {
        *ztguest_intercept::GET_SCENERY.lock().unwrap() = None;
        *ztguest_intercept::ADD_VISITED_SITE.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

struct WorldGuard {
    saved_world: u32,
    _world: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    _tiles: Vec<u32>,
}

impl WorldGuard {
    fn new() -> Self {
        let mut tiles = vec![0u32; 4 * 4 * (TILE_STRIDE / 4)];
        let tile_1_2 = tiles.as_mut_ptr() as u32 + ((2 * 4 + 1) * TILE_STRIDE) as u32;
        save_to_memory(tile_1_2 + TILE_GRID_POS, 12u32);
        save_to_memory(tile_1_2 + TILE_GRID_POS + 4, 34u32);
        save_to_memory(tile_1_2 + TILE_GRID_POS + 8, 5u32);

        let mut world = Box::new([0u32; vanilla::ZT_WORLD_MGR / 4]);
        let world_addr = world.as_mut_ptr() as u32;
        let map_addr = world_addr + MAP_OFFSET_IN_WORLDMGR;
        save_to_memory(map_addr + MAP_WIDTH, 4i32);
        save_to_memory(map_addr + MAP_HEIGHT, 4i32);
        save_to_memory(map_addr + MAP_TILES, tiles.as_ptr() as u32);

        let saved_world: u32 = get_from_memory(base() + RVA_GLOBAL_ZTWORLDMGR);
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world_addr);
        Self { saved_world, _world: world, _tiles: tiles }
    }
}

impl Drop for WorldGuard {
    fn drop(&mut self) {
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, self.saved_world);
    }
}

// ---- Fixture --------------------------------------------------------------------------------------------------------

struct Fixture {
    goal: SceneryGoal,
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    guest: Box<[u32; vanilla::ZT_GUEST / 4]>,
    _guest_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    _guest_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    scenery: Box<[u32; 0x160 / 4]>,
    _scenery_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    _scenery_type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    tile: Box<[u32; 0x90 / 4]>,
    bs_buf: Vec<u8>,
}

impl Fixture {
    fn new(class: SceneryGoalClass) -> Self {
        let goal_vt = make_goal_vtable();
        let guest_type_vt = make_guest_type_vtable();
        let scenery_type_vt = make_scenery_type_vtable();

        let mut guest_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        save_to_memory(guest_type.as_mut_ptr() as u32, guest_type_vt.as_ptr() as u32);

        let mut guest = Box::new([0u32; vanilla::ZT_GUEST / 4]);
        let guest_addr = guest.as_mut_ptr() as u32;
        save_to_memory(guest_addr + ENTITY_TYPE, guest_type.as_ptr() as u32);
        save_to_memory(guest_addr + UNIT_FIELD_230, 0xDEAD_BEEFu32);

        let mut scenery_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        save_to_memory(scenery_type.as_mut_ptr() as u32, scenery_type_vt.as_ptr() as u32);

        let mut scenery = Box::new([0u32; 0x160 / 4]);
        let scenery_addr = scenery.as_mut_ptr() as u32;
        save_to_memory(scenery_addr + ENTITY_TYPE, scenery_type.as_ptr() as u32);
        save_to_memory(scenery_addr + ENTITY_POS, 64 + 32i32);
        save_to_memory(scenery_addr + ENTITY_POS + 4, 128 + 32i32);

        let mut tile = Box::new([0u32; 0x90 / 4]);
        let tile_addr = tile.as_mut_ptr() as u32;
        save_to_memory(tile_addr + TILE_GRID_POS, 12u32);
        save_to_memory(tile_addr + TILE_GRID_POS + 4, 34u32);
        save_to_memory(tile_addr + TILE_GRID_POS + 8, 5u32);

        let goal = live_support::allocate_raw();
        save_to_memory(goal.0, goal_vt.as_ptr() as u32);
        save_to_memory(goal.0 + goal_offsets::UNIT, guest_addr);
        save_to_memory(goal.0 + goal_offsets::COG_GOAL, guest_addr + 0x15c);
        save_to_memory(goal.0 + goal_offsets::ID, class.goal_type());
        save_to_memory(goal.0 + goal_offsets::GUEST, guest_addr);

        Self {
            goal,
            _goal_vt: goal_vt,
            guest,
            _guest_type: guest_type,
            _guest_type_vt: guest_type_vt,
            scenery,
            _scenery_type: scenery_type,
            _scenery_type_vt: scenery_type_vt,
            tile,
            bs_buf: Vec::new(),
        }
    }

    fn guest_addr(&self) -> u32 {
        self.guest.as_ptr() as u32
    }

    fn scenery_addr(&self) -> u32 {
        self.scenery.as_ptr() as u32
    }

    fn tile_addr(&self) -> u32 {
        self.tile.as_ptr() as u32
    }

    fn set_guest_bs(&mut self, name: &[u8]) {
        self.bs_buf = name.to_vec();
        let begin = if self.bs_buf.is_empty() { 0 } else { self.bs_buf.as_ptr() as u32 };
        let end = begin + self.bs_buf.len() as u32;
        save_to_memory(self.guest_addr() + ENTITY_BS_NAME, begin);
        save_to_memory(self.guest_addr() + ENTITY_BS_NAME + 4, end);
        save_to_memory(self.guest_addr() + ENTITY_BS_NAME + 8, end);
    }

    fn field_230(&self) -> u32 {
        get_from_memory(self.guest_addr() + UNIT_FIELD_230)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        live_support::free_raw(self.goal);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalscenery_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALSCENERY_DETOURS_ENABLED";
    let status = live_support::detour_status();
    let mut failures = Vec::new();
    if status.len() != 11 {
        failures.push(format!("expected 11 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("{name} is not enabled"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalscenery_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALSCENERY_LIFECYCLE_LIVE";
    let mut failures = Vec::new();

    let guest_type_vt = make_guest_type_vtable();
    let mut guest_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
    save_to_memory(guest_type.as_mut_ptr() as u32, guest_type_vt.as_ptr() as u32);
    let mut unit = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr + ENTITY_TYPE, guest_type.as_ptr() as u32);

    let guest_tag = base() + RVA_TAG_ZTGUEST;

    for class in SceneryGoalClass::ALL {
        for (label, unit_arg, tags) in [
            ("null_unit", 0u32, vec![]),
            ("non_guest", unit_addr, vec![]),
            ("guest", unit_addr, vec![guest_tag]),
        ] {
            reset_fake().guest_cast_tags = tags;
            let real = live_support::build_real(class, unit_arg, 77);
            let port = live_support::build_port(class, unit_arg, 77);

            if goal_words(real) != goal_words(port) {
                failures.push(format!("{class:?} ctor {label}: real={:x?} port={:x?}", goal_words(real), goal_words(port)));
            }
            let rt = live_support::real_get_type(class, real);
            let pt = class.goal_type();
            if rt != pt {
                failures.push(format!("{class:?} getType: real={rt} port={pt}"));
            }

            let rr = live_support::real_destruct(class, real, 0);
            let pr = live_support::hooked_destruct(class, port, 0);
            if rr != real.0 || pr != port.0 {
                failures.push(format!("{class:?} dtor(0) ret mismatch"));
            }
            let expected_vt = base() + BFGOAL_VTABLE_RVA;
            if get_from_memory::<u32>(real.0) != expected_vt || get_from_memory::<u32>(port.0) != expected_vt {
                failures.push(format!("{class:?} dtor(0) vtable mismatch"));
            }

            let _ = live_support::real_destruct(class, real, 1);
            let _ = live_support::hooked_destruct(class, port, 1);
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalscenery_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALSCENERY_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let _world = WorldGuard::new();
    let expected_default: u32 = get_from_memory(base() + RVA_SHOW_DEFAULT);
    let unit_tag = base() + RVA_TAG_ZTUNIT;

    for (label, reached, has_scenery) in [
        ("not_reached", false, true),
        ("reached_no_scenery", true, false),
        ("reached_with_scenery", true, true),
    ] {
        let r = Fixture::new(SceneryGoalClass::Scenery);
        let p = Fixture::new(SceneryGoalClass::Scenery);

        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.scenery_ptr = if has_scenery { r.scenery_addr() } else { 0 };
            g.scenery_tile_ptr = r.tile_addr();
            g.guest_cast_tags = vec![unit_tag];
        }
        live_support::real_scenery_check_done(r.goal);
        let rc = take_calls();

        {
            let mut g = reset_fake();
            g.reached_target = reached;
            g.scenery_ptr = if has_scenery { p.scenery_addr() } else { 0 };
            g.scenery_tile_ptr = p.tile_addr();
            g.guest_cast_tags = vec![unit_tag];
        }
        p.goal.scenery_check_done();
        let pc = take_calls();

        let norm = |calls: Vec<String>, addr: u32| -> Vec<String> {
            let needle = format!("{addr:#x}");
            calls.into_iter().map(|c| c.replace(&needle, "<scenery>")).collect()
        };
        let rc = norm(rc, r.scenery_addr());
        let pc = norm(pc, p.scenery_addr());

        if rc != pc || r.field_230() != p.field_230() {
            failures.push(format!(
                "checkDone({label}): real=({rc:?},{:#x}) port=({pc:?},{:#x})",
                r.field_230(),
                p.field_230()
            ));
        }
        if reached && p.field_230() != expected_default {
            failures.push(format!("checkDone({label}): field_230={:#x} != {expected_default:#x}", p.field_230()));
        }
    }

    // complete -> reset(0x81, 0, 0)
    {
        let r = Fixture::new(SceneryGoalClass::Scenery);
        let p = Fixture::new(SceneryGoalClass::Scenery);
        drop(reset_fake());
        live_support::real_scenery_complete(r.goal);
        let rc = take_calls();
        drop(reset_fake());
        p.goal.scenery_complete();
        let pc = take_calls();
        if rc != pc {
            failures.push(format!("complete: real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

pub(crate) fn run_ztgoalscenerydo_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALSCENERYDO_LIVE";
    let mut failures = Vec::new();
    let _stubs = StubGuard::install();
    let _world = WorldGuard::new();
    let scenery_type_tag = base() + RVA_TAG_ZTSCENERYTYPE;

    // getScenery: null guest vs valid guest
    for (label, null_guest) in [("null_guest", true), ("valid_guest", false)] {
        let r = Fixture::new(SceneryGoalClass::SceneryDo);
        let p = Fixture::new(SceneryGoalClass::SceneryDo);
        if null_guest {
            save_to_memory(r.goal.0 + goal_offsets::GUEST, 0u32);
            save_to_memory(p.goal.0 + goal_offsets::GUEST, 0u32);
        }

        reset_fake().scenery_ptr = 0x1122_3344;
        let rr = live_support::real_do_get_scenery(r.goal);
        let rc = take_calls();

        reset_fake().scenery_ptr = 0x1122_3344;
        let pr = p.goal.do_get_scenery();
        let pc = take_calls();

        if rr != pr || rc != pc {
            failures.push(format!("getScenery({label}): real=({rr:#x},{rc:?}) port=({pr:#x},{pc:?})"));
        }
    }

    // init cases
    let init_cases: &[(&str, bool, &[u8], bool, u32)] = &[
        ("no_scenery", false, b"", false, 0),
        ("already_gawking", true, b"bGawkObject2", false, 0),
        ("set_bs_fails", true, b"bWalk", false, 999),
        ("set_bs_ok_no_thought", true, b"", true, 0),
        ("set_bs_ok_with_thought", true, b"bWalk", true, 0x2710),
    ];
    for &(label, has_scenery, cur_bs, set_bs_ok, thought_id) in init_cases {
        let mut r = Fixture::new(SceneryGoalClass::SceneryDo);
        let mut p = Fixture::new(SceneryGoalClass::SceneryDo);
        r.set_guest_bs(cur_bs);
        p.set_guest_bs(cur_bs);

        let setup = |scenery_addr: u32| {
            let mut g = reset_fake();
            g.scenery_ptr = if has_scenery { scenery_addr } else { 0 };
            g.gawk_string = "bGawkObject0".to_string();
            g.set_bs_result = set_bs_ok;
            g.scenery_thought_id = thought_id;
            g.scenery_cast_tags = vec![scenery_type_tag];
        };

        setup(r.scenery_addr());
        let rr = live_support::real_do_init(r.goal);
        let rc = take_calls();

        setup(p.scenery_addr());
        let pr = p.goal.do_init();
        let pc = take_calls();

        // Normalize scenery pointer in getScenery() log since r and p have different heap addresses.
        let norm = |calls: Vec<String>, addr: u32| -> Vec<String> {
            let needle = format!("{addr:#x}");
            calls.into_iter().map(|c| c.replace(&needle, "<scenery>")).collect()
        };
        let rc = norm(rc, r.scenery_addr());
        let pc = norm(pc, p.scenery_addr());

        if rr != pr || rc != pc {
            failures.push(format!("init({label}): real=({rr},{rc:?}) port=({pr},{pc:?})"));
        }
    }

    // checkDone cases
    for &(label, cur_bs) in &[("empty", &b""[..]), ("other_bs", b"bWalk"), ("gawking", b"bGawkObject1")] {
        let mut r = Fixture::new(SceneryGoalClass::SceneryDo);
        let mut p = Fixture::new(SceneryGoalClass::SceneryDo);
        r.set_guest_bs(cur_bs);
        p.set_guest_bs(cur_bs);

        drop(reset_fake());
        live_support::real_do_check_done(r.goal);
        let rc = take_calls();

        drop(reset_fake());
        p.goal.do_check_done();
        let pc = take_calls();

        if rc != pc {
            failures.push(format!("checkDone({label}): real={rc:?} port={pc:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}
