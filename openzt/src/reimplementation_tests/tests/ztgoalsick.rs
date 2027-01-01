//! Live reimplementation-comparison tests for `ztgoalsick.rs` (`ZTGoalSick`).
//!
//! Runs the real vanilla body (`live_support::real_*`) and the Rust port (`SickGoal::*`) against identical
//! standalone fixtures with recording vtables and test intercepts, comparing return values, call logs, and memory
//! state.

use crate::reimplementation_tests::fake_object::{class, FakeObject};
use std::sync::Mutex;

use crate::{
    bfentity::set_queued_call_new_override,
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    vanilla_string::VanillaString,
    ztgoalsick::{goal_offsets, live_support, SickGoal, SICK_GOAL_SIZE, SICK_GOAL_TYPE, SICK_VTABLE_RVA},
    ztguest::live_support::intercept as ztguest_intercept,
};

const RVA_TAG_ZTGUEST: u32 = 0x0023_8700;

const GOAL_VTABLE_SLOTS: usize = 34;
const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;

const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(goal: SickGoal) -> Vec<u32> {
    (0..SICK_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(goal.0 + i * 4)).collect()
}

#[derive(Default)]
struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
    set_queued_result: bool,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
    set_queued_result: false,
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

// ---- Test intercepts ------------------------------------------------------------------------------------------------

fn set_queued_call_new_hook(this: u32, begin: u32, end: u32, call_flag: u8, force: u8) -> Option<bool> {
    let name = if begin != 0 && end >= begin {
        let len = (end - begin) as usize;
        let bytes = unsafe { std::slice::from_raw_parts(begin as *const u8, len) };
        String::from_utf8_lossy(bytes).into_owned()
    } else {
        String::new()
    };
    let mut g = FAKE.lock().unwrap();
    g.calls.push(format!("setQueuedCallNew({this:#x}, {name:?}, {call_flag}, {force})"));
    Some(g.set_queued_result)
}

fn f_guest_thought_hook(guest: u32, thought: u32, subject: u32, habitat: u32) -> bool {
    FAKE.lock().unwrap().calls.push(format!("fGuestThought({guest:#x}, {thought:#x}, {subject:#x}, {habitat:#x})"));
    true
}

struct InterceptGuard;

impl InterceptGuard {
    fn install() -> Self {
        *set_queued_call_new_override::HOOK.lock().unwrap() = Some(set_queued_call_new_hook);
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = Some(f_guest_thought_hook);
        Self
    }
}

impl Drop for InterceptGuard {
    fn drop(&mut self) {
        *set_queued_call_new_override::HOOK.lock().unwrap() = None;
        *ztguest_intercept::F_GUEST_THOUGHT.lock().unwrap() = None;
    }
}

// ---- Fixture builder ------------------------------------------------------------------------------------------------

struct SickFixture {
    _goal_vt: Box<[u32; GOAL_VTABLE_SLOTS]>,
    _type_vt: Box<[u32; TYPE_VTABLE_SLOTS]>,
    _goal_buf: Box<[u32; 8]>,
    _guest_buf: FakeObject<class::ZtGuest>,
    _guest_type_buf: FakeObject<class::AnyEntityType>,
    _bs_str: Option<VanillaString>,
}

