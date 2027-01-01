//! Live checks for `ztmaint.rs`. Each comparison builds a maintenance worker with the real vanilla constructor twice
//! (one for the real body, one for the Rust port), runs the real body on one and the port on the other, and compares
//! return values and the workers' whole memory (heap pointers may differ, shared pointers may not).

use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};

use openzt_detour::generated::{
    bfentity::UPDATE as BFENTITY_UPDATE,
    bftile::IS_IN_ZOO as BFTILE_IS_IN_ZOO,
    standalone::OPERATOR_NEW,
    ztguest::F_ROUTINE,
    ztmaint::{CONSTRUCTOR, FIND_CLOSEST_ENTITY, FIND_FENCE_TO_FIX_ON_TILE, FINISH_TASK, IS_MATCHING_ENTITY_IN_WORLD, IS_TARGETED, IS_TASK_AVAILABLE},
    ztworldmgr::{ADD_TO_OBJECT_LIST, CREATE_SCENERY, REMOVE_FROM_OBJECT_LIST},
};

use super::ztkeeper::{goals_find_predator, goals_goal_set, install_goals_hook, GOALS_INTERCEPT, GOALS_LOG, GOALS_PREDATOR};
use crate::{
    globals::{get_module_base, globals},
    reimplementation_tests::{
        fake_object::{class, global, FakeObject, GlobalOverride},
        harness::{finish_test, write_success_line},
        io_redirect,
    },
    util::{get_from_memory, low_byte_bool, save_to_memory},
    vanilla_string::VanillaString,
    ztkeeper::{self, unit_offsets},
    ztmaint::{
        live_support::{self, real},
        task_offsets, ZTMaint, CURRENT_TASK_OFFSET, CURRENT_TASK_KIND_OFFSET, PREVIOUS_TASK_KIND_OFFSET, UNUSED_2A0_OFFSET, MAINT_SIZE, MAINT_TYPE_TAG_RVA,
        MAINT_VTABLE_RVA, TIMER_OFFSET,
    },
    ztscenerysubtypes::FOOD_TAG_RVA,
};

const VTABLE_SLOTS: u32 = 204;
/// The game's `rand` state (`DAT_00638060`), advanced by `ZTStaff::initStatusVars` and `BFUnit::idle`.
const RNG_STATE_RVA: u32 = 0x0023_8060;
/// `DAT_00638fa4`: the `ZTMaintTaskPool` list sentinel, swapped for a fake while a test runs.
const TASK_LIST_RVA: u32 = 0x0023_8fa4;
/// `DAT_00639474`: the world's entity list sentinel.
const ENTITY_LIST_RVA: u32 = 0x0023_9474;
use crate::vanilla_list::FREELIST_12_RVA;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn words(address: u32) -> Vec<u32> {
    (0..MAINT_SIZE / 4).map(|i| get_from_memory::<u32>(address + i * 4)).collect()
}

/// Whether two words agree: equal, or both heap pointers neither of which is a shared pointer.
fn equivalent(real: u32, port: u32, shared: &[u32]) -> bool {
    real == port || (crate::reimplementation_tests::tests::load_equivalence::strict_pointer(real) && crate::reimplementation_tests::tests::load_equivalence::strict_pointer(port) && !shared.contains(&real) && !shared.contains(&port))
}

fn compare_memory(label: &str, real: ZTMaint, port: ZTMaint, shared: &[u32], failures: &mut Vec<String>) {
    for (i, (r, p)) in words(real.0).into_iter().zip(words(port.0)).enumerate() {
        if !equivalent(r, p, shared) {
            failures.push(format!("{label}: +{:#x} real {r:#x}, port {p:#x}", i * 4));
        }
    }
}

fn alloc(size: u32) -> u32 {
    let memory = unsafe { OPERATOR_NEW.original()(size) } as u32;
    unsafe { std::ptr::write_bytes(memory as *mut u8, 0, size as usize) };
    memory
}

/// A circular doubly linked list of `payloads`: nodes are `{next, previous, payload}` (12 bytes, vanilla-allocated so
/// the freelist pushes of the code under test land on real pool memory). Returns the sentinel.
fn make_list(payloads: &[u32]) -> u32 {
    let sentinel = alloc(12);
    save_to_memory(sentinel, sentinel);
    save_to_memory(sentinel + 4, sentinel);
    for &payload in payloads {
        let node = alloc(12);
        let last: u32 = get_from_memory(sentinel + 4);
        save_to_memory(node, sentinel);
        save_to_memory(node + 4, last);
        save_to_memory(node + 8, payload);
        save_to_memory(last, node);
        save_to_memory(sentinel + 4, node);
    }
    sentinel
}

fn list_payloads(sentinel: u32) -> Vec<u32> {
    let mut payloads = Vec::new();
    let mut node: u32 = get_from_memory(sentinel);
    while node != sentinel && payloads.len() < 64 {
        payloads.push(get_from_memory(node + 8));
        node = get_from_memory(node);
    }
    payloads
}

/// How many nodes were pushed on the 12-byte freelist since its head was `before`.
fn freelist_pushed(before: u32) -> usize {
    let mut node: u32 = get_from_memory(base() + FREELIST_12_RVA);
    let mut count = 0;
    while node != before && node != 0 && count < 64 {
        count += 1;
        node = get_from_memory(node);
    }
    count
}

fn pin_rng(seed: u32) {
    save_to_memory(base() + RNG_STATE_RVA, seed);
}

fn rng() -> u32 {
    get_from_memory(base() + RNG_STATE_RVA)
}

/// `ZTMAINT_DETOURS_ENABLED`: every `ZTMaint` detour reports enabled, so the comparisons below exercise the hooked
/// path rather than silently running vanilla.
pub(crate) fn run_ztmaint_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

