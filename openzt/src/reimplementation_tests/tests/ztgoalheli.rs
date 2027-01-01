//! Live checks for `ztgoalheli.rs`. Goals are built over twin helicopters (one the real vanilla bodies drive, one the
//! port). The vtable slots a goal calls on itself (`reset`, `setDone`) and on its unit (`foundEscapedAnimal`) are
//! replaced by recording fakes, as are `BFUnit::goToDest` and `setBS`, so real and port are compared by call sequence
//! and by memory.

use std::sync::{
    atomic::{AtomicU32, Ordering},
    Mutex,
};

use openzt_detour::generated::{
    ztgoalhelibase::DESTRUCTOR_0 as BASE_DESTRUCTOR, ztgoalhelienter::DESTRUCTOR_0 as ENTER_DESTRUCTOR, ztgoalheliexit::DESTRUCTOR_0 as EXIT_DESTRUCTOR,
    ztgoalhelireturn::DESTRUCTOR_0 as RETURN_DESTRUCTOR,
};

use super::zthelicopter::{compare_memory, destroy, fake_sound, live_tiles, pair, place, set_both, words};
use crate::{
    globals::get_module_base,
    reimplementation_tests::harness::{finish_test, write_success_line},
    util::{get_from_memory, save_to_memory},
    vanilla_string::object_bytes,
    zthelicopter::{heli_offsets, live_support as heli_support, ZTHelicopter, HELICOPTER_VTABLE_RVA},
    ztgoalheli::{goal_offsets, live_support, HeliGoal, HeliGoalClass, GOAL_SIZE},
};

const POSITION: u32 = 0x114;
const DESTINATION: u32 = 0x1dc;
const BS_NAME_BEGIN: u32 = 0x54;
const BS_NAME_END: u32 = 0x58;
const GOAL_VTABLE_SLOTS: usize = 34;
const HELICOPTER_VTABLE_SLOTS: usize = 0x330 / 4 + 1;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: HeliGoal) -> Vec<u32> {
    (0..GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

/// `ZTGOALHELI_DETOURS_ENABLED`: every detour of the four goal classes reports enabled.
pub(crate) fn run_ztgoalheli_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHELI_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    if disabled.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        finish_test(test_name, vec![format!("detours not enabled: {disabled:?}")], failure_log)
    }
}

/// `ZTGOALHELI_LIFECYCLE_LIVE`: for every class, the real constructor and the port leave identical goals (for a
/// helicopter, a unit that is not one, and no unit), and both destructors put `BFGoal`'s vtable back.
pub(crate) fn run_ztgoalheli_lifecycle_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHELI_LIFECYCLE_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = heli_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let helicopter = heli_support::build_standalone_helicopter(helicopter_type);
    // A unit that is not a helicopter: zeroed memory has no entity type.
    let plain_unit = heli_support::allocate_zeroed_helicopter();
    for class in HeliGoalClass::ALL {
        // A unit with no entity type: vanilla dereferences the missing type, so only the port runs.
        let plain = live_support::build_port(class, plain_unit.0, 0x6a);
        if get_from_memory::<u32>(plain.0 + goal_offsets::HELICOPTER) != 0 {
            failures.push(format!("{class:?} constructor over a typeless unit kept a helicopter"));
        }
        live_support::free(plain);
        for (label, unit) in [("helicopter", helicopter.0), ("no unit", 0)] {
            let real = live_support::build_real(class, unit, 0x6a);
            let port = live_support::build_port(class, unit, 0x6a);
            if goal_words(real) != goal_words(port) {
                failures.push(format!("{class:?} constructor over {label}: real {:x?}, port {:x?}", goal_words(real), goal_words(port)));
            }
            let expected_helicopter = if label == "helicopter" { unit } else { 0 };
            if get_from_memory::<u32>(port.0 + goal_offsets::HELICOPTER) != expected_helicopter {
                failures.push(format!("{class:?} constructor over {label}: helicopter field {:#x}", get_from_memory::<u32>(port.0 + goal_offsets::HELICOPTER)));
            }
            let vtable: u32 = get_from_memory(port.0);
            if vtable != base() + class.vtable_rva() {
                failures.push(format!("{class:?} constructor: vtable {vtable:#x}"));
            }
            live_support::real_destruct(class, real);
            port.destruct();
            if goal_words(real) != goal_words(port) {
                failures.push(format!("{class:?} destructor: real {:x?}, port {:x?}", goal_words(real), goal_words(port)));
            }
            live_support::free(real);
            // The hooked scalar-deleting destructor frees the port goal itself.
            let destructor = unsafe {
                match class {
                    HeliGoalClass::Base => BASE_DESTRUCTOR.hooked(),
                    HeliGoalClass::Enter => ENTER_DESTRUCTOR.hooked(),
                    HeliGoalClass::Exit => EXIT_DESTRUCTOR.hooked(),
                    HeliGoalClass::Return => RETURN_DESTRUCTOR.hooked(),
                }
            };
            unsafe { destructor(port.0 as *const u32, 1) };
        }
    }
    destroy(helicopter);
    // Unconstructed memory has nothing for the destructor to tear down.
    unsafe { openzt_detour::generated::standalone::OPERATOR_DELETE.original()(plain_unit.0) };
    finish_test(test_name, failures, failure_log)
}

