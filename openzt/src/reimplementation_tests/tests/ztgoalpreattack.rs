//! Live reimplementation-comparison tests for `ztgoalpreattack.rs` (`ZTGoalPreattack`).
//!
//! Runs the real vanilla body (`live_support::real_*`) and the Rust port (`PreattackGoal::*`) against identical
//! standalone fixtures with recording vtables and test intercepts, comparing return values, call logs, and memory
//! state.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::Mutex;

use crate::{
    bfentity::set_bs_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    ztgoalpreattack::{
        goal_offsets, live_support, PreattackGoal, PREATTACK_GOAL_SIZE, PREATTACK_GOAL_TYPE, PREATTACK_VTABLE_RVA,
    },
    ztunit::live_support::intercept as ztunit_intercept,
};

const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;

const GOAL_VTABLE_SLOTS: usize = 34;
const UNIT_VTABLE_SLOTS: usize = 0x260 / 4;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_CLEAR_ON_STOP: u32 = 0xd4;
const ENTITY_STOP_REQUESTED: u32 = 0xd6;
const ENTITY_TYPE: u32 = 0x128;
const UNIT_MOVING_FLAG: u32 = 0x13c;
const UNIT_TARGET_LIST: u32 = 0x154;
const UNIT_LOCKED_FLAG_20D: u32 = 0x20d;
const UNIT_DEFENSE_FLAG_24C: u32 = 0x24c;
const ANIMAL_PREATTACK_FLAG_3A4: u32 = 0x3a4;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: PreattackGoal) -> Vec<u32> {
    (0..PREATTACK_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    target_unit: u32,
    set_bs_result: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    target_unit: 0,
    set_bs_result: false,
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

unsafe extern "thiscall" fn fake_goal_get_type(_this: u32) -> i32 {
    FAKE.lock().unwrap().calls.push("goal.getType()".to_string());
    PREATTACK_GOAL_TYPE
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

unsafe extern "thiscall" fn fake_unit_get_target_unit(_this: u32) -> u32 {
    let mut g = FAKE.lock().unwrap();
    let target = g.target_unit;
    g.calls.push(format!("unit.getTargetUnit()->{:#x}", target));
    target
}

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn face_toward_target_hook(unit: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("faceTowardTargetUnit({:#x})", unit));
    true
}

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

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *ztunit_intercept::FACE_TOWARD_TARGET_UNIT.lock().unwrap() = Some(face_toward_target_hook);
        *set_bs_override::HOOK.lock().unwrap() = Some(set_bs_hook);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *ztunit_intercept::FACE_TOWARD_TARGET_UNIT.lock().unwrap() = None;
        *set_bs_override::HOOK.lock().unwrap() = None;
    }
}

// ---- Fixture builder ------------------------------------------------------------------------------------------------

struct PreattackFixture {
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _unit_vt: Box<[u32; UNIT_VTABLE_SLOTS]>,
    _type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _goal_buf: Box<[u32; 8]>,
    _animal_buf: FakeObject<class::AnyUnit>,
    _target_buf: FakeObject<class::AnyUnit>,
    _animal_type_buf: FakeObject<class::AnyEntityType>,
    _target_type_buf: FakeObject<class::AnyEntityType>,
    _target_sentinel: Box<[u32; 5]>,
    _bs_str: Option<VanillaString>,
}