/// `ZTMAINT_FIXTURE_LAYOUT_LIVE`: a worker built by the vanilla constructor over a real maintenance type has the
/// `ZTMaint` vtable, `0x294`/`0x298` equal to 2, a 4-bit task vector whose set bits match `isTaskAvailable` and the
/// 16-bit count; the accessors read and write the offsets they name; and the real `initStatusVars` clears `+0x2a0`
/// and reloads the timer from the type without touching `0x294`/`0x298`. That last check ties the named offsets to
/// vanilla's own writes.
pub(crate) fn run_ztmaint_fixture_layout_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_FIXTURE_LAYOUT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let worker = live_support::build_standalone_maint(maint_type);

    let vtable: u32 = get_from_memory(worker.0);
    let expected_vtable = base() + MAINT_VTABLE_RVA;
    if vtable != expected_vtable {
        failures.push(format!("vtable {vtable:#x}, expected {expected_vtable:#x}"));
    }
    for offset in [CURRENT_TASK_KIND_OFFSET, PREVIOUS_TASK_KIND_OFFSET] {
        let value: u32 = get_from_memory(worker.0 + offset);
        if value != 2 {
            failures.push(format!("the constructor left +{offset:#x} at {value}, expected 2"));
        }
    }
    if worker.task_bit_count() != 4 {
        failures.push(format!("the task vector holds {} bits, expected 4", worker.task_bit_count()));
    }
    let mut set_bits = 0u16;
    for index in 0..4 {
        let available = unsafe { IS_TASK_AVAILABLE.vanilla()(worker.0 as *const i32, index) } & 0xff != 0;
        if worker.task_bit(index) != available {
            failures.push(format!("task bit {index} is {}, isTaskAvailable says {available}", worker.task_bit(index)));
        }
        set_bits += available as u16;
    }
    if worker.available_task_count() != set_bits {
        failures.push(format!("available task count {} but {set_bits} bits set", worker.available_task_count()));
    }
    if worker.current_task() != 0 {
        failures.push("the constructor left a current task".to_string());
    }

    worker.set_timer(77);
    worker.set_current_task(0x1234);
    let timer: u32 = get_from_memory(worker.0 + TIMER_OFFSET);
    let task: u32 = get_from_memory(worker.0 + CURRENT_TASK_OFFSET);
    if timer != 77 || task != 0x1234 {
        failures.push(format!("accessors wrote timer {timer}, task {task:#x}"));
    }
    worker.set_current_task(0);
    save_to_memory(worker.0 + UNUSED_2A0_OFFSET, 0x55u32);
    save_to_memory(worker.0 + CURRENT_TASK_KIND_OFFSET, 9u32);
    save_to_memory(worker.0 + PREVIOUS_TASK_KIND_OFFSET, 9u32);
    let seed = rng();
    real::init_status_vars(worker.0);
    pin_rng(seed);
    let cleared: u32 = get_from_memory(worker.0 + UNUSED_2A0_OFFSET);
    if cleared != 0 {
        failures.push(format!("real initStatusVars left +0x2a0 at {cleared}"));
    }
    let reload: i32 = get_from_memory(maint_type + 0x1fc);
    if worker.timer() != reload {
        failures.push(format!("real initStatusVars set the timer to {}, the type holds {reload}", worker.timer()));
    }
    for offset in [CURRENT_TASK_KIND_OFFSET, PREVIOUS_TASK_KIND_OFFSET] {
        let value: u32 = get_from_memory(worker.0 + offset);
        if value != 9 {
            failures.push(format!("real initStatusVars changed +{offset:#x} to {value}"));
        }
    }
    live_support::destroy_standalone_maint(worker);
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_F_ROUTINE_LIVE`: the shared `fRoutine` copies the stopped byte into `*done` and runs `BFUnit::idle`; real
/// body, port and the hooked address leave the same `done` byte, result and worker memory for both stopped settings.
/// A `ZTGuest` shares the body; the hooked address is exercised on a worker, which is the same code.
pub(crate) fn run_ztmaint_f_routine_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_F_ROUTINE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![maint_type];
    let seed = rng();
    for stopped in [0u8, 1, 0x80] {
        let (real_worker, port_worker, hooked_worker) =
            (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
        for worker in [real_worker, port_worker, hooked_worker] {
            save_to_memory(worker.0 + unit_offsets::STOPPED, stopped);
        }
        let (mut real_done, mut port_done, mut hooked_done) = (0xaau8, 0xaau8, 0xaau8);
        pin_rng(seed);
        let real_result = real::f_routine(real_worker.0, &mut real_done as *mut u8 as *const bool);
        let real_rng = rng();
        pin_rng(seed);
        let port_result = ZTMaint::f_routine(port_worker.0, &mut port_done as *mut u8 as *const bool);
        let port_rng = rng();
        pin_rng(seed);
        let hooked_result = unsafe { F_ROUTINE.hooked()(hooked_worker.0 as *const u32, &mut hooked_done as *mut u8 as *const bool) };
        pin_rng(seed);
        if real_result != port_result || real_result != hooked_result || !real_result {
            failures.push(format!("stopped {stopped:#x}: results real {real_result}, port {port_result}, hooked {hooked_result}"));
        }
        if real_done != port_done || real_done != hooked_done || real_done != stopped {
            failures.push(format!("stopped {stopped:#x}: done bytes real {real_done:#x}, port {port_done:#x}, hooked {hooked_done:#x}"));
        }
        if real_rng != port_rng {
            failures.push(format!("stopped {stopped:#x}: RNG state real {real_rng:#x}, port {port_rng:#x}"));
        }
        compare_memory(&format!("stopped {stopped:#x}"), real_worker, port_worker, &shared, &mut failures);
        compare_memory(&format!("stopped {stopped:#x} hooked"), real_worker, hooked_worker, &shared, &mut failures);
        for worker in [real_worker, port_worker, hooked_worker] {
            live_support::destroy_standalone_maint(worker);
        }
    }
    finish_test(test_name, failures, failure_log)
}

/// While set, `BFEntity::update` (the tail `ZTMaint::update` ends with) is recorded instead of run: the real one
/// animates and moves the unit, which a bare fixture cannot take.
pub(super) static UPDATE_INTERCEPT: AtomicU32 = AtomicU32::new(0);
pub(super) static UPDATE_LOG: Mutex<Vec<u32>> = Mutex::new(Vec::new());

#[openzt_detour_macro::detour_mod]
mod entity_update_hook {
    use super::*;

    #[detour(BFENTITY_UPDATE)]
    unsafe extern "thiscall" fn entity_update(this: *const u32, elapsed: u32) {
        if UPDATE_INTERCEPT.load(Ordering::SeqCst) != 0 {
            UPDATE_LOG.lock().unwrap().push(elapsed);
        } else {
            unsafe { BFENTITY_UPDATE_DETOUR.call(this, elapsed) }
        }
    }
}

/// Installs the `BFEntity::update` hook once; other live tests share it.
pub(super) fn install_entity_update_hook() -> Result<(), String> {
    static HOOK_INSTALLED: std::sync::Once = std::sync::Once::new();
    let mut result = Ok(());
    HOOK_INSTALLED.call_once(|| {
        if let Err(e) = unsafe { entity_update_hook::init_detours() } {
            result = Err(format!("could not install the BFEntity::update hook: {e:?}"));
        }
    });
    result
}

/// `ZTMAINT_UPDATE_LIVE`: `update` over every combination of starting timer (above, at and below the elapsed time) and
/// elapsed time, with the two staff pointer pairs set and the type present or absent, comparing the worker's whole
/// memory and the elapsed time handed to `BFEntity::update` (recorded by a test hook).
pub(crate) fn run_ztmaint_update_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_UPDATE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if let Err(message) = install_entity_update_hook() {
        failures.push(message);
    }
    UPDATE_INTERCEPT.store(1, Ordering::SeqCst);
    let shared = vec![maint_type];
    let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    let mut reloaded = false;
    // The fields the loop below overwrites, restored before the fixtures are destroyed: vanilla's destructor frees
    // the staff pointer pairs, which must never be Rust memory.
    let saved: Vec<[u32; 5]> = [real_worker, port_worker]
        .iter()
        .map(|worker| {
            [0x270u32, 0x274, 0x27c, 0x280, unit_offsets::ENTITY_TYPE].map(|offset| get_from_memory::<u32>(worker.0 + offset))
        })
        .collect();
    // Real memory behind the staff pointer pairs, so whatever vanilla does with them cannot fault.
    let buffers: [[Vec<u32>; 2]; 2] = [[vec![0x11; 8], vec![0x22; 8]], [vec![0x11; 8], vec![0x22; 8]]];
    for type_present in [true, false] {
        for timer in [1000i32, 11, 10, 5, 1, 0, -7] {
            for elapsed in [0u32, 1, 5, 10, 400] {
                let mut logs = Vec::new();
                for (pole, worker) in [real_worker, port_worker].into_iter().enumerate() {
                    save_to_memory(worker.0 + unit_offsets::ENTITY_TYPE, if type_present { maint_type } else { 0 });
                    let first = buffers[pole][0].as_ptr() as u32;
                    let second = buffers[pole][1].as_ptr() as u32;
                    save_to_memory(worker.0 + 0x270, first);
                    save_to_memory(worker.0 + 0x274, first + 16);
                    save_to_memory(worker.0 + 0x27c, second);
                    save_to_memory(worker.0 + 0x280, second + 8);
                    worker.set_timer(timer);
                    UPDATE_LOG.lock().unwrap().clear();
                    if pole == 0 {
                        real::update(worker.0, elapsed);
                    } else {
                        worker.update(elapsed);
                    }
                    logs.push(UPDATE_LOG.lock().unwrap().clone());
                }
                let case = format!("timer {timer}, elapsed {elapsed}, type {type_present}");
                if logs[0] != logs[1] || logs[0] != vec![elapsed] {
                    failures.push(format!("{case}: BFEntity::update calls real {:?}, port {:?}", logs[0], logs[1]));
                }
                compare_memory(&case, real_worker, port_worker, &shared, &mut failures);
                for (begin, end) in [(0x270u32, 0x274u32), (0x27c, 0x280)] {
                    let lengths: Vec<u32> = [real_worker, port_worker]
                        .iter()
                        .map(|worker| get_from_memory::<u32>(worker.0 + end).wrapping_sub(get_from_memory::<u32>(worker.0 + begin)))
                        .collect();
                    if lengths[0] != lengths[1] {
                        failures.push(format!("{case}: pair at +{begin:#x} has length real {}, port {}", lengths[0], lengths[1]));
                    }
                }
                if type_present && timer - (elapsed as i32) < 1 {
                    reloaded = true;
                    let reload: i32 = get_from_memory(maint_type + 0x1fc);
                    if port_worker.timer() != reload {
                        failures.push(format!("{case}: the timer reloaded to {}, the type holds {reload}", port_worker.timer()));
                    }
                }
            }
        }
    }
    if !reloaded {
        failures.push("no case reached the timer reload".to_string());
    }
    // The hooked address runs the port.
    UPDATE_LOG.lock().unwrap().clear();
    save_to_memory(port_worker.0 + unit_offsets::ENTITY_TYPE, maint_type);
    port_worker.set_timer(3);
    unsafe { openzt_detour::generated::ztmaint::UPDATE.hooked()(port_worker.0 as *const i32, 9) };
    if UPDATE_LOG.lock().unwrap().as_slice() != [9] {
        failures.push("the hooked address did not run update".to_string());
    }
    UPDATE_INTERCEPT.store(0, Ordering::SeqCst);
    for (worker, values) in [real_worker, port_worker].into_iter().zip(saved) {
        for (offset, value) in [0x270u32, 0x274, 0x27c, 0x280, unit_offsets::ENTITY_TYPE].into_iter().zip(values) {
            save_to_memory(worker.0 + offset, value);
        }
    }
    live_support::destroy_standalone_maint(real_worker);
    live_support::destroy_standalone_maint(port_worker);
    finish_test(test_name, failures, failure_log)
}

static VALID_ANSWER: AtomicU32 = AtomicU32::new(0);

extern "thiscall" fn fake_valid(_cog: u32) -> u32 {
    VALID_ANSWER.load(Ordering::SeqCst)
}

/// `ZTMAINT_UPDATE_GOALS_LIVE`: `updateGoals` over the pending-predator flag, the cog goal's current goal id, the
/// predator result, the cog validity (the real `valid` runs on the embedded cog goal; the test swaps in one that
/// answers 0 or 1) and the goal flag, through recording fakes for the virtual calls. `ZTUnit::updateGoals` is
/// recorded by the keeper test's hook. Compares the exact call sequence and the worker's memory.
pub(crate) fn run_ztmaint_update_goals_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_UPDATE_GOALS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if let Err(message) = install_goals_hook() {
        failures.push(message);
    }
    GOALS_INTERCEPT.store(1, Ordering::SeqCst);
    let shared = vec![maint_type];
    let real_vtable_address = base() + MAINT_VTABLE_RVA;
    let mut fake_vtable: Vec<u32> = (0..VTABLE_SLOTS).map(|i| get_from_memory::<u32>(real_vtable_address + i * 4)).collect();
    fake_vtable[0x2fc / 4] = goals_find_predator as *const () as usize as u32;
    fake_vtable[0x1d8 / 4] = goals_goal_set as *const () as usize as u32;
    let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    for worker in [real_worker, port_worker] {
        save_to_memory(worker.0, fake_vtable.as_ptr() as u32);
    }
    // The embedded cog goal's vtable, copied with slot 0 (`valid`) replaced by an answer the test controls.
    let original_cog_vtable: u32 = get_from_memory(real_worker.0 + unit_offsets::COG_GOAL);
    let mut cog_vtable: Vec<u32> = (0..16).map(|i| get_from_memory::<u32>(original_cog_vtable + i * 4)).collect();
    cog_vtable[0] = fake_valid as *const () as usize as u32;
    for worker in [real_worker, port_worker] {
        save_to_memory(worker.0 + unit_offsets::COG_GOAL, cog_vtable.as_ptr() as u32);
    }
    let seed = rng();
    let mut sequences = std::collections::BTreeSet::new();
    let mut cases = 0;
    for pending in [0u8, 1] {
        for goal in [0x75u32, 0x6e] {
            for predator in [0u32, 0x1234] {
                for valid in [0u32, 1] {
                    for goal_flag in [0u8, 1] {
                        cases += 1;
                        GOALS_PREDATOR.store(predator, Ordering::SeqCst);
                        VALID_ANSWER.store(valid, Ordering::SeqCst);
                        let mut logs = Vec::new();
                        for (pole, worker) in [real_worker, port_worker].into_iter().enumerate() {
                            save_to_memory(worker.0 + unit_offsets::PREDATOR_CHECK_PENDING, pending);
                            save_to_memory(worker.0 + unit_offsets::COG_GOAL + 0x14, goal);
                            save_to_memory(worker.0 + unit_offsets::COG_GOAL_FLAG, goal_flag);
                            GOALS_LOG.lock().unwrap().clear();
                            pin_rng(seed);
                            if pole == 0 {
                                real::update_goals(worker.0);
                            } else {
                                worker.update_goals();
                            }
                            logs.push(GOALS_LOG.lock().unwrap().clone());
                        }
                        let case = format!("pending {pending}, goal {goal:#x}, predator {predator:#x}, valid {valid}, goal flag {goal_flag}");
                        if logs[0] != logs[1] {
                            failures.push(format!("{case}: real calls {:?}, port calls {:?}", logs[0], logs[1]));
                        }
                        sequences.insert(format!("{:?}", logs[0]));
                        // `ZTUnit::updateGoals` is recorded (kind 6) at the end of every path.
                        compare_memory(&case, real_worker, port_worker, &shared, &mut failures);
                    }
                }
            }
        }
    }
    for (label, wanted) in [("predator goal", "[4, 117, 3, 0]"), ("fallback goal", "[4, 120, 4, 0]")] {
        if !sequences.iter().any(|sequence| sequence.contains(wanted)) {
            failures.push(format!("no case reached the {label} ({wanted}) in {cases} cases"));
        }
    }
    if !sequences.iter().any(|sequence| sequence == "[[6, 0, 0, 0]]") {
        failures.push("no case ended with only ZTUnit::updateGoals".to_string());
    }
    GOALS_LOG.lock().unwrap().clear();
    unsafe { openzt_detour::generated::ztmaint::UPDATE_GOALS.hooked()(port_worker.0 as *const i32) };
    if GOALS_LOG.lock().unwrap().is_empty() {
        failures.push("the hooked address made no calls".to_string());
    }
    for worker in [real_worker, port_worker] {
        save_to_memory(worker.0, real_vtable_address);
        save_to_memory(worker.0 + unit_offsets::COG_GOAL, original_cog_vtable);
    }
    live_support::destroy_standalone_maint(real_worker);
    live_support::destroy_standalone_maint(port_worker);
    pin_rng(seed);
    GOALS_INTERCEPT.store(0, Ordering::SeqCst);
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_INIT_STATUS_VARS_LIVE`: `initStatusVars` on twin fixtures whose `+0x2a0`, `+0x64`, `+0x68` and timer are
/// dirtied first, with and without a type, comparing the whole worker; the RNG is pinned because `ZTStaff` draws two
/// numbers.
pub(crate) fn run_ztmaint_init_status_vars_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_INIT_STATUS_VARS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![maint_type, maint_type + 0x80];
    let seed = rng();
    let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    // A worker with no type is not exercised: `ZTStaff::initStatusVars` reads the type before the maintenance
    // override's own null check is reached.
    for type_present in [true] {
        for worker in [real_worker, port_worker] {
            save_to_memory(worker.0 + unit_offsets::ENTITY_TYPE, if type_present { maint_type } else { 0 });
            save_to_memory(worker.0 + UNUSED_2A0_OFFSET, 0x1234_5678u32);
            save_to_memory(worker.0 + unit_offsets::SELF_POINTER, 0xdead_beefu32);
            save_to_memory(worker.0 + unit_offsets::TYPE_BLOCK_POINTER, 0xdead_beefu32);
            worker.set_timer(-5);
        }
        pin_rng(seed);
        real::init_status_vars(real_worker.0);
        pin_rng(seed);
        port_worker.init_status_vars();
        pin_rng(seed);
        compare_memory(&format!("type {type_present}"), real_worker, port_worker, &shared, &mut failures);
        if type_present {
            let link: u32 = get_from_memory(port_worker.0 + unit_offsets::TYPE_BLOCK_POINTER);
            let expected = if get_from_memory::<u32>(maint_type + 0x84) != 0 { maint_type + 0x80 } else { 0 };
            if link != expected {
                failures.push(format!("+0x68 is {link:#x}, expected {expected:#x}"));
            }
        }
    }
    live_support::destroy_standalone_maint(real_worker);
    live_support::destroy_standalone_maint(port_worker);
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_TASK_AVAILABLE_LIVE`: `isTaskAvailable` for indices 0 to 40 (past the end of the type's bit vector) with the
/// type present and absent, real against port and the hooked address (low byte only: vanilla leaves the rest undefined).
pub(crate) fn run_ztmaint_task_available_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_TASK_AVAILABLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let worker = live_support::build_standalone_maint(maint_type);
    let mut trues = 0;
    for type_present in [true, false] {
        save_to_memory(worker.0 + unit_offsets::ENTITY_TYPE, if type_present { maint_type } else { 0 });
        for index in 0..40u32 {
            let real_result = real::is_task_available(worker.0, index) & 0xff != 0;
            let port_result = worker.is_task_available(index);
            let hooked = unsafe { IS_TASK_AVAILABLE.hooked()(worker.0 as *const i32, index) } & 0xff != 0;
            if real_result != port_result || real_result != hooked {
                failures.push(format!("type {type_present}, index {index}: real {real_result}, port {port_result}, hooked {hooked}"));
            }
            trues += real_result as u32;
        }
    }
    if trues == 0 {
        failures.push("no index was available, so the bit test was never true".to_string());
    }
    save_to_memory(worker.0 + unit_offsets::ENTITY_TYPE, maint_type);
    live_support::destroy_standalone_maint(worker);
    finish_test(test_name, failures, failure_log)
}

/// Builds a fake pool list holding `payloads` and swaps it into `DAT_00638fa4`; returns the sentinel and the original.
fn swap_task_list(payloads: &[u32]) -> (u32, u32) {
    let sentinel = make_list(payloads);
    let original: u32 = get_from_memory(base() + TASK_LIST_RVA);
    save_to_memory(base() + TASK_LIST_RVA, sentinel);
    (sentinel, original)
}

/// The events the fake pool's `getEvents(out)` hands `listen`: `(message code, target id)` pairs.
static LISTEN_EVENTS: Mutex<Vec<(u16, u32)>> = Mutex::new(Vec::new());

/// Fills `out` with a `0x1c`-byte-record vector from vanilla's allocator, as the real `getEvents` does.
extern "thiscall" fn fake_pool_listen_events(_this: u32, out: u32) {
    use openzt_detour::generated::poolalloc::ALLOCATE;

    let events = LISTEN_EVENTS.lock().unwrap().clone();
    if events.is_empty() {
        for word in 0..3 {
            save_to_memory(out + word * 4, 0u32);
        }
        return;
    }
    let bytes = events.len() as u32 * 0x1c;
    let buffer = unsafe { ALLOCATE.original()(bytes) } as u32;
    for (index, (code, target)) in events.iter().enumerate() {
        let record = buffer + index as u32 * 0x1c;
        for offset in (0..0x1c).step_by(4) {
            save_to_memory(record + offset, 0u32);
        }
        save_to_memory(record + 0x10, *target);
        save_to_memory(record + 0x16, *code);
    }
    save_to_memory(out, buffer);
    save_to_memory(out + 4, buffer + bytes);
    save_to_memory(out + 8, buffer + bytes);
}

/// `ZTMAINT_POOL_LISTEN_LIVE`: `ZTMaintTaskPool::listen` against the real body over random message sequences (every
/// task code `0x272e..=0x2734`, other codes before and after a kind is set, empty and long sequences that reach both
/// event-vector free paths). A fake pool serves the events and holds a fresh list; the queued tasks (kind, target,
/// worker, flag, in list order) must match.
pub(crate) fn run_ztmaint_pool_listen_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::{standalone::OPERATOR_NEW, ztmainttaskpool::LISTEN};

    let test_name = "ZTMAINT_POOL_LISTEN_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let mut vtable = vec![0u32; 8];
    vtable[2] = fake_pool_listen_events as *const () as usize as u32;
    let vtable = Box::leak(vtable.into_boxed_slice()).as_ptr() as u32;
    let codes = [0x272eu16, 0x272f, 0x2730, 0x2731, 0x2732, 0x2733, 0x2734, 0x2800, 0x2801];
    let mut state = 0x1234_5678u32;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state >> 8
    };
    let mut queued_total = 0usize;
    for case in 0..120u32 {
        let length = if case < 40 { (case % 8) as usize } else { (next() % 12) as usize };
        let events: Vec<(u16, u32)> = (0..length).map(|_| (codes[next() as usize % codes.len()], 0x100 + next() % 50)).collect();
        let mut outcomes = Vec::new();
        for pole in 0..2 {
            *LISTEN_EVENTS.lock().unwrap() = events.clone();
            let sentinel = unsafe { OPERATOR_NEW.original()(12) } as u32;
            save_to_memory(sentinel, sentinel);
            save_to_memory(sentinel + 4, sentinel);
            let pool = Box::leak(vec![vtable, sentinel, 0, 0].into_boxed_slice()).as_ptr() as u32;
            if pole == 0 {
                real::pool_listen(pool);
            } else {
                unsafe { LISTEN.hooked()(pool as *const i32) };
            }
            let tasks: Vec<(u32, u32, u32, u8)> = list_payloads(sentinel)
                .into_iter()
                .map(|task| (get_from_memory(task), get_from_memory(task + 4), get_from_memory(task + 8), get_from_memory(task + 0xc)))
                .collect();
            outcomes.push(tasks);
        }
        queued_total += outcomes[0].len();
        if outcomes[0] != outcomes[1] {
            failures.push(format!("events {events:x?}: real {:?}, hooked {:?}", outcomes[0], outcomes[1]));
        }
    }
    if queued_total < 100 {
        failures.push(format!("only {queued_total} tasks were queued over all cases"));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_TASKS_LIVE_POOL`: `setNewTask(0)` against the live task pool's own list, with a task from vanilla's