// ---------------------------------------------------------------------------------------------------------------------
// Behaviour
// ---------------------------------------------------------------------------------------------------------------------

/// One recorded call: what, arguments, and a string argument.
type Call = (&'static str, Vec<u32>, Vec<u8>);
static CALLS: Mutex<Vec<Call>> = Mutex::new(Vec::new());
static FOUND_ESCAPED: AtomicU32 = AtomicU32::new(0);

fn record(what: &'static str, arguments: Vec<u32>, text: Vec<u8>) {
    CALLS.lock().unwrap().push((what, arguments, text));
}

fn take_calls() -> Vec<Call> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

extern "thiscall" fn fake_found_escaped_animal(_this: u32) -> u32 {
    record("foundEscapedAnimal", vec![], vec![]);
    FOUND_ESCAPED.load(Ordering::SeqCst)
}

extern "thiscall" fn fake_reset(_this: u32, goal: u32, target: u32, flag: u32) {
    record("reset", vec![goal, target, flag], vec![]);
}

extern "thiscall" fn fake_set_done(this: u32, flag: u32) {
    record("setDone", vec![flag], vec![]);
    save_to_memory(this + goal_offsets::DONE, flag as u8);
}

fn record_go_to_dest(_unit: u32, name: u32, call_flag: u32, force: i8) -> Option<bool> {
    record("goToDest", vec![call_flag, force as u32], object_bytes(name));
    Some(true)
}

fn record_set_bs(_this: u32, begin: u32, end: u32, call_flag: i8, force: i8, clear_mode: i32) -> Option<bool> {
    record("setBS", vec![call_flag as u32, force as u32, clear_mode as u32], (begin..end).map(get_from_memory::<u8>).collect());
    Some(true)
}

/// Replaces the goal's vtable with a copy whose `reset` and `setDone` slots record.
fn fake_goal(goal: HeliGoal) {
    let vtable: u32 = get_from_memory(goal.0);
    let mut copy: Vec<u32> = (0..GOAL_VTABLE_SLOTS as u32).map(|i| get_from_memory::<u32>(vtable + i * 4)).collect();
    copy[0x2c / 4] = fake_reset as *const () as usize as u32;
    copy[0x48 / 4] = fake_set_done as *const () as usize as u32;
    let leaked: &'static mut [u32] = Box::leak(copy.into_boxed_slice());
    save_to_memory(goal.0, leaked.as_ptr() as u32);
}

/// Replaces the helicopter's vtable with a copy whose `foundEscapedAnimal` slot records and answers.
fn fake_helicopter(helicopter: ZTHelicopter) {
    let vtable = base() + HELICOPTER_VTABLE_RVA;
    let mut copy: Vec<u32> = (0..HELICOPTER_VTABLE_SLOTS as u32).map(|i| get_from_memory::<u32>(vtable + i * 4)).collect();
    copy[0x32c / 4] = fake_found_escaped_animal as *const () as usize as u32;
    let leaked: &'static mut [u32] = Box::leak(copy.into_boxed_slice());
    save_to_memory(helicopter.0, leaked.as_ptr() as u32);
}

struct Rig {
    helis: (ZTHelicopter, ZTHelicopter),
    goals: (HeliGoal, HeliGoal),
    shared: Vec<u32>,
}

impl Rig {
    fn new(class: HeliGoalClass, helicopter_type: u32) -> Rig {
        let helis = pair(helicopter_type);
        let sound = fake_sound();
        set_both(helis, heli_offsets::SOUND, sound);
        let goals = (live_support::build_real(class, helis.0 .0, 0x6a), live_support::build_port(class, helis.1 .0, 0x6a));
        for goal in [goals.0, goals.1] {
            fake_goal(goal);
        }
        for heli in [helis.0, helis.1] {
            fake_helicopter(heli);
        }
        Rig { helis, goals, shared: vec![helicopter_type, helicopter_type + 0x80, sound] }
    }

    /// Runs `real` on the real goal and `port` on the port goal; compares the calls, both goals and both helicopters.
    fn compare(&self, label: &str, real: impl FnOnce(HeliGoal), port: impl FnOnce(HeliGoal), failures: &mut Vec<String>) {
        take_calls();
        real(self.goals.0);
        let real_calls = take_calls();
        port(self.goals.1);
        let port_calls = take_calls();
        if real_calls != port_calls {
            failures.push(format!("{label}: calls real {real_calls:?}, port {port_calls:?}"));
        }
        let (real_goal, port_goal) = (goal_words(self.goals.0), goal_words(self.goals.1));
        for (i, (r, p)) in real_goal.iter().zip(&port_goal).enumerate() {
            // Words 0-2 and 5 (vtable, unit, cog goal, helicopter) differ between the twin units by construction.
            if (i == 3 || i == 4) && r != p {
                failures.push(format!("{label}: goal +{:#x} real {r:#x}, port {p:#x}", i * 4));
            }
        }
        compare_memory(label, self.helis.0, self.helis.1, &self.shared, failures);
    }

    fn set_goal_done(&self, done: u8) {
        for goal in [self.goals.0, self.goals.1] {
            save_to_memory(goal.0 + goal_offsets::DONE, done);
        }
    }

    fn finish(self) {
        for goal in [self.goals.0, self.goals.1] {
            live_support::free(goal);
        }
        for heli in [self.helis.0, self.helis.1] {
            destroy(heli);
        }
    }
}

fn set_name(helis: (ZTHelicopter, ZTHelicopter), name: &'static [u8]) {
    let (begin, end) = if name.is_empty() { (0u32, 0u32) } else { (name.as_ptr() as u32, name.as_ptr() as u32 + name.len() as u32) };
    set_both(helis, BS_NAME_BEGIN, begin);
    set_both(helis, BS_NAME_END, end);
}

fn install_hooks() {
    crate::bfunit::live_support::intercept::GO_TO_DEST.lock().unwrap().push(record_go_to_dest);
    *crate::bfentity::set_bs_override::HOOK.lock().unwrap() = Some(record_set_bs);
}

fn remove_hooks() {
    crate::bfunit::live_support::intercept::GO_TO_DEST.lock().unwrap().retain(|hook| *hook as *const () != record_go_to_dest as *const ());
    *crate::bfentity::set_bs_override::HOOK.lock().unwrap() = None;
}

/// `ZTGOALHELI_BEHAVIOR_LIVE`: `checkDone`, `decide` and `complete` of every class, real against port, over the inputs
/// each branch reads (escaped animal found, position equal to destination, behaviour set name, mode).
pub(crate) fn run_ztgoalheli_behavior_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHELI_BEHAVIOR_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = heli_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let tiles = live_tiles();
    install_hooks();

    // Base: done when an escaped animal is found; completes to the exit goal.
    {
        let rig = Rig::new(HeliGoalClass::Base, helicopter_type);
        for found in [0u32, 1] {
            FOUND_ESCAPED.store(found, Ordering::SeqCst);
            rig.set_goal_done(0);
            rig.compare(&format!("Base checkDone found {found}"), |goal| live_support::real_base::check_done(goal.0), |goal| goal.base_check_done(), &mut failures);
        }
        rig.compare("Base complete", |goal| live_support::real_base::complete(goal.0), |goal| goal.base_complete(), &mut failures);
        rig.finish();
    }

    // Enter.
    {
        let rig = Rig::new(HeliGoalClass::Enter, helicopter_type);
        let spot = tiles.plain[0].1;
        for equal in [true, false] {
            place(rig.helis, spot);
            set_both(rig.helis, DESTINATION, if equal { spot } else { [spot[0] + 64, spot[1], spot[2]] });
            rig.set_goal_done(0);
            rig.compare(&format!("Enter checkDone equal {equal}"), |goal| live_support::real_enter::check_done(goal.0), |goal| goal.enter_check_done(), &mut failures);
        }
        // One coordinate differing at a time.
        for axis in 0..3 {
            let mut destination = spot;
            destination[axis] += 1;
            place(rig.helis, spot);
            set_both(rig.helis, DESTINATION, destination);
            rig.compare(&format!("Enter checkDone axis {axis}"), |goal| live_support::real_enter::check_done(goal.0), |goal| goal.enter_check_done(), &mut failures);
        }
        for name in [&b"bSpindown"[..], b"bIdleGround", b""] {
            set_name(rig.helis, Box::leak(name.to_vec().into_boxed_slice()));
            set_both(rig.helis, heli_offsets::MODE, 1i32);
            rig.compare(
                &format!("Enter complete name {:?}", String::from_utf8_lossy(name)),
                |goal| live_support::real_enter::complete(goal.0),
                |goal| goal.enter_complete(),
                &mut failures,
            );
        }
        rig.finish();
    }

    // Exit.
    {
        let rig = Rig::new(HeliGoalClass::Exit, helicopter_type);
        let spot = tiles.plain[0].1;
        for equal in [true, false] {
            place(rig.helis, spot);
            set_both(rig.helis, DESTINATION, if equal { spot } else { [spot[0], spot[1] + 64, spot[2]] });
            set_both(rig.helis, heli_offsets::MODE, 0i32);
            rig.set_goal_done(0);
            rig.compare(&format!("Exit checkDone equal {equal}"), |goal| live_support::real_exit::check_done(goal.0), |goal| goal.exit_check_done(), &mut failures);
        }
        for name in [&b"bSpinup"[..], b"bIdleGround", b""] {
            for mode in [0i32, 1] {
                set_name(rig.helis, Box::leak(name.to_vec().into_boxed_slice()));
                set_both(rig.helis, heli_offsets::MODE, mode);
                rig.compare(
                    &format!("Exit decide name {:?} mode {mode}", String::from_utf8_lossy(name)),
                    |goal| live_support::real_exit::decide(goal.0),
                    |goal| goal.exit_decide(),
                    &mut failures,
                );
            }
        }
        rig.finish();
    }

    // Return.
    {
        let rig = Rig::new(HeliGoalClass::Return, helicopter_type);
        let (first, second) = (tiles.plain[0].1, tiles.plain[tiles.plain.len() - 1].1);
        let off_map = [-5000, -5000, 0];
        for (here, there) in [(first, first), (first, second), (off_map, off_map), (first, off_map)] {
            place(rig.helis, here);
            set_both(rig.helis, DESTINATION, there);
            rig.set_goal_done(0);
            rig.compare(&format!("Return checkDone {here:?} -> {there:?}"), |goal| live_support::real_return::check_done(goal.0), |goal| goal.return_check_done(), &mut failures);
        }
        for found in [0u32, 1] {
            FOUND_ESCAPED.store(found, Ordering::SeqCst);
            set_both(rig.helis, crate::ztstaff::staff_offsets::ESCAPED_ANIMAL, 0x1234u32);
            rig.compare(&format!("Return decide found {found}"), |goal| live_support::real_return::decide(goal.0), |goal| goal.return_decide(), &mut failures);
        }
        rig.compare("Return complete", |goal| live_support::real_return::complete(goal.0), |goal| goal.return_complete(), &mut failures);
        rig.finish();
    }

    remove_hooks();
    FOUND_ESCAPED.store(0, Ordering::SeqCst);
    let _ = (words, tiles.tank);
    finish_test(test_name, failures, failure_log)
}

