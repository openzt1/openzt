//! Live comparison tests for `BFCogGoal` (`openzt/src/bfgoal.rs`).

use std::sync::Mutex;

use glam::i32::IVec3;

use crate::{
    bfgoal::{live_support, BFCogGoal},
    globals::get_module_base,
    reimplementation_tests::{
        harness::{finish_test, write_success_line},
        io_redirect,
    },
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory},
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
    mem: Box<[u8; 0x60]>,
}

impl CogBuf {
    fn new_zeroed() -> Self {
        Self { mem: Box::new([0u8; 0x60]) }
    }

    fn addr(&self) -> u32 {
        self.mem.as_ptr() as u32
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
    let mut owner_mem = vec![0u8; 0x200];
    let owner = owner_mem.as_mut_ptr() as u32;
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
    let factory_global = base() + 0x0023_936c;
    let saved_factory: u32 = get_from_memory(factory_global);
    save_to_memory(factory_global, fake_factory_obj.as_ptr() as u32);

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

    save_to_memory(factory_global, saved_factory);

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
