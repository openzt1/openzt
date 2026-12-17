//! Live comparison tests for `BFCogGoal` (`openzt/src/bfgoal.rs`).

use crate::reimplementation_tests::fake_object::{class, FakeObject, GlobalOverride};
use std::sync::Mutex;

use glam::i32::IVec3;

use crate::{
    bfgoal::{
        cog_slots, goal_size, goal_slots, live_support, unit_slots, BFCogGoal, BFGoal, BFGoalFactory, GoalKind,
        BFGOALFACTORY_VTABLE_RVA, BFOLDGOAL_VTABLE_RVA, BFOLDSUBGOAL_VTABLE_RVA, BFSUBGOAL_VTABLE_RVA,
        ZTGOALFACTORY_VTABLE_RVA,
    },
    globals::get_module_base,
    reimplementation_tests::{
        alloc_poison,
        harness::{finish_test, write_success_line},
        io_redirect,
    },
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{object_bytes, VanillaString},
};

const GLOBAL_ZTWORLDMGR_RVA: u32 = 0x0023_8040;
const NO_POSITION_RVA: u32 = 0x0023_9370;
const WORLD_MAP_OFFSET: u32 = 0x8;
const MAP_WIDTH: u32 = 0x2c;
const MAP_HEIGHT: u32 = 0x30;
const MAP_TILES: u32 = 0x38;
const TILE_SIZE: u32 = 0x8c;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn no_position() -> IVec3 {
    let at = base() + NO_POSITION_RVA;
    IVec3::new(get_from_memory(at), get_from_memory(at + 4), get_from_memory(at + 8))
}

fn first_live_tile() -> Option<(u32, i32, i32)> {
    let world_mgr: u32 = get_from_memory(base() + GLOBAL_ZTWORLDMGR_RVA);
    if world_mgr == 0 {
        return None;
    }
    let map = world_mgr + WORLD_MAP_OFFSET;
    let width: i32 = get_from_memory(map + MAP_WIDTH);
    let height: i32 = get_from_memory(map + MAP_HEIGHT);
    let tiles: u32 = get_from_memory(map + MAP_TILES);
    if width < 3 || height < 3 || tiles == 0 {
        return None;
    }
    let gx = 2;
    let gy = 2;
    let tile = tiles + ((width * gy + gx) as u32) * TILE_SIZE;
    Some((tile, gx, gy))
}

/// Snapshot of every comparable field of `BFCogGoal` (excluding the `target_name` heap pointer addresses themselves,
/// comparing the string's bytes instead).
#[derive(Debug, PartialEq, Eq)]
struct CogSnapshot {
    vtable: u32,
    target_name: Vec<u8>,
    goal_argument: i32,
    goal_id: i32,
    sub_goal_id: i32,
    target_id: u32,
    sub_target_id: u32,
    target_tile: u32,
    sub_target_tile: u32,
    target_pos: [i32; 3],
    sub_target_pos: [i32; 3],
    set_time: u32,
    field_48: u32,
    done: u8,
    sub_done: u8,
    goal_non_null: bool,
    goal_id_inner: Option<i32>,
    goal_aborted: Option<u8>,
    sub_goal_non_null: bool,
    sub_goal_id_inner: Option<i32>,
    sub_goal_aborted: Option<u8>,
    owner: u32,
    map: u32,
}

fn snapshot(addr: u32) -> CogSnapshot {
    let goal: u32 = get_from_memory(addr + 0x50);
    let sub_goal: u32 = get_from_memory(addr + 0x54);
    CogSnapshot {
        vtable: get_from_memory(addr),
        target_name: object_bytes(addr + 0x4),
        goal_argument: get_from_memory(addr + 0x10),
        goal_id: get_from_memory(addr + 0x14),
        sub_goal_id: get_from_memory(addr + 0x18),
        target_id: get_from_memory(addr + 0x1c),
        sub_target_id: get_from_memory(addr + 0x20),
        target_tile: get_from_memory(addr + 0x24),
        sub_target_tile: get_from_memory(addr + 0x28),
        target_pos: [get_from_memory(addr + 0x2c), get_from_memory(addr + 0x30), get_from_memory(addr + 0x34)],
        sub_target_pos: [get_from_memory(addr + 0x38), get_from_memory(addr + 0x3c), get_from_memory(addr + 0x40)],
        set_time: get_from_memory(addr + 0x44),
        field_48: get_from_memory(addr + 0x48),
        done: get_from_memory(addr + 0x4c),
        sub_done: get_from_memory(addr + 0x4d),
        goal_non_null: goal != 0,
        goal_id_inner: (goal != 0).then(|| get_from_memory::<i32>(goal + 0xc)),
        goal_aborted: (goal != 0).then(|| get_from_memory::<u8>(goal + 0x10)),
        sub_goal_non_null: sub_goal != 0,
        sub_goal_id_inner: (sub_goal != 0).then(|| get_from_memory::<i32>(sub_goal + 0xc)),
        sub_goal_aborted: (sub_goal != 0).then(|| get_from_memory::<u8>(sub_goal + 0x10)),
        owner: get_from_memory(addr + 0x58),
        map: get_from_memory(addr + 0x5c),
    }
}

struct CogBuf {
    mem: FakeObject<class::BfCogGoal>,
}

impl CogBuf {
    fn new_zeroed() -> Self {
        Self { mem: FakeObject::new() }
    }

    fn addr(&self) -> u32 {
        self.mem.addr()
    }

    fn as_ref(&self) -> &'static BFCogGoal {
        unsafe { ref_from_memory::<BFCogGoal>(self.addr()) }
    }
}

fn check_equal(label: &str, real_addr: u32, port_addr: u32, failures: &mut Vec<String>) {
    let r = snapshot(real_addr);
    let p = snapshot(port_addr);
    if r != p {
        failures.push(format!("{label}: real={r:?} != port={p:?}"));
    }
}

/// `BFCOGGOAL_DETOURS_ENABLED`: all 31 `BFCogGoal` detours report enabled.
pub(crate) fn run_bfcoggoal_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCOGGOAL_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status()
        .into_iter()
        .filter(|(_, enabled)| !enabled)
        .map(|(name, _)| name)
        .collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

// ---- fake goal for invalidateTarget / update / updateSub -----------------------------------------------------------

static FAKE_GOAL_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static FAKE_INIT_RETURN: Mutex<bool> = Mutex::new(true);

extern "thiscall" fn fake_goal_dtor(this: u32, flags: u32) -> u32 {
    let id: i32 = get_from_memory(this + 0xc);
    FAKE_GOAL_LOG.lock().unwrap().push(format!("dtor({id},{flags})"));
    this
}

extern "thiscall" fn fake_goal_get_type(this: u32) -> i32 {
    get_from_memory(this + 0xc)
}

extern "thiscall" fn fake_goal_save(_this: u32, _file: u32) -> u32 {
    1
}

extern "thiscall" fn fake_goal_load(_this: u32, _file: u32, _ver: u32) -> u32 {
    1
}

extern "thiscall" fn fake_goal_init(this: u32) -> u32 {
    let id: i32 = get_from_memory(this + 0xc);
    let ok = *FAKE_INIT_RETURN.lock().unwrap();
    FAKE_GOAL_LOG.lock().unwrap().push(format!("init({id})={ok}"));
    0x1234_5600 | ok as u32
}

extern "thiscall" fn fake_goal_update(this: u32) {
    let id: i32 = get_from_memory(this + 0xc);
    FAKE_GOAL_LOG.lock().unwrap().push(format!("update({id})"));
}

extern "thiscall" fn fake_goal_abort(this: u32) {
    let id: i32 = get_from_memory(this + 0xc);
    FAKE_GOAL_LOG.lock().unwrap().push(format!("abort({id})"));
}

extern "thiscall" fn fake_goal_invalidate_target(this: u32) {
    let id: i32 = get_from_memory(this + 0xc);
    FAKE_GOAL_LOG.lock().unwrap().push(format!("invalidateTarget({id})"));
}

fn fake_goal_vtable() -> [u32; 8] {
    [
        fake_goal_dtor as *const () as usize as u32,
        fake_goal_get_type as *const () as usize as u32,
        fake_goal_save as *const () as usize as u32,
        fake_goal_load as *const () as usize as u32,
        fake_goal_init as *const () as usize as u32,
        fake_goal_update as *const () as usize as u32,
        fake_goal_abort as *const () as usize as u32,
        fake_goal_invalidate_target as *const () as usize as u32,
    ]
}