impl PreattackFixture {
    fn new() -> Self {
        let mut goal_vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vt[0x4 / 4] = fake_goal_get_type as *const () as usize as u32;
        goal_vt[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
        goal_vt[0x5c / 4] = fake_goal_clear as *const () as usize as u32;

        let mut unit_vt = Box::new([0u32; UNIT_VTABLE_SLOTS]);
        unit_vt[0x25c / 4] = fake_unit_get_target_unit as *const () as usize as u32;

        let mut type_vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vt[0x1c / 4] = fake_type_is_cast_class as *const () as usize as u32;

        let mut goal_buf = Box::new([0u32; 8]);
        let mut animal_buf = FakeObject::<class::AnyUnit>::new();
        let mut target_buf = FakeObject::<class::AnyUnit>::new();
        let mut animal_type_buf = FakeObject::<class::AnyEntityType>::new();
        let mut target_type_buf = FakeObject::<class::AnyEntityType>::new();
        let mut target_sentinel = Box::new([0u32; 5]);

        let goal_vt_addr = goal_vt.as_ptr() as u32;
        let unit_vt_addr = unit_vt.as_ptr() as u32;
        let type_vt_addr = type_vt.as_ptr() as u32;
        let animal_addr = animal_buf.as_ptr() as u32;
        let animal_type_addr = animal_type_buf.as_ptr() as u32;
        let target_type_addr = target_type_buf.as_ptr() as u32;
        let sentinel_addr = target_sentinel.as_ptr() as u32;

        target_sentinel[0] = sentinel_addr;
        target_sentinel[1] = sentinel_addr;

        animal_type_buf[0] = type_vt_addr;
        target_type_buf[0] = type_vt_addr;

        animal_buf[0] = unit_vt_addr;
        animal_buf[(ENTITY_TYPE / 4) as usize] = animal_type_addr;
        animal_buf[(UNIT_TARGET_LIST / 4) as usize] = sentinel_addr;

        target_buf[0] = unit_vt_addr;
        target_buf[(ENTITY_TYPE / 4) as usize] = target_type_addr;

        goal_buf[0] = goal_vt_addr;
        goal_buf[(goal_offsets::UNIT / 4) as usize] = animal_addr;
        goal_buf[(goal_offsets::COG_GOAL / 4) as usize] = animal_addr + 0x15c;
        goal_buf[(goal_offsets::ID / 4) as usize] = PREATTACK_GOAL_TYPE as u32;
        goal_buf[(goal_offsets::ANIMAL / 4) as usize] = animal_addr;

        Self {
            _goal_vt: goal_vt,
            _unit_vt: unit_vt,
            _type_vt: type_vt,
            _goal_buf: goal_buf,
            _animal_buf: animal_buf,
            _target_buf: target_buf,
            _animal_type_buf: animal_type_buf,
            _target_type_buf: target_type_buf,
            _target_sentinel: target_sentinel,
            _bs_str: None,
        }
    }

    fn goal(&self) -> PreattackGoal {
        PreattackGoal(self._goal_buf.as_ptr() as u32)
    }

    fn animal(&self) -> u32 {
        self._animal_buf.as_ptr() as u32
    }

    fn target(&self) -> u32 {
        self._target_buf.as_ptr() as u32
    }

    fn animal_type(&self) -> u32 {
        self._animal_type_buf.as_ptr() as u32
    }

    fn target_type(&self) -> u32 {
        self._target_type_buf.as_ptr() as u32
    }

    fn set_bs_name(&mut self, bytes: &[u8]) {
        let s = VanillaString::from_bytes(bytes);
        let words = s.words();
        let addr = self.animal() + ENTITY_BS_NAME;
        save_to_memory(addr, words[0]);
        save_to_memory(addr + 4, words[1]);
        save_to_memory(addr + 8, words[2]);
        self._bs_str = Some(s);
    }
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalpreattack_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let statuses = live_support::detour_status();
    if statuses.len() != 6 {
        failures.push(format!("expected 6 ZTGoalPreattack detours, got {}", statuses.len()));
    }
    for (name, enabled) in statuses {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test("ZTGOALPREATTACK_DETOURS_ENABLED", failures, failure_log)
}

pub(crate) fn run_ztgoalpreattack_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tag_animal = base() + RVA_TAG_ZTANIMAL;

    // 1. Lifecycle: construct (null, non-animal, animal), getType, non-deleting destructor.
    for (label, use_unit, is_animal) in [
        ("null_unit", false, false),
        ("non_animal", true, false),
        ("animal", true, true),
    ] {
        let f_real = PreattackFixture::new();
        let f_port = PreattackFixture::new();

        {
            let mut g = reset_fake();
            if is_animal {
                g.cast_pairs.push((f_real.animal_type(), tag_animal));
                g.cast_pairs.push((f_port.animal_type(), tag_animal));
            }
        }

        let real_unit = if use_unit { f_real.animal() } else { 0 };
        let port_unit = if use_unit { f_port.animal() } else { 0 };

        let ret_real = live_support::real_construct(f_real.goal().0, real_unit, PREATTACK_GOAL_TYPE);
        let ret_port = PreattackGoal::construct(f_port.goal().0, port_unit, PREATTACK_GOAL_TYPE);

        if ret_real != f_real.goal().0 || ret_port != f_port.goal().0 {
            failures.push(format!("construct/{label}: ret mismatch real={ret_real:#x} port={ret_port:#x}"));
        }

        let w_real = goal_words(f_real.goal());
        let w_port = goal_words(f_port.goal());
        // Compare vtable, id, aborted, and subject presence/matching (unit & cog_goal differ by fixture address).
        if w_real[0] != base() + PREATTACK_VTABLE_RVA || w_port[0] != w_real[0] {
            failures.push(format!("construct/{label}: vtable real={:#x} port={:#x}", w_real[0], w_port[0]));
        }
        if w_real[3] != w_port[3] || (w_real[4] & 0xff) != (w_port[4] & 0xff) {
            failures.push(format!("construct/{label}: id/aborted real={w_real:?} port={w_port:?}"));
        }
        let expected_real_subj = if use_unit && is_animal { f_real.animal() } else { 0 };
        let expected_port_subj = if use_unit && is_animal { f_port.animal() } else { 0 };
        if w_real[5] != expected_real_subj || w_port[5] != expected_port_subj {
            failures.push(format!(
                "construct/{label}: subject real={:#x} (exp {expected_real_subj:#x}) port={:#x} (exp {expected_port_subj:#x})",
                w_real[5], w_port[5]
            ));
        }

        let gt_real = live_support::real_get_type(f_real.goal().0);
        let gt_port = f_port.goal().get_type();
        if gt_real != PREATTACK_GOAL_TYPE || gt_port != gt_real {
            failures.push(format!("getType/{label}: real={gt_real} port={gt_port}"));
        }

        let d_real = live_support::real_destruct(f_real.goal().0, 0);
        let d_port = PreattackGoal::destruct(f_port.goal().0, 0);
        if d_real != f_real.goal().0 || d_port != f_port.goal().0 {
            failures.push(format!("destruct/{label}: ret mismatch"));
        }
        let vt_real = get_from_memory::<u32>(f_real.goal().0);
        let vt_port = get_from_memory::<u32>(f_port.goal().0);
        if vt_real != base() + BFGOAL_VTABLE_RVA || vt_port != vt_real {
            failures.push(format!("destruct/{label}: vtable real={vt_real:#x} port={vt_port:#x}"));
        }
    }

    // 2. init() across all flag / setBS / target combinations.
    {
        let _guard = InterceptGuard::install();
        for (label, flag_3a4, flag_24c, set_bs_ok, target_kind) in [
            ("preattack_ok_no_target", 1u8, 0u8, true, 0u8),
            ("preattack_ok_non_animal_target", 1, 0, true, 1),
            ("preattack_ok_animal_target", 1, 0, true, 2),
            ("preattack_fail_animal_target", 1, 0, false, 2),
            ("defense_ok", 0, 1, true, 0),
            ("defense_fail", 0, 1, false, 0),
            ("neither_flag", 0, 0, true, 0),
        ] {
            let f_real = PreattackFixture::new();
            let f_port = PreattackFixture::new();

            for f in [&f_real, &f_port] {
                save_to_memory(f.animal() + ANIMAL_PREATTACK_FLAG_3A4, flag_3a4);
                save_to_memory(f.animal() + UNIT_DEFENSE_FLAG_24C, flag_24c);
                save_to_memory(f.animal() + ENTITY_CLEAR_ON_STOP, 1u8);
                save_to_memory(f.animal() + UNIT_MOVING_FLAG, 1u8);
                save_to_memory(f.animal() + UNIT_LOCKED_FLAG_20D, 0u8);
                save_to_memory(f.target() + UNIT_LOCKED_FLAG_20D, 0u8);
            }

            let run_one = |f: &PreattackFixture, call_port: bool| -> (bool, Vec<String>, [u8; 5]) {
                {
                    let mut g = reset_fake();
                    g.set_bs_result = set_bs_ok;
                    g.target_unit = if target_kind == 0 { 0 } else { f.target() };
                    if target_kind == 2 {
                        g.cast_pairs.push((f.target_type(), tag_animal));
                    }
                }
                let res = if call_port { f.goal().init() } else { live_support::real_init(f.goal().0) };
                let calls: Vec<String> = take_calls()
                    .into_iter()
                    .map(|c| {
                        c.replace(&format!("{:#x}", f.animal()), "<animal>")
                            .replace(&format!("{:#x}", f.target()), "<target>")
                    })
                    .collect();
                let state = [
                    get_from_memory::<u8>(f.animal() + ENTITY_CLEAR_ON_STOP),
                    get_from_memory::<u8>(f.animal() + ENTITY_STOP_REQUESTED),
                    get_from_memory::<u8>(f.animal() + UNIT_MOVING_FLAG),
                    get_from_memory::<u8>(f.animal() + UNIT_LOCKED_FLAG_20D),
                    get_from_memory::<u8>(f.target() + UNIT_LOCKED_FLAG_20D),
                ];
                (res, calls, state)
            };

            let (r_real, c_real, s_real) = run_one(&f_real, false);
            let (r_port, c_port, s_port) = run_one(&f_port, true);
            if r_real != r_port || c_real != c_port || s_real != s_port {
                failures.push(format!(
                    "init/{label}: ret=({r_real},{r_port}) state=({s_real:?},{s_port:?}) calls=({c_real:?},{c_port:?})"
                ));
            }
        }
    }

    // 3. checkDone() across all flag / bs_name combinations.
    for (label, flag_3a4, flag_24c, bs_name) in [
        ("preattack_matching", 1u8, 0u8, b"bPreattack".as_slice()),
        ("preattack_other", 1, 0, b"bWalk".as_slice()),
        ("defense_matching", 0, 1, b"bDefense".as_slice()),
        ("defense_other", 0, 1, b"bWalk".as_slice()),
        ("neither_flag", 0, 0, b"bWalk".as_slice()),
    ] {
        let mut f_real = PreattackFixture::new();
        let mut f_port = PreattackFixture::new();
        for f in [&mut f_real, &mut f_port] {
            save_to_memory(f.animal() + ANIMAL_PREATTACK_FLAG_3A4, flag_3a4);
            save_to_memory(f.animal() + UNIT_DEFENSE_FLAG_24C, flag_24c);
            f.set_bs_name(bs_name);
        }

        drop(reset_fake());
        live_support::real_check_done(f_real.goal().0);
        let c_real = take_calls();

        drop(reset_fake());
        f_port.goal().check_done();
        let c_port = take_calls();

        if c_real != c_port {
            failures.push(format!("checkDone/{label}: real={c_real:?} port={c_port:?}"));
        }
    }

    // 4. complete() across target combinations.
    for (label, target_kind) in [("no_target", 0u8), ("non_animal_target", 1), ("animal_target", 2)] {
        let f_real = PreattackFixture::new();
        let f_port = PreattackFixture::new();

        for f in [&f_real, &f_port] {
            save_to_memory(f.animal() + UNIT_LOCKED_FLAG_20D, 1u8);
            save_to_memory(f.target() + UNIT_LOCKED_FLAG_20D, 1u8);
        }

        let run_one = |f: &PreattackFixture, call_port: bool| -> (Vec<String>, [u8; 2]) {
            {
                let mut g = reset_fake();
                g.target_unit = if target_kind == 0 { 0 } else { f.target() };
                if target_kind == 2 {
                    g.cast_pairs.push((f.target_type(), tag_animal));
                }
            }
            if call_port {
                f.goal().complete();
            } else {
                live_support::real_complete(f.goal().0);
            }
            let calls: Vec<String> = take_calls()
                .into_iter()
                .map(|c| c.replace(&format!("{:#x}", f.target()), "<target>"))
                .collect();
            let state = [
                get_from_memory::<u8>(f.animal() + UNIT_LOCKED_FLAG_20D),
                get_from_memory::<u8>(f.target() + UNIT_LOCKED_FLAG_20D),
            ];
            (calls, state)
        };

        let (c_real, s_real) = run_one(&f_real, false);
        let (c_port, s_port) = run_one(&f_port, true);
        if c_real != c_port || s_real != s_port {
            failures.push(format!("complete/{label}: state=({s_real:?},{s_port:?}) calls=({c_real:?},{c_port:?})"));
        }
    }

    finish_test("ZTGOALPREATTACK_LIVE", failures, failure_log)
}