/// allocator queued twice through vanilla's `list<uint>::insert`. Real and port must leave the pool as they found it,
/// return both list nodes to the freelist and clear the worker's task; the task itself is freed through
/// `operator_delete`, which only matches vanilla's allocator because nothing here uses Rust's.
pub(crate) fn run_ztmaint_tasks_live_pool_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let test_name = "ZTMAINT_TASKS_LIVE_POOL";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let sentinel: u32 = get_from_memory(base() + TASK_LIST_RVA);
    if sentinel == 0 {
        failures.push("the live task pool has no list".to_string());
        return finish_test(test_name, failures, failure_log);
    }
    let baseline = list_payloads(sentinel);
    let mut outcomes = Vec::new();
    for pole in 0..2 {
        let worker = live_support::build_standalone_maint(maint_type);
        let task = unsafe { OPERATOR_NEW.original()(0x10) } as u32;
        save_to_memory(task + task_offsets::WORKER, worker.0);
        worker.set_current_task(task);
        crate::vanilla_list::push_back(sentinel, task);
        crate::vanilla_list::push_back(sentinel, task);
        let queued = list_payloads(sentinel).iter().filter(|payload| **payload == task).count();
        let before: u32 = get_from_memory(base() + FREELIST_12_RVA);
        if pole == 0 {
            real::set_new_task(worker.0, 0);
        } else {
            worker.set_new_task(0);
        }
        let pushed = freelist_pushed(before);
        outcomes.push((queued, list_payloads(sentinel) == baseline, worker.current_task(), pushed));
        live_support::destroy_standalone_maint(worker);
    }
    if outcomes[0] != outcomes[1] {
        failures.push(format!("(queued, pool restored, task, nodes freed) real {:?}, port {:?}", outcomes[0], outcomes[1]));
    }
    if outcomes[1] != (2, true, 0, 2) {
        failures.push(format!("port outcome {:?}, expected (2, true, 0, 2)", outcomes[1]));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_TASKS_LIVE`: `setNewTask` (no current task; a current task held by zero, one and two pool nodes among
/// others) and `finishTask` (through the hooked fastcall address), real against port. The pool list is a fake swapped
/// into the global; compared: the surviving payloads, the worker's task and how many nodes went on the freelist. Then
/// `removeFromMap` both ways: `false` detaches the task without freeing it (the task's worker field clears), `true`
/// finishes it.
pub(crate) fn run_ztmaint_tasks_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_TASKS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![maint_type];
    let other_a = 0x4000_0010u32;
    let other_b = 0x4000_0020u32;
    // Layout of each case: payload sequence with `T` standing for the worker's own task.
    let layouts: [(&str, &[Option<u32>]); 4] = [
        ("task not queued", &[Some(other_a), Some(other_b)]),
        ("queued once", &[Some(other_a), None, Some(other_b)]),
        ("queued twice", &[None, Some(other_a), None]),
        ("empty list", &[]),
    ];
    for (label, layout) in layouts {
        for new_task in [0u32, 0x5555] {
            let mut results = Vec::new();
            for pole in 0..2 {
                let worker = live_support::build_standalone_maint(maint_type);
                let task = alloc(0x10);
                save_to_memory(task + task_offsets::WORKER, worker.0);
                worker.set_current_task(task);
                let payloads: Vec<u32> = layout.iter().map(|entry| entry.unwrap_or(task)).collect();
                let (sentinel, original) = swap_task_list(&payloads);
                let before: u32 = get_from_memory(base() + FREELIST_12_RVA);
                if pole == 0 {
                    real::set_new_task(worker.0, new_task);
                } else {
                    worker.set_new_task(new_task);
                }
                let remaining: Vec<u32> = list_payloads(sentinel).into_iter().map(|p| if p == task { 1 } else { p }).collect();
                let pushed = freelist_pushed(before);
                results.push((remaining, worker.current_task(), pushed));
                save_to_memory(base() + TASK_LIST_RVA, original);
                live_support::destroy_standalone_maint(worker);
            }
            let case = format!("{label}, new task {new_task:#x}");
            if results[0] != results[1] {
                failures.push(format!("setNewTask {case}: real {:?}, port {:?}", results[0], results[1]));
            }
            let expected_queued = layout.iter().filter(|entry| entry.is_none()).count();
            if results[1].2 != expected_queued || results[1].1 != new_task {
                failures.push(format!("setNewTask {case}: port freed {} nodes (expected {expected_queued}), task {:#x}", results[1].2, results[1].1));
            }
        }
    }
    // No current task: the new one is simply stored and the list is untouched.
    for pole in 0..2 {
        let worker = live_support::build_standalone_maint(maint_type);
        let (sentinel, original) = swap_task_list(&[other_a]);
        if pole == 0 {
            real::set_new_task(worker.0, 0x777);
        } else {
            worker.set_new_task(0x777);
        }
        if worker.current_task() != 0x777 || list_payloads(sentinel) != vec![other_a] {
            failures.push(format!("setNewTask without a task, pole {pole}: task {:#x}, list {:?}", worker.current_task(), list_payloads(sentinel)));
        }
        worker.set_current_task(0);
        save_to_memory(base() + TASK_LIST_RVA, original);
        live_support::destroy_standalone_maint(worker);
    }
    // finishTask through the hooked fastcall address.
    {
        let worker = live_support::build_standalone_maint(maint_type);
        let task = alloc(0x10);
        worker.set_current_task(task);
        let (sentinel, original) = swap_task_list(&[task]);
        unsafe { FINISH_TASK.hooked()(worker.0 as *const std::ffi::c_void) };
        if worker.current_task() != 0 || !list_payloads(sentinel).is_empty() {
            failures.push(format!("hooked finishTask: task {:#x}, list {:?}", worker.current_task(), list_payloads(sentinel)));
        }
        save_to_memory(base() + TASK_LIST_RVA, original);
        live_support::destroy_standalone_maint(worker);
    }
    // removeFromMap both ways.
    for param in [false, true] {
        let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
        let mut observed = Vec::new();
        for (pole, worker) in [real_worker, port_worker].into_iter().enumerate() {
            let task = alloc(0x10);
            save_to_memory(task + task_offsets::WORKER, worker.0);
            worker.set_current_task(task);
            let (sentinel, original) = swap_task_list(&[task]);
            if pole == 0 {
                real::remove_from_map(worker.0, param);
            } else {
                worker.remove_from_map(param);
            }
            observed.push((worker.current_task(), list_payloads(sentinel).len(), if param { 0 } else { get_from_memory::<u32>(task + task_offsets::WORKER) }));
            save_to_memory(base() + TASK_LIST_RVA, original);
        }
        if observed[0] != observed[1] || observed[1].0 != 0 {
            failures.push(format!("removeFromMap({param}): real {:?}, port {:?}", observed[0], observed[1]));
        }
        compare_memory(&format!("removeFromMap({param})"), real_worker, port_worker, &shared, &mut failures);
        live_support::destroy_standalone_maint(real_worker);
        live_support::destroy_standalone_maint(port_worker);
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_IS_TARGETED_LIVE`: `isTargeted` against a fake entity list holding maintenance workers heading for
/// different tiles, a keeper (not a worker), a null entry and the asking worker itself, for tiles that match one
/// other worker, only the asker, only the keeper, or nothing; real, port and the hooked address.
pub(crate) fn run_ztmaint_is_targeted_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_IS_TARGETED_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let keeper = ztkeeper::live_support::find_keeper_type().map(ztkeeper::live_support::build_standalone_keeper);
    let asker = live_support::build_standalone_maint(maint_type);
    let (other_one, other_two) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    save_to_memory(asker.0 + unit_offsets::TARGET_TILE, 0x100u32);
    save_to_memory(other_one.0 + unit_offsets::TARGET_TILE, 0x200u32);
    save_to_memory(other_two.0 + unit_offsets::TARGET_TILE, 0x300u32);
    let mut entries = vec![0, asker.0, other_one.0, other_two.0];
    if let Some(keeper) = keeper {
        save_to_memory(keeper.0 + unit_offsets::TARGET_TILE, 0x400u32);
        entries.push(keeper.0);
    }
    let sentinel = make_list(&entries);
    let original: u32 = get_from_memory(base() + ENTITY_LIST_RVA);
    save_to_memory(base() + ENTITY_LIST_RVA, sentinel);
    let mut trues = 0;
    for tile in [0x100u32, 0x200, 0x300, 0x400, 0x500] {
        for worker in [asker, other_one] {
            let real_result = real::is_targeted(worker.0, tile) & 0xff != 0;
            let port_result = worker.is_targeted(tile);
            let hooked = unsafe { IS_TARGETED.hooked()(worker.0 as *const i32, tile as i32) } & 0xff != 0;
            if real_result != port_result || real_result != hooked {
                failures.push(format!("tile {tile:#x}, asker {:#x}: real {real_result}, port {port_result}, hooked {hooked}", worker.0));
            }
            trues += real_result as u32;
        }
    }
    if trues == 0 {
        failures.push("no query was answered true".to_string());
    }
    save_to_memory(base() + ENTITY_LIST_RVA, original);
    live_support::destroy_standalone_maint(asker);
    live_support::destroy_standalone_maint(other_one);
    live_support::destroy_standalone_maint(other_two);
    if let Some(keeper) = keeper {
        ztkeeper::live_support::destroy_standalone_keeper(keeper);
    }
    finish_test(test_name, failures, failure_log)
}

/// Bytes of worker data `load` consumes before `ZTStaff::load` for save version `version` and a stream storing `stored`
/// task bits.
fn maint_load_bytes(version: u32, stored: usize) -> usize {
    let mut length = 0;
    if version > 0x22 {
        length += 4;
    }
    if version > 0x5b {
        length += 4 + 4 + 2 + 4 + stored;
    }
    length
}

fn run_load(worker: ZTMaint, bytes: Vec<u8>, version: u32, real_body: bool) -> (bool, usize) {
    io_redirect::begin_replay(bytes);
    let result = if real_body { real::load(worker.0, std::ptr::null(), version) } else { worker.load(std::ptr::null(), version) };
    let consumed = io_redirect::replay_position();
    io_redirect::end_replay();
    (result, consumed)
}