/// `BFCOGGOAL_STATE_AND_SETTERS_LIVE`: compares constructor, destructor, predicates, tile/id/pos/grid setters &
/// getters, `set`, `clear`, `clearSub`, `clearSub_0x43eacc`, `reachedTarget` and `invalidateTarget`.
pub(crate) fn run_bfcoggoal_state_and_setters_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCOGGOAL_STATE_AND_SETTERS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some((live_tile, gx, gy)) = first_live_tile() else {
        failures.push("live world has no tiles".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let real_buf = CogBuf::new_zeroed();
    let port_buf = CogBuf::new_zeroed();
    let r = real_buf.addr();
    let p = port_buf.addr();

    let r_ret = live_support::real::construct(r);
    let p_ret = port_buf.as_ref().construct() as u32;
    if r_ret != r || p_ret != p {
        failures.push(format!("construct return mismatch: real={r_ret:#x} (want {r:#x}), port={p_ret:#x} (want {p:#x})"));
    }
    check_equal("after construct", r, p, &mut failures);

    // setTile / setTileSub
    live_support::real::set_tile(r, live_tile);
    port_buf.as_ref().set_tile(live_tile);
    check_equal("setTile(live)", r, p, &mut failures);

    live_support::real::set_tile(r, 0);
    port_buf.as_ref().set_tile(0);
    check_equal("setTile(0)", r, p, &mut failures);

    live_support::real::set_tile_sub(r, live_tile);
    port_buf.as_ref().set_tile_sub(live_tile);
    check_equal("setTileSub(live)", r, p, &mut failures);

    live_support::real::set_tile_sub(r, 0);
    port_buf.as_ref().set_tile_sub(0);
    check_equal("setTileSub(0)", r, p, &mut failures);

    // setID / setIDSub: short, long (reallocation), empty, self-assignment
    let short_str = VanillaString::new("abc");
    let long_str = VanillaString::new("a_much_longer_target_name_exceeding_8_bytes");
    let empty_str = VanillaString::new("");
    for (label, s_ptr) in [
        ("short", short_str.as_ptr() as u32),
        ("long", long_str.as_ptr() as u32),
        ("empty", empty_str.as_ptr() as u32),
    ] {
        live_support::real::set_id(r, 42, s_ptr);
        port_buf.as_ref().set_id(42, s_ptr);
        check_equal(&format!("setID({label})"), r, p, &mut failures);

        live_support::real::set_id_sub(r, 99, s_ptr);
        port_buf.as_ref().set_id_sub(99, s_ptr);
        check_equal(&format!("setIDSub({label})"), r, p, &mut failures);
    }
    // Self-assignment
    live_support::real::set_id(r, 7, r + 4);
    port_buf.as_ref().set_id(7, p + 4);
    check_equal("setID(self)", r, p, &mut failures);
    live_support::real::set_id_sub(r, 8, r + 4);
    port_buf.as_ref().set_id_sub(8, p + 4);
    check_equal("setIDSub(self)", r, p, &mut failures);

    // Predicates across combinations
    for goal_id in [0i32, 100] {
        for sub_goal_id in [0i32, 5] {
            for target_id in [0u32, 11] {
                for sub_target_id in [0u32, 22] {
                    for target_tile in [0u32, live_tile] {
                        for sub_target_tile in [0u32, live_tile] {
                            for addr in [r, p] {
                                save_to_memory(addr + 0x14, goal_id);
                                save_to_memory(addr + 0x18, sub_goal_id);
                                save_to_memory(addr + 0x1c, target_id);
                                save_to_memory(addr + 0x20, sub_target_id);
                                save_to_memory(addr + 0x24, target_tile);
                                save_to_memory(addr + 0x28, sub_target_tile);
                            }
                            if live_support::real::valid(r) != port_buf.as_ref().valid() {
                                failures.push(format!("valid mismatch for goal_id={goal_id}"));
                            }
                            if live_support::real::valid_sub(r) != port_buf.as_ref().valid_sub() {
                                failures.push(format!("validSub mismatch for sub_goal_id={sub_goal_id}"));
                            }
                            if live_support::real::has_tile(r) != port_buf.as_ref().has_tile() {
                                failures.push(format!("hasTile mismatch for target_tile={target_tile:#x}"));
                            }
                            if live_support::real::has_tile_sub(r) != port_buf.as_ref().has_tile_sub() {
                                failures.push(format!("hasTileSub mismatch for sub_target_tile={sub_target_tile:#x}"));
                            }
                            if live_support::real::has_target(r) != port_buf.as_ref().has_target() {
                                failures.push(format!("hasTarget mismatch ({target_id},{target_tile:#x},{sub_target_id},{sub_target_tile:#x})"));
                            }
                            if live_support::real::has_target_sub(r) != port_buf.as_ref().has_target_sub() {
                                failures.push(format!("hasTargetSub mismatch ({sub_target_id},{sub_target_tile:#x})"));
                            }
                        }
                    }
                }
            }
        }
    }

    // set / clear / clearSub / clearSub_0x43eacc / clearTarget / clearTargetSub
    let vt = fake_goal_vtable();
    let mut fake_g_r = [vt.as_ptr() as u32, 0, r, 100, 0];
    let mut fake_g_p = [vt.as_ptr() as u32, 0, p, 100, 0];
    let mut fake_sg_r = [vt.as_ptr() as u32, 0, r, 5, 0];
    let mut fake_sg_p = [vt.as_ptr() as u32, 0, p, 5, 0];

    save_to_memory(r + 0x50, fake_g_r.as_mut_ptr() as u32);
    save_to_memory(p + 0x50, fake_g_p.as_mut_ptr() as u32);
    save_to_memory(r + 0x54, fake_sg_r.as_mut_ptr() as u32);
    save_to_memory(p + 0x54, fake_sg_p.as_mut_ptr() as u32);
    save_to_memory(r + 0x4c, 1u8);
    save_to_memory(p + 0x4c, 1u8);
    save_to_memory(r + 0x4d, 1u8);
    save_to_memory(p + 0x4d, 1u8);

    live_support::real::set(r, 105, 3, 77, long_str.as_ptr() as u32, live_tile);
    port_buf.as_ref().set(105, 3, 77, long_str.as_ptr() as u32, live_tile);
    check_equal("set(with fake goals)", r, p, &mut failures);

    // Reset aborted flags and test clearSub_0x43eacc
    save_to_memory(fake_sg_r.as_mut_ptr() as u32 + 0x10, 0u8);
    save_to_memory(fake_sg_p.as_mut_ptr() as u32 + 0x10, 0u8);
    save_to_memory(r + 0x18, 9i32);
    save_to_memory(p + 0x18, 9i32);
    save_to_memory(r + 0x4d, 1u8);
    save_to_memory(p + 0x4d, 1u8);
    live_support::real::clear_sub_0x43eacc(r);
    port_buf.as_ref().clear_sub();
    check_equal("clearSub_0x43eacc", r, p, &mut failures);

    // invalidateTarget with non-null fake goals
    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::invalidate_target(r);
    let log_real = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    port_buf.as_ref().invalidate_target();
    let log_port = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_real != log_port {
        failures.push(format!("invalidateTarget(non-null) log mismatch: real={log_real:?}, port={log_port:?}"));
    }

    // Clear fake goal pointers before testing null-goal invalidateTarget and clear
    save_to_memory(r + 0x50, 0u32);
    save_to_memory(p + 0x50, 0u32);
    save_to_memory(r + 0x54, 0u32);
    save_to_memory(p + 0x54, 0u32);

    live_support::real::invalidate_target(r);
    port_buf.as_ref().invalidate_target();
    check_equal("invalidateTarget(null)", r, p, &mut failures);

    live_support::real::clear(r);
    port_buf.as_ref().clear();
    check_equal("clear", r, p, &mut failures);

    // setTargetPos / setTargetPosSub / getTargetPos / getTargetGridPos / getTargetGridPosSub
    let none = no_position();
    let pos_cases = [
        IVec3::new(gx * 64 + 17, gy * 64 + 31, 32),
        IVec3::new(-10, -70, -1),
        IVec3::new(0, 0, -16),
        IVec3::new(0, 0, -17),
        IVec3::new(999_999, 999_999, 0),
        none,
    ];
    for pos in pos_cases {
        let arr = [pos.x, pos.y, pos.z];
        live_support::real::set_target_pos(r, arr.as_ptr());
        port_buf.as_ref().set_target_pos(arr.as_ptr() as u32);
        check_equal(&format!("setTargetPos({pos:?})"), r, p, &mut failures);

        live_support::real::set_target_pos_sub(r, arr.as_ptr());
        port_buf.as_ref().set_target_pos_sub(arr.as_ptr() as u32);
        check_equal(&format!("setTargetPosSub({pos:?})"), r, p, &mut failures);

        let mut r_out = IVec3::ZERO;
        let mut p_out = IVec3::ZERO;
        live_support::real::get_target_pos(r, &mut r_out);
        port_buf.as_ref().get_target_pos(&mut p_out);
        if r_out != p_out {
            failures.push(format!("getTargetPos({pos:?}): real={r_out:?} != port={p_out:?}"));
        }

        let mut r_grid = IVec3::ZERO;
        let mut p_grid = IVec3::ZERO;
        live_support::real::get_target_grid_pos(r, &mut r_grid);
        port_buf.as_ref().get_target_grid_pos(&mut p_grid);
        if r_grid != p_grid {
            failures.push(format!("getTargetGridPos({pos:?}): real={r_grid:?} != port={p_grid:?}"));
        }

        let mut r_sgrid = IVec3::ZERO;
        let mut p_sgrid = IVec3::ZERO;
        live_support::real::get_target_grid_pos_sub(r, &mut r_sgrid);
        port_buf.as_ref().get_target_grid_pos_sub(&mut p_sgrid);
        if r_sgrid != p_sgrid {
            failures.push(format!("getTargetGridPosSub({pos:?}): real={r_sgrid:?} != port={p_sgrid:?}"));
        }
    }

    // setTargetGridPos / setTargetGridPosSub
    for grid in [IVec3::new(gx, gy, 2), IVec3::new(-1, 0, -3), IVec3::new(999, 999, 0), none] {
        live_support::real::set_target_grid_pos(r, &grid);
        port_buf.as_ref().set_target_grid_pos(&grid as *const IVec3 as u32);
        check_equal(&format!("setTargetGridPos({grid:?})"), r, p, &mut failures);

        live_support::real::set_target_grid_pos_sub(r, &grid);
        port_buf.as_ref().set_target_grid_pos_sub(&grid as *const IVec3 as u32);
        check_equal(&format!("setTargetGridPosSub({grid:?})"), r, p, &mut failures);
    }

    // reachedTarget for move_mode 1 (world pos), 3 (grid pos), and 0 (tile)
    let owner_mem = FakeObject::<class::BfUnit>::new();
    let owner = owner_mem.addr();
    save_to_memory(r + 0x58, owner);
    save_to_memory(p + 0x58, owner);
    let target_pos = IVec3::new(gx * 64 + 12, gy * 64 + 24, 16);
    let arr = [target_pos.x, target_pos.y, target_pos.z];
    live_support::real::set_target_pos(r, arr.as_ptr());
    port_buf.as_ref().set_target_pos(arr.as_ptr() as u32);

    for move_mode in [0i32, 1, 3] {
        save_to_memory(owner + 0x1bc, move_mode);
        for &(ox, oy, oz) in &[(target_pos.x, target_pos.y, target_pos.z), (target_pos.x + 128, target_pos.y, target_pos.z)] {
            save_to_memory(owner + 0x114, ox);
            save_to_memory(owner + 0x118, oy);
            save_to_memory(owner + 0x11c, oz);
            let r_reached = live_support::real::reached_target(r);
            let p_reached = port_buf.as_ref().reached_target();
            if r_reached != p_reached {
                failures.push(format!("reachedTarget(mode={move_mode}, pos=({ox},{oy},{oz})): real={r_reached} != port={p_reached}"));
            }
        }
    }

    // Cleanly destruct both
    save_to_memory(r + 0x50, 0u32);
    save_to_memory(p + 0x50, 0u32);
    save_to_memory(r + 0x54, 0u32);
    save_to_memory(p + 0x54, 0u32);
    live_support::real::destruct(r);
    port_buf.as_ref().destruct();

    finish_test(test_name, failures, failure_log)
}

/// `BFCOGGOAL_UPDATE_LIVE`: compares `update` and `updateSub` across abort+delete+recreate and normal dispatch.
pub(crate) fn run_bfcoggoal_update_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCOGGOAL_UPDATE_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let real_buf = CogBuf::new_zeroed();
    let port_buf = CogBuf::new_zeroed();
    let r = real_buf.addr();
    let p = port_buf.addr();
    live_support::real::construct(r);
    port_buf.as_ref().construct();

    // Fake goal already attached with aborted=0 -> update calls goal->update; then aborted=1 -> calls abort + dtor + factory create(0) -> BFOldGoal!
    let vt = fake_goal_vtable();
    let mut fake_r = [vt.as_ptr() as u32, 0, r, 77, 0];
    let mut fake_p = [vt.as_ptr() as u32, 0, p, 77, 0];
    save_to_memory(r + 0x50, fake_r.as_mut_ptr() as u32);
    save_to_memory(p + 0x50, fake_p.as_mut_ptr() as u32);

    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::update(r);
    let log_r = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    port_buf.as_ref().update();
    let log_p = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_r != log_p || log_p != vec!["update(77)"] {
        failures.push(format!("update(active) log mismatch: real={log_r:?}, port={log_p:?}"));
    }

    // Same for updateSub with active fake sub-goal
    let mut fake_sr = [vt.as_ptr() as u32, 0, r, 88, 0];
    let mut fake_sp = [vt.as_ptr() as u32, 0, p, 88, 0];
    save_to_memory(r + 0x54, fake_sr.as_mut_ptr() as u32);
    save_to_memory(p + 0x54, fake_sp.as_mut_ptr() as u32);

    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::update_sub(r);
    let log_r = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    port_buf.as_ref().update_sub();
    let log_p = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_r != log_p || log_p != vec!["update(88)"] {
        failures.push(format!("updateSub(active) log mismatch: real={log_r:?}, port={log_p:?}"));
    }

    // Aborted fake goal: update should abort + delete fake, then ask real factory for id=0 (BFOldGoal, whose init returns true and update on null owner returns safely? Wait: BFOldGoal::update touches owner! So use a zeroed fake unit as owner for safety, or keep id=0 only if BFOldGoal::update handles it. Actually, BFOldGoal::init returns true and BFOldGoal::update checks owner; let's check via real::update on a fake unit or just test abort+delete+recreate with a real unit? Even simpler: don't pass null owner to BFOldGoal::update! Wait: what does factory->create(owner, 0) return? BFOldGoal! Let's check with a fake factory!)
    let mut fake_created_r = [vt.as_ptr() as u32, 0, r, 123, 0];
    let mut fake_created_p = [vt.as_ptr() as u32, 0, p, 123, 0];

    static NEXT_CREATED: Mutex<u32> = Mutex::new(0);
    extern "thiscall" fn fake_factory_create(_factory: u32, _owner: u32, _id: i32) -> u32 {
        *NEXT_CREATED.lock().unwrap()
    }
    let factory_vt = [
        0u32,
        fake_factory_create as *const () as usize as u32,
        fake_factory_create as *const () as usize as u32,
    ];
    let fake_factory_obj = [factory_vt.as_ptr() as u32];
    // The goal factory's class is not known, and the fake is read only through its vtable word.
    let _factory = GlobalOverride::install_addr(0x0023_936c, fake_factory_obj.as_ptr() as u32);

    // Case 1: aborted goal -> abort + dtor + create + init(true) + update
    *FAKE_INIT_RETURN.lock().unwrap() = true;
    save_to_memory(fake_r.as_mut_ptr() as u32 + 0x10, 1u8);
    save_to_memory(fake_p.as_mut_ptr() as u32 + 0x10, 1u8);

    *NEXT_CREATED.lock().unwrap() = fake_created_r.as_mut_ptr() as u32;
    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::update(r);
    let log_r = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());

    *NEXT_CREATED.lock().unwrap() = fake_created_p.as_mut_ptr() as u32;
    port_buf.as_ref().update();
    let log_p = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_r != log_p {
        failures.push(format!("update(abort+init_ok) log mismatch: real={log_r:?}, port={log_p:?}"));
    }
    check_equal("update(abort+init_ok)", r, p, &mut failures);

    // Case 2: null goal -> create + init(false) -> dtor + clear (and same for updateSub -> clearSub)
    *FAKE_INIT_RETURN.lock().unwrap() = false;
    save_to_memory(r + 0x50, 0u32);
    save_to_memory(p + 0x50, 0u32);
    save_to_memory(r + 0x14, 105i32);
    save_to_memory(p + 0x14, 105i32);

    *NEXT_CREATED.lock().unwrap() = fake_created_r.as_mut_ptr() as u32;
    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::update(r);
    let log_r = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());

    *NEXT_CREATED.lock().unwrap() = fake_created_p.as_mut_ptr() as u32;
    port_buf.as_ref().update();
    let log_p = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_r != log_p {
        failures.push(format!("update(init_fail) log mismatch: real={log_r:?}, port={log_p:?}"));
    }
    check_equal("update(init_fail)", r, p, &mut failures);

    // Same for updateSub: aborted -> abort + dtor + createSub + init(false) -> dtor + clearSub
    save_to_memory(fake_sr.as_mut_ptr() as u32 + 0x10, 1u8);
    save_to_memory(fake_sp.as_mut_ptr() as u32 + 0x10, 1u8);
    save_to_memory(r + 0x18, 12i32);
    save_to_memory(p + 0x18, 12i32);

    *NEXT_CREATED.lock().unwrap() = fake_created_r.as_mut_ptr() as u32;
    FAKE_GOAL_LOG.lock().unwrap().clear();
    live_support::real::update_sub(r);
    let log_r = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());

    *NEXT_CREATED.lock().unwrap() = fake_created_p.as_mut_ptr() as u32;
    port_buf.as_ref().update_sub();
    let log_p = std::mem::take(&mut *FAKE_GOAL_LOG.lock().unwrap());
    if log_r != log_p {
        failures.push(format!("updateSub(abort+init_fail) log mismatch: real={log_r:?}, port={log_p:?}"));
    }
    check_equal("updateSub(abort+init_fail)", r, p, &mut failures);

    drop(_factory);

    save_to_memory(r + 0x50, 0u32);
    save_to_memory(p + 0x50, 0u32);
    save_to_memory(r + 0x54, 0u32);
    save_to_memory(p + 0x54, 0u32);
    live_support::real::destruct(r);
    port_buf.as_ref().destruct();

    finish_test(test_name, failures, failure_log)
}

