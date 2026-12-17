//! Live reimplementation-comparison tests for `ztgoalotherfood.rs` (`ZTGoalOtherFood`).

use crate::reimplementation_tests::vanilla_sizes as vanilla;
use std::sync::Mutex;

use openzt_detour::generated::standalone::OPERATOR_NEW;

use crate::{
    bfgoal::BFGOAL_VTABLE_RVA,
    globals::get_module_base,
    reimplementation_tests::harness::finish_test,
    util::{get_from_memory, save_to_memory},
    ztgoalotherfood::{
        goal_offsets, live_support, OtherFoodGoal, OTHER_FOOD_GOAL_SIZE, OTHER_FOOD_GOAL_TYPE, OTHER_FOOD_VTABLE_RVA,
    },
};

const RVA_TAG_ZTANIMAL: u32 = 0x0023_8690;

const TYPE_VTABLE_SLOTS: usize = 0x24 / 4;
const ANIMAL_VTABLE_SLOTS: usize = 0x260 / 4;

const ENTITY_TYPE_128: u32 = 0x128;
const ANIMAL_FOOD_TARGET_22C: u32 = 0x22c;
const ANIMAL_DEFENSE_FLAG_24C: u32 = 0x24c;
const ANIMAL_PREATTACK_FLAG_3A4: u32 = 0x3a4;

struct FakeState {
    calls: Vec<String>,
    cast_pairs: Vec<(u32, u32)>,
}

static FAKE: Mutex<FakeState> = Mutex::new(FakeState {
    calls: Vec::new(),
    cast_pairs: Vec::new(),
});

fn reset_fake() -> std::sync::MutexGuard<'static, FakeState> {
    let mut g = FAKE.lock().unwrap();
    g.calls.clear();
    g.cast_pairs.clear();
    g
}

fn take_calls() -> Vec<String> {
    std::mem::take(&mut FAKE.lock().unwrap().calls)
}

unsafe extern "thiscall" fn stub_type_is_cast_class(this: u32, tag: u32) -> u32 {
    let g = FAKE.lock().unwrap();
    u32::from(g.cast_pairs.contains(&(this, tag)))
}

unsafe extern "thiscall" fn stub_animal_reset_258(_this: u32) {
    FAKE.lock().unwrap().calls.push("resetOtherFood258".to_string());
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn goal_words(addr: u32) -> Vec<u32> {
    (0..OTHER_FOOD_GOAL_SIZE / 4).map(|i| get_from_memory::<u32>(addr + i * 4)).collect()
}

struct AnimalFixture {
    type_vtable: Box<[u32; TYPE_VTABLE_SLOTS]>,
    animal_vtable: Box<[u32; ANIMAL_VTABLE_SLOTS]>,
    entity_type: Box<[u32; vanilla::ZT_ANIMAL_TYPE / 4]>,
    animal: Box<[u32; vanilla::ZT_ANIMAL / 4]>,
    goal: Box<[u32; OTHER_FOOD_GOAL_SIZE as usize / 4]>,
}

impl AnimalFixture {
    fn new() -> Self {
        let mut type_vtable = Box::new([0u32; TYPE_VTABLE_SLOTS]);
        type_vtable[0x1c / 4] = stub_type_is_cast_class as *const () as u32;

        let mut animal_vtable = Box::new([0u32; ANIMAL_VTABLE_SLOTS]);
        animal_vtable[0x258 / 4] = stub_animal_reset_258 as *const () as u32;

        let mut entity_type = Box::new([0u32; vanilla::ZT_ANIMAL_TYPE / 4]);
        entity_type[0] = type_vtable.as_ptr() as u32;

        let mut animal = Box::new([0u32; vanilla::ZT_ANIMAL / 4]);
        animal[0] = animal_vtable.as_ptr() as u32;
        let a_addr = animal.as_mut_ptr() as u32;
        save_to_memory(a_addr + ENTITY_TYPE_128, entity_type.as_ptr() as u32);

        let mut goal = Box::new([0u32; OTHER_FOOD_GOAL_SIZE as usize / 4]);
        let g_addr = goal.as_mut_ptr() as u32;
        save_to_memory(g_addr + goal_offsets::UNIT, a_addr);
        save_to_memory(g_addr + goal_offsets::COG_GOAL, a_addr + 0x15c);
        save_to_memory(g_addr + goal_offsets::ANIMAL, a_addr);

        Self {
            type_vtable,
            animal_vtable,
            entity_type,
            animal,
            goal,
        }
    }

    fn goal_addr(&self) -> u32 {
        self.goal.as_ptr() as u32
    }

    fn animal_addr(&self) -> u32 {
        self.animal.as_ptr() as u32
    }

    fn type_addr(&self) -> u32 {
        self.entity_type.as_ptr() as u32
    }
}

pub fn run_ztgoalotherfood_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let status = live_support::detour_status();
    if status.len() != 4 {
        failures.push(format!("expected 4 detours, got {}", status.len()));
    }
    for (name, enabled) in status {
        if !enabled {
            failures.push(format!("detour not enabled: {name}"));
        }
    }
    finish_test("ZTGOALOTHERFOOD_DETOURS_ENABLED", failures, failure_log)
}

