//! Live reimplementation-comparison tests for `ztgoalhabitat.rs` (`ZTGoalHabitatDuties`, `ZTGoalKeeperHabitat`).
//!
//! Each case runs the real vanilla body (`DETOUR.call`) and the port (`.hooked()`) on the same freshly reset fixture: a
//! fake keeper, three fake habitats, a 4x4 map and recording vtables. The habitat queries are scripted through
//! `intercept::HABITAT_CALL`. The call log and the final memory must match, and cases name calls they must make, so two
//! runs that both do nothing do not pass.

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::{Mutex, MutexGuard};

use openzt_detour::generated::{
    msvc_std_vectorbyte::VECTORBYTE,
    standalone::OPERATOR_NEW,
    ztgoalhabitatduties::{
        CHECK_DONE as DUTIES_CHECK_DONE, COMPLETE as DUTIES_COMPLETE, CONSTRUCTOR as DUTIES_CONSTRUCTOR,
        DECIDE as DUTIES_DECIDE, GET_TYPE as DUTIES_GET_TYPE, INIT as DUTIES_INIT, NEED_CLEAN as DUTIES_NEED_CLEAN,
        NEED_HEAL as DUTIES_NEED_HEAL,
    },
    ztgoalkeeperhabitat::{
        CHECK_DONE as KEEPER_CHECK_DONE, CHECK_HABITAT_GATE as KEEPER_CHECK_HABITAT_GATE, COMPLETE as KEEPER_COMPLETE,
        CONSTRUCTOR as KEEPER_CONSTRUCTOR, DECIDE as KEEPER_DECIDE, GET_NEEDIEST_HABITAT as KEEPER_GET_NEEDIEST_HABITAT,
    },
};
use retour::GenericDetour;

use crate::{
    bfgoal::{goal_slots, BFGOAL_VTABLE_RVA},
    bfunit::live_support::intercept as bfunit_intercept,
    globals::get_module_base,
    reimplementation_tests::{display_message_recorder, harness::finish_test},
    util::{get_from_memory, save_to_memory},
    ztgoalhabitat::{
        goal_offsets, live_support, DUTIES_DESTRUCTOR, DUTIES_GOAL_SIZE, DUTIES_GOAL_TYPE, DUTIES_NEED_FOOD,
        DUTIES_NEED_SHOW, DUTIES_VTABLE_RVA, KEEPER_DESTRUCTOR, KEEPER_HABITAT_GOAL_SIZE, KEEPER_HABITAT_GOAL_TYPE,
        KEEPER_HABITAT_VTABLE_RVA, UI_FORMAT_DOUBLE_ARG,
    },
    zthabitatmgr::intercept as habitat_intercept,
};

const RVA_GLOBAL_ZTWORLDMGR: u32 = 0x0023_8040;
const RVA_GLOBAL_ZTHABITATMGR: u32 = 0x0023_805c;
const RVA_GLOBAL_ZTAIMGR: u32 = 0x0023_8098;
const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;
const RVA_TANK_CLEAN_THRESHOLD: u32 = 0x0023_90a4;

const MAP_W: usize = 4;
const MAP_H: usize = 4;
const TILE_STRIDE: usize = 0x8c;

const HABITATS: usize = 3;
const KEEPER_WORDS: usize = 0x400 / 4;
const HABITAT_WORDS: usize = 0x400 / 4;
const GOAL_WORDS: usize = 0x1c / 4;
const CLOCK: u32 = 5000;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Scripted answers for one fake habitat.
#[derive(Clone, Copy, Default)]
struct HabitatScript {
    addr: u32,
    tank: bool,
    block_service: u32,
    being_serviced: bool,
    needs_service: bool,
    needs_show: bool,
    sickly: i32,
    food: i32,
    hungry_animal: u32,
    dirt_tiles: i32,
    needy: u32,
    outer: u32,
    gate_in: u32,
    gate_out: u32,
    gate_pass: u32,
    enter_blocked: bool,
    random_tile: u32,
}

#[derive(Default)]
struct State {
    calls: Vec<String>,
    habitats: Vec<HabitatScript>,
    tile_habitats: Vec<(u32, u32)>,
    current_habitat: u32,
    role: i32,
    sub_type: i32,
    goal_tile: u32,
    reached_target: bool,
    get_path: Vec<bool>,
    go_to_dest: bool,
    keeper: u32,
    keeper_type: u32,
    animal_type: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap()
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(state().get_or_insert_with(State::default))
}

fn log(call: String) {
    with_state(|s| s.calls.push(call));
}

fn script(habitat: u32) -> Option<HabitatScript> {
    with_state(|s| s.habitats.iter().find(|h| h.addr == habitat).copied())
}

fn habitat_call(entry: &str, args: &[u32]) -> Option<u32> {
    let subject = match entry {
        "mgrGetOutermostTank" | "mgrGetNeedyNestedTank" => *args.get(1)?,
        _ => *args.first()?,
    };
    let h = script(subject)?;
    log(format!("{entry}{args:x?}"));
    Some(match entry {
        "blockService" => h.block_service,
        "getRandomTile" => h.random_tile,
        "getFoodToLeave" => h.food as u32,
        "isBeingServiced" => u32::from(h.being_serviced),
        "getNumSicklyAnimals" => h.sickly as u32,
        "needsShowKeeper" => u32::from(h.needs_show),
        "needsService" => u32::from(h.needs_service),
        "getRandomHungryAnimal" => h.hungry_animal,
        "getNumDirtTiles" => h.dirt_tiles as u32,
        "getNeedyNestedTank" | "mgrGetNeedyNestedTank" => h.needy,
        "mgrGetOutermostTank" => h.outer,
        "checkEnterHabitat" => u32::from(h.enter_blocked),
        _ => 0,
    })
}