fn capture_save(addr: u32, port: bool) -> (bool, Vec<u8>) {
    io_redirect::begin_capture();
    let res = if port {
        low_byte_bool(unsafe { ref_from_memory::<BFCogGoal>(addr) }.save(std::ptr::null()))
    } else {
        low_byte_bool(live_support::real::save(addr, std::ptr::null()))
    };
    (res, io_redirect::end_capture())
}

fn replay_load(addr: u32, bytes: &[u8], version: u32, port: bool) -> (bool, usize) {
    io_redirect::begin_replay(bytes.to_vec());
    let res = if port {
        unsafe { ref_from_memory::<BFCogGoal>(addr) }.load(std::ptr::null(), version)
    } else {
        live_support::real::load(addr, std::ptr::null(), version)
    };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();
    (res, consumed)
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

/// `BFCOGGOAL_SAVE_LOAD_LIVE`: byte-compares `save` through `io_redirect`, and compares `load` across save versions
/// below `0x22`, below `0x35`, below `0x48`, below `0x56`, and current (`0x60`), plus truncated streams.
pub(crate) fn run_bfcoggoal_save_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFCOGGOAL_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some((_live_tile, gx, gy)) = first_live_tile() else {
        failures.push("live world has no tiles".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let real_buf = CogBuf::new_zeroed();
    let port_buf = CogBuf::new_zeroed();
    let r = real_buf.addr();
    let p = port_buf.addr();
    live_support::real::construct(r);
    port_buf.as_ref().construct();

    // Populate fields for save comparison
    let vt = fake_goal_vtable();
    let mut fake_g_r = [vt.as_ptr() as u32, 0, r, 1, 0];
    let mut fake_g_p = [vt.as_ptr() as u32, 0, p, 1, 0];
    let mut fake_sg_r = [vt.as_ptr() as u32, 0, r, 0, 0];
    let mut fake_sg_p = [vt.as_ptr() as u32, 0, p, 0, 0];

    for addr in [r, p] {
        save_to_memory(addr + 0x14, 1i32);
        save_to_memory(addr + 0x18, 0i32);
        save_to_memory(addr + 0x1c, 1234u32);
        save_to_memory(addr + 0x20, 5678u32);
        save_to_memory(addr + 0x2c, gx * 64 + 10);
        save_to_memory(addr + 0x30, gy * 64 + 20);
        save_to_memory(addr + 0x34, 32i32);
        save_to_memory(addr + 0x38, gx * 64 + 5);
        save_to_memory(addr + 0x3c, gy * 64 + 15);
        save_to_memory(addr + 0x40, 16i32);
        save_to_memory(addr + 0x44, 0x1122_3344u32);
        save_to_memory(addr + 0x48, 0x5566_7788u32);
        save_to_memory(addr + 0x4c, 1u8);
        save_to_memory(addr + 0x4d, 0u8);
    }

    // 1. Save with null goals
    let (r_ok, r_bytes_null) = capture_save(r, false);
    let (p_ok, p_bytes_null) = capture_save(p, true);
    if r_ok != p_ok || !r_ok || r_bytes_null != p_bytes_null {
        failures.push(format!("save(null goals): real=({r_ok}, len={}) port=({p_ok}, len={})", r_bytes_null.len(), p_bytes_null.len()));
    }

    // 2. Save with active goals (type 1 and type 0 -> BFOldGoal on reload!)
    save_to_memory(r + 0x50, fake_g_r.as_mut_ptr() as u32);
    save_to_memory(p + 0x50, fake_g_p.as_mut_ptr() as u32);
    save_to_memory(r + 0x54, fake_sg_r.as_mut_ptr() as u32);
    save_to_memory(p + 0x54, fake_sg_p.as_mut_ptr() as u32);

    let (r_ok, r_bytes_active) = capture_save(r, false);
    let (p_ok, p_bytes_active) = capture_save(p, true);
    if r_ok != p_ok || !r_ok || r_bytes_active != p_bytes_active {
        failures.push(format!("save(active goals): real=({r_ok}, len={}) port=({p_ok}, len={})", r_bytes_active.len(), p_bytes_active.len()));
    }

    save_to_memory(r + 0x50, 0u32);
    save_to_memory(p + 0x50, 0u32);
    save_to_memory(r + 0x54, 0u32);
    save_to_memory(p + 0x54, 0u32);
    live_support::real::destruct(r);
    port_buf.as_ref().destruct();

    // Helper to compare load on fresh twin BFCogGoals
    let mut compare_load = |label: &str, bytes: &[u8], version: u32| {
        let rb = CogBuf::new_zeroed();
        let pb = CogBuf::new_zeroed();
        let ra = rb.addr();
        let pa = pb.addr();
        live_support::real::construct(ra);
        pb.as_ref().construct();

        let (r_ok, r_pos) = replay_load(ra, bytes, version, false);
        let (p_ok, p_pos) = replay_load(pa, bytes, version, true);
        if r_ok != p_ok || r_pos != p_pos {
            failures.push(format!("load({label}, v={version:#x}): real=({r_ok},{r_pos}) != port=({p_ok},{p_pos})"));
        }
        check_equal(&format!("load({label}, v={version:#x})"), ra, pa, &mut failures);

        // Both real and port goals were allocated by vanilla factory -> both destructors free them via vtable[0].
        live_support::real::destruct(ra);
        pb.as_ref().destruct();
    };

    // Version <= 0x22: empty stream succeeds, zeroes set_time/field_48/goal/sub_goal
    compare_load("below_0x22", &[], 0x20);
    compare_load("exact_0x22", &[], 0x22);

    // Version 0x30 (> 0x22, < 0x35, < 0x48, < 0x56): 4 ids + 2D grid + 2D sub-grid + 2 done bytes
    let mut v30 = Vec::new();
    push_i32(&mut v30, 1);
    push_i32(&mut v30, 2);
    push_u32(&mut v30, 100);
    push_u32(&mut v30, 200);
    push_i32(&mut v30, gx);
    push_i32(&mut v30, gy);
    push_i32(&mut v30, gx + 1);
    push_i32(&mut v30, gy + 1);
    v30.push(1);
    v30.push(0);
    compare_load("v0x30_valid_tiles", &v30, 0x30);

    // Version 0x40 (>= 0x35, < 0x48, < 0x56): adds set_time + field_48
    let mut v40 = v30.clone();
    push_u32(&mut v40, 0x1234);
    push_u32(&mut v40, 0x5678);
    compare_load("v0x40_with_time", &v40, 0x40);

    // Version 0x50 (>= 0x48, < 0x56): adds goal_type and sub_type (use BFOldGoal ids 1 and -1, plus mismatched goal_type=0 != goal_id=1)
    let mut v50 = v40.clone();
    push_i32(&mut v50, 0); // goal_type=0 != goal_id=1 -> sets aborted=1 on goal!
    push_i32(&mut v50, -1); // no sub_goal
    compare_load("v0x50_mismatched_goal", &v50, 0x50);

    // Version 0x50 with NO_POSITION in 2D tile slot (gx/gy = NO_POSITION)
    let none = no_position();
    let mut v50_none = Vec::new();
    push_i32(&mut v50_none, 1);
    push_i32(&mut v50_none, 0);
    push_u32(&mut v50_none, 0);
    push_u32(&mut v50_none, 0);
    push_i32(&mut v50_none, none.x);
    push_i32(&mut v50_none, none.y);
    push_i32(&mut v50_none, none.x);
    push_i32(&mut v50_none, none.y);
    v50_none.push(0);
    v50_none.push(0);
    push_u32(&mut v50_none, 10);
    push_u32(&mut v50_none, 20);
    push_i32(&mut v50_none, -1);
    push_i32(&mut v50_none, -1);
    compare_load("v0x50_no_position", &v50_none, 0x50);

    // Current version (>= 0x56): round-trip captured save bytes (null goals, active goals, truncated)
    compare_load("current_null_goals", &r_bytes_null, 0x60);
    compare_load("current_active_goals", &r_bytes_active, 0x60);
    compare_load("current_truncated_mid", &r_bytes_active[..20], 0x60);
    compare_load("current_truncated_before_sub", &r_bytes_active[..r_bytes_active.len() - 2], 0x60);

    finish_test(test_name, failures, failure_log)
}

// ---- BFGoal live comparison tests ----------------------------------------------------------------------------------

/// `BFGOAL_DETOURS_ENABLED`: all 28 detourable `BFGoal` entries report enabled (`getType` is 4 bytes and stays vanilla).
pub(crate) fn run_bfgoal_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFGOAL_DETOURS_ENABLED";
    let status = live_support::goal_detour_status();
    let mut failures = Vec::new();
    if status.len() != 28 {
        failures.push(format!("expected 28 BFGoal detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct GoalHeaderSnapshot {
    vtable: u32,
    unit: u32,
    cog_goal: u32,
    id: i32,
    aborted: u8,
}

fn snapshot_goal_header(addr: u32) -> GoalHeaderSnapshot {
    GoalHeaderSnapshot {
        vtable: get_from_memory(addr),
        unit: get_from_memory(addr + 0x4),
        cog_goal: get_from_memory(addr + 0x8),
        id: get_from_memory(addr + 0xc),
        aborted: get_from_memory(addr + 0x10),
    }
}

/// `BFGOAL_LIFECYCLE_AND_ACCESSORS_LIVE`: real-vs-port comparison for `BFGoal` construct/destruct, setters/getters,
/// duration checks, `hasTarget`, `reachedTarget`, `getTargetEntity`, `reset`, `resetSub` overloads, `clear`,
/// `clearTarget`, `invalidateTarget`, and `isValid`.
pub(crate) fn run_bfgoal_lifecycle_and_accessors_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "BFGOAL_LIFECYCLE_AND_ACCESSORS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let Some((tile, gx, gy)) = first_live_tile() else {
        failures.push("could not locate live map tile".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    // Twin fake units with embedded BFCogGoal at +0x15c and entity pos at +0x114 / move mode at +0x1bc.
    let mut unit_r = FakeObject::<class::ZtAnimal>::new();
    let mut unit_p = FakeObject::<class::ZtAnimal>::new();
    let unit_r_addr = unit_r.as_mut_ptr() as u32;
    let unit_p_addr = unit_p.as_mut_ptr() as u32;
    let cog_r_addr = unit_r_addr + 0x15c;
    let cog_p_addr = unit_p_addr + 0x15c;

    live_support::real::construct(cog_r_addr);
    unsafe { ref_from_memory::<BFCogGoal>(cog_p_addr) }.construct();
    save_to_memory(cog_r_addr + 0x58, unit_r_addr);
    save_to_memory(cog_p_addr + 0x58, unit_p_addr);

    let mut goal_r_buf = Box::new([0xAAu8; 0x14]);
    let mut goal_p_buf = Box::new([0xAAu8; 0x14]);
    let goal_r_addr = goal_r_buf.as_mut_ptr() as u32;
    let goal_p_addr = goal_p_buf.as_mut_ptr() as u32;
    let goal_p = unsafe { ref_from_memory::<BFGoal>(goal_p_addr) };

    // 1. Constructor
    let r_ret = live_support::real_goal::construct(goal_r_addr, unit_r_addr, 105);
    let p_ret = goal_p.construct(unit_p_addr, 105) as u32;
    if r_ret != goal_r_addr || p_ret != goal_p_addr {
        failures.push(format!("construct return mismatch: real={r_ret:#x}, port={p_ret:#x}"));
    }
    let hr = snapshot_goal_header(goal_r_addr);
    let hp = snapshot_goal_header(goal_p_addr);
    if hr.vtable != hp.vtable || hr.id != hp.id || hr.aborted != hp.aborted || hr.unit != unit_r_addr || hp.unit != unit_p_addr || hr.cog_goal != cog_r_addr || hp.cog_goal != cog_p_addr {
        failures.push(format!("construct header mismatch: real={hr:?}, port={hp:?}"));
    }

    // 2. setDone / getDone
    for done in [true, false, true] {
        live_support::real_goal::set_done(goal_r_addr, done);
        goal_p.set_done_for(GoalKind::Main, done);
        let r_done = live_support::real_goal::get_done(goal_r_addr);
        let p_done = goal_p.get_done_for(GoalKind::Main);
        if r_done != p_done || r_done != done {
            failures.push(format!("set_done/get_done({done}): real={r_done}, port={p_done}"));
        }
    }

    // 3. setGoalTile / getGoalTile / hasTarget
    for t in [tile, 0u32] {
        live_support::real_goal::set_goal_tile(goal_r_addr, t);
        goal_p.set_goal_tile_for(GoalKind::Main, t);
        let rt = live_support::real_goal::get_goal_tile(goal_r_addr);
        let pt = goal_p.get_goal_tile_for(GoalKind::Main);
        let r_has = live_support::real_goal::has_target(goal_r_addr);
        let p_has = goal_p.has_target_for(GoalKind::Main);
        if rt != pt || r_has != p_has {
            failures.push(format!("set_goal_tile({t:#x}): tile=({rt:#x},{pt:#x}) has=({r_has},{p_has})"));
        }
    }

    // 4. setGoalTargetPos / getGoalTargetPos
    let pos_val = IVec3::new(gx * 64 + 12, gy * 64 + 34, 32);
    let none = no_position();
    for pos in [pos_val, none] {
        live_support::real_goal::set_goal_target_pos(goal_r_addr, &pos);
        goal_p.set_goal_target_pos_for(GoalKind::Main, &pos as *const IVec3 as u32);
        let mut r_out = IVec3::ZERO;
        let mut p_out = IVec3::ZERO;
        let r_ptr = live_support::real_goal::get_goal_target_pos(goal_r_addr, &mut r_out);
        let p_ptr = goal_p.get_goal_target_pos_for(GoalKind::Main, &mut p_out);
        if r_out != p_out || r_ptr != &r_out as *const IVec3 || p_ptr != &p_out as *const IVec3 {
            failures.push(format!("target_pos({pos:?}): real={r_out:?}, port={p_out:?}"));
        }
    }

    // 5. setGoalTargetGridPos / getGoalTargetGridPos
    for grid in [IVec3::new(gx, gy, 2), IVec3::new(gx, gy, -1), none] {
        live_support::real_goal::set_goal_target_grid_pos(goal_r_addr, &grid);
        goal_p.set_goal_target_grid_pos_for(GoalKind::Main, &grid as *const IVec3 as u32);
        let mut r_out = IVec3::ZERO;
        let mut p_out = IVec3::ZERO;
        live_support::real_goal::get_goal_target_grid_pos(goal_r_addr, &mut r_out);
        goal_p.get_goal_target_grid_pos_for(GoalKind::Main, &mut p_out);
        if r_out != p_out {
            failures.push(format!("target_grid_pos({grid:?}): real={r_out:?}, port={p_out:?}"));
        }
    }

    // 6. setGoalID / getGoalID / getTargetEntity / hasTarget
    for id in [0i32, 0x1234_5678] {
        live_support::real_goal::set_goal_id(goal_r_addr, id);
        goal_p.set_goal_id_for(GoalKind::Main, id);
        let r_id = live_support::real_goal::get_goal_id(goal_r_addr);
        let p_id = goal_p.get_goal_id_for(GoalKind::Main);
        let r_ent = live_support::real_goal::get_target_entity(goal_r_addr);
        let p_ent = goal_p.get_target_entity_for(GoalKind::Main);
        let r_has = live_support::real_goal::has_target(goal_r_addr);
        let p_has = goal_p.has_target_for(GoalKind::Main);
        if r_id != p_id || r_ent != p_ent || r_has != p_has {
            failures.push(format!("goal_id({id}): id=({r_id},{p_id}) ent=({r_ent:#x},{p_ent:#x}) has=({r_has},{p_has})"));
        }
    }

    // 7. reachedTarget (unit pos at target vs away)
    let target_p = IVec3::new(gx * 64 + 32, gy * 64 + 32, 0);
    live_support::real_goal::set_goal_target_pos(goal_r_addr, &target_p);
    goal_p.set_goal_target_pos_for(GoalKind::Main, &target_p as *const IVec3 as u32);
    for unit_pos in [target_p, IVec3::new(0, 0, 0)] {
        save_to_memory(unit_r_addr + 0x114, unit_pos);
        save_to_memory(unit_p_addr + 0x114, unit_pos);
        let r_reached = live_support::real_goal::reached_target(goal_r_addr);
        let p_reached = goal_p.reached_target();
        if r_reached != p_reached {
            failures.push(format!("reached_target({unit_pos:?}): real={r_reached}, port={p_reached}"));
        }
    }

    // 8. setDuration / checkDuration against live ZTAIMgr clock
    const GLOBAL_ZTAIMGR_RVA: u32 = 0x0023_8098;
    let ai_mgr: u32 = get_from_memory(base() + GLOBAL_ZTAIMGR_RVA);
    if ai_mgr != 0 {
        let clock: u32 = get_from_memory(ai_mgr + 0xec);
        for (elapsed, duration) in [(5u32, 10u32), (10, 10), (11, 10), (0, 0), (1, 0)] {
            let set_time = clock.wrapping_sub(elapsed);
            save_to_memory(cog_r_addr + 0x44, set_time);
            save_to_memory(cog_p_addr + 0x44, set_time);
            live_support::real_goal::set_duration(goal_r_addr, duration);
            goal_p.set_duration(duration);
            let r_chk = live_support::real_goal::check_duration(goal_r_addr);
            let p_chk = goal_p.check_duration();
            if r_chk != p_chk {
                failures.push(format!("check_duration(elapsed={elapsed}, dur={duration}): real={r_chk}, port={p_chk}"));
            }
        }
    }

    // 9. isValid (matching vs mismatched cog.goal_id)
    for cog_goal_id in [105i32, 106, 0] {
        save_to_memory(cog_r_addr + 0x14, cog_goal_id);
        save_to_memory(cog_p_addr + 0x14, cog_goal_id);
        let r_valid = live_support::real_goal::is_valid(goal_r_addr);
        let p_valid = goal_p.is_valid_for(GoalKind::Main);
        if r_valid != p_valid {
            failures.push(format!("is_valid(cog_goal_id={cog_goal_id}): real={r_valid}, port={p_valid}"));
        }
    }

    // 10. reset, resetSub_0 (target/tile), resetSub_1 (pos), getSubType, getSubGoal
    let mut dummy_sub_r = FakeObject::<class::AnyGoal>::new();
    let mut dummy_sub_p = FakeObject::<class::AnyGoal>::new();
    let dummy_sub_r_addr = dummy_sub_r.as_mut_ptr() as u32;
    let dummy_sub_p_addr = dummy_sub_p.as_mut_ptr() as u32;
    save_to_memory(cog_r_addr + 0x54, dummy_sub_r_addr);
    save_to_memory(cog_p_addr + 0x54, dummy_sub_p_addr);
    save_to_memory(cog_r_addr + 0x4d, 1u8);
    save_to_memory(cog_p_addr + 0x4d, 1u8);

    let check_twin_cog = |label: &str, failures: &mut Vec<String>| {
        let mut r = snapshot(cog_r_addr);
        let mut p = snapshot(cog_p_addr);
        if r.owner != unit_r_addr || p.owner != unit_p_addr {
            failures.push(format!("{label}: owner changed: real={:#x}, port={:#x}", r.owner, p.owner));
        }
        r.owner = 0;
        p.owner = 0;
        if r != p {
            failures.push(format!("{label}: real={r:?} != port={p:?}"));
        }
    };

    live_support::real_goal::reset_sub_0(goal_r_addr, 7, 99, tile);
    goal_p.reset_sub_target(7, 99, tile);
    if live_support::real_goal::get_sub_type(goal_r_addr) != goal_p.get_sub_type()
        || (live_support::real_goal::get_sub_goal(goal_r_addr) != dummy_sub_r_addr)
        || (goal_p.get_sub_goal() != dummy_sub_p_addr)
        || get_from_memory::<u8>(dummy_sub_r_addr + 0x10) != get_from_memory::<u8>(dummy_sub_p_addr + 0x10)
    {
        failures.push("reset_sub_0 / get_sub_type / get_sub_goal mismatch".to_string());
    }
    check_twin_cog("after_reset_sub_0", &mut failures);

    // Reset aborted byte on dummy sub-goals and test reset_sub_1 (pos)
    save_to_memory(dummy_sub_r_addr + 0x10, 0u8);
    save_to_memory(dummy_sub_p_addr + 0x10, 0u8);
    save_to_memory(cog_r_addr + 0x4d, 1u8);
    save_to_memory(cog_p_addr + 0x4d, 1u8);
    live_support::real_goal::reset_sub_1(goal_r_addr, 12, &pos_val);
    goal_p.reset_sub_pos(12, &pos_val as *const IVec3 as u32);
    check_twin_cog("after_reset_sub_1", &mut failures);

    // Clear dummy sub_goal before reset/clear so destructor won't try to delete stack/box memory
    save_to_memory(cog_r_addr + 0x54, 0u32);
    save_to_memory(cog_p_addr + 0x54, 0u32);

    live_support::real_goal::reset(goal_r_addr, 110, 77, tile);
    goal_p.reset(110, 77, tile);
    // Align set_time in case clock ticked between calls
    let st_r: u32 = get_from_memory(cog_r_addr + 0x44);
    save_to_memory(cog_p_addr + 0x44, st_r);
    check_twin_cog("after_reset", &mut failures);

    // 11. invalidateTarget -> virtual clearTarget, and clear
    live_support::real_goal::invalidate_target(goal_r_addr);
    goal_p.invalidate_target();
    check_twin_cog("after_invalidate_target", &mut failures);

    live_support::real_goal::set_goal_id(goal_r_addr, 55);
    goal_p.set_goal_id_for(GoalKind::Main, 55);
    live_support::real_goal::clear_target(goal_r_addr);
    goal_p.clear_target_for(GoalKind::Main);
    check_twin_cog("after_clear_target", &mut failures);

    live_support::real_goal::clear(goal_r_addr);
    goal_p.clear_for(GoalKind::Main);
    let st_r: u32 = get_from_memory(cog_r_addr + 0x44);
    save_to_memory(cog_p_addr + 0x44, st_r);
    check_twin_cog("after_clear", &mut failures);

    // 12. destructor_0 and destructor_1 (flags=0 and flags=1 on operator_new memory)
    save_to_memory(goal_r_addr, 0x1111_2222u32);
    save_to_memory(goal_p_addr, 0x1111_2222u32);
    live_support::real_goal::destructor_0(goal_r_addr);
    goal_p.destruct_in_place();
    if get_from_memory::<u32>(goal_r_addr) != get_from_memory::<u32>(goal_p_addr) {
        failures.push("destructor_0 vtable mismatch".to_string());
    }

    save_to_memory(goal_r_addr, 0x3333_4444u32);
    save_to_memory(goal_p_addr, 0x3333_4444u32);
    let r_d1 = live_support::real_goal::destructor_1(goal_r_addr, 0);
    let p_d1 = goal_p.scalar_deleting_destruct(0) as u32;
    if r_d1 != goal_r_addr || p_d1 != goal_p_addr || get_from_memory::<u32>(goal_r_addr) != get_from_memory::<u32>(goal_p_addr) {
        failures.push("destructor_1(0) mismatch".to_string());
    }

    // flags=1 on vanilla operator_new allocations
    let heap_r = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
    live_support::real_goal::construct(heap_r, unit_r_addr, 100);
    unsafe { ref_from_memory::<BFGoal>(heap_p) }.construct(unit_p_addr, 100);
    let r_del = live_support::real_goal::destructor_1(heap_r, 1);
    let p_del = unsafe { ref_from_memory::<BFGoal>(heap_p) }.scalar_deleting_destruct(1) as u32;
    if r_del != heap_r || p_del != heap_p {
        failures.push("destructor_1(1) return pointer mismatch".to_string());
    }

    // Teardown twin BFCogGoals
    live_support::real::destruct(cog_r_addr);
    unsafe { ref_from_memory::<BFCogGoal>(cog_p_addr) }.destruct();

    finish_test(test_name, failures, failure_log)
}

// ---- fake BFGoal vtable for BFGoal::update live comparison ---------------------------------------------------------

static UPDATE_LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static UPDATE_DONE: Mutex<bool> = Mutex::new(false);
static UPDATE_SET_DONE_IN_CHECK: Mutex<bool> = Mutex::new(false);
static UPDATE_VALID: Mutex<bool> = Mutex::new(true);

extern "thiscall" fn fake_upd_get_done(_this: u32) -> u32 {
    let done = *UPDATE_DONE.lock().unwrap();
    UPDATE_LOG.lock().unwrap().push(if done { "getDone=1" } else { "getDone=0" });
    0xDEAD_BE00 | done as u32
}

extern "thiscall" fn fake_upd_check_done(_this: u32) {
    UPDATE_LOG.lock().unwrap().push("checkDone");
    if *UPDATE_SET_DONE_IN_CHECK.lock().unwrap() {
        *UPDATE_DONE.lock().unwrap() = true;
    }
}

extern "thiscall" fn fake_upd_is_valid(_this: u32) -> u32 {
    let valid = *UPDATE_VALID.lock().unwrap();
    UPDATE_LOG.lock().unwrap().push(if valid { "isValid=1" } else { "isValid=0" });
    0xCAFE_BA00 | valid as u32
}

extern "thiscall" fn fake_upd_decide(_this: u32) {
    UPDATE_LOG.lock().unwrap().push("decide");
}

extern "thiscall" fn fake_upd_complete(_this: u32) {
    UPDATE_LOG.lock().unwrap().push("complete");
}

/// `BFGOAL_UPDATE_LIVE`: compares all four branches of `BFGoal::update` against vanilla, including garbage upper bytes
/// in `getDone` / `isValid` returns.
pub(crate) fn run_bfgoal_update_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFGOAL_UPDATE_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let mut vtable = [0u32; 34];
    vtable[(goal_slots::DECIDE / 4) as usize] = fake_upd_decide as *const () as u32;
    vtable[(goal_slots::CHECK_DONE / 4) as usize] = fake_upd_check_done as *const () as u32;
    vtable[(goal_slots::COMPLETE / 4) as usize] = fake_upd_complete as *const () as u32;
    vtable[(goal_slots::GET_DONE / 4) as usize] = fake_upd_get_done as *const () as u32;
    vtable[(goal_slots::IS_VALID / 4) as usize] = fake_upd_is_valid as *const () as u32;

    let cases = [
        ("not_done_valid_decide", false, false, true),
        ("not_done_becomes_done_complete", false, true, true),
        ("already_done_valid_complete", true, false, true),
        ("invalid_sets_aborted", false, false, false),
    ];

    for (label, init_done, set_done_in_check, valid) in cases {
        let mut goal_r = FakeObject::<class::AnyGoal>::new();
        let mut goal_p = FakeObject::<class::AnyGoal>::new();
        let r_addr = goal_r.as_mut_ptr() as u32;
        let p_addr = goal_p.as_mut_ptr() as u32;
        save_to_memory(r_addr, vtable.as_ptr() as u32);
        save_to_memory(p_addr, vtable.as_ptr() as u32);

        *UPDATE_DONE.lock().unwrap() = init_done;
        *UPDATE_SET_DONE_IN_CHECK.lock().unwrap() = set_done_in_check;
        *UPDATE_VALID.lock().unwrap() = valid;
        UPDATE_LOG.lock().unwrap().clear();
        live_support::real_goal::update(r_addr);
        let r_log = UPDATE_LOG.lock().unwrap().clone();
        let r_aborted: u8 = get_from_memory(r_addr + 0x10);

        *UPDATE_DONE.lock().unwrap() = init_done;
        *UPDATE_SET_DONE_IN_CHECK.lock().unwrap() = set_done_in_check;
        *UPDATE_VALID.lock().unwrap() = valid;
        UPDATE_LOG.lock().unwrap().clear();
        unsafe { ref_from_memory::<BFGoal>(p_addr) }.update();
        let p_log = UPDATE_LOG.lock().unwrap().clone();
        let p_aborted: u8 = get_from_memory(p_addr + 0x10);

        if r_log != p_log || r_aborted != p_aborted {
            failures.push(format!(
                "{label}: real=({r_log:?}, aborted={r_aborted}) != port=({p_log:?}, aborted={p_aborted})"
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ---- BFSubGoal / BFOldGoal / BFOldSubGoal live comparison tests ----------------------------------------------------

/// `BFSUBGOAL_DETOURS_ENABLED`: all 18 `BFSubGoal` detours report enabled.
pub(crate) fn run_bfsubgoal_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFSUBGOAL_DETOURS_ENABLED";
    let status = live_support::sub_goal_detour_status();
    let mut failures = Vec::new();
    if status.len() != 18 {
        failures.push(format!("expected 18 BFSubGoal detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

/// `BFOLDGOAL_DETOURS_ENABLED`: all 5 `BFOldGoal` detours report enabled.
pub(crate) fn run_bfoldgoal_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOLDGOAL_DETOURS_ENABLED";
    let status = live_support::old_goal_detour_status();
    let mut failures = Vec::new();
    if status.len() != 5 {
        failures.push(format!("expected 5 BFOldGoal detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

/// `BFOLDSUBGOAL_DETOURS_ENABLED`: all 3 `BFOldSubGoal` detours report enabled.
pub(crate) fn run_bfoldsubgoal_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFOLDSUBGOAL_DETOURS_ENABLED";
    let status = live_support::old_sub_goal_detour_status();
    let mut failures = Vec::new();
    if status.len() != 3 {
        failures.push(format!("expected 3 BFOldSubGoal detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

/// `BFSUBGOAL_LIFECYCLE_AND_ACCESSORS_LIVE`: real-vs-port comparison for all 18 `BFSubGoal` entries.
pub(crate) fn run_bfsubgoal_lifecycle_and_accessors_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "BFSUBGOAL_LIFECYCLE_AND_ACCESSORS_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let Some((tile, gx, gy)) = first_live_tile() else {
        failures.push("could not locate live map tile".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let mut unit_r = FakeObject::<class::AnyUnit>::new();
    let mut unit_p = FakeObject::<class::AnyUnit>::new();
    let unit_r_addr = unit_r.as_mut_ptr() as u32;
    let unit_p_addr = unit_p.as_mut_ptr() as u32;
    let cog_r_addr = unit_r_addr + 0x15c;
    let cog_p_addr = unit_p_addr + 0x15c;

    live_support::real::construct(cog_r_addr);
    unsafe { ref_from_memory::<BFCogGoal>(cog_p_addr) }.construct();
    save_to_memory(cog_r_addr + 0x58, unit_r_addr);
    save_to_memory(cog_p_addr + 0x58, unit_p_addr);

    let mut sub_r_buf = Box::new([0xAAu8; 0x18]);
    let mut sub_p_buf = Box::new([0xAAu8; 0x18]);
    let sub_r_addr = sub_r_buf.as_mut_ptr() as u32;
    let sub_p_addr = sub_p_buf.as_mut_ptr() as u32;
    let sub_p = unsafe { ref_from_memory::<BFGoal>(sub_p_addr) };

    // 1. Constructor
    let r_ret = live_support::real_sub_goal::construct(sub_r_addr, unit_r_addr, 7);
    let p_ret = sub_p.construct_subclass(BFSUBGOAL_VTABLE_RVA, unit_p_addr, 7) as u32;
    if r_ret != sub_r_addr || p_ret != sub_p_addr {
        failures.push(format!("construct return mismatch: real={r_ret:#x}, port={p_ret:#x}"));
    }
    let hr = snapshot_goal_header(sub_r_addr);
    let hp = snapshot_goal_header(sub_p_addr);
    if hr.vtable != hp.vtable
        || hr.id != hp.id
        || hr.aborted != hp.aborted
        || hr.unit != unit_r_addr
        || hp.unit != unit_p_addr
        || hr.cog_goal != cog_r_addr
        || hp.cog_goal != cog_p_addr
    {
        failures.push(format!("construct header mismatch: real={hr:?}, port={hp:?}"));
    }

    // 2. setDone / getDone
    for done in [true, false, true] {
        live_support::real_sub_goal::set_done(sub_r_addr, done);
        sub_p.set_done_for(GoalKind::Sub, done);
        let r_done = live_support::real_sub_goal::get_done(sub_r_addr);
        let p_done = sub_p.get_done_for(GoalKind::Sub);
        if r_done != p_done || r_done != done {
            failures.push(format!("set_done/get_done({done}): real={r_done}, port={p_done}"));
        }
    }

    // 3. setGoalTile / getGoalTile / hasTarget
    for t in [tile, 0u32] {
        live_support::real_sub_goal::set_goal_tile(sub_r_addr, t);
        sub_p.set_goal_tile_for(GoalKind::Sub, t);
        let rt = live_support::real_sub_goal::get_goal_tile(sub_r_addr);
        let pt = sub_p.get_goal_tile_for(GoalKind::Sub);
        let r_has = live_support::real_sub_goal::has_target(sub_r_addr);
        let p_has = sub_p.has_target_for(GoalKind::Sub);
        if rt != pt || r_has != p_has {
            failures.push(format!("set_goal_tile({t:#x}): tile=({rt:#x},{pt:#x}) has=({r_has},{p_has})"));
        }
    }

    // 4. setGoalTargetPos / getGoalTargetPos
    let pos_val = IVec3::new(gx * 64 + 12, gy * 64 + 34, 32);
    let none = no_position();
    for pos in [pos_val, none] {
        live_support::real_sub_goal::set_goal_target_pos(sub_r_addr, &pos);
        sub_p.set_goal_target_pos_for(GoalKind::Sub, &pos as *const IVec3 as u32);
        let mut r_out = IVec3::ZERO;
        let mut p_out = IVec3::ZERO;
        let r_ptr = live_support::real_sub_goal::get_goal_target_pos(sub_r_addr, &mut r_out);
        let p_ptr = sub_p.get_goal_target_pos_for(GoalKind::Sub, &mut p_out);
        if r_out != p_out || r_ptr != &r_out as *const IVec3 || p_ptr != &p_out as *const IVec3 {
            failures.push(format!("target_pos({pos:?}): real={r_out:?}, port={p_out:?}"));
        }
    }

    // 5. setGoalTargetGridPos / getGoalTargetGridPos
    for grid in [IVec3::new(gx, gy, 2), IVec3::new(gx, gy, -1), none] {
        live_support::real_sub_goal::set_goal_target_grid_pos(sub_r_addr, &grid);
        sub_p.set_goal_target_grid_pos_for(GoalKind::Sub, &grid as *const IVec3 as u32);
        let mut r_out = IVec3::ZERO;
        let mut p_out = IVec3::ZERO;
        let r_ptr = live_support::real_sub_goal::get_goal_target_grid_pos(sub_r_addr, &mut r_out);
        let p_ptr = sub_p.get_goal_target_grid_pos_for(GoalKind::Sub, &mut p_out);
        if r_out != p_out || r_ptr != &r_out as *const IVec3 || p_ptr != &p_out as *const IVec3 {
            failures.push(format!("target_grid_pos({grid:?}): real={r_out:?}, port={p_out:?}"));
        }
    }

    // 6. setGoalID / getGoalID / getTargetEntity / hasTarget
    for id in [0i32, 0x1234_5678] {
        live_support::real_sub_goal::set_goal_id(sub_r_addr, id);
        sub_p.set_goal_id_for(GoalKind::Sub, id);
        let r_id = live_support::real_sub_goal::get_goal_id(sub_r_addr);
        let p_id = sub_p.get_goal_id_for(GoalKind::Sub);
        let r_ent = live_support::real_sub_goal::get_target_entity(sub_r_addr);
        let p_ent = sub_p.get_target_entity_for(GoalKind::Sub);
        let r_has = live_support::real_sub_goal::has_target(sub_r_addr);
        let p_has = sub_p.has_target_for(GoalKind::Sub);
        if r_id != p_id || r_ent != p_ent || r_has != p_has {
            failures.push(format!("goal_id({id}): id=({r_id},{p_id}) ent=({r_ent:#x},{p_ent:#x}) has=({r_has},{p_has})"));
        }
    }

    // 7. reachedTarget across move_mode 0 (tile), 1 (world pos), and 3 (grid pos)
    let target_p = IVec3::new(gx * 64 + 32, gy * 64 + 32, 16);
    live_support::real_sub_goal::set_goal_target_pos(sub_r_addr, &target_p);
    sub_p.set_goal_target_pos_for(GoalKind::Sub, &target_p as *const IVec3 as u32);
    for move_mode in [0i32, 1, 3] {
        save_to_memory(unit_r_addr + 0x1bc, move_mode);
        save_to_memory(unit_p_addr + 0x1bc, move_mode);
        for unit_pos in [target_p, IVec3::new(gx * 64 + 10, gy * 64 + 10, 16), IVec3::new(0, 0, 0)] {
            save_to_memory(unit_r_addr + 0x114, unit_pos);
            save_to_memory(unit_p_addr + 0x114, unit_pos);
            // Set BFEntity tile field (+0x120) for move_mode 0 getTile fallback if needed
            let ent_tile = if unit_pos.x / 64 == gx && unit_pos.y / 64 == gy { tile } else { 0u32 };
            save_to_memory(unit_r_addr + 0x120, ent_tile);
            save_to_memory(unit_p_addr + 0x120, ent_tile);
            let r_reached = live_support::real_sub_goal::reached_target(sub_r_addr);
            let p_reached = sub_p.reached_target_for(GoalKind::Sub);
            if r_reached != p_reached {
                failures.push(format!(
                    "reached_target(mode={move_mode}, pos={unit_pos:?}): real={r_reached}, port={p_reached}"
                ));
            }
        }
    }

    // 8. isValid (matching vs mismatched cog.sub_goal_id)
    for sub_id in [7i32, 8, 0] {
        save_to_memory(cog_r_addr + 0x18, sub_id);
        save_to_memory(cog_p_addr + 0x18, sub_id);
        let r_valid = live_support::real_sub_goal::is_valid(sub_r_addr);
        let p_valid = sub_p.is_valid_for(GoalKind::Sub);
        if r_valid != p_valid {
            failures.push(format!("is_valid(sub_id={sub_id}): real={r_valid}, port={p_valid}"));
        }
    }

    // 9. clearTarget and clear (with active sub_goal pointer to check aborted flag)
    let mut dummy_sub_r = FakeObject::<class::AnyGoal>::new();
    let mut dummy_sub_p = FakeObject::<class::AnyGoal>::new();
    let dummy_sub_r_addr = dummy_sub_r.as_mut_ptr() as u32;
    let dummy_sub_p_addr = dummy_sub_p.as_mut_ptr() as u32;
    save_to_memory(cog_r_addr + 0x54, dummy_sub_r_addr);
    save_to_memory(cog_p_addr + 0x54, dummy_sub_p_addr);
    save_to_memory(cog_r_addr + 0x18, 7i32);
    save_to_memory(cog_p_addr + 0x18, 7i32);
    save_to_memory(cog_r_addr + 0x4d, 1u8);
    save_to_memory(cog_p_addr + 0x4d, 1u8);

    let check_twin_cog = |label: &str, failures: &mut Vec<String>| {
        let mut r = snapshot(cog_r_addr);
        let mut p = snapshot(cog_p_addr);
        r.owner = 0;
        p.owner = 0;
        if r != p {
            failures.push(format!("{label}: real={r:?} != port={p:?}"));
        }
    };

    live_support::real_sub_goal::clear_target(sub_r_addr);
    sub_p.clear_target_for(GoalKind::Sub);
    check_twin_cog("after_clear_target", &mut failures);

    live_support::real_sub_goal::set_goal_id(sub_r_addr, 44);
    sub_p.set_goal_id_for(GoalKind::Sub, 44);
    live_support::real_sub_goal::clear(sub_r_addr);
    sub_p.clear_for(GoalKind::Sub);
    check_twin_cog("after_clear", &mut failures);

    save_to_memory(cog_r_addr + 0x54, 0u32);
    save_to_memory(cog_p_addr + 0x54, 0u32);

    // 10. destructor (flags=0 in-place and flags=1 on vanilla operator_new memory)
    let r_d0 = live_support::real_sub_goal::destructor(sub_r_addr, 0);
    let p_d0 = sub_p.scalar_deleting_destruct(0) as u32;
    if r_d0 != sub_r_addr || p_d0 != sub_p_addr || get_from_memory::<u32>(sub_r_addr) != get_from_memory::<u32>(sub_p_addr) {
        failures.push("destructor(0) mismatch".to_string());
    }

    let heap_r = unsafe { OPERATOR_NEW.original()(0x18) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(0x18) } as u32;
    live_support::real_sub_goal::construct(heap_r, unit_r_addr, 7);
    unsafe { ref_from_memory::<BFGoal>(heap_p) }.construct_subclass(BFSUBGOAL_VTABLE_RVA, unit_p_addr, 7);
    let r_del = live_support::real_sub_goal::destructor(heap_r, 1);
    let p_del = unsafe { ref_from_memory::<BFGoal>(heap_p) }.scalar_deleting_destruct(1) as u32;
    if r_del != heap_r || p_del != heap_p {
        failures.push("destructor(1) return pointer mismatch".to_string());
    }

    live_support::real::destruct(cog_r_addr);
    unsafe { ref_from_memory::<BFCogGoal>(cog_p_addr) }.destruct();

    finish_test(test_name, failures, failure_log)
}

// ---- fake unit / cog vtables for BFOldGoal::update and BFOldSubGoal::update ----------------------------------------

#[derive(Clone, Default)]
struct OldUpdateCfg {
    cog_valid: bool,
    cog_has_target: bool,
    cog_valid_sub: bool,
    cog_has_target_sub: bool,
    skip_goal_update: bool,
    is_moving: bool,
    set_done_in_status: bool,
    set_sub_done_in_status: bool,
    set_tile_in_choose: u32,
}

static OLD_UPD_CFG: Mutex<OldUpdateCfg> = Mutex::new(OldUpdateCfg {
    cog_valid: false,
    cog_has_target: false,
    cog_valid_sub: false,
    cog_has_target_sub: false,
    skip_goal_update: false,
    is_moving: false,
    set_done_in_status: false,
    set_sub_done_in_status: false,
    set_tile_in_choose: 0,
});
static OLD_UPD_LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_cog_valid(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().cog_valid;
    OLD_UPD_LOG.lock().unwrap().push(if v { "cog.valid=1" } else { "cog.valid=0" });
    0xABCD_0000 | v as u32
}

extern "thiscall" fn fake_cog_has_target(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().cog_has_target;
    OLD_UPD_LOG.lock().unwrap().push(if v { "cog.hasTarget=1" } else { "cog.hasTarget=0" });
    0xBCDE_0000 | v as u32
}

extern "thiscall" fn fake_cog_valid_sub(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().cog_valid_sub;
    OLD_UPD_LOG.lock().unwrap().push(if v { "cog.validSub=1" } else { "cog.validSub=0" });
    0xCDEF_0000 | v as u32
}

extern "thiscall" fn fake_cog_has_target_sub(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().cog_has_target_sub;
    OLD_UPD_LOG.lock().unwrap().push(if v { "cog.hasTargetSub=1" } else { "cog.hasTargetSub=0" });
    0xDEF0_0000 | v as u32
}

extern "thiscall" fn fake_unit_skip_goal_update(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().skip_goal_update;
    OLD_UPD_LOG.lock().unwrap().push(if v { "unit.skip=1" } else { "unit.skip=0" });
    0x1122_0000 | v as u32
}

extern "thiscall" fn fake_unit_on_idle_done_1(_this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.onIdleDone1");
}

extern "thiscall" fn fake_unit_is_moving(_this: u32) -> u32 {
    let v = OLD_UPD_CFG.lock().unwrap().is_moving;
    OLD_UPD_LOG.lock().unwrap().push(if v { "unit.isMoving=1" } else { "unit.isMoving=0" });
    0x3344_0000 | v as u32
}

extern "thiscall" fn fake_unit_on_idle_done_2(_this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.onIdleDone2");
}

extern "thiscall" fn fake_unit_stop_moving(_this: u32, a: u32, b: u32) {
    OLD_UPD_LOG.lock().unwrap().push(if a == 1 && b == 1 { "unit.stop(1,1)" } else { "unit.stop(other)" });
}

extern "thiscall" fn fake_unit_choose_target(this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.chooseTarget");
    let tile = OLD_UPD_CFG.lock().unwrap().set_tile_in_choose;
    if tile != 0 {
        save_to_memory(this + 0x15c + 0x24, tile);
    }
}

extern "thiscall" fn fake_unit_choose_sub_target(_this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.chooseSubTarget");
}

extern "thiscall" fn fake_unit_update_goal_status(this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.updateGoalStatus");
    if OLD_UPD_CFG.lock().unwrap().set_done_in_status {
        save_to_memory(this + 0x15c + 0x4c, 1u8);
    }
}

extern "thiscall" fn fake_unit_update_sub_goal_status(this: u32) {
    OLD_UPD_LOG.lock().unwrap().push("unit.updateSubGoalStatus");
    if OLD_UPD_CFG.lock().unwrap().set_sub_done_in_status {
        save_to_memory(this + 0x15c + 0x4d, 1u8);
    }
}

fn make_fake_cog_vtable() -> [u32; 11] {
    let mut vt = [0u32; 11];
    vt[(cog_slots::VALID / 4) as usize] = fake_cog_valid as *const () as u32;
    vt[(cog_slots::HAS_TARGET / 4) as usize] = fake_cog_has_target as *const () as u32;
    vt[(cog_slots::VALID_SUB / 4) as usize] = fake_cog_valid_sub as *const () as u32;
    vt[(cog_slots::HAS_TARGET_SUB / 4) as usize] = fake_cog_has_target_sub as *const () as u32;
    vt
}

fn make_fake_unit_vtable() -> [u32; 0x80] {
    let mut vt = [0u32; 0x80];
    vt[(unit_slots::SKIP_GOAL_UPDATE / 4) as usize] = fake_unit_skip_goal_update as *const () as u32;
    vt[(unit_slots::ON_IDLE_DONE_1 / 4) as usize] = fake_unit_on_idle_done_1 as *const () as u32;
    vt[(unit_slots::IS_MOVING / 4) as usize] = fake_unit_is_moving as *const () as u32;
    vt[(unit_slots::ON_IDLE_DONE_2 / 4) as usize] = fake_unit_on_idle_done_2 as *const () as u32;
    vt[(unit_slots::STOP_MOVING / 4) as usize] = fake_unit_stop_moving as *const () as u32;
    vt[(unit_slots::CHOOSE_TARGET / 4) as usize] = fake_unit_choose_target as *const () as u32;
    vt[(unit_slots::CHOOSE_SUB_TARGET / 4) as usize] = fake_unit_choose_sub_target as *const () as u32;
    vt[(unit_slots::UPDATE_GOAL_STATUS / 4) as usize] = fake_unit_update_goal_status as *const () as u32;
    vt[(unit_slots::UPDATE_SUB_GOAL_STATUS / 4) as usize] = fake_unit_update_sub_goal_status as *const () as u32;
    vt
}

/// `BFOLDGOAL_LIVE`: real-vs-port comparison for `BFOldGoal` construct, all 3 destructors, and every branch of `update`.
pub(crate) fn run_bfoldgoal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "BFOLDGOAL_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let cog_vt = make_fake_cog_vtable();
    let unit_vt = make_fake_unit_vtable();

    // 1. Constructor & destructors
    let mut unit_r = FakeObject::<class::AnyUnit>::new();
    let mut unit_p = FakeObject::<class::AnyUnit>::new();
    let unit_r_addr = unit_r.as_mut_ptr() as u32;
    let unit_p_addr = unit_p.as_mut_ptr() as u32;

    let mut goal_r = Box::new([0xAAu8; 0x14]);
    let mut goal_p = Box::new([0xAAu8; 0x14]);
    let goal_r_addr = goal_r.as_mut_ptr() as u32;
    let goal_p_addr = goal_p.as_mut_ptr() as u32;
    let goal_p_ref = unsafe { ref_from_memory::<BFGoal>(goal_p_addr) };

    let r_ret = live_support::real_old_goal::construct(goal_r_addr, unit_r_addr, 1);
    let p_ret = goal_p_ref.construct_subclass(BFOLDGOAL_VTABLE_RVA, unit_p_addr, 1) as u32;
    let hr = snapshot_goal_header(goal_r_addr);
    let hp = snapshot_goal_header(goal_p_addr);
    if r_ret != goal_r_addr || p_ret != goal_p_addr || hr.vtable != hp.vtable || hr.id != hp.id || hr.aborted != hp.aborted {
        failures.push(format!("construct mismatch: real={hr:?}, port={hp:?}"));
    }

    // destructor_1, destructor_2, destructor_0(0)
    save_to_memory(goal_r_addr, 0x1234_5678u32);
    save_to_memory(goal_p_addr, 0x1234_5678u32);
    live_support::real_old_goal::destructor_1(goal_r_addr);
    goal_p_ref.destruct_in_place();
    if get_from_memory::<u32>(goal_r_addr) != get_from_memory::<u32>(goal_p_addr) {
        failures.push("destructor_1 vtable mismatch".to_string());
    }

    save_to_memory(goal_r_addr, 0x2345_6789u32);
    save_to_memory(goal_p_addr, 0x2345_6789u32);
    live_support::real_old_goal::destructor_2(goal_r_addr);
    goal_p_ref.destruct_in_place();
    if get_from_memory::<u32>(goal_r_addr) != get_from_memory::<u32>(goal_p_addr) {
        failures.push("destructor_2 vtable mismatch".to_string());
    }

    save_to_memory(goal_r_addr, 0x3456_789Au32);
    save_to_memory(goal_p_addr, 0x3456_789Au32);
    let r_d0 = live_support::real_old_goal::destructor_0(goal_r_addr, 0);
    let p_d0 = goal_p_ref.scalar_deleting_destruct(0) as u32;
    if r_d0 != goal_r_addr || p_d0 != goal_p_addr || get_from_memory::<u32>(goal_r_addr) != get_from_memory::<u32>(goal_p_addr) {
        failures.push(format!("destructor_0(0) mismatch: r={r_d0:#x}, p={p_d0:#x}"));
    }

    let heap_r = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(0x14) } as u32;
    live_support::real_old_goal::construct(heap_r, unit_r_addr, 1);
    unsafe { ref_from_memory::<BFGoal>(heap_p) }.construct_subclass(BFOLDGOAL_VTABLE_RVA, unit_p_addr, 1);
    let r_del = live_support::real_old_goal::destructor_0(heap_r, 1);
    let p_del = unsafe { ref_from_memory::<BFGoal>(heap_p) }.scalar_deleting_destruct(1) as u32;
    if r_del != heap_r || p_del != heap_p {
        failures.push("destructor_0(1) return pointer mismatch".to_string());
    }

    // 2. BFOldGoal::update across all branches
    struct Case {
        label: &'static str,
        goal_id: i32,
        target_id: u32,
        target_tile: u32,
        done: u8,
        cog_invalid: u8,
        cfg: OldUpdateCfg,
    }

    let cases = [
        Case {
            label: "invalid_cog_invalid_moving_goal0",
            goal_id: 0,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { is_moving: true, ..Default::default() },
        },
        Case {
            label: "invalid_cog_valid_flag0_goal99",
            goal_id: 99,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 0,
            cfg: OldUpdateCfg { is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_done_idle_goal1",
            goal_id: 1,
            target_id: 0,
            target_tile: 0,
            done: 1,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_skip_update_clears_invalid_without_stop",
            goal_id: 1,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, skip_goal_update: true, is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_status_sets_done_triggers_idle_tail",
            goal_id: 1,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, set_done_in_status: true, ..Default::default() },
        },
        Case {
            label: "valid_no_target_choose_leaves_tile0_stops",
            goal_id: 5,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_no_target_choose_sets_tile_no_stop",
            goal_id: 5,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, is_moving: true, set_tile_in_choose: 0x1234, ..Default::default() },
        },
        Case {
            label: "valid_has_target_id_without_tile_chooses",
            goal_id: 5,
            target_id: 42,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, cog_has_target: true, is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_has_target_with_tile_skips_choose",
            goal_id: 5,
            target_id: 42,
            target_tile: 0x5678,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, cog_has_target: true, is_moving: true, ..Default::default() },
        },
        Case {
            label: "valid_no_target_but_valid_sub_skips_choose",
            goal_id: 5,
            target_id: 0,
            target_tile: 0,
            done: 0,
            cog_invalid: 1,
            cfg: OldUpdateCfg { cog_valid: true, cog_valid_sub: true, is_moving: true, ..Default::default() },
        },
    ];

    for c in cases {
        let setup = |unit_addr: u32, goal_addr: u32| {
            save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
            save_to_memory(unit_addr + 0x20e, c.cog_invalid);
            let cog = unit_addr + 0x15c;
            save_to_memory(cog, cog_vt.as_ptr() as u32);
            save_to_memory(cog + 0x14, c.goal_id);
            save_to_memory(cog + 0x1c, c.target_id);
            save_to_memory(cog + 0x24, c.target_tile);
            save_to_memory(cog + 0x4c, c.done);
            save_to_memory(goal_addr + 0x4, unit_addr);
            save_to_memory(goal_addr + 0x8, cog);
        };

        setup(unit_r_addr, goal_r_addr);
        *OLD_UPD_CFG.lock().unwrap() = c.cfg.clone();
        OLD_UPD_LOG.lock().unwrap().clear();
        live_support::real_old_goal::update(goal_r_addr);
        let r_log = OLD_UPD_LOG.lock().unwrap().clone();
        let r_inv: u8 = get_from_memory(unit_r_addr + 0x20e);
        let r_tile: u32 = get_from_memory(unit_r_addr + 0x15c + 0x24);

        setup(unit_p_addr, goal_p_addr);
        *OLD_UPD_CFG.lock().unwrap() = c.cfg.clone();
        OLD_UPD_LOG.lock().unwrap().clear();
        goal_p_ref.old_goal_update();
        let p_log = OLD_UPD_LOG.lock().unwrap().clone();
        let p_inv: u8 = get_from_memory(unit_p_addr + 0x20e);
        let p_tile: u32 = get_from_memory(unit_p_addr + 0x15c + 0x24);

        if r_log != p_log || r_inv != p_inv || r_tile != p_tile {
            failures.push(format!(
                "{}: real=({r_log:?}, inv={r_inv}, tile={r_tile:#x}) != port=({p_log:?}, inv={p_inv}, tile={p_tile:#x})",
                c.label
            ));
        }
    }

    finish_test(test_name, failures, failure_log)
}

/// `BFOLDSUBGOAL_LIVE`: real-vs-port comparison for `BFOldSubGoal` construct, destructor, and every branch of `update`.
pub(crate) fn run_bfoldsubgoal_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "BFOLDSUBGOAL_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let cog_vt = make_fake_cog_vtable();
    let unit_vt = make_fake_unit_vtable();

    let mut unit_r = FakeObject::<class::AnyUnit>::new();
    let mut unit_p = FakeObject::<class::AnyUnit>::new();
    let unit_r_addr = unit_r.as_mut_ptr() as u32;
    let unit_p_addr = unit_p.as_mut_ptr() as u32;

    let mut sub_r = Box::new([0xAAu8; 0x18]);
    let mut sub_p = Box::new([0xAAu8; 0x18]);
    let sub_r_addr = sub_r.as_mut_ptr() as u32;
    let sub_p_addr = sub_p.as_mut_ptr() as u32;
    let sub_p_ref = unsafe { ref_from_memory::<BFGoal>(sub_p_addr) };

    // 1. Constructor & destructor
    let r_ret = live_support::real_old_sub_goal::construct(sub_r_addr, unit_r_addr, 3);
    let p_ret = sub_p_ref.construct_subclass(BFOLDSUBGOAL_VTABLE_RVA, unit_p_addr, 3) as u32;
    let hr = snapshot_goal_header(sub_r_addr);
    let hp = snapshot_goal_header(sub_p_addr);
    if r_ret != sub_r_addr || p_ret != sub_p_addr || hr.vtable != hp.vtable || hr.id != hp.id || hr.aborted != hp.aborted {
        failures.push(format!("construct mismatch: real={hr:?}, port={hp:?}"));
    }

    let r_d0 = live_support::real_old_sub_goal::destructor(sub_r_addr, 0);
    let p_d0 = sub_p_ref.scalar_deleting_destruct(0) as u32;
    if r_d0 != sub_r_addr || p_d0 != sub_p_addr || get_from_memory::<u32>(sub_r_addr) != get_from_memory::<u32>(sub_p_addr) {
        failures.push(format!("destructor(0) mismatch: r={r_d0:#x}, p={p_d0:#x}"));
    }

    let heap_r = unsafe { OPERATOR_NEW.original()(0x18) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(0x18) } as u32;
    live_support::real_old_sub_goal::construct(heap_r, unit_r_addr, 3);
    unsafe { ref_from_memory::<BFGoal>(heap_p) }.construct_subclass(BFOLDSUBGOAL_VTABLE_RVA, unit_p_addr, 3);
    let r_del = live_support::real_old_sub_goal::destructor(heap_r, 1);
    let p_del = unsafe { ref_from_memory::<BFGoal>(heap_p) }.scalar_deleting_destruct(1) as u32;
    if r_del != heap_r || p_del != heap_p {
        failures.push("destructor(1) return pointer mismatch".to_string());
    }

    // 2. BFOldSubGoal::update across all 5 branches
    let cases = [
        ("invalid_sub", 0u8, OldUpdateCfg { cog_valid_sub: false, ..Default::default() }),
        ("already_sub_done", 1u8, OldUpdateCfg { cog_valid_sub: true, ..Default::default() }),
        (
            "status_sets_sub_done",
            0u8,
            OldUpdateCfg { cog_valid_sub: true, set_sub_done_in_status: true, ..Default::default() },
        ),
        (
            "has_target_sub_skips_choose",
            0u8,
            OldUpdateCfg { cog_valid_sub: true, cog_has_target_sub: true, ..Default::default() },
        ),
        (
            "no_target_sub_calls_choose",
            0u8,
            OldUpdateCfg { cog_valid_sub: true, cog_has_target_sub: false, ..Default::default() },
        ),
    ];

    for (label, sub_done, cfg) in cases {
        let setup = |unit_addr: u32, goal_addr: u32| {
            save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
            let cog = unit_addr + 0x15c;
            save_to_memory(cog, cog_vt.as_ptr() as u32);
            save_to_memory(cog + 0x4d, sub_done);
            save_to_memory(goal_addr + 0x4, unit_addr);
            save_to_memory(goal_addr + 0x8, cog);
        };

        setup(unit_r_addr, sub_r_addr);
        *OLD_UPD_CFG.lock().unwrap() = cfg.clone();
        OLD_UPD_LOG.lock().unwrap().clear();
        live_support::real_old_sub_goal::update(sub_r_addr);
        let r_log = OLD_UPD_LOG.lock().unwrap().clone();

        setup(unit_p_addr, sub_p_addr);
        *OLD_UPD_CFG.lock().unwrap() = cfg.clone();
        OLD_UPD_LOG.lock().unwrap().clear();
        sub_p_ref.old_sub_goal_update();
        let p_log = OLD_UPD_LOG.lock().unwrap().clone();

        if r_log != p_log {
            failures.push(format!("{label}: real={r_log:?} != port={p_log:?}"));
        }
    }

    finish_test(test_name, failures, failure_log)
}

// ---- BFGoalFactory / ZTGoalFactory live comparison tests -----------------------------------------------------------

/// `BFGOALFACTORY_DETOURS_ENABLED`: all 4 `BFGoalFactory` detours report enabled.
pub(crate) fn run_bfgoalfactory_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "BFGOALFACTORY_DETOURS_ENABLED";
    let status = live_support::bf_factory_detour_status();
    let mut failures = Vec::new();
    if status.len() != 4 {
        failures.push(format!("expected 4 BFGoalFactory detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

/// `ZTGOALFACTORY_DETOURS_ENABLED`: all 4 `ZTGoalFactory` detours report enabled.
pub(crate) fn run_ztgoalfactory_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALFACTORY_DETOURS_ENABLED";
    let status = live_support::zt_factory_detour_status();
    let mut failures = Vec::new();
    if status.len() != 4 {
        failures.push(format!("expected 4 ZTGoalFactory detours, got {}", status.len()));
    }
    let disabled: Vec<&'static str> = status.into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

fn delete_goal_virtual(goal: u32) {
    if goal == 0 {
        return;
    }
    let dtor: unsafe extern "thiscall" fn(*const u32, u8) -> *const u32 =
        unsafe { virtual_method(goal, goal_slots::SCALAR_DELETING_DTOR) };
    unsafe { dtor(goal as *const u32, 1) };
}

fn read_bytes(addr: u32, len: usize) -> Vec<u8> {
    unsafe { std::slice::from_raw_parts(addr as *const u8, len).to_vec() }
}

/// `BFGOALFACTORY_LIVE`: real-vs-port comparison for `BFGoalFactory` constructor, destructor (flags 0 & 1),
/// `create`, and `createSub`.
pub(crate) fn run_bfgoalfactory_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "BFGOALFACTORY_LIVE";
    let mut failures: Vec<String> = Vec::new();

    // 1. Constructor & in-place destructor (flags=0)
    let mut fac_r = Box::new([0xAAu8; 4]);
    let mut fac_p = Box::new([0xAAu8; 4]);
    let fac_r_addr = fac_r.as_mut_ptr() as u32;
    let fac_p_addr = fac_p.as_mut_ptr() as u32;
    let expected_bf_vt = base() + BFGOALFACTORY_VTABLE_RVA;

    live_support::real_bf_factory::construct(fac_r_addr);
    unsafe { ref_from_memory::<BFGoalFactory>(fac_p_addr) }.init_base_vtable();
    let r_vt: u32 = get_from_memory(fac_r_addr);
    let p_vt: u32 = get_from_memory(fac_p_addr);
    if r_vt != expected_bf_vt || p_vt != expected_bf_vt {
        failures.push(format!("construct vtable mismatch: real={r_vt:#x}, port={p_vt:#x}, exp={expected_bf_vt:#x}"));
    }

    save_to_memory(fac_r_addr, 0x1122_3344u32);
    save_to_memory(fac_p_addr, 0x1122_3344u32);
    let r_d0 = live_support::real_bf_factory::destruct(fac_r_addr, 0);
    let p_d0 = unsafe { ref_from_memory::<BFGoalFactory>(fac_p_addr) }.destruct_bf(0) as u32;
    if r_d0 != fac_r_addr
        || p_d0 != fac_p_addr
        || get_from_memory::<u32>(fac_r_addr) != expected_bf_vt
        || get_from_memory::<u32>(fac_p_addr) != expected_bf_vt
    {
        failures.push(format!("destruct(0) mismatch: r={r_d0:#x}, p={p_d0:#x}"));
    }

    // 2. Scalar-deleting destructor (flags=1) on operator_new memory
    let heap_r = unsafe { OPERATOR_NEW.original()(4) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(4) } as u32;
    live_support::real_bf_factory::construct(heap_r);
    unsafe { ref_from_memory::<BFGoalFactory>(heap_p) }.init_base_vtable();
    let r_d1 = live_support::real_bf_factory::destruct(heap_r, 1);
    let p_d1 = unsafe { ref_from_memory::<BFGoalFactory>(heap_p) }.destruct_bf(1) as u32;
    if r_d1 != heap_r || p_d1 != heap_p {
        failures.push(format!("destruct(1) return pointer mismatch: r={r_d1:#x}, p={p_d1:#x}"));
    }

    // 3. create & createSub
    let mut unit = FakeObject::<class::ZtAnimal>::new();
    let unit_addr = unit.as_mut_ptr() as u32;

    alloc_poison::set_poison(true);
    for id in [0i32, 1, 100, -5] {
        let _ = alloc_poison::take_first_size();
        let r_goal = live_support::real_bf_factory::create(fac_r_addr, unit_addr, id);
        let r_size = alloc_poison::take_first_size();
        let p_goal = BFGoalFactory::create_base(unit_addr, id) as u32;
        let p_size = alloc_poison::take_first_size();
        if r_goal == 0 || p_goal == 0 || r_size != p_size || r_size != 0x14 {
            failures.push(format!("create({id}): r=({r_goal:#x}, sz={r_size:#x}) p=({p_goal:#x}, sz={p_size:#x})"));
        } else {
            let r_bytes = read_bytes(r_goal, 0x14);
            let p_bytes = read_bytes(p_goal, 0x14);
            if r_bytes != p_bytes {
                failures.push(format!("create({id}) bytes mismatch: real={r_bytes:02x?} port={p_bytes:02x?}"));
            }
        }
        delete_goal_virtual(r_goal);
        delete_goal_virtual(p_goal);
    }

    for id in [0i32, 1, 29, 99] {
        let _ = alloc_poison::take_first_size();
        let r_goal = live_support::real_bf_factory::create_sub(fac_r_addr, unit_addr, id);
        let r_size = alloc_poison::take_first_size();
        let p_goal = BFGoalFactory::create_sub_base(unit_addr, id) as u32;
        let p_size = alloc_poison::take_first_size();
        if r_goal == 0 || p_goal == 0 || r_size != p_size || r_size != 0x14 {
            failures.push(format!("create_sub({id}): r=({r_goal:#x}, sz={r_size:#x}) p=({p_goal:#x}, sz={p_size:#x})"));
        } else {
            let r_bytes = read_bytes(r_goal, 0x14);
            let p_bytes = read_bytes(p_goal, 0x14);
            if r_bytes != p_bytes {
                failures.push(format!("create_sub({id}) bytes mismatch: real={r_bytes:02x?} port={p_bytes:02x?}"));
            }
        }
        delete_goal_virtual(r_goal);
        delete_goal_virtual(p_goal);
    }
    alloc_poison::set_poison(false);

    finish_test(test_name, failures, failure_log)
}

static ACTIVE_CAST_TAG: Mutex<u32> = Mutex::new(0);

extern "thiscall" fn fake_is_cast_class(_this: *const u32, tag: *const u32) -> u32 {
    let active = *ACTIVE_CAST_TAG.lock().unwrap();
    let matched = active != 0 && tag as u32 == active;
    0xDEAD_BE00 | matched as u32
}

extern "thiscall" fn fake_unit_slot_274(_this: *const u32, _flag: u32) {}

extern "thiscall" fn fake_unit_slot_298(_this: *const u32) -> i32 {
    0
}

/// `ZTGOALFACTORY_LIVE`: real-vs-port comparison for `ZTGoalFactory` destructors, all 35 main goal ids (`100..=134`)
/// across all unit-type cast tags + null unit + fallbacks, and all 29 sub-goal ids (`1..=29`) + fallbacks.
pub(crate) fn run_ztgoalfactory_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "ZTGOALFACTORY_LIVE";
    let mut failures: Vec<String> = Vec::new();

    const RVA_TAG_ZTHELICOPTER: u32 = 0x0023_8790;
    const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;
    const RVA_TAG_ZTKEEPER: u32 = 0x0023_8760;
    const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;
    const RVA_TAG_ZTUNITTYPE: u32 = 0x0023_86b0;
    const RNG_STATE_RVA: u32 = 0x0023_8060;

    let expected_bf_vt = base() + BFGOALFACTORY_VTABLE_RVA;
    let expected_zt_vt = base() + ZTGOALFACTORY_VTABLE_RVA;

    // 1. Destructors (in-place, flags=0, flags=1)
    let mut fac_r = Box::new([0u8; 4]);
    let mut fac_p = Box::new([0u8; 4]);
    let fac_r_addr = fac_r.as_mut_ptr() as u32;
    let fac_p_addr = fac_p.as_mut_ptr() as u32;

    save_to_memory(fac_r_addr, 0x1111_2222u32);
    save_to_memory(fac_p_addr, 0x1111_2222u32);
    live_support::real_zt_factory::destruct_1(fac_r_addr);
    unsafe { ref_from_memory::<BFGoalFactory>(fac_p_addr) }.destruct_zt_in_place();
    if get_from_memory::<u32>(fac_r_addr) != expected_bf_vt || get_from_memory::<u32>(fac_p_addr) != expected_bf_vt {
        failures.push("destruct_1 vtable mismatch".to_string());
    }

    save_to_memory(fac_r_addr, expected_zt_vt);
    save_to_memory(fac_p_addr, expected_zt_vt);
    let r_d0 = live_support::real_zt_factory::destruct_0(fac_r_addr, 0);
    let p_d0 = unsafe { ref_from_memory::<BFGoalFactory>(fac_p_addr) }.destruct_zt(0) as u32;
    if r_d0 != fac_r_addr
        || p_d0 != fac_p_addr
        || get_from_memory::<u32>(fac_r_addr) != expected_bf_vt
        || get_from_memory::<u32>(fac_p_addr) != expected_bf_vt
    {
        failures.push(format!("destruct_0(0) mismatch: r={r_d0:#x}, p={p_d0:#x}"));
    }

    let heap_r = unsafe { OPERATOR_NEW.original()(4) } as u32;
    let heap_p = unsafe { OPERATOR_NEW.original()(4) } as u32;
    save_to_memory(heap_r, expected_zt_vt);
    save_to_memory(heap_p, expected_zt_vt);
    let r_d1 = live_support::real_zt_factory::destruct_0(heap_r, 1);
    let p_d1 = unsafe { ref_from_memory::<BFGoalFactory>(heap_p) }.destruct_zt(1) as u32;
    if r_d1 != heap_r || p_d1 != heap_p {
        failures.push(format!("destruct_0(1) return pointer mismatch: r={r_d1:#x}, p={p_d1:#x}"));
    }

    // Fake BFEntityType + fake unit (0x300 bytes) with vtable slots +0x274/+0x298 and entity_type at +0x128
    let mut et_vt = [0u32; 16];
    et_vt[0x1c / 4] = fake_is_cast_class as *const () as u32;
    let mut et_obj = FakeObject::<class::AnyEntityType>::new();
    let et_addr = et_obj.as_mut_ptr() as u32;
    save_to_memory(et_addr, et_vt.as_ptr() as u32);

    let mut unit_vt = [0u32; 0x300 / 4];
    unit_vt[0x274 / 4] = fake_unit_slot_274 as *const () as u32;
    unit_vt[0x298 / 4] = fake_unit_slot_298 as *const () as u32;
    let mut unit = FakeObject::<class::AnyUnit>::new();
    let unit_addr = unit.as_mut_ptr() as u32;
    save_to_memory(unit_addr, unit_vt.as_ptr() as u32);
    save_to_memory(unit_addr + 0x128, et_addr);

    let saved_rng: u32 = get_from_memory(base() + RNG_STATE_RVA);

    let compare_main = |label: &str, u: u32, id: i32, tag_addr: u32, failures: &mut Vec<String>| {
        *ACTIVE_CAST_TAG.lock().unwrap() = tag_addr;
        save_to_memory(base() + RNG_STATE_RVA, 0x1234_5678u32);
        let _ = alloc_poison::take_first_size();
        let r_goal = live_support::real_zt_factory::create(fac_r_addr, u, id);
        let r_size = alloc_poison::take_first_size();
        save_to_memory(base() + RNG_STATE_RVA, 0x1234_5678u32);
        let p_goal = BFGoalFactory::create_zt(u, id) as u32;
        let p_size = alloc_poison::take_first_size();

        if (r_goal == 0) != (p_goal == 0) || r_size != p_size {
            failures.push(format!(
                "{label} id={id}: r=({r_goal:#x}, sz={r_size:#x}) != p=({p_goal:#x}, sz={p_size:#x})"
            ));
        } else if r_goal != 0 {
            let expected_size = goal_size(id);
            if r_size as usize != expected_size {
                failures.push(format!("{label} id={id}: size {r_size:#x} != goal_size {expected_size:#x}"));
            } else {
                let r_bytes = read_bytes(r_goal, expected_size);
                let p_bytes = read_bytes(p_goal, expected_size);
                if r_bytes != p_bytes {
                    failures.push(format!("{label} id={id}: bytes mismatch real={r_bytes:02x?} port={p_bytes:02x?}"));
                }
            }
        }
        delete_goal_virtual(r_goal);
        delete_goal_virtual(p_goal);
    };

    alloc_poison::set_poison(true);

    // 2. All main goal ids (100..=134) plus fallbacks (0, 1, 99, 135)
    for id in [0i32, 1, 99, 135] {
        compare_main("fallback", unit_addr, id, 0, &mut failures);
    }
    for id in 100..=134 {
        match id {
            101 | 103..=106 | 118 => {
                for (tag_name, tag_addr) in [
                    ("none", 0u32),
                    ("heli", base() + RVA_TAG_ZTHELICOPTER),
                    ("guide", base() + RVA_TAG_ZTGUIDE),
                    ("keeper", base() + RVA_TAG_ZTKEEPER),
                    ("guest", base() + RVA_TAG_ZTGUEST),
                ] {
                    compare_main(tag_name, unit_addr, id, tag_addr, &mut failures);
                }
                compare_main("null_unit", 0, id, 0, &mut failures);
            }
            110 => compare_main("keeper_duties", unit_addr, id, base() + RVA_TAG_ZTKEEPER, &mut failures),
            130 | 131 => compare_main("ztunit", unit_addr, id, base() + RVA_TAG_ZTUNITTYPE, &mut failures),
            _ => compare_main("main", unit_addr, id, 0, &mut failures),
        }
    }

    save_to_memory(base() + RNG_STATE_RVA, saved_rng);

    // 3. All sub-goal ids (1..=29) plus fallbacks (0, 30, -1)
    for id in (-1..=30).collect::<Vec<i32>>() {
        let _ = alloc_poison::take_first_size();
        let r_goal = live_support::real_zt_factory::create_sub(fac_r_addr, unit_addr, id);
        let r_size = alloc_poison::take_first_size();
        let p_goal = BFGoalFactory::create_sub_zt(unit_addr, id) as u32;
        let p_size = alloc_poison::take_first_size();

        let expected_size = if (1..=29).contains(&id) { 0x18usize } else { 0x14usize };
        if r_goal == 0 || p_goal == 0 || r_size != p_size || r_size as usize != expected_size {
            failures.push(format!(
                "create_sub({id}): r=({r_goal:#x}, sz={r_size:#x}) p=({p_goal:#x}, sz={p_size:#x}) exp_sz={expected_size:#x}"
            ));
        } else {
            let r_bytes = read_bytes(r_goal, expected_size);
            let p_bytes = read_bytes(p_goal, expected_size);
            if r_bytes != p_bytes {
                failures.push(format!("create_sub({id}): bytes mismatch real={r_bytes:02x?} port={p_bytes:02x?}"));
            }
        }
        delete_goal_virtual(r_goal);
        delete_goal_virtual(p_goal);
    }

    alloc_poison::set_poison(false);

    finish_test(test_name, failures, failure_log)
}