pub fn run_ztgoalotherfood_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let mut failures = Vec::new();
    let animal_tag = base() + RVA_TAG_ZTANIMAL;
    let bfgoal_vtable = base() + BFGOAL_VTABLE_RVA;

    // 1) Lifecycle: construct / getType / destruct (flags 0 and 1)
    for (case, use_unit, matches_tag) in [("matching", true, true), ("mismatch", true, false), ("null", false, false)] {
        let fx = AnimalFixture::new();
        {
            let mut g = reset_fake();
            if matches_tag {
                g.cast_pairs.push((fx.type_addr(), animal_tag));
            }
        }
        let unit_arg = if use_unit { fx.animal_addr() } else { 0 };
        let mut real_buf = Box::new([0xaa55_aa55u32; OTHER_FOOD_GOAL_SIZE as usize / 4]);
        let mut port_buf = Box::new([0xaa55_aa55u32; OTHER_FOOD_GOAL_SIZE as usize / 4]);
        let r_addr = real_buf.as_mut_ptr() as u32;
        let p_addr = port_buf.as_mut_ptr() as u32;

        let r_ret = live_support::real_construct(r_addr, unit_arg, OTHER_FOOD_GOAL_TYPE);
        let p_ret = OtherFoodGoal::construct(p_addr, unit_arg, OTHER_FOOD_GOAL_TYPE);
        let r_ty = live_support::real_get_type(r_addr);
        let p_ty = OtherFoodGoal(p_addr).get_type();
        if goal_words(r_addr) != goal_words(p_addr)
            || get_from_memory::<u32>(p_addr) != base() + OTHER_FOOD_VTABLE_RVA
        {
            failures.push(format!("ctor::{case} bytes mismatch"));
        }
        let r_d0 = live_support::real_destruct(r_addr, 0);
        let p_d0 = OtherFoodGoal::destruct(p_addr, 0);
        if r_ret != r_addr
            || p_ret != p_addr
            || r_ty != p_ty
            || p_ty != OTHER_FOOD_GOAL_TYPE
            || r_d0 != r_addr
            || p_d0 != p_addr
            || get_from_memory::<u32>(r_addr) != bfgoal_vtable
            || get_from_memory::<u32>(p_addr) != bfgoal_vtable
        {
            failures.push(format!("lifecycle::{case} mismatch"));
        }
    }
    {
        let r_mem = unsafe { OPERATOR_NEW.original()(OTHER_FOOD_GOAL_SIZE) } as u32;
        let p_mem = unsafe { OPERATOR_NEW.original()(OTHER_FOOD_GOAL_SIZE) } as u32;
        drop(reset_fake());
        live_support::real_construct(r_mem, 0, OTHER_FOOD_GOAL_TYPE);
        OtherFoodGoal::construct(p_mem, 0, OTHER_FOOD_GOAL_TYPE);
        if live_support::real_destruct(r_mem, 1) != r_mem || OtherFoodGoal::destruct(p_mem, 1) != p_mem {
            failures.push("dtor(1) return mismatch".to_string());
        }
    }

    // 2) init: clears +0x24c, +0x3a4, calls vtable[+0x258], clears +0x22c, returns true
    {
        let r = AnimalFixture::new();
        let p = AnimalFixture::new();
        for addr in [r.animal_addr(), p.animal_addr()] {
            save_to_memory(addr + ANIMAL_DEFENSE_FLAG_24C, 1u8);
            save_to_memory(addr + ANIMAL_PREATTACK_FLAG_3A4, 1u8);
            save_to_memory(addr + ANIMAL_FOOD_TARGET_22C, 0x1234_5678u32);
        }

        drop(reset_fake());
        let r_ok = live_support::real_init(r.goal_addr());
        let r_calls = take_calls();

        drop(reset_fake());
        let p_ok = OtherFoodGoal(p.goal_addr()).init();
        let p_calls = take_calls();

        let r_state = (
            get_from_memory::<u8>(r.animal_addr() + ANIMAL_DEFENSE_FLAG_24C),
            get_from_memory::<u8>(r.animal_addr() + ANIMAL_PREATTACK_FLAG_3A4),
            get_from_memory::<u32>(r.animal_addr() + ANIMAL_FOOD_TARGET_22C),
        );
        let p_state = (
            get_from_memory::<u8>(p.animal_addr() + ANIMAL_DEFENSE_FLAG_24C),
            get_from_memory::<u8>(p.animal_addr() + ANIMAL_PREATTACK_FLAG_3A4),
            get_from_memory::<u32>(p.animal_addr() + ANIMAL_FOOD_TARGET_22C),
        );
        if !r_ok || !p_ok || r_calls != p_calls || r_state != p_state || p_state != (0, 0, 0) {
            failures.push(format!(
                "init mismatch: ok {r_ok} vs {p_ok}, state {r_state:?} vs {p_state:?}, calls {r_calls:?} vs {p_calls:?}"
            ));
        }
    }

    finish_test("ZTGOALOTHERFOOD_LIVE", failures, failure_log)
}