/// `ZTGOALHELI_INIT_LIVE`: the three `init` bodies and `Exit::complete`, real against port, with a live building as the
/// helibase. (With no helibase vanilla dereferences null; the port reports failure instead.)
pub(crate) fn run_ztgoalheli_init_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTGOALHELI_INIT_LIVE";
    let mut failures: Vec<String> = Vec::new();
    let Some(helicopter_type) = heli_support::find_helicopter_type() else {
        failures.push("the live world holds no helicopter type".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    let tiles = live_tiles();
    let Some((_, _, _, building)) = tiles.building else {
        failures.push("the live world has no building to use as a helibase".to_string());
        return finish_test(test_name, failures, failure_log);
    };
    install_hooks();
    let id: u32 = get_from_memory(building + 0x124);
    let spot = tiles.plain[0].1;
    let leave = |rig: &Rig| {
        for heli in [rig.helis.0, rig.helis.1] {
            crate::ztbuilding::ZTBuilding(building).yank_user_if_present(heli.0);
        }
    };

    for class in [HeliGoalClass::Enter, HeliGoalClass::Exit, HeliGoalClass::Return] {
        let rig = Rig::new(class, helicopter_type);
        place(rig.helis, spot);
        set_both(rig.helis, heli_offsets::HELIBASE, id);
        set_both(rig.helis, DESTINATION, spot);
        // The helibase being a live building, init can't leave a unit behind in it.
        let (mut real_result, mut port_result) = (false, false);
        rig.compare(
            &format!("{class:?} init"),
            |goal| real_result = live_support::real_init(class, goal),
            |goal| {
                port_result = match class {
                    HeliGoalClass::Enter => goal.enter_init(),
                    HeliGoalClass::Exit => goal.exit_init(),
                    _ => goal.return_init(),
                }
            },
            &mut failures,
        );
        if real_result != port_result {
            failures.push(format!("{class:?} init result real {real_result}, port {port_result}"));
        }
        leave(&rig);
        // A missing helibase: the port fails cleanly.
        set_both(rig.helis, heli_offsets::HELIBASE, 0u32);
        let refused = match class {
            HeliGoalClass::Enter => rig.goals.1.enter_init(),
            HeliGoalClass::Exit => rig.goals.1.exit_init(),
            _ => rig.goals.1.return_init(),
        };
        if refused {
            failures.push(format!("{class:?} init without a helibase reported success"));
        }
        if class == HeliGoalClass::Exit {
            // complete: the helicopter leaves the building and the goal moves on to the rescue goal.
            set_both(rig.helis, heli_offsets::HELIBASE, id);
            set_both(rig.helis, crate::ztstaff::staff_offsets::ESCAPED_ANIMAL, 0x4321u32);
            for heli in [rig.helis.0, rig.helis.1] {
                crate::ztbuilding::ZTBuilding(building).add_user(heli.0, 0);
            }
            rig.compare("Exit complete", |goal| live_support::real_exit::complete(goal.0), |goal| goal.exit_complete(), &mut failures);
            leave(&rig);
        }
        rig.finish();
    }

    remove_hooks();
    finish_test(test_name, failures, failure_log)
}