impl SickFixture {
    fn new() -> Self {
        let mut goal_vt = Box::new([0u32; GOAL_VTABLE_SLOTS]);
        goal_vt[0x48 / 4] = fake_goal_set_done as *const () as usize as u32;
        goal_vt[0x5c / 4] = fake_goal_clear as *const () as usize as u32;

        let mut type_vt = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vt[0x1c / 4] = fake_type_is_cast_class as *const () as usize as u32;

        let mut goal_buf = Box::new([0u32; 8]);
        let mut guest_buf = FakeObject::<class::ZtGuest>::new();
        let mut guest_type_buf = FakeObject::<class::AnyEntityType>::new();

        let goal_vt_addr = goal_vt.as_ptr() as u32;
        let type_vt_addr = type_vt.as_ptr() as u32;
        let guest_addr = guest_buf.as_ptr() as u32;
        let guest_type_addr = guest_type_buf.as_ptr() as u32;

        guest_type_buf[0] = type_vt_addr;
        guest_buf[(ENTITY_TYPE / 4) as usize] = guest_type_addr;

        goal_buf[0] = goal_vt_addr;
        goal_buf[(goal_offsets::UNIT / 4) as usize] = guest_addr;
        goal_buf[(goal_offsets::COG_GOAL / 4) as usize] = guest_addr + 0x15c;
        goal_buf[(goal_offsets::ID / 4) as usize] = SICK_GOAL_TYPE as u32;
        goal_buf[(goal_offsets::GUEST / 4) as usize] = guest_addr;

        Self {
            _goal_vt: goal_vt,
            _type_vt: type_vt,
            _goal_buf: goal_buf,
            _guest_buf: guest_buf,
            _guest_type_buf: guest_type_buf,
            _bs_str: None,
        }
    }

    fn goal(&self) -> SickGoal {
        SickGoal(self._goal_buf.as_ptr() as u32)
    }

    fn guest(&self) -> u32 {
        self._guest_buf.as_ptr() as u32
    }

    fn guest_type(&self) -> u32 {
        self._guest_type_buf.as_ptr() as u32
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
}

// ---- Tests ----------------------------------------------------------------------------------------------------------

pub(crate) fn run_ztgoalsick_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let statuses = live_support::detour_status();
    if statuses.len() != 6 {
        failures.push(format!("expected 6 ZTGoalSick detours, got {}", statuses.len()));
    }
    for (name, enabled) in statuses {
        if !enabled {
            failures.push(format!("{name} detour not enabled"));
        }
    }
    finish_test("ZTGOALSICK_DETOURS_ENABLED", failures, failure_log)
}