/// `ZTMAINT_SAVE_LOAD_LIVE`: `save` writes the same bytes and result as the real body for a dirtied worker (the bytes
/// are `+0x2a0`, `+0x298`, `+0x294`, the 16-bit count, the bit count, one byte per bit, then the `ZTStaff` data); `load` is
/// compared over the version boundaries (`0x22`, `0x23`, `0x5b`, `0x5c`, `0x5d`) with streams that hold exactly the
/// worker's data (so the `ZTStaff` read finds nothing left), one byte short, and with 3 / 4 stored task bits
/// against the worker's 4-bit vector and with 6 / 9 stored bits (the bits past the vector's length are left in the stream
/// for `ZTStaff::load`, which reads and fails identically on both sides), comparing result, bytes consumed and the
/// whole worker. A last round trip loads a real save.
pub(crate) fn run_ztmaint_save_load_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_SAVE_LOAD_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let shared = vec![maint_type];
    let dirty = |worker: ZTMaint| {
        save_to_memory(worker.0 + UNUSED_2A0_OFFSET, 0x0102_0304u32);
        save_to_memory(worker.0 + PREVIOUS_TASK_KIND_OFFSET, 0x1112_1314u32);
        save_to_memory(worker.0 + CURRENT_TASK_KIND_OFFSET, 0x2122_2324u32);
        save_to_memory(worker.0 + 0x2bc, 0x3132u16);
        worker.set_task_bit(0, true);
        worker.set_task_bit(1, false);
        worker.set_task_bit(2, true);
        worker.set_task_bit(3, true);
    };

    let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    dirty(real_worker);
    dirty(port_worker);
    io_redirect::begin_capture();
    let real_ok = real::save(real_worker.0, std::ptr::null());
    let real_bytes = io_redirect::end_capture();
    io_redirect::begin_capture();
    let port_ok = port_worker.save(std::ptr::null());
    let port_bytes = io_redirect::end_capture();
    if real_ok != port_ok {
        failures.push(format!("save: real returned {real_ok}, port {port_ok}"));
    }
    if real_bytes != port_bytes {
        failures.push(format!("save: real wrote {} bytes, port {}, or the bytes differ", real_bytes.len(), port_bytes.len()));
    }
    let expected_prefix = [0x04u8, 0x03, 0x02, 0x01, 0x14, 0x13, 0x12, 0x11, 0x24, 0x23, 0x22, 0x21, 0x32, 0x31, 4, 0, 0, 0, 1, 0, 1, 1];
    if !port_bytes.starts_with(&expected_prefix) {
        failures.push(format!("save: leading bytes {:02x?}, expected {:02x?}", &port_bytes[..port_bytes.len().min(22)], expected_prefix));
    }
    live_support::destroy_standalone_maint(real_worker);
    live_support::destroy_standalone_maint(port_worker);

    for version in [0x22_u32, 0x23, 0x5b, 0x5c, 0x5d] {
        for stored in [3usize, 4, 6, 9] {
            if version <= 0x5b && stored != 4 {
                continue;
            }
            let length = maint_load_bytes(version, stored);
            let mut stream: Vec<u8> = Vec::new();
            if version > 0x22 {
                stream.extend_from_slice(&0x0a0b_0c0du32.to_le_bytes());
            }
            if version > 0x5b {
                stream.extend_from_slice(&0x1112_1314u32.to_le_bytes());
                stream.extend_from_slice(&0x2122_2324u32.to_le_bytes());
                stream.extend_from_slice(&3u16.to_le_bytes());
                stream.extend_from_slice(&(stored as u32).to_le_bytes());
                stream.extend((0..stored).map(|i| (i % 2) as u8));
            }
            debug_assert_eq!(stream.len(), length);
            let mut streams = vec![("exact", stream.clone())];
            if length > 0 {
                streams.push(("short", stream[..length - 1].to_vec()));
            }
            for (label, bytes) in streams {
                let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
                let (real_result, real_consumed) = run_load(real_worker, bytes.clone(), version, true);
                let (port_result, port_consumed) = run_load(port_worker, bytes, version, false);
                let case = format!("load v{version:#x} stored {stored} ({label})");
                if real_result != port_result {
                    failures.push(format!("{case}: real returned {real_result}, port {port_result}"));
                }
                if real_consumed != port_consumed {
                    failures.push(format!("{case}: real consumed {real_consumed} bytes, port {port_consumed}"));
                }
                compare_memory(&case, real_worker, port_worker, &shared, &mut failures);
                live_support::destroy_standalone_maint(real_worker);
                live_support::destroy_standalone_maint(port_worker);
            }
        }
    }

    let source = live_support::build_standalone_maint(maint_type);
    dirty(source);
    io_redirect::begin_capture();
    real::save(source.0, std::ptr::null());
    let saved = io_redirect::end_capture();
    live_support::destroy_standalone_maint(source);
    let (real_worker, port_worker) = (live_support::build_standalone_maint(maint_type), live_support::build_standalone_maint(maint_type));
    let (real_result, real_consumed) = run_load(real_worker, saved.clone(), 0x5d, true);
    let (port_result, port_consumed) = run_load(port_worker, saved, 0x5d, false);
    if real_result != port_result || real_consumed != port_consumed {
        failures.push(format!("round trip: real {real_result}/{real_consumed}, port {port_result}/{port_consumed}"));
    }
    compare_memory("round trip", real_worker, port_worker, &shared, &mut failures);
    if port_worker.task_bit(0) != true || port_worker.task_bit(1) != false || port_worker.task_bit(2) != true || port_worker.task_bit(3) != true {
        failures.push("round trip: the port did not restore the task bits".to_string());
    }
    live_support::destroy_standalone_maint(real_worker);
    live_support::destroy_standalone_maint(port_worker);
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_FIND_FENCE_LIVE`: `findFenceToFixOnTile` over every live tile (up to 200x200): the returned direction and
/// the wear written through the out pointer, real against port, plus the hooked address on a sample. A zoo with no
/// fence worth fixing only exercises the empty result, which is logged as the coverage gap it is.
pub(crate) fn run_ztmaint_find_fence_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_FIND_FENCE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();
    let mut mismatches = 0;
    let mut found = 0;
    // Interior tiles only: vanilla dereferences a missing neighbour on the map edge and faults.
    for y in 1..world.map_y_size.min(200) - 1 {
        for x in 1..world.map_x_size.min(200) - 1 {
            let tile = world.get_tile_ptr(x, y);
            let (mut real_wear, mut port_wear, mut hooked_wear) = (0xabcdi32, 0xabcdi32, 0xabcdi32);
            let real_direction = real::find_fence_to_fix_on_tile(tile, &mut real_wear as *mut i32 as u32);
            let port_direction = crate::ztmaint::find_fence_to_fix_on_tile(tile, &mut port_wear as *mut i32 as u32);
            if real_direction != port_direction || real_wear != port_wear {
                mismatches += 1;
                if mismatches <= 10 {
                    failures.push(format!("tile ({x},{y}): real {real_direction:#x}/{real_wear}, port {port_direction:#x}/{port_wear}"));
                }
            }
            found += (real_direction != 0xffff_ffff) as u32;
            if x == y && x % 17 == 0 {
                let hooked = unsafe { FIND_FENCE_TO_FIX_ON_TILE.hooked()(tile as *const u32, &mut hooked_wear as *mut i32 as *const i32) };
                if hooked != real_direction || hooked_wear != real_wear {
                    failures.push(format!("tile ({x},{y}): hooked {hooked:#x}/{hooked_wear}, real {real_direction:#x}/{real_wear}"));
                }
            }
        }
    }
    if mismatches > 10 {
        failures.push(format!("{mismatches} mismatches in all"));
    }
    tracing::info!("{test_name}: {found} tiles had a fence worth fixing");
    finish_test(test_name, failures, failure_log)
}

static POOL_EVENT_CALLS: Mutex<Vec<[u32; 3]>> = Mutex::new(Vec::new());

extern "thiscall" fn fake_pool_get_events(_this: u32, a: u32, b: u32, c: u32) {
    POOL_EVENT_CALLS.lock().unwrap().push([a, b, c]);
}

/// `ZTMAINT_TASK_POOL_LIVE`: `ZTMaintTaskPool::getEvents` forwards `(out, 0, 0x4d)` to its own vtable `+0xc`; `clear` on a
/// fake pool of three tasks (one with no worker, one whose worker holds that task, one whose worker holds another
/// task) releases the workers' tasks as vanilla does, leaves the list empty and self-linked, and pushes every list
/// node on the freelist; real against port.
pub(crate) fn run_ztmaint_task_pool_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_TASK_POOL_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let mut fake_pool_vtable = vec![0u32; 8];
    fake_pool_vtable[3] = fake_pool_get_events as *const () as usize as u32;
    let pool_for_events = vec![fake_pool_vtable.as_ptr() as u32, 0];
    for pole in 0..2 {
        POOL_EVENT_CALLS.lock().unwrap().clear();
        if pole == 0 {
            real::pool_get_events(pool_for_events.as_ptr() as u32, 0x77);
        } else {
            unsafe { openzt_detour::generated::ztmainttaskpool::GET_EVENTS.hooked()(pool_for_events.as_ptr() as *const i32, 0x77) };
        }
        if POOL_EVENT_CALLS.lock().unwrap().as_slice() != [[0x77, 0, 0x4d]] {
            failures.push(format!("getEvents pole {pole}: calls {:?}", POOL_EVENT_CALLS.lock().unwrap()));
        }
    }

    let mut observed = Vec::new();
    for pole in 0..2 {
        let worker_holding = live_support::build_standalone_maint(maint_type);
        let worker_other = live_support::build_standalone_maint(maint_type);
        let tasks = [alloc(0x10), alloc(0x10), alloc(0x10)];
        let other_task = alloc(0x10);
        save_to_memory(tasks[1] + task_offsets::WORKER, worker_holding.0);
        worker_holding.set_current_task(tasks[1]);
        save_to_memory(tasks[2] + task_offsets::WORKER, worker_other.0);
        worker_other.set_current_task(other_task);
        save_to_memory(other_task + task_offsets::WORKER, worker_other.0);
        let sentinel = make_list(&tasks);
        let pool = [0u32, sentinel];
        let before: u32 = get_from_memory(base() + FREELIST_12_RVA);
        if pole == 0 {
            real::pool_clear(pool.as_ptr() as u32);
        } else {
            unsafe { openzt_detour::generated::ztmainttaskpool::CLEAR.hooked()(pool.as_ptr() as *const std::ffi::c_void) };
        }
        let empty = get_from_memory::<u32>(sentinel) == sentinel && get_from_memory::<u32>(sentinel + 4) == sentinel;
        observed.push((empty, freelist_pushed(before), worker_holding.current_task(), worker_other.current_task(), get_from_memory::<u32>(other_task + task_offsets::WORKER)));
        live_support::destroy_standalone_maint(worker_holding);
        live_support::destroy_standalone_maint(worker_other);
    }
    if observed[0] != observed[1] || observed[1] != (true, 3, 0, 0, 0) {
        failures.push(format!("clear: real {:?}, port {:?}, expected (true, 3, 0, 0, 0)", observed[0], observed[1]));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_FIND_FENCE_LOWERED_LIVE`: `findFenceToFixOnTile` with live fences made worth fixing. Up to six distinct