fn gate_in(habitat: u32) -> Option<u32> {
    script(habitat).map(|h| h.gate_in)
}

fn gate_out(habitat: u32) -> Option<u32> {
    script(habitat).map(|h| h.gate_out)
}

fn gate_pass(habitat: u32, _unit: u32) -> Option<u32> {
    script(habitat).map(|h| h.gate_pass)
}

fn get_path(unit: u32, tile: u32, flag: bool) -> Option<bool> {
    with_state(|s| {
        if unit != s.keeper {
            return None;
        }
        let result = !s.get_path.is_empty() && s.get_path.remove(0);
        s.calls.push(format!("getPath({tile:#x},{flag})={result}"));
        Some(result)
    })
}

fn go_to_dest(unit: u32, run: bool, force: u32) -> Option<bool> {
    with_state(|s| {
        if unit != s.keeper {
            return None;
        }
        s.calls.push(format!("goToDest({run},{force})={}", s.go_to_dest));
        Some(s.go_to_dest)
    })
}

unsafe extern "thiscall" fn stub_is_cast_class(this: u32, tag: u32) -> u32 {
    with_state(|s| {
        u32::from((this == s.keeper_type && tag == base() + RVA_TAG_ZTKEEPER) || (this == s.animal_type && tag == base() + RVA_TAG_ZTANIMAL))
    })
}

unsafe extern "thiscall" fn stub_is_tank(this: u32) -> u32 {
    u32::from(script(this).is_some_and(|h| h.tank))
}

unsafe extern "thiscall" fn stub_clear_goal(_this: u32) {
    log("unit.clearGoal".into());
}

unsafe extern "thiscall" fn stub_habitat_from_tile(_this: u32, tile: u32) -> u32 {
    with_state(|s| s.tile_habitats.iter().find(|(t, _)| *t == tile).map_or(0, |(_, h)| *h))
}

unsafe extern "thiscall" fn stub_habitat(_this: u32) -> u32 {
    with_state(|s| s.current_habitat)
}

unsafe extern "thiscall" fn stub_role(_this: u32) -> i32 {
    with_state(|s| s.role)
}

unsafe extern "thiscall" fn stub_set_goal_tile(_this: u32, tile: u32, sub_goal: u32) {
    log(format!("unit.setGoalTile({tile:#x},{sub_goal})"));
}

unsafe extern "thiscall" fn stub_no_habitat(_this: u32) {
    log("unit.noHabitatFound".into());
}