pub(crate) fn run_ztgoalsick_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let tag_guest = base() + RVA_TAG_ZTGUEST;

    // 1. Lifecycle: construct (null, non-guest, guest), getType, non-deleting destructor.
    for (label, use_unit, is_guest) in [
        ("null_unit", false, false),
        ("non_guest", true, false),
        ("guest", true, true),
    ] {
        let f_real = SickFixture::new();
        let f_port = SickFixture::new();

        {
            let mut g = reset_fake();
            if is_guest {
                g.cast_pairs.push((f_real.guest_type(), tag_guest));
                g.cast_pairs.push((f_port.guest_type(), tag_guest));
            }
        }

        let real_unit = if use_unit { f_real.guest() } else { 0 };
        let port_unit = if use_unit { f_port.guest() } else { 0 };

        let ret_real = live_support::real_construct(f_real.goal().0, real_unit, SICK_GOAL_TYPE);
        let ret_port = SickGoal::construct(f_port.goal().0, port_unit, SICK_GOAL_TYPE);

        if ret_real != f_real.goal().0 || ret_port != f_port.goal().0 {
            failures.push(format!("construct/{label}: ret mismatch real={ret_real:#x} port={ret_port:#x}"));
        }

        let w_real = goal_words(f_real.goal());
        let w_port = goal_words(f_port.goal());
        if w_real[0] != base() + SICK_VTABLE_RVA || w_port[0] != w_real[0] {
            failures.push(format!("construct/{label}: vtable real={:#x} port={:#x}", w_real[0], w_port[0]));
        }
        if w_real[3] != w_port[3] || (w_real[4] & 0xff) != (w_port[4] & 0xff) {
            failures.push(format!("construct/{label}: id/aborted real={w_real:?} port={w_port:?}"));
        }
        let expected_real_subj = if use_unit && is_guest { f_real.guest() } else { 0 };
        let expected_port_subj = if use_unit && is_guest { f_port.guest() } else { 0 };
        if w_real[5] != expected_real_subj || w_port[5] != expected_port_subj {
            failures.push(format!(
                "construct/{label}: subject real={:#x} (exp {expected_real_subj:#x}) port={:#x} (exp {expected_port_subj:#x})",
                w_real[5], w_port[5]
            ));
        }

        let gt_real = live_support::real_get_type(f_real.goal().0);
        let gt_port = f_port.goal().get_type();
        if gt_real != SICK_GOAL_TYPE || gt_port != gt_real {
            failures.push(format!("getType/{label}: real={gt_real} port={gt_port}"));
        }

        let d_real = live_support::real_destruct(f_real.goal().0, 0);
        let d_port = SickGoal::destruct(f_port.goal().0, 0);
        if d_real != f_real.goal().0 || d_port != f_port.goal().0 {
            failures.push(format!("destruct/{label}: ret mismatch"));
        }
        let vt_real = get_from_memory::<u32>(f_real.goal().0);
        let vt_port = get_from_memory::<u32>(f_port.goal().0);
        if vt_real != base() + BFGOAL_VTABLE_RVA || vt_port != vt_real {
            failures.push(format!("destruct/{label}: vtable real={vt_real:#x} port={vt_port:#x}"));
        }
    }

    // 2. init() with setQueuedCallNew returning true and false.
    {
        let _guard = InterceptGuard::install();
        for (label, queued_ok) in [("queued_true", true), ("queued_false", false)] {
            let f_real = SickFixture::new();
            let f_port = SickFixture::new();

            let run_one = |f: &SickFixture, call_port: bool| -> (bool, Vec<String>) {
                {
                    let mut g = reset_fake();
                    g.set_queued_result = queued_ok;
                }
                let res = if call_port { f.goal().init() } else { live_support::real_init(f.goal().0) };
                let calls: Vec<String> = take_calls()
                    .into_iter()
                    .map(|c| c.replace(&format!("{:#x}", f.guest()), "<guest>"))
                    .collect();
                (res, calls)
            };

            let (r_real, c_real) = run_one(&f_real, false);
            let (r_port, c_port) = run_one(&f_port, true);
            if r_real != r_port || c_real != c_port {
                failures.push(format!("init/{label}: ret=({r_real},{r_port}) calls=({c_real:?},{c_port:?})"));
            }
        }
    }

    // 3. checkDone() across matching, non-matching, longer prefix, and empty behavior-set names.
    for (label, bs_name) in [
        ("matching", b"bSick".as_slice()),
        ("other", b"bWalk".as_slice()),
        ("longer_prefix", b"bSick2".as_slice()),
        ("empty", b"".as_slice()),
    ] {
        let mut f_real = SickFixture::new();
        let mut f_port = SickFixture::new();
        if !bs_name.is_empty() {
            f_real.set_bs_name(bs_name);
            f_port.set_bs_name(bs_name);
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

    // 4. complete().
    {
        let f_real = SickFixture::new();
        let f_port = SickFixture::new();
        save_to_memory(f_real.guest() + crate::ztguest::guest_offsets::STAND_DOWN, 0u8);
        save_to_memory(f_port.guest() + crate::ztguest::guest_offsets::STAND_DOWN, 0u8);

        drop(reset_fake());
        live_support::real_complete(f_real.goal().0);
        let c_real = take_calls();
        let flag_real = get_from_memory::<u8>(f_real.guest() + crate::ztguest::guest_offsets::STAND_DOWN);

        drop(reset_fake());
        f_port.goal().complete();
        let c_port = take_calls();
        let flag_port = get_from_memory::<u8>(f_port.guest() + crate::ztguest::guest_offsets::STAND_DOWN);

        if c_real != c_port || flag_real != flag_port || flag_port != 1 {
            failures.push(format!("complete: flag=({flag_real},{flag_port}) calls=({c_real:?},{c_port:?})"));
        }
    }

    finish_test("ZTGOALSICK_LIVE", failures, failure_log)
}