/// fences have their wear dwords (`+0x15c`, `+0x160`) set low and are kept only if the real `isWorthFixing` agrees (the
/// fence type must be a repairable one). Each fence's own tile and its eight neighbours are then compared real, port
/// and hooked address, so a shared edge is seen from both sides; the fence's own tile must find a fence with that
/// wear. The dwords are restored afterwards.
pub(crate) fn run_ztmaint_find_fence_lowered_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::{util::get_from_memory as read, ztmegatilemgr::entity_type_matches};
    const FENCE_TAG_RVA: u32 = 0x0023_8660;
    const EDGE_SLOTS: u32 = 0x14;
    const WEAR_DWORDS: [u32; 2] = [0x15c, 0x160];
    let test_name = "ZTMAINT_FIND_FENCE_LOWERED_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let world = globals().ztworldmgr();

    let mut fences: Vec<(u32, (u32, u32))> = Vec::new();
    'search: for y in 2..world.map_y_size.min(200) - 2 {
        for x in 2..world.map_x_size.min(200) - 2 {
            let tile = world.get_tile_ptr(x, y);
            for slot in 0..4 {
                let fence: u32 = read(tile + EDGE_SLOTS + slot * 4);
                if fence != 0 && unsafe { entity_type_matches(fence, FENCE_TAG_RVA) } && !fences.iter().any(|&(f, _)| f == fence) {
                    // Keep the chosen fences apart so their neighbourhoods do not overlap.
                    if fences.iter().all(|&(_, (fx, fy))| fx.abs_diff(x) > 3 || fy.abs_diff(y) > 3) {
                        fences.push((fence, (x, y)));
                    }
                    if fences.len() >= 6 {
                        break 'search;
                    }
                }
            }
        }
    }
    if fences.is_empty() {
        failures.push("the live zoo holds no fence".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let mut lowered = 0;
    for (index, &(fence, (fx, fy))) in fences.iter().enumerate() {
        let saved: Vec<i32> = WEAR_DWORDS.iter().map(|&offset| read::<i32>(fence + offset)).collect();
        let wear = -1000 - index as i32;
        for &offset in &WEAR_DWORDS {
            save_to_memory(fence + offset, wear);
        }
        let worth = crate::ztfence::test_real::is_worth_fixing(fence as u32);
        if worth {
            lowered += 1;
            let mut own_tile_found = false;
            for dy in [-1i32, 0, 1] {
                for dx in [-1i32, 0, 1] {
                    let (x, y) = ((fx as i32 + dx) as u32, (fy as i32 + dy) as u32);
                    let tile = world.get_tile_ptr(x, y);
                    let (mut real_wear, mut port_wear, mut hooked_wear) = (0xabcdi32, 0xabcdi32, 0xabcdi32);
                    let real_direction = real::find_fence_to_fix_on_tile(tile, &mut real_wear as *mut i32 as u32);
                    let port_direction = crate::ztmaint::find_fence_to_fix_on_tile(tile, &mut port_wear as *mut i32 as u32);
                    let hooked = unsafe { FIND_FENCE_TO_FIX_ON_TILE.hooked()(tile as *const u32, &mut hooked_wear as *mut i32 as *const i32) };
                    if real_direction != port_direction || real_wear != port_wear || hooked != real_direction || hooked_wear != real_wear {
                        failures.push(format!(
                            "fence {fence:#x} tile ({x},{y}): real {real_direction:#x}/{real_wear}, port {port_direction:#x}/{port_wear}, hooked {hooked:#x}/{hooked_wear}"
                        ));
                    }
                    if (dx, dy) == (0, 0) && real_direction != 0xffff_ffff && real_wear <= wear {
                        own_tile_found = true;
                    }
                }
            }
            if !own_tile_found {
                failures.push(format!("fence {fence:#x} at ({fx},{fy}) lowered to {wear} was not found from its own tile"));
            }
        }
        for (&offset, &value) in WEAR_DWORDS.iter().zip(&saved) {
            save_to_memory(fence + offset, value);
        }
    }
    if lowered == 0 {
        failures.push(format!("none of {} live fences was worth fixing once its wear was lowered", fences.len()));
    }
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_PERF_COMPARE_LIVE`: per-call cost of the maintenance worker's per-tick and pathfinder functions, vanilla
/// against the Rust port: `update` (the timer path, with `BFEntity::update` recorded by the test hook), `isTaskAvailable`
/// over the type's bit vector and `findFenceToFixOnTile` over every interior live tile. Release battery only (skipped in
/// debug builds, where `.vanilla()` looks the address up in a registry on each call).
pub(crate) fn run_ztmaint_perf_compare_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::hint::black_box;

    use super::ztkeeper::{median_ns_per_call, PoleTimes, PERF_FAIL_RATIO};

    let test_name = "ZTMAINT_PERF_COMPARE_LIVE";
    if cfg!(debug_assertions) {
        write_success_line(failure_log, &format!("{test_name} (skipped: debug build)"));
        return false;
    }
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    if let Err(message) = install_entity_update_hook() {
        failures.push(message);
        return finish_test(test_name, failures, failure_log);
    }
    let world = globals().ztworldmgr();
    let mut results: Vec<PoleTimes> = Vec::new();

    {
        let worker = live_support::build_standalone_maint(maint_type);
        let saved = [0x270u32, 0x274, 0x27c, 0x280].map(|offset| get_from_memory::<u32>(worker.0 + offset));
        let (first, second) = (vec![0x11u32; 8], vec![0x22u32; 8]);
        save_to_memory(worker.0 + 0x270, first.as_ptr() as u32);
        save_to_memory(worker.0 + 0x274, first.as_ptr() as u32 + 16);
        save_to_memory(worker.0 + 0x27c, second.as_ptr() as u32);
        save_to_memory(worker.0 + 0x280, second.as_ptr() as u32 + 8);
        UPDATE_INTERCEPT.store(1, Ordering::SeqCst);
        const CALLS: usize = 20_000;
        let mut vanilla = || {
            worker.set_timer(i32::MAX / 2);
            UPDATE_LOG.lock().unwrap().clear();
            for _ in 0..CALLS {
                real::update(worker.0, black_box(1));
            }
        };
        let mut port = || {
            worker.set_timer(i32::MAX / 2);
            UPDATE_LOG.lock().unwrap().clear();
            for _ in 0..CALLS {
                worker.update(black_box(1));
            }
        };
        let mut hooked = || {
            worker.set_timer(i32::MAX / 2);
            UPDATE_LOG.lock().unwrap().clear();
            for _ in 0..CALLS {
                unsafe { openzt_detour::generated::ztmaint::UPDATE.hooked()(worker.0 as *const i32, black_box(1)) };
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, CALLS);
        results.push(PoleTimes { label: "update (timer path)".to_string(), vanilla: times[0], port: times[1], hooked: times[2] });
        UPDATE_INTERCEPT.store(0, Ordering::SeqCst);
        UPDATE_LOG.lock().unwrap().clear();
        for (offset, value) in [0x270u32, 0x274, 0x27c, 0x280].into_iter().zip(saved) {
            save_to_memory(worker.0 + offset, value);
        }
        live_support::destroy_standalone_maint(worker);
        drop((first, second));
    }

    {
        let worker = live_support::build_standalone_maint(maint_type);
        const CALLS: usize = 40;
        let mut vanilla = || {
            for _ in 0..1000 {
                for index in 0..CALLS as u32 {
                    black_box(real::is_task_available(worker.0, black_box(index)) & 0xff);
                }
            }
        };
        let mut port = || {
            for _ in 0..1000 {
                for index in 0..CALLS as u32 {
                    black_box(worker.is_task_available(black_box(index)));
                }
            }
        };
        let mut hooked = || {
            for _ in 0..1000 {
                for index in 0..CALLS as u32 {
                    black_box(unsafe { IS_TASK_AVAILABLE.hooked()(worker.0 as *const i32, black_box(index)) } & 0xff);
                }
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, 1000 * CALLS);
        results.push(PoleTimes { label: "isTaskAvailable".to_string(), vanilla: times[0], port: times[1], hooked: times[2] });
        live_support::destroy_standalone_maint(worker);
    }

    {
        let mut tiles: Vec<u32> = Vec::new();
        for y in 1..world.map_y_size.min(200) - 1 {
            for x in 1..world.map_x_size.min(200) - 1 {
                tiles.push(world.get_tile_ptr(x, y));
            }
        }
        let calls = tiles.len();
        let mut wear = 0i32;
        let wear_pointer = &mut wear as *mut i32;
        let mut vanilla = || {
            for &tile in &tiles {
                black_box(real::find_fence_to_fix_on_tile(black_box(tile), wear_pointer as u32));
            }
        };
        let mut port = || {
            for &tile in &tiles {
                black_box(crate::ztmaint::find_fence_to_fix_on_tile(black_box(tile), wear_pointer as u32));
            }
        };
        let mut hooked = || {
            for &tile in &tiles {
                black_box(unsafe { FIND_FENCE_TO_FIX_ON_TILE.hooked()(black_box(tile) as *const u32, wear_pointer as *const i32) });
            }
        };
        let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, calls);
        results.push(PoleTimes { label: format!("findFenceToFixOnTile ({calls} tiles)"), vanilla: times[0], port: times[1], hooked: times[2] });
    }

    {
        // `updateGoals` with the virtual calls and `ZTUnit::updateGoals` going to the recording fakes the correctness test
        // uses, so the numbers include the same small recording cost in every pole.
        if let Err(message) = install_goals_hook() {
            failures.push(message);
        }
        GOALS_INTERCEPT.store(1, Ordering::SeqCst);
        let worker = live_support::build_standalone_maint(maint_type);
        let real_vtable_address = base() + MAINT_VTABLE_RVA;
        let mut fake_vtable: Vec<u32> = (0..VTABLE_SLOTS).map(|i| get_from_memory::<u32>(real_vtable_address + i * 4)).collect();
        fake_vtable[0x2fc / 4] = goals_find_predator as *const () as usize as u32;
        fake_vtable[0x1d8 / 4] = goals_goal_set as *const () as usize as u32;
        save_to_memory(worker.0, fake_vtable.as_ptr() as u32);
        let original_cog_vtable: u32 = get_from_memory(worker.0 + unit_offsets::COG_GOAL);
        let mut cog_vtable: Vec<u32> = (0..16).map(|i| get_from_memory::<u32>(original_cog_vtable + i * 4)).collect();
        cog_vtable[0] = fake_valid as *const () as usize as u32;
        save_to_memory(worker.0 + unit_offsets::COG_GOAL, cog_vtable.as_ptr() as u32);
        const CALLS: usize = 20_000;
        for (label, pending, goal, predator, valid) in [("updateGoals (valid cog goal)", 0u8, 0x6eu32, 0u32, 1u32), ("updateGoals (predator branch)", 1, 0x75, 0x1234, 1)] {
            GOALS_PREDATOR.store(predator, Ordering::SeqCst);
            VALID_ANSWER.store(valid, Ordering::SeqCst);
            save_to_memory(worker.0 + unit_offsets::PREDATOR_CHECK_PENDING, pending);
            save_to_memory(worker.0 + unit_offsets::COG_GOAL + 0x14, goal);
            let mut vanilla = || {
                GOALS_LOG.lock().unwrap().clear();
                for _ in 0..CALLS {
                    real::update_goals(worker.0);
                    save_to_memory(worker.0 + unit_offsets::PREDATOR_CHECK_PENDING, pending);
                }
            };
            let mut port = || {
                GOALS_LOG.lock().unwrap().clear();
                for _ in 0..CALLS {
                    worker.update_goals();
                    save_to_memory(worker.0 + unit_offsets::PREDATOR_CHECK_PENDING, pending);
                }
            };
            let mut hooked = || {
                GOALS_LOG.lock().unwrap().clear();
                for _ in 0..CALLS {
                    unsafe { openzt_detour::generated::ztmaint::UPDATE_GOALS.hooked()(worker.0 as *const i32) };
                    save_to_memory(worker.0 + unit_offsets::PREDATOR_CHECK_PENDING, pending);
                }
            };
            let times = median_ns_per_call(&mut [&mut vanilla, &mut port, &mut hooked], 9, CALLS);
            results.push(PoleTimes { label: label.to_string(), vanilla: times[0], port: times[1], hooked: times[2] });
        }
        GOALS_LOG.lock().unwrap().clear();
        GOALS_INTERCEPT.store(0, Ordering::SeqCst);
        save_to_memory(worker.0, real_vtable_address);
        save_to_memory(worker.0 + unit_offsets::COG_GOAL, original_cog_vtable);
        live_support::destroy_standalone_maint(worker);
    }

    for result in &results {
        if result.hooked / result.vanilla > PERF_FAIL_RATIO {
            failures.push(format!("hooked is more than {PERF_FAIL_RATIO}x vanilla: {}", result.summary()));
        }
    }
    if failures.is_empty() {
        let summary = results.iter().map(PoleTimes::summary).collect::<Vec<_>>().join("; ");
        write_success_line(failure_log, &format!("{test_name} ({summary})"));
        false
    } else {
        finish_test(test_name, failures, failure_log)
    }
}

/// `ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD_LIVE`: compares vanilla and ported `ZTMaint::isMatchingEntityInWorld`
/// (`0x004a2408`) across seeded object lists, fake `ZTFood`/`ZTScenery` entities and a fake 4x4 habitat tile grid,
/// covering: no list, empty list, list with wrong name, non-food match (`param_2` false/true, non-world vs world
/// habitat, null tile), food match (`param_2` false/true), and the `"objectsotherpoo"` world-entity-vector `ZTFood`
/// scan (out of zoo, null habitat, occupied exhibit, targeted tile, empty exhibit, world habitat, wrong name).
pub(crate) fn run_ztmaint_is_matching_entity_in_world_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    const GRID_W: usize = 4;
    const GRID_H: usize = 4;
    const TILE_STRIDE: usize = 0x8c;
    const MAP_OFFSET: u32 = 0x8;
    const MAP_WIDTH: u32 = 0x2c;
    const MAP_HEIGHT: u32 = 0x30;
    const MAP_TILES: u32 = 0x38;
    const WORLD_ENTITIES_BEGIN: u32 = 0x80;
    const WORLD_ENTITIES_END: u32 = 0x84;
    const HABITATMGR_GRID: u32 = 0x28;
    const TILE_X: u32 = 0x34;
    const TILE_Y: u32 = 0x38;
    const TILE_FLAGS: u32 = 0x83;
    const ENTITY_POS_X: u32 = 0x114;
    const ENTITY_POS_Y: u32 = 0x118;
    const ENTITY_TYPE: u32 = 0x128;
    const HABITAT_IS_WORLD: u32 = 0x2c;

    unsafe extern "thiscall" fn fake_is_cast_food(_this: u32, tag: u32) -> bool {
        tag == base() + FOOD_TAG_RVA
    }
    unsafe extern "thiscall" fn fake_is_cast_maint(_this: u32, tag: u32) -> bool {
        tag == base() + MAINT_TYPE_TAG_RVA
    }
    unsafe extern "thiscall" fn fake_is_cast_other(_this: u32, _tag: u32) -> bool {
        false
    }
    unsafe extern "thiscall" fn fake_get_habitat_from_tile(_this: u32, tile: u32) -> u32 {
        if tile == 0 {
            return 0;
        }
        let hab_mgr: u32 = get_from_memory(base() + crate::ztworld::mgr::statics::GLOBAL_ZTHABITATMGR_RVA);
        if hab_mgr == 0 {
            return 0;
        }
        let tx = get_from_memory::<i32>(tile + TILE_X);
        let ty = get_from_memory::<i32>(tile + TILE_Y);
        let grid_base = get_from_memory::<u32>(hab_mgr + HABITATMGR_GRID);
        let col_ptr = get_from_memory::<u32>(grid_base.wrapping_add((tx * 0xc) as u32));
        get_from_memory::<u32>(col_ptr.wrapping_add((ty * 0x28) as u32))
    }

    let test_name = "ZTMAINT_IS_MATCHING_ENTITY_IN_WORLD_LIVE";
    let mut failures: Vec<String> = Vec::new();

    // Fake world + 4x4 map + 4x4 habitat grid.
    let world_buf = FakeObject::<class::ZtWorldMgr>::new();
    let hab_mgr_buf = FakeObject::<class::ZtHabitatMgr>::new();
    let mut tiles = Box::new([0u8; GRID_W * GRID_H * TILE_STRIDE]);
    let mut hab_grid_cols = Box::new([0u32; GRID_W * 3]);
    let mut hab_grid_cells = Box::new([0u32; GRID_W * GRID_H * 10]);

    let tiles_base = tiles.as_mut_ptr() as u32;
    for x in 0..GRID_W {
        for y in 0..GRID_H {
            let tile_addr = tiles_base + ((y * GRID_W + x) * TILE_STRIDE) as u32;
            save_to_memory(tile_addr + TILE_X, x as i32);
            save_to_memory(tile_addr + TILE_Y, y as i32);
            save_to_memory(tile_addr + TILE_FLAGS, 0x40u8);
        }
    }
    let map_addr = world_buf.addr() + MAP_OFFSET;
    save_to_memory(map_addr + MAP_WIDTH, GRID_W as u32);
    save_to_memory(map_addr + MAP_HEIGHT, GRID_H as u32);
    save_to_memory(map_addr + MAP_TILES, tiles_base);

    let cells_base = hab_grid_cells.as_ptr() as u32;
    for x in 0..GRID_W {
        hab_grid_cols[x * 3] = cells_base + (x * GRID_H * 0x28) as u32;
    }
    save_to_memory(hab_mgr_buf.addr() + HABITATMGR_GRID, hab_grid_cols.as_ptr() as u32);

    // Install globals after the backing buffers so Drop restores the originals first.
    let _world_override = GlobalOverride::install(global::ZT_WORLD_MGR, &world_buf);
    let _hab_mgr_override = GlobalOverride::install(global::ZT_HABITAT_MGR, &hab_mgr_buf);

    // Fake habitats: (0,0) = empty exhibit, (1,0) = world habitat, (2,0) = occupied exhibit, (3,0) = null habitat.
    let empty_exhibit_hab = FakeObject::<class::ZtHabitat>::new();
    let world_hab = FakeObject::<class::ZtHabitat>::new();
    save_to_memory(world_hab.addr() + HABITAT_IS_WORLD, 1u8);
    unsafe { (*(world_hab.addr() as *mut crate::zthabitat::habitat::ZTHabitat)).num_animals = 3 };
    let occupied_exhibit_hab = FakeObject::<class::ZtHabitat>::new();
    unsafe { (*(occupied_exhibit_hab.addr() as *mut crate::zthabitat::habitat::ZTHabitat)).num_animals = 2 };

    hab_grid_cells[0] = empty_exhibit_hab.addr(); // (0, 0)
    hab_grid_cells[GRID_H * 10] = world_hab.addr(); // (1, 0)
    hab_grid_cells[2 * GRID_H * 10] = occupied_exhibit_hab.addr(); // (2, 0)
    // (3, 0) remains 0 (null habitat).

    // Fake entity types + vtables.
    let mut food_type_vt = Box::new([0u32; 0x24 / 4]);
    food_type_vt[0x1c / 4] = fake_is_cast_food as *const () as u32;
    let food_type = FakeObject::<class::AnyEntityType>::new();
    save_to_memory(food_type.addr(), food_type_vt.as_ptr() as u32);

    let mut maint_type_vt = Box::new([0u32; 0x24 / 4]);
    maint_type_vt[0x1c / 4] = fake_is_cast_maint as *const () as u32;
    let maint_type = FakeObject::<class::AnyEntityType>::new();
    save_to_memory(maint_type.addr(), maint_type_vt.as_ptr() as u32);

    let mut other_type_vt = Box::new([0u32; 0x24 / 4]);
    other_type_vt[0x1c / 4] = fake_is_cast_other as *const () as u32;
    let other_type = FakeObject::<class::AnyEntityType>::new();
    save_to_memory(other_type.addr(), other_type_vt.as_ptr() as u32);

    // Fake worker + another worker for isTargeted.
    let mut worker_vt = Box::new([0u32; VTABLE_SLOTS as usize]);
    worker_vt[0x248 / 4] = fake_get_habitat_from_tile as *const () as u32;
    let worker = FakeObject::<class::ZtMaint>::new();
    save_to_memory(worker.addr(), worker_vt.as_ptr() as u32);
    save_to_memory(worker.addr() + ENTITY_TYPE, maint_type.addr());

    let other_worker = FakeObject::<class::ZtMaint>::new();
    save_to_memory(other_worker.addr(), worker_vt.as_ptr() as u32);
    save_to_memory(other_worker.addr() + ENTITY_TYPE, maint_type.addr());

    let scenery_ent = FakeObject::<class::ZtScenery>::new();
    save_to_memory(scenery_ent.addr() + ENTITY_TYPE, other_type.addr());

    let food_ent = FakeObject::<class::ZtFood>::new();
    save_to_memory(food_ent.addr() + ENTITY_TYPE, food_type.addr());

    let set_pos = |ent: u32, tx: i32, ty: i32| {
        save_to_memory(ent + ENTITY_POS_X, tx * 64 + 32);
        save_to_memory(ent + ENTITY_POS_Y, ty * 64 + 32);
    };
    let tile_addr = |tx: usize, ty: usize| tiles_base + ((ty * GRID_W + tx) * TILE_STRIDE) as u32;

    // Temporary entity list for `ZTMaint::isTargeted` (restored before exit).
    let original_entity_list: u32 = get_from_memory(base() + ENTITY_LIST_RVA);
    let fake_entity_list = make_list(&[other_worker.addr()]);
    save_to_memory(base() + ENTITY_LIST_RVA, fake_entity_list);

    let check = |failures: &mut Vec<String>, label: &str, name_bytes: &[u8], param_2: u32, expected: bool| {
        let name = VanillaString::from_bytes(name_bytes);
        // Both poles are called with a raw 32-bit flag slot so the garbage-upper-byte cases still reach the callee.
        type RawFn = unsafe extern "thiscall" fn(*const i32, *const u8, u32) -> u32;
        let (vanilla_fn, hooked_fn): (RawFn, RawFn) = unsafe {
            (
                std::mem::transmute(IS_MATCHING_ENTITY_IN_WORLD.vanilla()),
                std::mem::transmute(IS_MATCHING_ENTITY_IN_WORLD.hooked()),
            )
        };
        let real_val = low_byte_bool(unsafe { vanilla_fn(worker.addr() as *const i32, name.as_ptr() as *const u8, param_2) });
        let port_val = low_byte_bool(unsafe { hooked_fn(worker.addr() as *const i32, name.as_ptr() as *const u8, param_2) });
        if real_val != port_val {
            failures.push(format!("{label}: real {real_val} != port {port_val}"));
        } else if port_val != expected {
            failures.push(format!("{label}: got {port_val}, expected {expected}"));
        }
    };

    // 1. No list.
    check(&mut failures, "no_list(false)", b"__openzt_1b_nolist__", 0, false);
    check(&mut failures, "no_list(true)", b"__openzt_1b_nolist__", 1, false);

    // 2. Seeded object list: empty vector, wrong name, and match cases.
    let seeded_key = b"__openzt_1b_seeded__";
    let seeded_str = VanillaString::from_bytes(seeded_key);
    set_pos(scenery_ent.addr(), 0, 0); // non-world habitat
    unsafe { ADD_TO_OBJECT_LIST.hooked()(seeded_str.as_ptr() as *const u8, scenery_ent.addr()) };

    // 2a. Explicitly empty vector in map (temporarily replace entry with empty Vec).
    crate::ztworld::mgr::stores::object_lists::set_rust_entry(seeded_key, Vec::new());
    check(&mut failures, "empty_list(false)", seeded_key, 0, false);
    check(&mut failures, "empty_list(true)", seeded_key, 1, false);
    crate::ztworld::mgr::stores::object_lists::set_rust_entry(seeded_key, vec![scenery_ent.addr()]);

    // 2b. List exists, wrong name queried.
    check(&mut failures, "wrong_name(false)", b"__openzt_1b_wrong__", 0, false);
    check(&mut failures, "wrong_name(true)", b"__openzt_1b_wrong__", 1, false);

    // 2c. Non-food match on non-world habitat (including upper-byte garbage in param_2).
    check(&mut failures, "scenery_nonworld(false)", seeded_key, 0, true);
    check(&mut failures, "scenery_nonworld(garbage_false)", seeded_key, 0xDEAD_BE00, true);
    check(&mut failures, "scenery_nonworld(true)", seeded_key, 1, false);
    check(&mut failures, "scenery_nonworld(garbage_true)", seeded_key, 0xDEAD_BE01, false);

    // 2d. Non-food match on world habitat.
    set_pos(scenery_ent.addr(), 1, 0);
    check(&mut failures, "scenery_world(false)", seeded_key, 0, true);
    check(&mut failures, "scenery_world(true)", seeded_key, 1, true);

    // 2e. Non-food match with null tile (out of map bounds).
    set_pos(scenery_ent.addr(), -2, -2);
    check(&mut failures, "scenery_null_tile(false)", seeded_key, 0, true);
    check(&mut failures, "scenery_null_tile(true)", seeded_key, 1, false);

    // 2f. Food match in object list on non-world habitat.
    unsafe {
        REMOVE_FROM_OBJECT_LIST.hooked()(seeded_str.as_ptr() as *const u8, scenery_ent.addr() as i32);
        ADD_TO_OBJECT_LIST.hooked()(seeded_str.as_ptr() as *const u8, food_ent.addr());
    }
    set_pos(food_ent.addr(), 0, 0);
    check(&mut failures, "food_in_list(false)", seeded_key, 0, true);
    check(&mut failures, "food_in_list(true)", seeded_key, 1, true);

    // Remove seeded key and verify it returns false again.
    unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(seeded_str.as_ptr() as *const u8, food_ent.addr() as i32) };
    check(&mut failures, "after_remove(false)", seeded_key, 0, false);
    check(&mut failures, "after_remove(true)", seeded_key, 1, false);

    // 3. `"objectsotherpoo"` world-entity-vector scan for ZTFood.
    let world_entities = [0u32, scenery_ent.addr(), food_ent.addr()];
    let ent_begin = world_entities.as_ptr() as u32;
    let ent_end = ent_begin + (world_entities.len() * 4) as u32;
    save_to_memory(world_buf.addr() + WORLD_ENTITIES_BEGIN, ent_begin);
    save_to_memory(world_buf.addr() + WORLD_ENTITIES_END, ent_end);

    // 3a. Food on out-of-zoo tile -> false.
    set_pos(food_ent.addr(), 0, 0);
    save_to_memory(tile_addr(0, 0) + TILE_FLAGS, 0u8);
    check(&mut failures, "poo_out_of_zoo(false)", b"objectsotherpoo", 0, false);
    check(&mut failures, "poo_out_of_zoo(true)", b"objectsotherpoo", 1, false);
    save_to_memory(tile_addr(0, 0) + TILE_FLAGS, 0x40u8);

    // 3b. Food on in-zoo tile with null habitat (3, 0) -> false.
    set_pos(food_ent.addr(), 3, 0);
    check(&mut failures, "poo_null_hab(false)", b"objectsotherpoo", 0, false);
    check(&mut failures, "poo_null_hab(true)", b"objectsotherpoo", 1, false);

    // 3c. Food on occupied non-world exhibit (2, 0) -> false.
    set_pos(food_ent.addr(), 2, 0);
    check(&mut failures, "poo_occupied_exhibit(false)", b"objectsotherpoo", 0, false);
    check(&mut failures, "poo_occupied_exhibit(true)", b"objectsotherpoo", 1, false);

    // 3d. Food on empty exhibit (0, 0), tile targeted by other_worker -> false.
    set_pos(food_ent.addr(), 0, 0);
    save_to_memory(other_worker.addr() + unit_offsets::TARGET_TILE, tile_addr(0, 0));
    check(&mut failures, "poo_targeted(false)", b"objectsotherpoo", 0, false);
    check(&mut failures, "poo_targeted(true)", b"objectsotherpoo", 1, false);

    // 3e. Food on empty exhibit (0, 0), untargeted -> true.
    save_to_memory(other_worker.addr() + unit_offsets::TARGET_TILE, 0u32);
    check(&mut failures, "poo_empty_exhibit(false)", b"objectsotherpoo", 0, true);
    check(&mut failures, "poo_empty_exhibit(true)", b"objectsotherpoo", 1, true);

    // 3f. Food on world habitat (1, 0) with num_animals > 0, untargeted -> true.
    set_pos(food_ent.addr(), 1, 0);
    check(&mut failures, "poo_world_hab(false)", b"objectsotherpoo", 0, true);
    check(&mut failures, "poo_world_hab(true)", b"objectsotherpoo", 1, true);

    // 3g. Non-poo query ignores world-entity-vector food.
    check(&mut failures, "non_poo_ignores_food(false)", b"objectsothertrash", 0, false);
    check(&mut failures, "non_poo_ignores_food(true)", b"objectsothertrash", 1, false);

    save_to_memory(world_buf.addr() + WORLD_ENTITIES_BEGIN, 0u32);
    save_to_memory(world_buf.addr() + WORLD_ENTITIES_END, 0u32);
    save_to_memory(base() + ENTITY_LIST_RVA, original_entity_list);

    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_FIND_CLOSEST_ENTITY_CANDIDATES_LIVE`: seeds poo piles on the real live zoo (both in world habitat and in
/// exhibits when available), calls Rust's `ZTMaint::gather_candidates` (passes 1 and 2 of `findClosestEntity`) and
/// `FIND_CLOSEST_ENTITY.vanilla()` with `rand()` pinned across multiple seeds, positions, `in_exhibit` flags, and
/// habitat filters, and checks set membership: whenever the Rust candidate set is empty vanilla must return null, and
/// whenever it is non-empty vanilla's returned entity must be a member of the Rust candidate set. Also checks a
/// missing object-list name. Removes all seeded piles afterwards.
pub(crate) fn run_ztmaint_find_closest_entity_candidates_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::ffi::c_void;

    const SLOT_GET_HABITAT_FROM_TILE: u32 = 0x248;
    const HABITAT_IS_WORLD: u32 = 0x2c;
    const TILE_CENTRE_SLOT: u32 = 0x10;
    const TILE_FLAGS: u32 = 0x83;

    let test_name = "ZTMAINT_FIND_CLOSEST_ENTITY_CANDIDATES_LIVE";
    let mut failures: Vec<String> = Vec::new();

    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let dirt_type = crate::ztunittype::dirt_type();
    if dirt_type == 0 {
        failures.push("the live world holds no poo (dirt) scenery type".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let worker = live_support::build_standalone_maint(maint_type);
    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as u32;
    let map_x = world.map_x_size.min(200);
    let map_y = world.map_y_size.min(200);

    // Seed up to 4 poo piles in world habitat and up to 4 in exhibit habitats, spaced apart across the zoo.
    let mut seeded: Vec<(u32, i32, i32, u32, bool)> = Vec::new();
    let mut world_count = 0usize;
    let mut exhibit_count = 0usize;
    'seed: for y in (2..map_y.saturating_sub(2)).step_by(3) {
        for x in (2..map_x.saturating_sub(2)).step_by(3) {
            let tile = world.get_tile_ptr(x, y);
            if tile == 0 {
                continue;
            }
            if !low_byte_bool(unsafe { BFTILE_IS_IN_ZOO.hooked()(tile as *const u32, 1) }) {
                continue;
            }
            // Skip occupied or water tiles so CREATE_SCENERY lands cleanly.
            if get_from_memory::<u32>(tile + TILE_CENTRE_SLOT) != 0 {
                continue;
            }
            if get_from_memory::<u8>(tile + TILE_FLAGS) & 0x04 != 0 {
                continue;
            }
            let habitat = ztkeeper::call_slot_1(worker.0, SLOT_GET_HABITAT_FROM_TILE, tile);
            if habitat == 0 {
                continue;
            }
            let is_world = get_from_memory::<u8>(habitat + HABITAT_IS_WORLD) != 0;
            if is_world && world_count >= 4 {
                continue;
            }
            if !is_world && exhibit_count >= 4 {
                continue;
            }
            let px = (x as i32) * 64 + 32;
            let py = (y as i32) * 64 + 32;
            if seeded.iter().any(|&(_, sx, sy, _, _)| (sx - px).abs() < 256 && (sy - py).abs() < 256) {
                continue;
            }
            let pile = unsafe {
                CREATE_SCENERY.hooked()(
                    world_ptr as *const u32,
                    dirt_type as u32 as *const u32,
                    0,
                    tile as *const u32,
                    glam::IVec3::new(0x20, 0x20, 0),
                )
            } as u32;
            if pile != 0 {
                seeded.push((pile, px, py, habitat, is_world));
                if is_world {
                    world_count += 1;
                } else {
                    exhibit_count += 1;
                }
                if world_count >= 4 && exhibit_count >= 4 {
                    break 'seed;
                }
            }
        }
    }

    if seeded.is_empty() {
        failures.push("could not seed any poo pile on the live zoo".to_string());
        live_support::destroy_standalone_maint(worker);
        return finish_test(test_name, failures, failure_log);
    }

    // Build target positions: each seeded pile, midpoints between consecutive piles, map centre, and offsets.
    let mut positions: Vec<[i32; 2]> = seeded.iter().map(|&(_, x, y, _, _)| [x, y]).collect();
    for pair in seeded.windows(2) {
        positions.push([(pair[0].1 + pair[1].1) / 2, (pair[0].2 + pair[1].2) / 2]);
    }
    positions.push([(map_x as i32) * 32, (map_y as i32) * 32]);
    positions.push([seeded[0].1 + 128, seeded[0].2 + 64]);
    positions.push([seeded[0].1 - 192, seeded[0].2 + 128]);

    let mut habitats: Vec<u32> = vec![0];
    if let Some(&(_, _, _, hab, _)) = seeded.iter().find(|&&(_, _, _, _, is_world)| is_world) {
        habitats.push(hab);
    }
    if let Some(&(_, _, _, hab, _)) = seeded.iter().find(|&&(_, _, _, _, is_world)| !is_world) {
        if !habitats.contains(&hab) {
            habitats.push(hab);
        }
    }

    let poo_name = VanillaString::from_bytes(b"objectsotherpoo");
    let missing_name = VanillaString::from_bytes(b"__openzt_stage1_missing__");
    let seeds = [1u32, 42, 1337, 0x1234_5678];

    let mut non_empty_hits = 0usize;
    let mut empty_hits = 0usize;
    let mut total_checks = 0usize;

    for &pos in &positions {
        for in_exhibit in [false, true] {
            for &habitat in &habitats {
                let (candidates, _min_dist_sq) =
                    live_support::gather_candidates(worker, pos.as_ptr(), poo_name.as_ptr() as *const u8, in_exhibit, habitat);
                for &seed in &seeds {
                    pin_rng(seed);
                    let vanilla_ent = unsafe {
                        FIND_CLOSEST_ENTITY.vanilla()(
                            worker.0 as *const i32,
                            pos.as_ptr() as *const c_void,
                            poo_name.as_ptr() as *const c_void,
                            in_exhibit,
                            habitat as *const c_void,
                        )
                    } as u32;
                    total_checks += 1;
                    if candidates.is_empty() {
                        empty_hits += 1;
                        if vanilla_ent != 0 {
                            failures.push(format!(
                                "pos={pos:?} in_exhibit={in_exhibit} hab={habitat:#x} seed={seed}: Rust candidates empty, vanilla returned {vanilla_ent:#x}"
                            ));
                        }
                    } else {
                        non_empty_hits += 1;
                        if vanilla_ent == 0 || !candidates.contains(&vanilla_ent) {
                            failures.push(format!(
                                "pos={pos:?} in_exhibit={in_exhibit} hab={habitat:#x} seed={seed}: vanilla returned {vanilla_ent:#x}, not in Rust candidates ({} items: {candidates:#x?})",
                                candidates.len()
                            ));
                        }
                    }
                    if failures.len() >= 12 {
                        break;
                    }
                }
                if failures.len() >= 12 {
                    break;
                }
            }
            if failures.len() >= 12 {
                break;
            }
        }
        if failures.len() >= 12 {
            break;
        }
    }

    // Missing object-list name must yield empty on both sides.
    for in_exhibit in [false, true] {
        let pos = positions[0];
        let (candidates, _) =
            live_support::gather_candidates(worker, pos.as_ptr(), missing_name.as_ptr() as *const u8, in_exhibit, 0);
        pin_rng(42);
        let vanilla_ent = unsafe {
            FIND_CLOSEST_ENTITY.vanilla()(
                worker.0 as *const i32,
                pos.as_ptr() as *const c_void,
                missing_name.as_ptr() as *const c_void,
                in_exhibit,
                std::ptr::null(),
            )
        } as u32;
        if !candidates.is_empty() || vanilla_ent != 0 {
            failures.push(format!(
                "missing list in_exhibit={in_exhibit}: Rust candidates len {}, vanilla {vanilla_ent:#x}",
                candidates.len()
            ));
        }
    }

    if non_empty_hits == 0 {
        failures.push(format!("no query produced non-empty candidates (seeded {} piles)", seeded.len()));
    }

    // Clean up all seeded poo piles and the standalone worker.
    for &(pile, _, _, _, _) in &seeded {
        super::world_effects::remove(pile);
    }
    live_support::destroy_standalone_maint(worker);

    tracing::info!(
        "{test_name}: seeded {} piles ({world_count} world, {exhibit_count} exhibit), {total_checks} checks ({non_empty_hits} non-empty, {empty_hits} empty)",
        seeded.len()
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_FIND_CLOSEST_ENTITY_LIVE`: compares `FIND_CLOSEST_ENTITY.vanilla()` and `.hooked()` on the real live zoo
/// across >= 20 target positions, with and without a habitat argument, with `in_exhibit` both ways, and with `rand()`
/// pinned to multiple seeds (verifying both returned entity and post-call RNG state, and confirming tie-breaking draws
/// actually vary across seeds). Also covers the empty case (null return and no `rand()` draw), the missing object-list
/// case, and the `0x9c4000` (3200-unit) distance cut-off just inside, at, and just outside 3200 units. Removes all
/// seeded poo piles afterwards.
pub(crate) fn run_ztmaint_find_closest_entity_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use std::collections::BTreeSet;
    use std::ffi::c_void;

    const SLOT_GET_HABITAT_FROM_TILE: u32 = 0x248;
    const HABITAT_IS_WORLD: u32 = 0x2c;
    const TILE_CENTRE_SLOT: u32 = 0x10;
    const TILE_FLAGS: u32 = 0x83;

    let test_name = "ZTMAINT_FIND_CLOSEST_ENTITY_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let saved_rng = rng();

    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let dirt_type = crate::ztunittype::dirt_type();
    if dirt_type == 0 {
        failures.push("the live world holds no poo (dirt) scenery type".to_string());
        return finish_test(test_name, failures, failure_log);
    }

    let worker = live_support::build_standalone_maint(maint_type);
    let world = globals().ztworldmgr();
    let world_ptr = globals().ztworldmgr_ptr() as u32;
    let map_x = world.map_x_size.min(200);
    let map_y = world.map_y_size.min(200);

    let mut seeded: Vec<(u32, i32, i32, u32, bool)> = Vec::new();
    let mut world_count = 0usize;
    let mut exhibit_count = 0usize;
    let mut cluster_anchor: Option<(i32, i32)> = None;
    let mut cluster_count = 0usize;

    // Seed up to 4 world-habitat poo piles (plus a tight cluster of 3 within 640 units for Pass 3 tie-breaking)
    // and up to 4 exhibit-habitat poo piles.
    'seed: for y in 2..map_y.saturating_sub(2) {
        for x in 2..map_x.saturating_sub(2) {
            let tile = world.get_tile_ptr(x, y);
            if tile == 0 {
                continue;
            }
            if !low_byte_bool(unsafe { BFTILE_IS_IN_ZOO.hooked()(tile as *const u32, 1) }) {
                continue;
            }
            if get_from_memory::<u32>(tile + TILE_CENTRE_SLOT) != 0 {
                continue;
            }
            if get_from_memory::<u8>(tile + TILE_FLAGS) & 0x04 != 0 {
                continue;
            }
            let habitat = ztkeeper::call_slot_1(worker.0, SLOT_GET_HABITAT_FROM_TILE, tile);
            if habitat == 0 {
                continue;
            }
            let is_world = get_from_memory::<u8>(habitat + HABITAT_IS_WORLD) != 0;
            let px = (x as i32) * 64 + 32;
            let py = (y as i32) * 64 + 32;

            let want_cluster = is_world
                && cluster_count < 3
                && match cluster_anchor {
                    None => true,
                    Some((ax, ay)) => {
                        let dx = (px - ax).abs();
                        let dy = (py - ay).abs();
                        (dx > 0 || dy > 0) && dx <= 256 && dy <= 256 && !seeded.iter().any(|&(_, sx, sy, _, _)| sx == px && sy == py)
                    }
                };
            let want_world = is_world
                && !want_cluster
                && world_count < 4
                && !seeded.iter().any(|&(_, sx, sy, _, _)| (sx - px).abs() < 320 && (sy - py).abs() < 320);
            let want_exhibit = !is_world
                && exhibit_count < 4
                && !seeded.iter().any(|&(_, sx, sy, _, _)| (sx - px).abs() < 256 && (sy - py).abs() < 256);

            if !want_cluster && !want_world && !want_exhibit {
                continue;
            }

            let pile = unsafe {
                CREATE_SCENERY.hooked()(
                    world_ptr as *const u32,
                    dirt_type as u32 as *const u32,
                    0,
                    tile as *const u32,
                    glam::IVec3::new(0x20, 0x20, 0),
                )
            } as u32;
            if pile != 0 {
                seeded.push((pile, px, py, habitat, is_world));
                if want_cluster {
                    if cluster_anchor.is_none() {
                        cluster_anchor = Some((px, py));
                    }
                    cluster_count += 1;
                } else if is_world {
                    world_count += 1;
                } else {
                    exhibit_count += 1;
                }
                if cluster_count >= 3 && world_count >= 4 && exhibit_count >= 4 {
                    break 'seed;
                }
            }
        }
    }

    if seeded.is_empty() {
        failures.push("could not seed any poo pile on the live zoo".to_string());
        pin_rng(saved_rng);
        live_support::destroy_standalone_maint(worker);
        return finish_test(test_name, failures, failure_log);
    }

    // Build >= 20 target positions across the zoo, including pile locations, midpoints, and offsets.
    let mut positions: Vec<[i32; 2]> = seeded.iter().map(|&(_, x, y, _, _)| [x, y]).collect();
    for pair in seeded.windows(2) {
        positions.push([(pair[0].1 + pair[1].1) / 2, (pair[0].2 + pair[1].2) / 2]);
    }
    if let Some((ax, ay)) = cluster_anchor {
        for &(dx, dy) in &[(64, 0), (-64, 64), (128, -128), (320, 192), (-256, -128), (512, 0)] {
            positions.push([ax + dx, ay + dy]);
        }
    }
    positions.push([(map_x as i32) * 32, (map_y as i32) * 32]);
    positions.push([0, 0]);
    positions.push([(map_x as i32) * 64, (map_y as i32) * 64]);
    if positions.len() < 20 {
        let (_, bx, by, _, _) = seeded[0];
        let mut step = 1i32;
        while positions.len() < 20 {
            positions.push([bx + step * 96, by - step * 64]);
            step += 1;
        }
    }

    let mut habitats: Vec<u32> = vec![0];
    if let Some(&(_, _, _, hab, _)) = seeded.iter().find(|&&(_, _, _, _, is_world)| is_world) {
        habitats.push(hab);
    }
    if let Some(&(_, _, _, hab, _)) = seeded.iter().find(|&&(_, _, _, _, is_world)| !is_world) {
        if !habitats.contains(&hab) {
            habitats.push(hab);
        }
    }

    let poo_name = VanillaString::from_bytes(b"objectsotherpoo");
    let missing_name = VanillaString::from_bytes(b"__openzt_stage2_missing__");
    let seeds = [1u32, 7, 42, 1337, 0x1234_5678, 0xdead_beef];

    let mut non_empty_hits = 0usize;
    let mut empty_hits = 0usize;
    let mut total_checks = 0usize;
    let mut tie_break_varied = false;

    for &pos in &positions {
        for in_exhibit in [false, true] {
            for &habitat in &habitats {
                let mut distinct_for_query: BTreeSet<u32> = BTreeSet::new();
                for &seed in &seeds {
                    pin_rng(seed);
                    let vanilla_ent = unsafe {
                        FIND_CLOSEST_ENTITY.vanilla()(
                            worker.0 as *const i32,
                            pos.as_ptr() as *const c_void,
                            poo_name.as_ptr() as *const c_void,
                            in_exhibit,
                            habitat as *const c_void,
                        )
                    } as u32;
                    let vanilla_rng = rng();

                    pin_rng(seed);
                    let hooked_ent = unsafe {
                        FIND_CLOSEST_ENTITY.hooked()(
                            worker.0 as *const i32,
                            pos.as_ptr() as *const c_void,
                            poo_name.as_ptr() as *const c_void,
                            in_exhibit,
                            habitat as *const c_void,
                        )
                    } as u32;
                    let hooked_rng = rng();

                    total_checks += 1;
                    if vanilla_ent == 0 {
                        empty_hits += 1;
                    } else {
                        non_empty_hits += 1;
                        distinct_for_query.insert(vanilla_ent);
                    }
                    if vanilla_ent != hooked_ent || vanilla_rng != hooked_rng {
                        failures.push(format!(
                            "pos={pos:?} in_exhibit={in_exhibit} hab={habitat:#x} seed={seed:#x}: vanilla=({vanilla_ent:#x}, rng={vanilla_rng:#x}) != hooked=({hooked_ent:#x}, rng={hooked_rng:#x})"
                        ));
                    }
                    if failures.len() >= 12 {
                        break;
                    }
                }
                if distinct_for_query.len() > 1 {
                    tie_break_varied = true;
                }
                if failures.len() >= 12 {
                    break;
                }
            }
            if failures.len() >= 12 {
                break;
            }
        }
        if failures.len() >= 12 {
            break;
        }
    }

    // Empty case: far-away position beyond 3200 units from all piles (but small enough that dx^2 + dy^2 stays
    // positive in signed 32-bit arithmetic) must return null and draw no rand().
    {
        let far_pos = [20_000i32, 20_000i32];
        let seed = 0x55aa_1234u32;
        for in_exhibit in [false, true] {
            pin_rng(seed);
            let vanilla_ent = unsafe {
                FIND_CLOSEST_ENTITY.vanilla()(
                    worker.0 as *const i32,
                    far_pos.as_ptr() as *const c_void,
                    poo_name.as_ptr() as *const c_void,
                    in_exhibit,
                    std::ptr::null(),
                )
            } as u32;
            let vanilla_rng = rng();

            pin_rng(seed);
            let hooked_ent = unsafe {
                FIND_CLOSEST_ENTITY.hooked()(
                    worker.0 as *const i32,
                    far_pos.as_ptr() as *const c_void,
                    poo_name.as_ptr() as *const c_void,
                    in_exhibit,
                    std::ptr::null(),
                )
            } as u32;
            let hooked_rng = rng();

            if vanilla_ent != 0 || hooked_ent != 0 || vanilla_rng != seed || hooked_rng != seed {
                failures.push(format!(
                    "empty_far in_exhibit={in_exhibit}: vanilla=({vanilla_ent:#x}, rng={vanilla_rng:#x}), hooked=({hooked_ent:#x}, rng={hooked_rng:#x}), expected=(0, rng={seed:#x})"
                ));
            }
        }
    }

    // Object list missing case: returns null and draws no rand().
    {
        let pos = positions[0];
        let seed = 0x9988_7766u32;
        for in_exhibit in [false, true] {
            pin_rng(seed);
            let vanilla_ent = unsafe {
                FIND_CLOSEST_ENTITY.vanilla()(
                    worker.0 as *const i32,
                    pos.as_ptr() as *const c_void,
                    missing_name.as_ptr() as *const c_void,
                    in_exhibit,
                    std::ptr::null(),
                )
            } as u32;
            let vanilla_rng = rng();

            pin_rng(seed);
            let hooked_ent = unsafe {
                FIND_CLOSEST_ENTITY.hooked()(
                    worker.0 as *const i32,
                    pos.as_ptr() as *const c_void,
                    missing_name.as_ptr() as *const c_void,
                    in_exhibit,
                    std::ptr::null(),
                )
            } as u32;
            let hooked_rng = rng();

            if vanilla_ent != 0 || hooked_ent != 0 || vanilla_rng != seed || hooked_rng != seed {
                failures.push(format!(
                    "missing_list in_exhibit={in_exhibit}: vanilla=({vanilla_ent:#x}, rng={vanilla_rng:#x}), hooked=({hooked_ent:#x}, rng={hooked_rng:#x}), expected=(0, rng={seed:#x})"
                ));
            }
        }
    }

    // 0x9c4000 (3200^2) cut-off case: place a single seeded world-habitat pile in an isolated custom object list
    // and probe distances just inside, exactly at, and just outside 3200 units (axis-aligned and diagonal).
    if let Some(&(pile, px, py, _, _)) = seeded.iter().find(|&&(_, _, _, _, is_world)| is_world).or_else(|| seeded.first()) {
        let cutoff_name = VanillaString::from_bytes(b"__openzt_stage2_cutoff__");
        unsafe { ADD_TO_OBJECT_LIST.hooked()(cutoff_name.as_ptr() as *const u8, pile) };

        let cutoff_cases: [(&str, [i32; 2], u32); 5] = [
            ("axis_inside_3199", [px + 3199, py], pile),
            ("axis_exact_3200", [px + 3200, py], 0),
            ("axis_outside_3201", [px + 3201, py], 0),
            ("diag_inside_2262_2263", [px + 2262, py + 2263], pile),
            ("diag_outside_2263_2263", [px + 2263, py + 2263], 0),
        ];
        let seed = 0x1357_2468u32;
        for (label, probe_pos, expected) in cutoff_cases {
            pin_rng(seed);
            let vanilla_ent = unsafe {
                FIND_CLOSEST_ENTITY.vanilla()(
                    worker.0 as *const i32,
                    probe_pos.as_ptr() as *const c_void,
                    cutoff_name.as_ptr() as *const c_void,
                    false,
                    std::ptr::null(),
                )
            } as u32;
            let vanilla_rng = rng();

            pin_rng(seed);
            let hooked_ent = unsafe {
                FIND_CLOSEST_ENTITY.hooked()(
                    worker.0 as *const i32,
                    probe_pos.as_ptr() as *const c_void,
                    cutoff_name.as_ptr() as *const c_void,
                    false,
                    std::ptr::null(),
                )
            } as u32;
            let hooked_rng = rng();

            if vanilla_ent != hooked_ent || hooked_ent != expected || vanilla_rng != hooked_rng {
                failures.push(format!(
                    "cutoff {label}: vanilla=({vanilla_ent:#x}, rng={vanilla_rng:#x}), hooked=({hooked_ent:#x}, rng={hooked_rng:#x}), expected={expected:#x}"
                ));
            }
            if expected == 0 && hooked_rng != seed {
                failures.push(format!("cutoff {label}: empty result unexpectedly drew rand() (rng {hooked_rng:#x} != {seed:#x})"));
            }
        }

        unsafe { REMOVE_FROM_OBJECT_LIST.hooked()(cutoff_name.as_ptr() as *const u8, pile as i32) };
    }

    if non_empty_hits == 0 {
        failures.push(format!("no query produced non-empty results (seeded {} piles)", seeded.len()));
    }
    if !tie_break_varied {
        failures.push(format!("tie-breaking rand() draw never varied across seeds (cluster_count={cluster_count}, seeded={})", seeded.len()));
    }

    // Clean up all seeded poo piles, restore RNG, and destroy the standalone worker.
    for &(pile, _, _, _, _) in &seeded {
        super::world_effects::remove(pile);
    }
    pin_rng(saved_rng);
    live_support::destroy_standalone_maint(worker);

    tracing::info!(
        "{test_name}: seeded {} piles (cluster={cluster_count}, world={world_count}, exhibit={exhibit_count}), {} positions, {total_checks} checks ({non_empty_hits} non-empty, {empty_hits} empty, tie_break_varied={tie_break_varied})",
        seeded.len(),
        positions.len(),
    );
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_CONSTRUCT_LIVE`: the constructor over each fill of a fresh block, with the type allowing several sets of
/// task kinds and holding a short task vector, leaves the same worker as the real body, task bits included.
pub(crate) fn run_ztmaint_construct_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTMAINT_CONSTRUCT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(maint_type) = live_support::find_maint_type() else {
        failures.push("the live world holds no maintenance-worker type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let [begin, begin_bit, end, end_bit]: [u32; 4] = get_from_memory(maint_type + 0x200);
    if begin == 0 || begin != end || begin_bit != 0 {
        failures.push(format!("the type's task vector is not one word: {begin:#x}+{begin_bit} to {end:#x}+{end_bit}"));
        return finish_test(test_name, failures, failure_log);
    }
    let saved_word: u32 = get_from_memory(begin);
    for (allowed, length) in [(0b0000u32, 4u32), (0b1111, 4), (0b0101, 4), (0b1010, 4), (0b1111, 2)] {
        save_to_memory(begin, (saved_word & !0xf) | allowed);
        save_to_memory(maint_type + 0x20c, length);
        let expected = (allowed & ((1 << length) - 1)).count_ones() as u16;
        for fill in [0u8, 0xa5] {
            let label = format!("allowed {allowed:#b} of {length}, fill {fill:#x}");
            let workers: [ZTMaint; 3] = std::array::from_fn(|_| {
                let worker = live_support::allocate_zeroed_maint();
                unsafe { std::ptr::write_bytes(worker.0 as *mut u8, fill, MAINT_SIZE as usize) };
                worker
            });
            let returned = [
                real::constructor(workers[0].0, maint_type),
                workers[1].construct(maint_type),
                unsafe { CONSTRUCTOR.hooked()(workers[2].0 as *const i32, maint_type as *const i32) } as u32,
            ];
            if returned != workers.map(|worker| worker.0) {
                failures.push(format!("{label}: returned {returned:x?}"));
            }
            let bits = |worker: ZTMaint| (worker.task_bit_count(), (0..4).map(|index| worker.task_bit(index)).collect::<Vec<_>>(), worker.available_task_count());
            if bits(workers[0]).2 != expected {
                failures.push(format!("{label}: the real body counted {} tasks, expected {expected}", bits(workers[0]).2));
            }
            for (pole, &worker) in ["port", "hooked"].iter().zip(&workers[1..]) {
                if bits(worker) != bits(workers[0]) {
                    failures.push(format!("{label}: task bits real {:?}, {pole} {:?}", bits(workers[0]), bits(worker)));
                }
                compare_memory(&format!("{label} {pole}"), workers[0], worker, &[maint_type], &mut failures);
            }
            workers.into_iter().for_each(live_support::destroy_standalone_maint);
        }
    }
    save_to_memory(begin, saved_word);
    save_to_memory(maint_type + 0x20c, end_bit);
    failures.truncate(20);
    finish_test(test_name, failures, failure_log)
}

/// `ZTMAINT_UPDATE_FENCE_LIST_LIVE`: compares `ZTMaint::updateFenceList` (`0x005942af`) across `.vanilla()` (with
/// sibling detours switched off), `ztmaint::update_fence_list`, and `.hooked()` on both the throttled skip path
/// (`force = false` with future deadline) and the forced rebuild path (`force = true`).
pub(crate) fn run_ztmaint_update_fence_list_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use crate::reimplementation_tests::harness::with_all_ports_off;
    use openzt_detour::generated::ztmaint::UPDATE_FENCE_LIST;
    use windows::Win32::System::SystemInformation::GetTickCount;

    let test_name = "ZTMAINT_UPDATE_FENCE_LIST_LIVE";
    let base = base();
    let guard_addr = base + 0x0024_1818;
    let next_tick_addr = base + 0x0024_1820;
    let queue_addr = base + 0x0024_1870;

    let saved_guard: u8 = get_from_memory(guard_addr);
    let saved_next_tick: u32 = get_from_memory(next_tick_addr);

    let read_queue = || -> Vec<(i32, u32)> {
        let head: u32 = get_from_memory(queue_addr);
        if head == 0 {
            return Vec::new();
        }
        crate::vanilla_rbtree::walk_nodes(head)
            .map(|node| (get_from_memory::<i32>(node + 0x10), get_from_memory::<u32>(node + 0x14)))
            .collect()
    };

    #[derive(Clone, Copy)]
    enum Pole {
        Vanilla,
        Port,
        Hooked,
    }

    let mut failures = Vec::new();

    // Case 1: throttled skip (force = false, deadline far in the future).
    let mut skip_results = Vec::new();
    for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
        save_to_memory(guard_addr, saved_guard | 1);
        let deadline = unsafe { GetTickCount() }.wrapping_add(1_000_000);
        save_to_memory(next_tick_addr, deadline);
        match pole {
            Pole::Vanilla => with_all_ports_off(&[], || unsafe { UPDATE_FENCE_LIST.vanilla()(0) }),
            Pole::Port => crate::ztmaint::update_fence_list(false),
            Pole::Hooked => unsafe { UPDATE_FENCE_LIST.hooked()(0) },
        }
        skip_results.push(get_from_memory::<u32>(next_tick_addr) == deadline);
    }
    if skip_results != [true, true, true] {
        failures.push(format!("throttled skip failed: {skip_results:?}"));
    }

    // Case 2: forced rebuild (force = true) on the live world.
    // Wear at least one in-zoo habitat fence so it is worth fixing, and seed every live maintenance
    // worker's cached vectors (+0x270, +0x27c) as non-empty so clearing them is verified across all poles.
    let world = globals().ztworldmgr();
    let mut worn_fence: Option<(u32, i32)> = None;
    let mut maint_workers: Vec<(u32, [u32; 4])> = Vec::new();
    for entity in world.entity_array() {
        if entity == 0 {
            continue;
        }
        if worn_fence.is_none() && unsafe { crate::ztmegatilemgr::entity_type_matches(entity, 0x0023_8660) } {
            let entity_type: u32 = get_from_memory(entity + 0x128);
            let tile = unsafe { openzt_detour::generated::bfentity::GET_TILE.hooked()(entity as *const u32) } as u32;
            if entity_type != 0 && get_from_memory::<u8>(entity_type + 0x192) != 0 && crate::bftile::is_in_zoo(tile, true) {
                worn_fence = Some((entity, get_from_memory::<i32>(entity + 0x160)));
            }
        }
        if unsafe { crate::ztmegatilemgr::entity_type_matches(entity, crate::ztmaint::MAINT_TYPE_TAG_RVA) } {
            maint_workers.push((
                entity,
                [
                    get_from_memory(entity + 0x270),
                    get_from_memory(entity + 0x274),
                    get_from_memory(entity + 0x27c),
                    get_from_memory(entity + 0x280),
                ],
            ));
        }
    }
    if worn_fence.is_none() {
        failures.push("no in-zoo habitat fence found in live world to wear".to_string());
    }
    if maint_workers.is_empty() {
        failures.push("no live ZTMaint workers found in live world".to_string());
    }
    if let Some((fence, _)) = worn_fence {
        save_to_memory(fence + 0x160, 0i32);
    }

    let mut force_results = Vec::new();
    for pole in [Pole::Vanilla, Pole::Port, Pole::Hooked] {
        save_to_memory(guard_addr, saved_guard | 1);
        save_to_memory(next_tick_addr, 0u32);
        for &(worker, saved_vecs) in &maint_workers {
            let b1 = if saved_vecs[0] != 0 { saved_vecs[0] } else { 0x1000 };
            let b2 = if saved_vecs[2] != 0 { saved_vecs[2] } else { 0x2000 };
            save_to_memory(worker + 0x270, b1);
            save_to_memory(worker + 0x274, b1.wrapping_add(4));
            save_to_memory(worker + 0x27c, b2);
            save_to_memory(worker + 0x280, b2.wrapping_add(4));
        }
        match pole {
            Pole::Vanilla => with_all_ports_off(&[], || unsafe { UPDATE_FENCE_LIST.vanilla()(1) }),
            Pole::Port => crate::ztmaint::update_fence_list(true),
            Pole::Hooked => unsafe { UPDATE_FENCE_LIST.hooked()(1) },
        }
        let worker_vecs: Vec<[u32; 4]> = maint_workers
            .iter()
            .map(|&(worker, _)| {
                [
                    get_from_memory(worker + 0x270),
                    get_from_memory(worker + 0x274),
                    get_from_memory(worker + 0x27c),
                    get_from_memory(worker + 0x280),
                ]
            })
            .collect();
        force_results.push((read_queue(), worker_vecs));
    }

    if let Some((fence, orig_condition)) = worn_fence {
        save_to_memory(fence + 0x160, orig_condition);
    }
    for &(worker, saved_vecs) in &maint_workers {
        save_to_memory(worker + 0x270, saved_vecs[0]);
        save_to_memory(worker + 0x274, saved_vecs[1]);
        save_to_memory(worker + 0x27c, saved_vecs[2]);
        save_to_memory(worker + 0x280, saved_vecs[3]);
    }

    if force_results[0].0.is_empty() {
        failures.push("force rebuild produced an empty fence queue".to_string());
    }
    if force_results[1].0 != force_results[0].0 {
        failures.push(format!("force port queue != vanilla: {} vs {} entries", force_results[1].0.len(), force_results[0].0.len()));
    }
    if force_results[2].0 != force_results[0].0 {
        failures.push(format!("force hooked queue != vanilla: {} vs {} entries", force_results[2].0.len(), force_results[0].0.len()));
    }
    if force_results[1].1 != force_results[0].1 {
        failures.push(format!("force port maint vectors != vanilla: {:x?} vs {:x?}", force_results[1].1, force_results[0].1));
    }
    if force_results[2].1 != force_results[0].1 {
        failures.push(format!("force hooked maint vectors != vanilla: {:x?} vs {:x?}", force_results[2].1, force_results[0].1));
    }
    for (idx, vecs) in force_results[0].1.iter().enumerate() {
        if vecs[0] != vecs[1] || vecs[2] != vecs[3] {
            failures.push(format!("maint worker {idx} cached vectors were not cleared: {vecs:x?}"));
        }
    }

    save_to_memory(guard_addr, saved_guard);
    save_to_memory(next_tick_addr, saved_next_tick);
    finish_test(test_name, failures, failure_log)
}