unsafe extern "thiscall" fn stub_goal_reset(_this: u32, id: i32, target: i32, tile: u32) {
    log(format!("goal.reset({id:#x},{target},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_reset_sub(_this: u32, id: i32, target: i32, tile: u32) {
    log(format!("goal.resetSub({id:#x},{target},{tile:#x})"));
}

unsafe extern "thiscall" fn stub_goal_sub_type(_this: u32) -> i32 {
    with_state(|s| s.sub_type)
}

unsafe extern "thiscall" fn stub_goal_set_done(_this: u32, done: u8) {
    log(format!("goal.setDone({done})"));
}

unsafe extern "thiscall" fn stub_goal_tile(_this: u32) -> u32 {
    with_state(|s| s.goal_tile)
}

unsafe extern "thiscall" fn stub_goal_clear_target(_this: u32) {
    log("goal.clearTarget".into());
}

unsafe extern "thiscall" fn stub_goal_reached(_this: u32) -> u32 {
    with_state(|s| u32::from(s.reached_target))
}

/// Answers with an empty string on the vanilla pool, which the caller frees.
unsafe extern "cdecl" fn stub_format_double_arg(out: *const std::ffi::c_void, id: u32, first: *const i8, second: *const i8) -> *const std::ffi::c_void {
    let (out, first, second) = (out as *mut u32, first as u32, second as u32);
    log(format!("formatDoubleArg({id:#x},{first:#x},{second:#x})"));
    unsafe {
        VECTORBYTE.original()(out as *const u8, 1 as *const u32);
        let begin = *out;
        if begin != 0 {
            save_to_memory(begin, 0u8);
            *out.add(1) = begin;
        }
    }
    out.cast_const().cast()
}

fn addr<T>(value: &T) -> u32 {
    value as *const T as u32
}

struct Fixture {
    keeper: Box<[u32; KEEPER_WORDS]>,
    habitats: Box<[[u32; HABITAT_WORDS]; HABITATS]>,
    goal: Box<[u32; GOAL_WORDS]>,
    animal: Box<[u32; vanilla::ZT_ANIMAL / 4]>,
    animal_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    keeper_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    keeper_vt: Box<[u32; 0x320 / 4]>,
    habitat_vt: Box<[u32; 0x40 / 4]>,
    type_vt: Box<[u32; 0x24 / 4]>,
    goal_vt: Box<[u32; 36]>,
    world: Box<[u32; vanilla::ZT_WORLD_MGR / 4]>,
    tiles: Box<[u8; MAP_W * MAP_H * TILE_STRIDE]>,
    habitat_mgr: Box<[u32; vanilla::ZT_HABITAT_MGR / 4]>,
    exhibits: Box<[u32; HABITATS]>,
    ai_mgr: Box<[u32; vanilla::ZT_AI_MGR / 4]>,
    /// `{next, prev, x, y, z}`: the keeper's target list sentinel and one node.
    targets: Box<[[u32; 5]; 2]>,
    /// `{next, prev, value}`: the keeper's assigned habitat list sentinel and one node per habitat.
    assigned: Box<[[u32; 3]; HABITATS + 1]>,
    saved: [(u32, u32); 4],
    d_format: GenericDetour<unsafe extern "cdecl" fn(*const std::ffi::c_void, u32, *const i8, *const i8) -> *const std::ffi::c_void>,
}

impl Fixture {
    fn new() -> Self {
        let mut type_vt = Box::new([0u32; 0x24 / 4]);
        type_vt[0x1c / 4] = stub_is_cast_class as *const () as u32;
        let mut habitat_vt = Box::new([0u32; 0x40 / 4]);
        habitat_vt[0x20 / 4] = stub_is_tank as *const () as u32;
        let mut keeper_vt = Box::new([0u32; 0x320 / 4]);
        keeper_vt[0x174 / 4] = stub_clear_goal as *const () as u32;
        keeper_vt[0x248 / 4] = stub_habitat_from_tile as *const () as u32;
        keeper_vt[0x24c / 4] = stub_habitat as *const () as u32;
        keeper_vt[0x2c8 / 4] = stub_role as *const () as u32;
        keeper_vt[0x2d8 / 4] = stub_set_goal_tile as *const () as u32;
        keeper_vt[0x310 / 4] = stub_no_habitat as *const () as u32;
        let mut goal_vt = Box::new([0u32; 36]);
        let slots: [(u32, *const ()); 7] = [
            (goal_slots::RESET, stub_goal_reset as *const ()),
            (goal_slots::RESET_SUB_TARGET, stub_goal_reset_sub as *const ()),
            (goal_slots::GET_SUB_TYPE, stub_goal_sub_type as *const ()),
            (goal_slots::SET_DONE, stub_goal_set_done as *const ()),
            (goal_slots::GET_GOAL_TILE, stub_goal_tile as *const ()),
            (goal_slots::CLEAR_TARGET, stub_goal_clear_target as *const ()),
            (goal_slots::REACHED_TARGET, stub_goal_reached as *const ()),
        ];
        for (slot, f) in slots {
            goal_vt[(slot / 4) as usize] = f as u32;
        }

        let d_format = unsafe {
            let d = GenericDetour::new(UI_FORMAT_DOUBLE_ARG.original(), stub_format_double_arg as _).unwrap();
            d.enable().unwrap();
            d
        };
        let saved = [RVA_GLOBAL_ZTWORLDMGR, RVA_GLOBAL_ZTHABITATMGR, RVA_GLOBAL_ZTAIMGR, RVA_TANK_CLEAN_THRESHOLD]
            .map(|rva| (base() + rva, get_from_memory::<u32>(base() + rva)));

        *habitat_intercept::HABITAT_CALL.lock().unwrap() = Some(habitat_call);
        *habitat_intercept::GET_GATE_TILE_IN.lock().unwrap() = Some(gate_in);
        *habitat_intercept::GET_GATE_TILE_OUT.lock().unwrap() = Some(gate_out);
        *habitat_intercept::GET_GATE_TILE_PASS_IN.lock().unwrap() = Some(gate_pass);
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = Some(get_path);
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = Some(go_to_dest);

        let mut fixture = Self {
            keeper: Box::new([0; KEEPER_WORDS]),
            habitats: Box::new([[0; HABITAT_WORDS]; HABITATS]),
            goal: Box::new([0; GOAL_WORDS]),
            animal: Box::new([0; vanilla::ZT_ANIMAL / 4]),
            animal_type: Box::new([0; vanilla::ZT_ANIMAL_TYPE / 4]),
            keeper_type: Box::new([0; vanilla::ZT_ANIMAL_TYPE / 4]),
            keeper_vt,
            habitat_vt,
            type_vt,
            goal_vt,
            world: Box::new([0; vanilla::ZT_WORLD_MGR / 4]),
            tiles: Box::new([0; MAP_W * MAP_H * TILE_STRIDE]),
            habitat_mgr: Box::new([0; vanilla::ZT_HABITAT_MGR / 4]),
            exhibits: Box::new([0; HABITATS]),
            ai_mgr: Box::new([0; vanilla::ZT_AI_MGR / 4]),
            targets: Box::new([[0; 5]; 2]),
            assigned: Box::new([[0; 3]; HABITATS + 1]),
            saved,
            d_format,
        };
        fixture.reset();
        fixture
    }

    fn keeper_addr(&self) -> u32 {
        addr(&self.keeper[0])
    }

    fn habitat(&self, i: usize) -> u32 {
        addr(&self.habitats[i][0])
    }

    fn goal_addr(&self) -> u32 {
        addr(&self.goal[0])
    }

    fn tile(&self, x: usize, y: usize) -> u32 {
        addr(&self.tiles[(y * MAP_W + x) * TILE_STRIDE])
    }

    /// Back to the neutral state: keeper in habitat 0, three habitats with nothing to do, goal fields filled.
    fn reset(&mut self) {
        self.keeper.fill(0);
        self.animal.fill(0);
        self.animal_type.fill(0);
        for habitat in self.habitats.iter_mut() {
            habitat.fill(0);
        }
        self.goal.fill(0);

        let tiles = addr(&self.tiles[0]);
        for x in 0..MAP_W {
            for y in 0..MAP_H {
                let tile = tiles + ((y * MAP_W + x) * TILE_STRIDE) as u32;
                save_to_memory(tile + 0x34, x as i32);
                save_to_memory(tile + 0x38, y as i32);
            }
        }
        let world = addr(&self.world[0]);
        save_to_memory(world + 0x8 + 0x2c, MAP_W as u32);
        save_to_memory(world + 0x8 + 0x30, MAP_H as u32);
        save_to_memory(world + 0x8 + 0x38, tiles);

        for i in 0..HABITATS {
            let habitat = self.habitat(i);
            self.exhibits[i] = habitat;
            save_to_memory(habitat, addr(&self.habitat_vt[0]));
        }
        let mgr = addr(&self.habitat_mgr[0]);
        let exhibits = addr(&self.exhibits[0]);
        save_to_memory(mgr + 0x1c, exhibits);
        save_to_memory(mgr + 0x20, exhibits + (HABITATS * 4) as u32);
        let ai_mgr = addr(&self.ai_mgr[0]);
        save_to_memory(ai_mgr + 0xec, CLOCK);
        save_to_memory(base() + RVA_GLOBAL_ZTWORLDMGR, world);
        save_to_memory(base() + RVA_GLOBAL_ZTHABITATMGR, mgr);
        save_to_memory(base() + RVA_GLOBAL_ZTAIMGR, ai_mgr);
        save_to_memory(base() + RVA_TANK_CLEAN_THRESHOLD, 50i32);

        let sentinel = addr(&self.targets[0][0]);
        self.targets[0] = [sentinel, sentinel, 0, 0, 0];
        let list = addr(&self.assigned[0][0]);
        self.assigned[0] = [list, list, 0];

        let keeper = self.keeper_addr();
        let type_vt = addr(&self.type_vt[0]);
        self.keeper_type[0] = type_vt;
        let animal_type = addr(&self.animal_type[0]);
        self.animal_type[0] = type_vt;
        self.animal_type[0x3c8 / 4] = 7;
        self.animal[0x124 / 4] = 0x4321;
        self.animal[0x128 / 4] = animal_type;

        save_to_memory(keeper, addr(&self.keeper_vt[0]));
        save_to_memory(keeper + 0x108, 0x1111u32);
        save_to_memory(keeper + 0x114, 32i32);
        save_to_memory(keeper + 0x118, 32i32);
        save_to_memory(keeper + 0x128, addr(&self.keeper_type[0]));
        save_to_memory(keeper + 0x154, sentinel);
        save_to_memory(keeper + 0x260, list);
        // Distinct begin/end values, so clearing the two vectors is visible.
        save_to_memory(keeper + 0x270, 0x100u32);
        save_to_memory(keeper + 0x274, 0x108u32);
        save_to_memory(keeper + 0x27c, 0x200u32);
        save_to_memory(keeper + 0x280, 0x20cu32);

        let goal = self.goal_addr();
        save_to_memory(goal, addr(&self.goal_vt[0]));
        save_to_memory(goal + goal_offsets::UNIT, keeper);
        save_to_memory(goal + goal_offsets::KEEPER, keeper);

        let habitats = (0..HABITATS).map(|i| HabitatScript { addr: self.habitat(i), ..HabitatScript::default() }).collect();
        *state() = Some(State {
            habitats,
            current_habitat: self.habitat(0),
            keeper,
            keeper_type: addr(&self.keeper_type[0]),
            animal_type,
            go_to_dest: true,
            ..State::default()
        });
    }

    fn script(&self, i: usize, f: impl FnOnce(&mut HabitatScript)) {
        with_state(|s| f(&mut s.habitats[i]));
    }

    fn set(&self, i: usize, offset: u32, value: u32) {
        save_to_memory(self.habitat(i) + offset, value);
    }

    fn assign(&mut self, order: &[usize]) {
        let sentinel = addr(&self.assigned[0][0]);
        let mut previous = 0;
        for (n, &habitat) in order.iter().enumerate() {
            let node = addr(&self.assigned[n + 1][0]);
            let back = addr(&self.assigned[previous][0]);
            let value = self.habitat(habitat);
            self.assigned[n + 1] = [sentinel, back, value];
            self.assigned[previous][0] = node;
            previous = n + 1;
        }
        self.assigned[0][1] = addr(&self.assigned[previous][0]);
    }

    fn set_last_target(&mut self, x: i32, y: i32) {
        let sentinel = addr(&self.targets[0][0]);
        let node = addr(&self.targets[1][0]);
        self.targets[0] = [node, node, 0, 0, 0];
        self.targets[1] = [sentinel, sentinel, x as u32, y as u32, 0];
    }

    fn snapshot(&self) -> (Vec<String>, Vec<u32>, Vec<u32>, Vec<u32>) {
        let calls = with_state(|s| std::mem::take(&mut s.calls));
        (calls, self.keeper.to_vec(), self.habitats.iter().flatten().copied().collect(), self.goal.to_vec())
    }

    /// Runs `real` and `port` from the same `setup` and compares everything, then checks each of `expected` appears in the
    /// log.
    fn diff<R: PartialEq + std::fmt::Debug>(
        &mut self,
        label: &str,
        setup: impl Fn(&mut Fixture),
        real: impl Fn(&Fixture) -> R,
        port: impl Fn(&Fixture) -> R,
        expected: &[&str],
        failures: &mut Vec<String>,
    ) {
        let mut run = |f: &dyn Fn(&Fixture) -> R| {
            self.reset();
            setup(self);
            display_message_recorder::begin_capture();
            let result = f(self);
            let messages = display_message_recorder::end_capture();
            (result, messages, self.snapshot())
        };
        let r = run(&real);
        let p = run(&port);
        if r.0 != p.0 {
            failures.push(format!("{label}: result real={:?} port={:?}", r.0, p.0));
        }
        if r.1 != p.1 {
            failures.push(format!("{label}: messages real={:?} port={:?}", r.1, p.1));
        }
        if r.2 .0 != p.2 .0 {
            failures.push(format!("{label}: calls real={:?} port={:?}", r.2 .0, p.2 .0));
        }
        for (name, a, b) in [("keeper", &r.2 .1, &p.2 .1), ("habitats", &r.2 .2, &p.2 .2), ("goal", &r.2 .3, &p.2 .3)] {
            if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
                failures.push(format!("{label}: {name}+{:#x} real={:#x} port={:#x}", i * 4, a[i], b[i]));
            }
        }
        for want in expected {
            if !p.2 .0.iter().any(|call| call.contains(want)) {
                failures.push(format!("{label}: no call matching {want:?} in {:?}", p.2 .0));
            }
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = unsafe { self.d_format.disable() };
        *habitat_intercept::HABITAT_CALL.lock().unwrap() = None;
        *habitat_intercept::GET_GATE_TILE_IN.lock().unwrap() = None;
        *habitat_intercept::GET_GATE_TILE_OUT.lock().unwrap() = None;
        *habitat_intercept::GET_GATE_TILE_PASS_IN.lock().unwrap() = None;
        *bfunit_intercept::GET_PATH_TO_TILE.lock().unwrap() = None;
        *bfunit_intercept::GO_TO_DEST_MOVING.lock().unwrap() = None;
        for (address, value) in self.saved {
            save_to_memory(address, value);
        }
        *state() = None;
    }
}

pub fn run_ztgoalhabitat_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHABITAT_DETOURS_ENABLED";
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 18 {
        failures.push(format!("expected 18 detour entries, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoalhabitat_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHABITAT_LIFECYCLE_LIVE";
    let mut failures = Vec::new();
    let mut fx = Fixture::new();

    let ported_type = unsafe { DUTIES_GET_TYPE.hooked()(fx.goal_addr() as *const u32) };
    if live_support::real_duties_get_type(fx.goal_addr()) != DUTIES_GOAL_TYPE || ported_type != DUTIES_GOAL_TYPE {
        failures.push("HabitatDuties getType".into());
    }

    let garbage = |fx: &mut Fixture| {
        let goal = fx.goal_addr();
        for i in 0..GOAL_WORDS {
            save_to_memory(goal + (i * 4) as u32, 0xcccc_ccccu32);
        }
    };
    fx.diff(
        "duties ctor",
        garbage,
        |fx| live_support::real_duties_construct(fx.goal_addr(), fx.keeper_addr(), DUTIES_GOAL_TYPE),
        |fx| unsafe { DUTIES_CONSTRUCTOR.hooked()(fx.goal_addr() as *const u32, fx.keeper_addr() as *const u32, DUTIES_GOAL_TYPE) as u32 },
        &[],
        &mut failures,
    );
    for (label, unit_is_keeper, has_unit) in [("keeper", true, true), ("other unit", false, true), ("null unit", false, false)] {
        fx.diff(
            &format!("keeper habitat ctor, {label}"),
            |fx| {
                garbage(fx);
                if !unit_is_keeper {
                    with_state(|s| s.keeper_type = 0);
                }
            },
            |fx| live_support::real_keeper_construct(fx.goal_addr(), if has_unit { fx.keeper_addr() } else { 0 }, KEEPER_HABITAT_GOAL_TYPE),
            |fx| {
                let unit = if has_unit { fx.keeper_addr() } else { 0 };
                unsafe { KEEPER_CONSTRUCTOR.hooked()(fx.goal_addr() as *const u32, unit as *const u32, KEEPER_HABITAT_GOAL_TYPE) as u32 }
            },
            &[],
            &mut failures,
        );
    }

    fx.diff(
        "duties dtor(0)",
        |_| {},
        |fx| live_support::real_duties_destruct(fx.goal_addr(), 0),
        |fx| unsafe { DUTIES_DESTRUCTOR.hooked()(fx.goal_addr() as *const u32, 0) as u32 },
        &[],
        &mut failures,
    );
    fx.diff(
        "keeper habitat dtor(0)",
        |_| {},
        |fx| live_support::real_keeper_destruct(fx.goal_addr(), 0),
        |fx| unsafe { KEEPER_DESTRUCTOR.hooked()(fx.goal_addr() as *const u32, 0) as u32 },
        &[],
        &mut failures,
    );
    if get_from_memory::<u32>(fx.goal_addr()) != base() + BFGOAL_VTABLE_RVA {
        failures.push("dtor(0) did not restore BFGoal's vtable".into());
    }

    // Deleting destructors, on goals from vanilla's `operator new`.
    for real in [true, false] {
        fx.reset();
        let goal = unsafe { OPERATOR_NEW.hooked()(DUTIES_GOAL_SIZE) } as u32;
        live_support::real_duties_construct(goal, fx.keeper_addr(), DUTIES_GOAL_TYPE);
        let vtable_ok = get_from_memory::<u32>(goal) == base() + DUTIES_VTABLE_RVA;
        let returned = if real {
            live_support::real_duties_destruct(goal, 1)
        } else {
            unsafe { DUTIES_DESTRUCTOR.hooked()(goal as *const u32, 1) as u32 }
        };
        if returned != goal || !vtable_ok {
            failures.push(format!("duties dtor(1), real={real}: returned {returned:#x} for {goal:#x}, vtable ok={vtable_ok}"));
        }

        let goal = unsafe { OPERATOR_NEW.hooked()(KEEPER_HABITAT_GOAL_SIZE) } as u32;
        live_support::real_keeper_construct(goal, fx.keeper_addr(), KEEPER_HABITAT_GOAL_TYPE);
        let vtable_ok = get_from_memory::<u32>(goal) == base() + KEEPER_HABITAT_VTABLE_RVA;
        let returned = if real {
            live_support::real_keeper_destruct(goal, 1)
        } else {
            unsafe { KEEPER_DESTRUCTOR.hooked()(goal as *const u32, 1) as u32 }
        };
        if returned != goal || !vtable_ok {
            failures.push(format!("keeper habitat dtor(1), real={real}: returned {returned:#x} for {goal:#x}, vtable ok={vtable_ok}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// Which duty is pending in the current habitat.
#[derive(Clone, Copy, Debug)]
enum Duty {
    Blocked,
    BlockedWithNeedyTank,
    SubGoalRunning,
    Show,
    Feed,
    Heal,
    Clean,
    Nothing,
    NeedyTank,
}

pub fn run_ztgoalhabitatduties_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHABITATDUTIES_LIVE";
    let mut failures = Vec::new();
    let mut fx = Fixture::new();

    for (label, in_habitat, expected) in [("no habitat", false, &[][..]), ("habitat", true, &["triggerKeeperArrived"][..])] {
        fx.diff(
            &format!("init, {label}"),
            |_| {
                if !in_habitat {
                    with_state(|s| s.current_habitat = 0);
                }
            },
            |fx| live_support::real_duties_init(fx.goal_addr()),
            |fx| unsafe { DUTIES_INIT.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }

    for (label, done_byte, give_up, expected) in
        [("busy", 0u32, 0u8, &[][..]), ("habitat done", 1, 0, &["setDone(1)"][..]), ("gave up", 0, 1, &["setDone(1)"][..])]
    {
        fx.diff(
            &format!("checkDone, {label}"),
            |fx| {
                fx.set(0, 0x2c, done_byte);
                save_to_memory(fx.goal_addr() + goal_offsets::GIVE_UP, give_up);
            },
            |fx| live_support::real_duties_check_done(fx.goal_addr()),
            |fx| unsafe { DUTIES_CHECK_DONE.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }

    for needs_show in [false, true] {
        fx.diff(
            &format!("needShow {needs_show}"),
            |fx| fx.script(0, |h| h.needs_show = needs_show),
            |fx| live_support::real_duties_need_show(fx.goal_addr(), fx.habitat(0)),
            |fx| unsafe { DUTIES_NEED_SHOW.hooked()(fx.goal_addr() as *const u32, fx.habitat(0) as *const u32) },
            &["needsShowKeeper"],
            &mut failures,
        );
    }

    for (label, tank, flag, animal, food) in [
        ("show tank", true, 1u32, true, 3),
        ("no hungry animal", false, 0, false, 3),
        ("no food", false, 0, true, 0),
        ("feed", false, 0, true, 3),
        ("feed in tank", true, 0, true, 2),
    ] {
        fx.diff(
            &format!("needFood, {label}"),
            |fx| {
                let animal_addr = if animal { addr(&fx.animal[0]) } else { 0 };
                fx.set(0, 0x4, flag);
                fx.script(0, |h| {
                    h.tank = tank;
                    h.hungry_animal = animal_addr;
                    h.food = food;
                });
            },
            |fx| {
                let mut out = -1;
                (live_support::real_duties_need_food(fx.goal_addr(), fx.habitat(0), &mut out), out)
            },
            |fx| {
                let mut out = -1;
                let found = unsafe { DUTIES_NEED_FOOD.hooked()(fx.goal_addr() as *const u32, fx.habitat(0) as *const u32, &mut out) };
                (found, out)
            },
            &[],
            &mut failures,
        );
    }

    for sickly in [0, 2] {
        fx.diff(
            &format!("needHeal {sickly}"),
            |fx| fx.script(0, |h| h.sickly = sickly),
            |fx| live_support::real_duties_need_heal(fx.goal_addr(), fx.habitat(0)),
            |fx| unsafe { DUTIES_NEED_HEAL.hooked()(fx.goal_addr() as *const u32, fx.habitat(0) as *const u32) & 0xff != 0 },
            &["getNumSicklyAnimals"],
            &mut failures,
        );
    }

    for (label, tank, dirt_tiles, depth, water_dirt) in [
        ("clean", false, 0, 0u32, 0u32),
        ("dirty", false, 4, 0, 0),
        ("dry tank", true, 0, 0, 10),
        ("dirty tank", true, 0, 2, 10),
        ("clean tank", true, 0, 2, 90),
    ] {
        fx.diff(
            &format!("needClean, {label}"),
            |fx| {
                fx.set(0, 0x188, depth);
                fx.set(0, 0x1a8, water_dirt);
                fx.script(0, |h| {
                    h.tank = tank;
                    h.dirt_tiles = dirt_tiles;
                });
            },
            |fx| live_support::real_duties_need_clean(fx.goal_addr(), fx.habitat(0)),
            |fx| unsafe { DUTIES_NEED_CLEAN.hooked()(fx.goal_addr() as *const u32, fx.habitat(0) as *const u32) & 0xff != 0 },
            &[],
            &mut failures,
        );
    }

    let duties = [
        Duty::Blocked,
        Duty::BlockedWithNeedyTank,
        Duty::SubGoalRunning,
        Duty::Show,
        Duty::Feed,
        Duty::Heal,
        Duty::Clean,
        Duty::Nothing,
        Duty::NeedyTank,
    ];
    for duty in duties {
        for tank in [false, true] {
            for role in [0, 2] {
                fx.diff(
                    &format!("decide, {duty:?}, tank={tank}, role={role}"),
                    |fx| {
                        let animal = addr(&fx.animal[0]);
                        let nested = fx.habitat(1);
                        fx.set(0, 0x168, 1);
                        fx.set(0, 0x188, 2);
                        // Dirty water only when cleaning is the duty.
                        fx.set(0, 0x1a8, if matches!(duty, Duty::Clean) { 10 } else { 90 });
                        with_state(|s| {
                            s.role = role;
                            if matches!(duty, Duty::SubGoalRunning) {
                                s.sub_type = 3;
                            }
                        });
                        fx.script(0, |h| {
                            h.tank = tank;
                            h.block_service = u32::from(matches!(duty, Duty::Blocked | Duty::BlockedWithNeedyTank));
                            h.needy = if matches!(duty, Duty::BlockedWithNeedyTank | Duty::NeedyTank) { nested } else { 0 };
                            h.needs_show = matches!(duty, Duty::Show);
                            h.hungry_animal = if matches!(duty, Duty::Feed) { animal } else { 0 };
                            h.food = 1;
                            h.sickly = i32::from(matches!(duty, Duty::Heal));
                            h.dirt_tiles = i32::from(matches!(duty, Duty::Clean));
                        });
                    },
                    |fx| live_support::real_duties_decide(fx.goal_addr()),
                    |fx| unsafe { DUTIES_DECIDE.hooked()(fx.goal_addr() as *const u32) },
                    &["blockService"],
                    &mut failures,
                );
            }
        }
    }

    for (label, needy, expected) in [
        ("done", false, &["setTimeLastServiced", "unit.clearGoal"][..]),
        ("nested tank", true, &["unit.setGoalTile", "goal.reset(0x7e"][..]),
    ] {
        fx.diff(
            &format!("complete, {label}"),
            |fx| {
                let nested = fx.habitat(1);
                let tile = fx.tile(2, 2);
                fx.set(2, 0x168, 1);
                fx.script(0, |h| h.needy = if needy { nested } else { 0 });
                fx.script(1, |h| h.random_tile = tile);
                save_to_memory(fx.keeper_addr() + 0x294, 5u32);
                save_to_memory(fx.keeper_addr() + 0x298, 6u32);
                save_to_memory(fx.keeper_addr() + 0x29c, 7u32);
            },
            |fx| live_support::real_duties_complete(fx.goal_addr()),
            |fx| unsafe { DUTIES_COMPLETE.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }
    // Vanilla writes through a null habitat here, so only the port runs: it must skip the write and still clear the goal.
    fx.reset();
    with_state(|s| s.current_habitat = 0);
    unsafe { DUTIES_COMPLETE.hooked()(fx.goal_addr() as *const u32) };
    let calls = fx.snapshot().0;
    if calls != ["unit.clearGoal"] {
        failures.push(format!("complete with no habitat: {calls:?}"));
    }

    finish_test(test_name, failures, failure_log)
}

pub fn run_ztgoalkeeperhabitat_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALKEEPERHABITAT_LIVE";
    let mut failures = Vec::new();
    let mut fx = Fixture::new();

    // checkDone: the keeper stands on tile (0, 0) and targets tile (1, 1), which belongs to habitat 1.
    for (label, reached, blocked, same, tank, at_gate, expected) in [
        ("walking", false, false, false, false, false, &[][..]),
        ("walking, blocked", false, true, false, false, false, &["unit.clearGoal"][..]),
        ("arrived", true, false, true, false, false, &["goal.setDone"][..]),
        ("elsewhere", true, false, false, false, false, &["goal.reset(0x65"][..]),
        ("at gate, not a tank", true, false, false, false, true, &["goal.reset(0x65"][..]),
        ("at tank gate", true, false, false, true, true, &["goal.setDone"][..]),
    ] {
        fx.diff(
            &format!("checkDone, {label}"),
            |fx| {
                let (here, target, tile) = (fx.habitat(0), fx.habitat(1), fx.tile(1, 1));
                let gate = if at_gate { fx.tile(0, 0) } else { fx.tile(3, 3) };
                save_to_memory(fx.keeper_addr() + 0x234, tile);
                fx.script(1, |h| {
                    h.tank = tank;
                    h.block_service = u32::from(blocked);
                    h.outer = target;
                    h.gate_out = gate;
                });
                with_state(|s| {
                    s.reached_target = reached;
                    s.current_habitat = if same { target } else { here };
                    s.tile_habitats = vec![(tile, target)];
                });
            },
            |fx| live_support::real_keeper_check_done(fx.goal_addr()),
            |fx| unsafe { KEEPER_CHECK_DONE.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }

    for (label, has_target, tank, nested, serviced, servicing, expected) in [
        ("tank", true, true, false, false, 0u32, &["goal.reset(0x7e"][..]),
        ("nested tank", true, true, true, false, 0, &["unit.setGoalTile"][..]),
        ("no habitat", false, false, false, false, 0, &["unit.clearGoal"][..]),
        ("unserviced", true, false, false, false, 5, &["goal.reset(0x6e"][..]),
        ("one servicing", true, false, false, true, 1, &["goal.reset(0x6e"][..]),
        ("crowded", true, false, false, true, 2, &["unit.clearGoal"][..]),
    ] {
        fx.diff(
            &format!("complete, {label}"),
            |fx| {
                let (target, outer, tile) = (fx.habitat(1), fx.habitat(2), fx.tile(1, 1));
                let outer_tile = fx.tile(2, 3);
                save_to_memory(fx.keeper_addr() + 0x234, tile);
                fx.set(1, 0xf0, servicing);
                fx.script(1, |h| {
                    h.tank = tank;
                    h.being_serviced = serviced;
                    h.outer = if nested { outer } else { target };
                });
                fx.script(2, |h| h.random_tile = outer_tile);
                if has_target {
                    with_state(|s| s.tile_habitats = vec![(tile, target)]);
                }
            },
            |fx| live_support::real_keeper_complete(fx.goal_addr()),
            |fx| unsafe { KEEPER_COMPLETE.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }

    // getNeediestHabitat. The comparator orders by sick animals (+0xa0), hungry animals, dirt tiles, then time waited
    // since +0xec, all highest first.
    type Setup = fn(&mut Fixture);
    let neediest: [(&str, Setup, Option<usize>); 8] = [
        ("nobody needs", |_| {}, None),
        ("locked", |fx| save_to_memory(fx.keeper_addr() + 0x2a0, 1u32), None),
        (
            "most sick",
            |fx| {
                for i in 1..3 {
                    fx.script(i, |h| h.needs_service = true);
                }
                fx.set(1, 0xa0, 1);
                fx.set(2, 0xa0, 4);
            },
            Some(2),
        ),
        (
            "most dirt",
            |fx| {
                for i in 1..3 {
                    fx.script(i, |h| {
                        h.needs_service = true;
                        h.dirt_tiles = if i == 1 { 9 } else { 2 };
                    });
                }
            },
            Some(1),
        ),
        (
            "assigned list only",
            |fx| {
                for i in 1..3 {
                    fx.script(i, |h| h.needs_service = true);
                }
                fx.set(1, 0xa0, 9);
                fx.assign(&[0, 2]);
            },
            Some(2),
        ),
        (
            "waited longest of the busy",
            |fx| {
                for i in 1..3 {
                    fx.script(i, |h| h.needs_service = true);
                    fx.set(i, 0xf4, 1);
                }
                fx.set(1, 0xec, CLOCK - 500);
                fx.set(2, 0xec, CLOCK - 2000);
            },
            Some(2),
        ),
        (
            "too busy",
            |fx| {
                fx.script(1, |h| h.needs_service = true);
                fx.set(1, 0xf4, 1);
                fx.set(1, 0xf0, 1);
            },
            None,
        ),
        ("only the current one", |fx| fx.script(0, |h| h.needs_service = true), None),
    ];
    for (label, setup, want) in neediest {
        fx.diff(
            &format!("getNeediestHabitat, {label}"),
            setup,
            |fx| live_support::real_keeper_get_neediest_habitat(fx.goal_addr()),
            |fx| unsafe { KEEPER_GET_NEEDIEST_HABITAT.hooked()(fx.goal_addr() as *const u32) as u32 },
            &[],
            &mut failures,
        );
        fx.reset();
        setup(&mut fx);
        let got = unsafe { KEEPER_GET_NEEDIEST_HABITAT.hooked()(fx.goal_addr() as *const u32) as u32 };
        let want = want.map_or(0, |i| fx.habitat(i));
        if got != want {
            failures.push(format!("getNeediestHabitat, {label}: got {got:#x}, want {want:#x}"));
        }
    }

    for (label, enter_blocked, flag, expected) in [
        ("allowed", false, true, &["checkEnterHabitat"][..]),
        ("no way in", false, false, &["formatDoubleArg"][..]),
        ("blocked", true, true, &["checkEnterHabitat"][..]),
    ] {
        fx.diff(
            &format!("checkHabitatGate, {label}"),
            |fx| {
                let (habitat, tile) = (fx.habitat(1), fx.tile(1, 1));
                let gate = fx.tile(1, 2);
                save_to_memory(fx.keeper_addr() + 0x234, tile);
                fx.set(1, 0xf4, 3);
                fx.script(1, |h| {
                    h.enter_blocked = enter_blocked;
                    h.gate_in = gate;
                });
                with_state(|s| s.tile_habitats = vec![(tile, habitat)]);
            },
            |fx| live_support::real_keeper_check_habitat_gate(fx.goal_addr(), fx.habitat(1), flag),
            |fx| unsafe { KEEPER_CHECK_HABITAT_GATE.hooked()(fx.goal_addr() as *const u32, fx.habitat(1) as *const u32, flag) },
            expected,
            &mut failures,
        );
    }

    for (label, has_goal_tile, needy, tank, has_gate, paths, go_to_dest, other_way, expected) in [
        ("already going", true, true, false, true, &[true][..], true, false, &[][..]),
        ("nothing to do", false, false, false, true, &[true][..], true, false, &["unit.noHabitatFound"][..]),
        ("no gate", false, true, false, false, &[true][..], true, false, &["unit.noHabitatFound"][..]),
        ("direct", false, true, false, true, &[true][..], true, false, &["unit.setGoalTile"][..]),
        ("tank", false, true, true, true, &[true][..], true, false, &["unit.setGoalTile"][..]),
        ("cannot set off", false, true, false, true, &[true][..], false, false, &["unit.noHabitatFound"][..]),
        ("no path at all", false, true, false, true, &[false, false][..], true, false, &["unit.noHabitatFound"][..]),
        ("forced path in", false, true, false, true, &[false, true][..], true, false, &["unit.setGoalTile"][..]),
        ("forced path elsewhere", false, true, false, true, &[false, true][..], true, true, &["unit.setGoalTile"][..]),
    ] {
        fx.diff(
            &format!("decide, {label}"),
            |fx| {
                let (target, gate, random, end) = (fx.habitat(1), fx.tile(1, 2), fx.tile(3, 3), fx.tile(2, 1));
                fx.set_last_target(2, 1);
                fx.script(1, |h| {
                    h.needs_service = needy;
                    h.tank = tank;
                    h.outer = target;
                    h.gate_pass = if has_gate { gate } else { 0 };
                    h.gate_out = if has_gate { gate } else { 0 };
                    h.gate_in = gate;
                    h.random_tile = random;
                });
                with_state(|s| {
                    s.goal_tile = if has_goal_tile { gate } else { 0 };
                    s.get_path = paths.to_vec();
                    s.go_to_dest = go_to_dest;
                    s.tile_habitats = vec![(end, if other_way { 0 } else { target })];
                });
            },
            |fx| live_support::real_keeper_decide(fx.goal_addr()),
            |fx| unsafe { KEEPER_DECIDE.hooked()(fx.goal_addr() as *const u32) },
            expected,
            &mut failures,
        );
    }

    finish_test(test_name, failures, failure_log)
}
