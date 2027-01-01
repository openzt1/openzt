//! `ZTMaint`: the maintenance worker entity, a `ZTStaff` subclass (`ZTUnit` -> `BFUnit` -> `BFEntity`), plus the
//! small `ZTMaintTaskPool` helpers that share its task nodes.
//!
//! Vanilla-layout-compatible (style 1): maintenance workers are heap entities that un-ported `ZTStaff`/`ZTUnit`/
//! `BFEntity` code, the goal classes and `ZTMaintTaskPool` read by raw offset, so the object stays vanilla memory
//! and this module reads and writes it in place. A worker is `0x2c4` bytes: the `ZTStaff` prefix (`0x000`-`0x293`)
//! followed by the fields below. Nothing here owns an allocation. Task nodes (`0x10` bytes) and the pool's list
//! nodes come from vanilla's allocator (`ZTMaintTaskPool::listen`); this module frees them only through the same
//! paths vanilla uses (`operator_delete` for a task, the 12-byte small-block freelist for a list node).
//!
//! The destructors stay vanilla: they free the task-availability bit vector through the small-block freelist.
//!
//! `doConditionals` and `getTerrainCost` are `ZTStaff`'s. `getRandomAssignedHabitat` (`0x4a95c9`,
//! `XOR EAX,EAX; RET`, 3 bytes, referenced only by the vtable) is too short for a detour and stays vanilla; only vtable
//! dispatch reaches it.

use crate::game_rand::rand;
use std::ffi::c_void;
use windows::Win32::System::SystemInformation::GetTickCount;

use openzt_detour::generated::{
    bfcoggoal::SET_ID as COG_GOAL_SET_ID,
    bfentity::{GET_TILE as BFENTITY_GET_TILE, UPDATE as BFENTITY_UPDATE},
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    ztfence::IS_WORTH_FIXING as ZTFENCE_IS_WORTH_FIXING,
    ztguest::F_ROUTINE,
    zthabitat::GET_NUM_ANIMALS_0 as ZTHABITAT_GET_NUM_ANIMALS,
    ztmaint::{
        CONSTRUCTOR, DESTRUCTOR, DESTRUCTOR_BODY_0X50200F, DO_CONDITIONALS, FIND_CLOSEST_ENTITY, FIND_FENCE_TO_FIX_ON_TILE, FINISH_TASK, GET_FENCE_LIST, GET_GOAL_TEXT, INIT_STATUS_VARS,
        IS_MATCHING_ENTITY_IN_WORLD, IS_TARGETED, IS_TASK_AVAILABLE, LOAD, REMOVE_FROM_MAP, SAVE, SET_NEW_TASK, TRASH_IN_TILE, UPDATE, UPDATE_FENCE_LIST, UPDATE_GOALS,
    },
    ztmainttaskpool::{CLEAR, GET_EVENTS, LISTEN},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfmap;
use crate::std_vectors;
use crate::{
    bfunit::BFUnit,
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, save_to_memory},
    vanilla_list, vanilla_pool, vanilla_rbtree, vanilla_string,
    ztkeeper::{call_slot_0, call_slot_1, call_slot_2, call_slot_3, read_field, unit_offsets, write_field},
    ztmegatilemgr::entity_type_matches,
    ztscenerysubtypes::FOOD_TAG_RVA,
    ztstaff::{construct_text, game_string, ZTStaff},
    ztworld::mgr::statics::{static_addr, GLOBAL_ZTHABITATMGR_RVA, GLOBAL_ZTWORLDMGR_RVA},
    ztworld::mgr::stores::object_lists,
};

/// `ZTMaint::getTerrainCost` (`0x00439c73`), which returns a cost that `generated.rs` omits.
pub(crate) use openzt_detour::generated::ztmaint::GET_TERRAIN_COST;

/// `ZTMaintType::createEntity` allocates this many bytes.
pub const MAINT_SIZE: u32 = 0x2c4;

/// Vtable address of `ZTMaint` (`0x0062ea54`) as an RVA from the `zoo.exe` base.
pub const MAINT_VTABLE_RVA: u32 = 0x0022_ea54;

/// Class tag (RVA) the entity type's `isCastClass` takes to test for a maintenance-worker type (`CAST_ZTMaint`).
pub const MAINT_TYPE_TAG_RVA: u32 = 0x0023_8780;

/// The vanilla layout of a `ZTMaint`.
#[repr(C)]
#[allow(dead_code)]
pub struct ZTMaintLayout {
    staff: crate::ztstaff::ZTStaffLayout,
    pub current_task_kind: u32,
    /// Written, never read.
    pub previous_task_kind: u32,
    /// Countdown `update` subtracts the frame time from.
    pub timer: i32,
    /// Zeroed by `initStatusVars`.
    pub unused_2a0: u32,
    /// Set when the current task cannot be done.
    pub task_failed: u8,
    _gap_2a5: [u8; 0x3],
    /// `vector<bool>` of available task kinds: begin word, begin bit, end word, end bit, end of storage.
    pub task_bits: [u32; 5],
    pub available_task_count: u16,
    _gap_2be: [u8; 0x2],
    pub current_task: u32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTMaintLayout>() == MAINT_SIZE as usize);
    assert!(std::mem::offset_of!(ZTMaintLayout, current_task_kind) == 0x294);
    assert!(std::mem::offset_of!(ZTMaintLayout, previous_task_kind) == 0x298);
    assert!(std::mem::offset_of!(ZTMaintLayout, timer) == 0x29c);
    assert!(std::mem::offset_of!(ZTMaintLayout, unused_2a0) == 0x2a0);
    assert!(std::mem::offset_of!(ZTMaintLayout, task_failed) == 0x2a4);
    assert!(std::mem::offset_of!(ZTMaintLayout, task_bits) == 0x2a8);
    assert!(std::mem::offset_of!(ZTMaintLayout, available_task_count) == 0x2bc);
    assert!(std::mem::offset_of!(ZTMaintLayout, current_task) == 0x2c0);
};

/// The current and previous task kinds, set to `2` by the constructor and saved. The current kind is read only to copy
/// it into the previous one, which nothing reads.
pub const CURRENT_TASK_KIND_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, current_task_kind) as u32;
pub const PREVIOUS_TASK_KIND_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, previous_task_kind) as u32;
/// Countdown the worker's `update` subtracts the frame time from; reloaded from the type's `+0x1fc`.
pub const TIMER_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, timer) as u32;
/// Unused: zeroed by `initStatusVars`; saved first.
pub const UNUSED_2A0_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, unused_2a0) as u32;
/// Set when the current task cannot be done; the constructor clears it.
pub const TASK_FAILED_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_failed) as u32;
/// `vector<bool>` of per-task-kind "available" bits: begin word pointer, begin bit offset, end word pointer, end bit
/// offset, end-of-storage pointer. The constructor sizes it to 4 bits.
pub const TASK_BITS_BEGIN_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_bits) as u32;
pub const TASK_BITS_BEGIN_BIT_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_bits) as u32 + 4;
pub const TASK_BITS_END_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_bits) as u32 + 8;
pub const TASK_BITS_END_BIT_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_bits) as u32 + 12;
pub const TASK_BITS_CAPACITY_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, task_bits) as u32 + 16;
/// `u16`: number of available task kinds, counted by the constructor; saved.
pub const AVAILABLE_TASK_COUNT_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, available_task_count) as u32;
/// The worker's current task node (see [`task_offsets`]); null when idle.
pub const CURRENT_TASK_OFFSET: u32 = std::mem::offset_of!(ZTMaintLayout, current_task) as u32;

/// Task kinds a worker carries an availability bit for.
const TASK_KIND_COUNT: u32 = 4;

/// Fields of a `0x10`-byte task node, allocated by `ZTMaintTaskPool::listen`.
pub mod task_offsets {
    pub const KIND: u32 = 0x0;
    pub const TARGET_ID: u32 = 0x4;
    /// The worker the task is assigned to; cleared when the worker lets go of the task.
    pub const WORKER: u32 = 0x8;
    pub const FLAG: u32 = 0xc;
}

/// `ZTMaintType`'s task-availability `vector<bool>`: begin word pointer, begin bit offset, end word pointer, end bit
/// offset.
mod type_offsets {
    pub const TASK_BITS_BEGIN: u32 = 0x200;
    pub const TASK_BITS_BEGIN_BIT: u32 = 0x204;
    pub const TASK_BITS_END: u32 = 0x208;
    pub const TASK_BITS_END_BIT: u32 = 0x20c;
    /// Initial value of the worker's countdown timer.
    pub const TIMER_RELOAD: u32 = 0x1fc;
    pub const BLOCK: u32 = 0x80;
    pub const BLOCK_GATE: u32 = 0x84;
}

/// Staff fields `update` and `ZTMaint::updateFenceList` treat as two `{begin, end}` pointer pairs.
mod staff_vectors {
    use crate::ztstaff::staff_offsets;

    pub const FIRST_BEGIN: u32 = staff_offsets::SKIP_ENTITIES_BEGIN;
    pub const FIRST_END: u32 = staff_offsets::SKIP_ENTITIES_END;
    pub const SECOND_BEGIN: u32 = staff_offsets::SKIP_TILES_BEGIN;
    pub const SECOND_END: u32 = staff_offsets::SKIP_TILES_END;
}

/// Vtable slots (byte offsets) dispatched through so subclass overrides are honoured.
mod slots {
    pub const GOAL_SET: u32 = 0x1d8;
    pub const GET_HABITAT_FROM_TILE: u32 = 0x248;
    pub const FIND_PREDATOR: u32 = 0x2fc;
    /// `BFCogGoal::valid` (cog goal vtable).
    pub const COG_VALID: u32 = 0x0;
    /// `ZTMaintTaskPool::getEvents` three-argument form (pool vtable).
    pub const POOL_GET_EVENTS: u32 = 0xc;
    /// The pool's one-argument `getEvents(out)` (pool vtable), which `listen` calls.
    pub const POOL_EVENTS_OUT: u32 = 0x8;
}

/// `goalSet` ids.
const GOAL_PREDATOR: u32 = 0x75;
const GOAL_NO_HABITAT: u32 = 0x01;
/// The goal `updateGoals` falls back to when the cog goal is invalid or its flag is set.
const GOAL_FALLBACK: u32 = 0x78;
/// Event kind the pool's `getEvents` asks for.
const EVENT_KIND_MAINT: u32 = 0x4d;

/// Globals, as RVAs from the `zoo.exe` base.
mod globals_rva {
    /// `GLOBAL_ZTWorldMgr`; the `BFMap` is embedded at `+0x8`.
    pub const WORLD_MGR: u32 = 0x0023_8040;
    /// Value is the sentinel node of the `ZTMaintTaskPool`'s list (the pool's `+0x4`).
    pub const TASK_LIST: u32 = 0x0023_8fa4;
    /// Value is the sentinel node of the world's entity list (node `+0x0` next, `+0x8` entity).
    pub const ENTITY_LIST: u32 = 0x0023_9474;
    /// `BFCogGoal::setID`'s trailing argument (`DAT_00639360`).
    pub const COG_GOAL_ARG: u32 = 0x0023_9360;
    /// `CAST_ZTFence`.
    pub const FENCE_TAG: u32 = 0x0023_8660;
    /// `CAST_ZTBuilding`.
    pub const BUILDING_TAG: u32 = 0x0023_8680;
    /// Value is the head node of the `map<int, ZTMaint*>` of fences queued for repair.
    pub const FENCE_QUEUE: u32 = 0x0024_1870;
    /// One-time static init guard (bit 0) for `ZTMaint::updateFenceList`'s next-refresh timestamp.
    pub const FENCE_LIST_INIT_GUARD: u32 = 0x0024_1818;
    /// Next `GetTickCount()` deadline (`_DAT_00641820`) for `ZTMaint::updateFenceList`.
    pub const FENCE_LIST_NEXT_TICK: u32 = 0x0024_1820;
}

/// Edge slots of a tile: the fence entities on its four edges at `+0x14 + (direction / 2) * 4`.
const TILE_EDGE_SLOTS_OFFSET: u32 = 0x14;
/// Tile coordinates (`BFTile +0x34` / `+0x38`), used to index `ZTHabitatMgr`'s tile grid.
const TILE_X_OFFSET: u32 = 0x34;
const TILE_Y_OFFSET: u32 = 0x38;
/// `BFWorldMgr` entity vector `{begin, end}` at `+0x80` / `+0x84`.
const WORLD_ENTITIES_BEGIN_OFFSET: u32 = 0x80;
const WORLD_ENTITIES_END_OFFSET: u32 = 0x84;
/// `ZTHabitat::isWorldHabitat` byte at `+0x2c`.
const HABITAT_IS_WORLD_OFFSET: u32 = 0x2c;
/// `ZTHabitatMgr` 2D habitat tile grid vector base pointer at `+0x28` (`col[x]` stride `0xc`, `cell[y]` stride `0x28`).
const HABITAT_MGR_GRID_OFFSET: u32 = 0x28;
/// Object-list name (`s_objectsotherpoo_0063949c`) that triggers the extra `ZTFood` scan in `isMatchingEntityInWorld`
/// and `findClosestEntity`. Confirmed from `zoo.exe` VA `0x0063949c`: `"objectsotherpoo\0"`.
const POO_OBJECT_LIST_NAME: &[u8] = b"objectsotherpoo";
/// `BFEntity` world position coordinates (`+0x114` / `+0x118`) and rotation (`+0x12c`).
const ENTITY_POS_X_OFFSET: u32 = crate::bfentity::POSITION;
const ENTITY_POS_Y_OFFSET: u32 = 0x118;
const ENTITY_ROTATION_OFFSET: u32 = crate::bfentity::ROTATION;
/// Initial running minimum squared distance in `ZTMaint::findClosestEntity` (`3200^2`).
const FIND_CLOSEST_INITIAL_DIST_SQ: i32 = 0x9c_4000;
/// Distance slack added to the minimum distance in Pass 3 of `ZTMaint::findClosestEntity` (`DAT_00636180` = `640.0`).
const FIND_CLOSEST_DIST_SLACK: f64 = 640.0;
/// Save versions that change what `load` reads.
mod save_version {
    pub const FIELD_0X2A0_AFTER: u32 = 0x22;
    pub const TASK_STATE_AFTER: u32 = 0x5b;
}

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

/// Computes `sqrt(dist_sq) + slack` on the x87 FPU stack (`FILD` -> `FSQRT` -> `FADD` -> `FSTP`),
/// matching vanilla's rounding at whatever precision the FPU control word selects (single precision in-game).
fn x87_sqrt_plus(dist_sq: i32, slack: f64) -> f64 {
    let mut out = 0.0f64;
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{dist_sq}]",
            "fsqrt",
            "fadd qword ptr [{slack}]",
            "fstp qword ptr [{out}]",
            dist_sq = in(reg) &dist_sq,
            slack = in(reg) &slack,
            out = in(reg) &mut out,
            out("st(0)") _, out("st(1)") _,
            options(nostack),
        );
    }
    out
}

/// Computes `sqrt(dist_sq) < threshold` on the x87 FPU stack (`FILD` -> `FSQRT` -> `FCOMP` -> `FNSTSW AX`),
/// testing the x87 C0 flag (`AH & 1`, i.e. `AX & 0x0100`) exactly as vanilla's `findClosestEntity` does.
fn x87_sqrt_lt(dist_sq: i32, threshold: f64) -> bool {
    let status: u16;
    unsafe {
        std::arch::asm!(
            "fild dword ptr [{dist_sq}]",
            "fsqrt",
            "fcomp qword ptr [{threshold}]",
            "fnstsw ax",
            dist_sq = in(reg) &dist_sq,
            threshold = in(reg) &threshold,
            out("ax") status,
            out("st(0)") _, out("st(1)") _,
            options(nostack),
        );
    }
    (status & 0x0100) != 0
}

/// A `vector<bool>` in vanilla memory, as the four words `{begin word pointer, begin bit offset, end word pointer,
/// end bit offset}` stored at `address`.
#[derive(Clone, Copy)]
struct BitVec {
    begin: u32,
    begin_bit: u32,
    end: u32,
    end_bit: u32,
}

impl BitVec {
    fn read(begin: u32, begin_bit: u32, end: u32, end_bit: u32) -> Self {
        BitVec { begin: get_from_memory(begin), begin_bit: get_from_memory(begin_bit), end: get_from_memory(end), end_bit: get_from_memory(end_bit) }
    }

    /// Number of bits, as vanilla computes it: whole words between the pointers times 32, minus the begin offset,
    /// plus the end offset.
    fn len(self) -> u32 {
        (((self.end.wrapping_sub(self.begin) as i32) >> 2) << 5).wrapping_sub(self.begin_bit as i32).wrapping_add(self.end_bit as i32) as u32
    }

    /// The word address and mask of bit `index`.
    fn locate(self, index: u32) -> (u32, u32) {
        let position = (self.begin_bit as i32).wrapping_add(index as i32);
        let word = self.begin.wrapping_add(((position >> 5) as u32).wrapping_mul(4));
        (word, 1u32 << (position & 31))
    }

    fn get(self, index: u32) -> bool {
        let (word, mask) = self.locate(index);
        get_from_memory::<u32>(word) & mask != 0
    }

    fn set(self, index: u32, value: bool) {
        let (word, mask) = self.locate(index);
        let current: u32 = get_from_memory(word);
        save_to_memory(word, if value { current | mask } else { current & !mask });
    }
}

/// A maintenance worker in vanilla memory. All reads and writes are volatile through the raw address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZTMaint(pub u32);

#[allow(dead_code)]
impl ZTMaint {
    /// `ZTMaint::ZTMaint` (`0x004c5ecf`): `ZTStaff`'s constructor over `staff_type`, the own fields and vtable, no
    /// target tile, then a bit per task kind, set for each kind the type allows. Returns `this`.
    pub fn construct(self, staff_type: u32) -> u32 {
        ZTStaff(self.0).construct(staff_type);
        save_to_memory(self.0 + CURRENT_TASK_KIND_OFFSET, 2u32);
        save_to_memory(self.0 + PREVIOUS_TASK_KIND_OFFSET, 2u32);
        save_to_memory(self.0 + TASK_FAILED_OFFSET, 0u8);
        for offset in (TASK_BITS_BEGIN_OFFSET..=TASK_BITS_CAPACITY_OFFSET).step_by(4) {
            save_to_memory(self.0 + offset, 0u32);
        }
        self.set_current_task(0);
        save_to_memory(self.0, base() + MAINT_VTABLE_RVA);
        ZTStaff(self.0).set_target_tile(0, true);
        std_vectors::bool_resize(self.0 + TASK_BITS_BEGIN_OFFSET, TASK_KIND_COUNT, false);
        save_to_memory(self.0 + AVAILABLE_TASK_COUNT_OFFSET, 0u16);
        for kind in 0..TASK_KIND_COUNT {
            let available = self.is_task_available(kind);
            self.set_task_bit(kind, available);
            if available {
                save_to_memory(self.0 + AVAILABLE_TASK_COUNT_OFFSET, self.available_task_count().wrapping_add(1));
            }
        }
        self.0
    }

    /// `ZTMaint::getGoalText` (`0x004725ea`): by the cog goal's state (`+0x174`), else by the no-habitat goal.
    pub fn get_goal_text(self, out: u32) -> u32 {
        let goal: u32 = get_from_memory(self.0 + unit_offsets::GOAL_ID);
        let state: u32 = get_from_memory(self.0 + unit_offsets::SUB_GOAL_ID);
        let id = match (state, goal) {
            (7..=0xc, _) => Some(0x2904 + state - 7),
            (0x10 | 0x11, _) => Some(0x290d + state - 0x10),
            (0x1a | 0x1b, _) => Some(0x2913 + state - 0x1a),
            (_, GOAL_NO_HABITAT) => Some(0x290a),
            _ => None,
        };
        construct_text(out, &id.map(game_string).unwrap_or_default())
    }

    /// `ZTMaint::~ZTMaint` (`0x0050200f`, non-deleting): restores the `ZTMaint` vtable, frees the task-kind
    /// `vector<bool>`'s words, then runs the `ZTStaff` destructor. Returns what that returns.
    pub fn destruct(self) -> *const u32 {
        save_to_memory(self.0, base() + MAINT_VTABLE_RVA);
        let begin: u32 = get_from_memory(self.0 + TASK_BITS_BEGIN_OFFSET);
        let words = (get_from_memory::<u32>(self.0 + TASK_BITS_CAPACITY_OFFSET).wrapping_sub(begin) as i32) >> 2;
        vanilla_pool::free(begin, (words as u32).wrapping_mul(4));
        ZTStaff(self.0).destruct()
    }

    pub fn timer(self) -> i32 {
        get_from_memory(self.0 + TIMER_OFFSET)
    }

    pub fn set_timer(self, value: i32) {
        save_to_memory(self.0 + TIMER_OFFSET, value);
    }

    pub fn current_task(self) -> u32 {
        get_from_memory(self.0 + CURRENT_TASK_OFFSET)
    }

    pub fn set_current_task(self, task: u32) {
        save_to_memory(self.0 + CURRENT_TASK_OFFSET, task);
    }

    pub fn available_task_count(self) -> u16 {
        get_from_memory(self.0 + AVAILABLE_TASK_COUNT_OFFSET)
    }

    fn task_bits(self) -> BitVec {
        BitVec::read(
            self.0 + TASK_BITS_BEGIN_OFFSET,
            self.0 + TASK_BITS_BEGIN_BIT_OFFSET,
            self.0 + TASK_BITS_END_OFFSET,
            self.0 + TASK_BITS_END_BIT_OFFSET,
        )
    }

    /// Number of task-availability bits the worker carries (4 after construction).
    pub fn task_bit_count(self) -> u32 {
        self.task_bits().len()
    }

    pub fn task_bit(self, index: u32) -> bool {
        self.task_bits().get(index)
    }

    pub fn set_task_bit(self, index: u32, value: bool) {
        self.task_bits().set(index, value);
    }

    /// `ZTMaint::fRoutine` and `ZTGuest::fRoutine` (one folded body, `0x0042201e`): report whether the unit is
    /// stopped, then let `BFUnit::idle` run. Always `true`.
    pub fn f_routine(this: u32, done: *const bool) -> bool {
        let stopped: u8 = get_from_memory(this + unit_offsets::STOPPED);
        save_to_memory(done as u32, stopped);
        BFUnit(this).idle();
        true
    }

    /// `ZTMaint::update` (`0x00439c06`): counts the timer down by `elapsed`; once it reaches zero the two staff
    /// pointer pairs at `+0x270` and `+0x27c` are emptied (end set to begin) and the timer reloads from the type.
    /// Then `BFEntity::update`.
    pub fn update(self, elapsed: u32) {
        let remaining = self.timer().wrapping_sub(elapsed as i32);
        self.set_timer(remaining);
        if remaining < 1 {
            save_to_memory(self.0 + staff_vectors::FIRST_END, get_from_memory::<u32>(self.0 + staff_vectors::FIRST_BEGIN));
            save_to_memory(self.0 + staff_vectors::SECOND_END, get_from_memory::<u32>(self.0 + staff_vectors::SECOND_BEGIN));
            let entity_type: u32 = get_from_memory(self.0 + unit_offsets::ENTITY_TYPE);
            if entity_type != 0 {
                self.set_timer(get_from_memory(entity_type + type_offsets::TIMER_RELOAD));
            }
        }
        // `BFEntity::update`; nothing detours it, so `.hooked()` runs the real body.
        unsafe { BFENTITY_UPDATE.hooked()(self.0 as *const u32, elapsed) };
    }

    fn finish_update_goals(self) {
        crate::ztunit::ZTUnit(self.0).update_goals();
    }

    /// `ZTMaint::updateGoals` (`0x00439c33`), from the `.asm`: a pending predator check (`+0x24c`) off the predator
    /// goal looks for a predator, switching to goal `0x75` and recording it at `+0x22c` when found, clears the check
    /// and hands over to `ZTUnit::updateGoals`. Otherwise an invalid cog goal, or a set goal flag (`+0x1a8`), goes to
    /// goal `0x78` first. Every path ends in `ZTUnit::updateGoals`.
    pub fn update_goals(self) {
        let cog_goal = self.0 + unit_offsets::COG_GOAL;
        if get_from_memory::<u8>(self.0 + unit_offsets::PREDATOR_CHECK_PENDING) != 0 && get_from_memory::<u32>(cog_goal + 0x14) != GOAL_PREDATOR {
            let predator = crate::ztkeeper::call_slot_1(self.0, slots::FIND_PREDATOR, 0);
            if predator != 0 {
                call_slot_2(self.0, slots::GOAL_SET, GOAL_PREDATOR, 3);
                let arg = (base() + globals_rva::COG_GOAL_ARG) as *const u32;
                unsafe { COG_GOAL_SET_ID.hooked()(cog_goal as *const u32, predator as i32, arg) };
                save_to_memory(self.0 + unit_offsets::PREDATOR, predator);
            }
            save_to_memory(self.0 + unit_offsets::PREDATOR_CHECK_PENDING, 0u8);
            return self.finish_update_goals();
        }
        let cog_valid = call_slot_0(cog_goal, slots::COG_VALID) & 0xff != 0;
        if !cog_valid || get_from_memory::<u8>(self.0 + unit_offsets::COG_GOAL_FLAG) != 0 {
            call_slot_2(self.0, slots::GOAL_SET, GOAL_FALLBACK, 4);
        }
        self.finish_update_goals();
    }

    /// `ZTMaint::initStatusVars` (`0x004c6056`): the `ZTStaff` reset; then, when the unit has a type, `+0x2a0` is
    /// cleared, `+0x64` links to the unit itself, `+0x68` to the type's `+0x80` block (null when the type's `+0x84`
    /// is clear), and the timer reloads from the type.
    pub fn init_status_vars(self) {
        ZTStaff(self.0).init_status_vars();
        let entity_type: u32 = get_from_memory(self.0 + unit_offsets::ENTITY_TYPE);
        if entity_type == 0 {
            return;
        }
        save_to_memory(self.0 + UNUSED_2A0_OFFSET, 0u32);
        save_to_memory(self.0 + unit_offsets::SELF_POINTER, self.0);
        let block = if get_from_memory::<u32>(entity_type + type_offsets::BLOCK_GATE) == 0 { 0 } else { entity_type + type_offsets::BLOCK };
        save_to_memory(self.0 + unit_offsets::TYPE_BLOCK_POINTER, block);
        self.set_timer(get_from_memory(entity_type + type_offsets::TIMER_RELOAD));
    }

    /// `ZTMaint::isTaskAvailable` (`0x004a9742`): whether the worker's type allows task kind `index`. A missing type
    /// or an index past the type's bit vector is `false`.
    pub fn is_task_available(self, index: u32) -> bool {
        let entity_type: u32 = get_from_memory(self.0 + unit_offsets::ENTITY_TYPE);
        if entity_type == 0 {
            return false;
        }
        let bits = BitVec::read(
            entity_type + type_offsets::TASK_BITS_BEGIN,
            entity_type + type_offsets::TASK_BITS_BEGIN_BIT,
            entity_type + type_offsets::TASK_BITS_END,
            entity_type + type_offsets::TASK_BITS_END_BIT,
        );
        index < bits.len() && bits.get(index)
    }

    /// `ZTMaint::setNewTask` (`0x004a97c0`): replaces the worker's current task. With no current task the new one is
    /// stored. Otherwise every pool list node that holds the old task is unlinked and pushed on vanilla's 12-byte
    /// freelist, the old task is freed with `operator_delete`, and the new one is stored.
    pub fn set_new_task(self, task: u32) {
        let old = self.current_task();
        if old == 0 {
            return self.set_current_task(task);
        }
        let sentinel: u32 = get_from_memory(base() + globals_rva::TASK_LIST);
        vanilla_list::remove_matching(sentinel, old);
        unsafe { OPERATOR_DELETE.original()(old) };
        self.set_current_task(task);
    }

    /// `ZTMaint::finishTask` (`0x004a97e5`): `setNewTask(0)`.
    pub fn finish_task(self) {
        self.set_new_task(0);
    }

    /// `ZTMaint::isTargeted` (`0x004a2768`): whether another maintenance worker in the world is already heading for
    /// `tile` (its `+0x234` target tile).
    pub fn is_targeted(self, tile: u32) -> bool {
        let sentinel: u32 = get_from_memory(base() + globals_rva::ENTITY_LIST);
        let mut node: u32 = get_from_memory(sentinel);
        while node != sentinel {
            let entity: u32 = get_from_memory(node + 8);
            if entity != 0
                && unsafe { entity_type_matches(entity, MAINT_TYPE_TAG_RVA) }
                && entity != self.0
                && get_from_memory::<u32>(entity + unit_offsets::TARGET_TILE) == tile
            {
                return true;
            }
            node = get_from_memory(node);
        }
        false
    }

    /// Pass 1 of `isMatchingEntityInWorld` (`0x004a2408`) and `findClosestEntity` (`0x0060c2ca`): copies the named
    /// object list from [`object_lists`], and when `name == "objectsotherpoo"`, also scans
    /// `GLOBAL_ZTWorldMgr`'s entity vector (`+0x80..+0x84`) for untargeted `ZTFood` entities on in-zoo tiles whose
    /// habitat is a world habitat or has no animals, and (when `habitat_filter != 0`) matches `habitat_filter`.
    fn gather_object_list_candidates(self, name: *const u8, habitat_filter: u32) -> Vec<u32> {
        let world_mgr: u32 = get_from_memory(static_addr(GLOBAL_ZTWORLDMGR_RVA));
        let name_bytes = vanilla_string::object_bytes(name as u32);
        let mut candidates: Vec<u32> = object_lists::get(&name_bytes).unwrap_or_default();

        if name_bytes == POO_OBJECT_LIST_NAME {
            let mut slot: u32 = get_from_memory(world_mgr + WORLD_ENTITIES_BEGIN_OFFSET);
            while slot != get_from_memory::<u32>(world_mgr + WORLD_ENTITIES_END_OFFSET) {
                let entity: u32 = get_from_memory(slot);
                slot += 4;
                if entity == 0 || !unsafe { entity_type_matches(entity, FOOD_TAG_RVA) } {
                    continue;
                }
                let tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
                if tile == 0 {
                    continue;
                }
                if !crate::bftile::is_in_zoo(tile, true) {
                    continue;
                }
                let habitat = call_slot_1(self.0, slots::GET_HABITAT_FROM_TILE, tile);
                if habitat == 0 {
                    continue;
                }
                let is_world_habitat = get_from_memory::<u8>(habitat + HABITAT_IS_WORLD_OFFSET) != 0;
                if !is_world_habitat && unsafe { ZTHABITAT_GET_NUM_ANIMALS.hooked()(habitat as *const u32, false) } > 0 {
                    continue;
                }
                if low_byte_bool(unsafe { IS_TARGETED.hooked()(self.0 as *const i32, tile as i32) }) {
                    continue;
                }
                if habitat_filter != 0 && habitat != habitat_filter {
                    continue;
                }
                candidates.push(entity);
            }
        }

        candidates
    }

    /// Passes 1 and 2 of `ZTMaint::findClosestEntity` (`0x0060c2ca`): gathers initial candidates via
    /// [`Self::gather_object_list_candidates`], then keeps in-zoo, untargeted entities whose squared distance to
    /// `pos` is strictly below the running minimum (starting at `0x9c4000`, 3200^2), applying the `in_exhibit` and
    /// `habitat` filters exactly as the `.asm` does (dispatched through vtable slot `+0x248`, `getHabitatFromTile`).
    /// Returns `(candidates, min_dist_sq)`.
    fn gather_candidates(self, pos: *const i32, name: *const u8, in_exhibit: bool, habitat: u32) -> (Vec<u32>, i32) {
        let initial = self.gather_object_list_candidates(name, habitat);
        let mut best_dist_sq: i32 = FIND_CLOSEST_INITIAL_DIST_SQ;
        let mut filtered: Vec<u32> = Vec::new();

        for entity in initial {
            if entity == 0 {
                continue;
            }
            let mut tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
            if tile == 0 {
                continue;
            }
            if !crate::bftile::is_in_zoo(tile, true) {
                continue;
            }
            let pos_x: i32 = get_from_memory(pos as u32);
            let pos_y: i32 = get_from_memory((pos as u32).wrapping_add(4));
            let ent_x: i32 = get_from_memory(entity + ENTITY_POS_X_OFFSET);
            let ent_y: i32 = get_from_memory(entity + ENTITY_POS_Y_OFFSET);
            let dx = pos_x.wrapping_sub(ent_x);
            let dy = pos_y.wrapping_sub(ent_y);
            let dist_sq = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
            if dist_sq >= best_dist_sq {
                continue;
            }
            let is_food = unsafe { entity_type_matches(entity, FOOD_TAG_RVA) };
            if in_exhibit {
                tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
                let ent_habitat = call_slot_1(self.0, slots::GET_HABITAT_FROM_TILE, tile);
                let is_world_habitat = ent_habitat != 0 && get_from_memory::<u8>(ent_habitat + HABITAT_IS_WORLD_OFFSET) != 0;
                if !is_world_habitat && !is_food {
                    continue;
                }
                if habitat != 0 && ent_habitat != habitat {
                    continue;
                }
            }
            if low_byte_bool(unsafe { IS_TARGETED.hooked()(self.0 as *const i32, tile as i32) }) {
                continue;
            }
            best_dist_sq = dist_sq;
            filtered.push(entity);
        }

        (filtered, best_dist_sq)
    }

    /// `ZTMaint::findClosestEntity` (`0x0060c2ca`): gathers candidates through passes 1 and 2 via
    /// [`Self::gather_candidates`], then in pass 3 keeps every candidate whose x87 square-root distance to `pos` is
    /// strictly below `sqrt(min_dist_sq) + 640.0` (`DAT_00636180`), and returns `final_candidates[rand() % count]`
    /// (drawing from `msvc_std::rand` only when the candidate set is non-empty). Returns `0` when no candidate passes.
    ///
    /// Vanilla holds all three intermediate lists in stack-local `PoolAlloc`-backed `std::vector<u32>`s that never
    /// escape this function and are freed before returning; Rust `Vec<u32>`s are used here instead.
    pub fn find_closest_entity(self, pos: *const i32, name: *const u8, in_exhibit: bool, habitat: u32) -> u32 {
        let (filtered, best_dist_sq) = self.gather_candidates(pos, name, in_exhibit, habitat);
        if filtered.is_empty() {
            return 0;
        }
        let threshold = x87_sqrt_plus(best_dist_sq, FIND_CLOSEST_DIST_SLACK);
        let mut final_candidates: Vec<u32> = Vec::with_capacity(filtered.len());
        for entity in filtered {
            let pos_x: i32 = get_from_memory(pos as u32);
            let pos_y: i32 = get_from_memory((pos as u32).wrapping_add(4));
            let ent_x: i32 = get_from_memory(entity + ENTITY_POS_X_OFFSET);
            let ent_y: i32 = get_from_memory(entity + ENTITY_POS_Y_OFFSET);
            let dx = pos_x.wrapping_sub(ent_x);
            let dy = pos_y.wrapping_sub(ent_y);
            let dist_sq = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
            if x87_sqrt_lt(dist_sq, threshold) {
                final_candidates.push(entity);
            }
        }
        if final_candidates.is_empty() {
            return 0;
        }
        let draw = rand() as i32;
        let idx = (draw % (final_candidates.len() as i32)) as usize;
        final_candidates[idx]
    }

    /// `ZTMaint::isMatchingEntityInWorld` (`0x004a2408`): checks whether any entity matching the named object list
    /// exists in the world, additionally scanning the world's entity vector for un-targeted `ZTFood` entities on
    /// in-zoo tiles in a world habitat or animal-free habitat when `name == "objectsotherpoo"`. When `param_2` is
    /// `false`, any candidate suffices; when `param_2` is `true`, at least one candidate must be a `ZTFood` entity
    /// or sit on a tile belonging to a world habitat (`+0x2c != 0`).
    ///
    /// Vanilla copies `getObjectListObjects(name)` into a stack-local `PoolAlloc`-backed `std::vector<u32>` and
    /// frees it before returning; because the vector never escapes this function, a Rust `Vec<u32>` is used here.
    pub fn is_matching_entity_in_world(self, name: *const u8, param_2: bool) -> bool {
        let candidates = self.gather_object_list_candidates(name, 0);

        if candidates.is_empty() {
            return false;
        }
        if !param_2 {
            return true;
        }

        let hab_mgr: u32 = get_from_memory(static_addr(GLOBAL_ZTHABITATMGR_RVA));
        for entity in candidates {
            let is_food = entity != 0 && unsafe { entity_type_matches(entity, FOOD_TAG_RVA) };
            if is_food {
                return true;
            }
            let tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
            if tile == 0 {
                continue;
            }
            let tile_x = get_from_memory::<i32>(tile + TILE_X_OFFSET);
            let tile_y = get_from_memory::<i32>(tile + TILE_Y_OFFSET);
            let grid_base = get_from_memory::<u32>(hab_mgr + HABITAT_MGR_GRID_OFFSET);
            let col_ptr = get_from_memory::<u32>(grid_base.wrapping_add((tile_x * 0xc) as u32));
            let habitat = get_from_memory::<u32>(col_ptr.wrapping_add((tile_y * 0x28) as u32));
            if habitat != 0 && get_from_memory::<u8>(habitat + HABITAT_IS_WORLD_OFFSET) != 0 {
                return true;
            }
        }
        false
    }

    /// `ZTMaint::removeFromMap` (`0x00502078`): a worker removed for good finishes its task; one only being moved
    /// detaches its task node from itself without freeing it. Then the `ZTStaff` removal.
    pub fn remove_from_map(self, param: bool) {
        if param {
            self.finish_task();
        } else {
            let task = self.current_task();
            if task != 0 {
                save_to_memory(task + task_offsets::WORKER, 0u32);
                self.set_current_task(0);
            }
        }
        ZTStaff(self.0).remove_from_map(param);
    }

    /// `ZTMaint::save` (`0x004794be`): `+0x2a0`, `+0x298`, `+0x294`, the 16-bit task count, the bit count, one byte
    /// per task bit, then the `ZTStaff` data. Every write and the `ZTStaff` save run even after a failure; the
    /// result is their conjunction.
    pub fn save(self, file: *const u32) -> bool {
        let mut ok = write_field(self.0 + UNUSED_2A0_OFFSET, 4, file);
        ok &= write_field(self.0 + PREVIOUS_TASK_KIND_OFFSET, 4, file);
        ok &= write_field(self.0 + CURRENT_TASK_KIND_OFFSET, 4, file);
        ok &= write_field(self.0 + AVAILABLE_TASK_COUNT_OFFSET, 2, file);
        let bits = self.task_bits();
        let count = bits.len();
        ok &= write_field(&count as *const u32 as u32, 4, file);
        for index in 0..count {
            let byte = bits.get(index) as u32;
            ok &= write_field(&byte as *const u32 as u32, 1, file);
        }
        let staff_ok = ZTStaff(self.0).save(file);
        staff_ok && ok
    }

    /// `ZTMaint::load` (`0x004c60bc`): mirrors `save`, gated by the save `version`. Above `0x22` `+0x2a0` is read;
    /// above `0x5b` the rest follows, and each stored task bit is applied while it is inside the worker's own bit
    /// vector (stored bits beyond it are still consumed from the stream, but only up to the vector's length, as
    /// vanilla stops there). Any failed read returns `false` without running `ZTStaff::load`.
    pub fn load(self, file: *const u32, version: u32) -> bool {
        let mut ok = true;
        if version > save_version::FIELD_0X2A0_AFTER {
            ok = read_field(self.0 + UNUSED_2A0_OFFSET, 4, file);
        }
        if version > save_version::TASK_STATE_AFTER {
            ok &= read_field(self.0 + PREVIOUS_TASK_KIND_OFFSET, 4, file);
            ok &= read_field(self.0 + CURRENT_TASK_KIND_OFFSET, 4, file);
            ok &= read_field(self.0 + AVAILABLE_TASK_COUNT_OFFSET, 2, file);
            let mut stored: u32 = 0;
            ok &= read_field(&mut stored as *mut u32 as u32, 4, file);
            if !ok {
                return false;
            }
            let bits = self.task_bits();
            let mut index = 0;
            while index < stored && index < bits.len() {
                let mut byte: u8 = 1;
                if !read_field(&mut byte as *mut u8 as u32, 1, file) {
                    return false;
                }
                bits.set(index, byte != 0);
                index += 1;
            }
        }
        if !ok {
            return false;
        }
        ZTStaff(self.0).load(file, version)
    }
}

/// `ZTBuilding`'s trash count.
const BUILDING_TRASH_OFFSET: u32 = crate::ztbuilding::building_offsets::TYPE_STATE;

/// `ZTMaint::trashInTile` (`0x0052d2b8`): the trash held by the buildings on `tile`'s four quarter cells.
///
/// `0` for a null tile, where vanilla faults.
pub fn trash_in_tile(tile: u32) -> i32 {
    if tile == 0 {
        return 0;
    }
    (0..4).fold(0i32, |total, quarter| {
        let entity: u32 = get_from_memory(tile + 4 + quarter * 4);
        if entity != 0 && unsafe { entity_type_matches(entity, globals_rva::BUILDING_TAG) } {
            total.wrapping_add(get_from_memory::<i32>(entity + BUILDING_TRASH_OFFSET))
        } else {
            total
        }
    })
}

/// A fence repair queue key as `(tile x, tile y, edge direction)`.
fn fence_queue_key(key: i32) -> (i32, i32, i32) {
    const SPAN: i32 = 0x25990;
    let column = key / SPAN;
    let row = ((key % SPAN) >> 4) & 0x7fff;
    let edge = key.wrapping_sub(column.wrapping_mul(0x2599).wrapping_add(row).wrapping_mul(16));
    (column / 64, row / 64, edge)
}

/// `ZTMaint::updateFenceList` (`0x005942af`): every 25 seconds (or immediately when `force` is true), clears
/// the global fence-repair queue (`DAT_00641870`), re-populates it with every in-zoo fence worth fixing, and
/// clears every maintenance worker's two cached vectors at `+0x270`/`+0x27c`.
///
/// Covers private tree24 helpers `0x00402561` (`_Erase`), `0x004533ac` (`clear_0x4533ac`), `0x00404b2d`
/// (`_Buynode`), and `0x005a188c` (`map<int_float>::insert_unique`).
pub fn update_fence_list(force: bool) {
    let base = base();
    let guard_addr = base + globals_rva::FENCE_LIST_INIT_GUARD;
    let next_tick_addr = base + globals_rva::FENCE_LIST_NEXT_TICK;
    let guard: u8 = get_from_memory(guard_addr);
    if guard & 1 == 0 {
        save_to_memory(guard_addr, guard | 1);
        save_to_memory(next_tick_addr, unsafe { GetTickCount() });
    }
    let now = unsafe { GetTickCount() };
    if !force && now < get_from_memory::<u32>(next_tick_addr) {
        return;
    }
    save_to_memory(next_tick_addr, now.wrapping_add(25_000));

    let queue = base + globals_rva::FENCE_QUEUE;
    vanilla_rbtree::rb_tree_clear(queue, vanilla_rbtree::MAP_NODE_SIZE);

    let world: u32 = get_from_memory(base + globals_rva::WORLD_MGR);
    let mut slot: u32 = get_from_memory(world + WORLD_ENTITIES_BEGIN_OFFSET);
    let end_field = world + WORLD_ENTITIES_END_OFFSET;
    while slot != get_from_memory::<u32>(end_field) {
        let entity: u32 = get_from_memory(slot);
        if entity != 0 && unsafe { entity_type_matches(entity, globals_rva::FENCE_TAG) } {
            let tile = unsafe { BFENTITY_GET_TILE.hooked()(entity as *const u32) } as u32;
            if crate::bftile::is_in_zoo(tile, true) && unsafe { crate::ztfence::is_worth_fixing(entity) } {
                let x: i32 = get_from_memory(entity + ENTITY_POS_X_OFFSET);
                let y: i32 = get_from_memory(entity + ENTITY_POS_Y_OFFSET);
                let rotation: i32 = get_from_memory(entity + ENTITY_ROTATION_OFFSET);
                let key = x.wrapping_mul(0x2599).wrapping_add(y).wrapping_mul(16).wrapping_add(rotation);
                vanilla_rbtree::rb_int_map_insert(queue, key, 0);
            }
        }
        let entity: u32 = get_from_memory(slot);
        if entity != 0 && unsafe { entity_type_matches(entity, MAINT_TYPE_TAG_RVA) } {
            let begin1: u32 = get_from_memory(entity + crate::ztguest::guest_offsets::ITEMS + 4);
            save_to_memory(entity + crate::ztguest::guest_offsets::ITEMS + 8, begin1);
            let begin2: u32 = get_from_memory(entity + crate::ztguest::guest_offsets::SAVED_IDS + 4);
            save_to_memory(entity + crate::ztguest::guest_offsets::SAVED_IDS + 8, begin2);
        }
        slot = slot.wrapping_add(4);
    }
}

/// `ZTMaint::getFenceList` (`0x0060c122`): constructs at `out` a vector of the fences queued for repair that no
/// worker has claimed, in queue order. Returns `out`.
///
/// A queued edge off the map or with no tile is skipped, where vanilla faults.
pub fn get_fence_list(out: u32) -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(hook) = *live_support::intercept::GET_FENCE_LIST.lock().unwrap() {
        hook(out);
        return out;
    }
    let mut fences = Vec::new();
    let world: u32 = get_from_memory(base() + globals_rva::WORLD_MGR);
    let queue: u32 = get_from_memory(base() + globals_rva::FENCE_QUEUE);
    if world != 0 && queue != 0 {
        for node in vanilla_rbtree::walk_nodes(queue) {
            if get_from_memory::<u32>(node + 0x14) != 0 {
                continue;
            }
            let (x, y, edge) = fence_queue_key(get_from_memory(node + 0x10));
            let tile = bfmap::get_tile_at(world + 8, x, y);
            if tile == 0 || edge == -1 {
                continue;
            }
            let fence: u32 = get_from_memory(tile.wrapping_add(TILE_EDGE_SLOTS_OFFSET).wrapping_add(((edge / 2) * 4) as u32));
            if fence != 0 && unsafe { entity_type_matches(fence, globals_rva::FENCE_TAG) } {
                fences.push(fence);
            }
        }
    }
    std_vectors::reserve_empty(out, fences.len() as u32, 4);
    let begin: u32 = get_from_memory(out);
    for (index, fence) in fences.iter().enumerate() {
        save_to_memory(begin + index as u32 * 4, *fence);
    }
    save_to_memory(out + 4, begin.wrapping_add(fences.len() as u32 * 4));
    out
}

/// `ZTMaint::findFenceToFixOnTile` (`0x004a1f99`): of the fences on `tile`'s four edges (read from the tile and from
/// the neighbour on the far side, so each shared edge is looked at from both sides), the one worth fixing with the
/// least wear. Returns the direction it was found in (`0xffffffff` when none) and stores the wear at `*out_wear`
/// (`0x7fffffff` when none).
pub fn find_fence_to_fix_on_tile(tile: u32, out_wear: u32) -> u32 {
    let world: u32 = get_from_memory(base() + globals_rva::WORLD_MGR);
    let map = world.wrapping_add(8);
    let mut best_direction: u32 = 0xffff_ffff;
    let mut best_wear: i32 = 0x7fff_ffff;
    let mut consider = |fence: u32, direction: u32| {
        if fence == 0 {
            return;
        }
        if !unsafe { entity_type_matches(fence, globals_rva::FENCE_TAG) } {
            return;
        }
        if !unsafe { ZTFENCE_IS_WORTH_FIXING.hooked()(fence as *const u32) } {
            return;
        }
        let wear: i32 = get_from_memory(fence + crate::ztfence::STRENGTH);
        if wear < best_wear {
            best_wear = wear;
            best_direction = direction;
        }
    };
    for direction in [0u32, 2, 4, 6] {
        consider(get_from_memory(tile + TILE_EDGE_SLOTS_OFFSET + (direction / 2) * 4), direction);
        let neighbour = bfmap::get_neighbor(map, tile, direction);
        let far_edge = direction.wrapping_sub(4) & 7;
        // Vanilla reads the neighbour's edge slot unchecked, so repairing a fence on a map-edge tile is a known vanilla
        // crash (see `docs/vanilla-quirks.md`); the port treats the missing neighbour as no fence.
        if neighbour != 0 {
            consider(get_from_memory(neighbour + TILE_EDGE_SLOTS_OFFSET + (far_edge / 2) * 4), direction);
        }
    }
    save_to_memory(out_wear, best_wear);
    best_direction
}

/// `ZTMaintTaskPool::getEvents` (`0x00434e8b`): forwards to the pool's own three-argument `getEvents` (vtable
/// `+0xc`) with `(out, 0, 0x4d)`.
fn pool_get_events(pool: u32, out: u32) {
    call_slot_3(pool, slots::POOL_GET_EVENTS, out, 0, EVENT_KIND_MAINT);
}

/// Event-record layout `listen` scans: `0x1c` bytes each, the target entity id at `+0x10` and the message code (a
/// `u16`) at `+0x16`.
const EVENT_RECORD_BYTES: u32 = 0x1c;
const EVENT_TARGET_OFFSET: u32 = 0x10;
const EVENT_CODE_OFFSET: u32 = 0x16;
/// A task node is `{kind, target entity id, worker, flag byte}`.
const TASK_NODE_BYTES: u32 = 0x10;
const TASK_FLAG_OFFSET: u32 = 0xc;

/// `ZTMaintTaskPool::listen` (`0x00434e30`): asks the pool for its pending events (vtable `+0x8`) and turns the task
/// messages `0x272e..=0x2734` into task nodes queued on the pool's list (`pool + 0x4`). A message sets the current
/// kind (`0x272e` 9, `0x272f` 7, `0x2730` 0xb, `0x2731` and `0x2732` 0x10, `0x2733` and `0x2734` 0x1a); `0x2732` and
/// `0x2734` queue at the front, the others at the back. Any other message queues another back task of the current
/// kind once one has been set. The event vector is then freed (the small-block freelist up to `0x80` bytes,
/// `operator_delete` above). The decompile's "call a helper and return" for `0x272e` is Ghidra's split of the shared
/// create-node block: that case creates a kind 9 task and carries on.
fn pool_listen(pool: u32) {
    let mut events = [0u32; 3];
    call_slot_1(pool, slots::POOL_EVENTS_OUT, events.as_mut_ptr() as u32);
    let (begin, end, capacity) = (events[0], events[1], events[2]);
    let list = get_from_memory::<u32>(pool + 4);
    let mut kind = 0u32;
    if begin != end {
        let mut record = begin;
        loop {
            let target: u32 = get_from_memory(record + EVENT_TARGET_OFFSET);
            let mut front = false;
            let mut queue = true;
            match get_from_memory::<u16>(record + EVENT_CODE_OFFSET) {
                0x272e => kind = 9,
                0x272f => kind = 7,
                0x2730 => kind = 0xb,
                0x2731 => kind = 0x10,
                0x2732 => {
                    kind = 0x10;
                    front = true;
                }
                0x2733 => kind = 0x1a,
                0x2734 => {
                    kind = 0x1a;
                    front = true;
                }
                _ => queue = kind != 0,
            }
            if queue {
                let task = unsafe { OPERATOR_NEW.original()(TASK_NODE_BYTES) } as u32;
                if task != 0 {
                    save_to_memory(task, kind);
                    save_to_memory(task + 4, target);
                    save_to_memory(task + 8, 0u32);
                    save_to_memory(task + TASK_FLAG_OFFSET, front as u8);
                    if front {
                        vanilla_list::push_front(list, task);
                    } else {
                        vanilla_list::push_back(list, task);
                    }
                }
            }
            record = record.wrapping_add(EVENT_RECORD_BYTES);
            if record == end {
                break;
            }
        }
    }
    if begin != 0 {
        let bytes = (capacity.wrapping_sub(begin) / EVENT_RECORD_BYTES) * EVENT_RECORD_BYTES;
        if bytes > 0x80 {
            unsafe { OPERATOR_DELETE.original()(begin) };
        } else if bytes != 0 {
            let bucket = get_module_base("zoo.exe") as u32 + 0x0023_8000 + ((bytes - 1) >> 3) * 4;
            save_to_memory(begin, get_from_memory::<u32>(bucket));
            save_to_memory(bucket, begin);
        }
    }
}

/// `ZTMaintTaskPool::clear` (`0x005b11a2`): releases every queued task. A task assigned to a worker lets that worker
/// go of it, the task is freed with `operator_delete`, then every list node goes back on vanilla's 12-byte freelist
/// and the list is emptied.
fn pool_clear(pool: u32) {
    let sentinel: u32 = get_from_memory(pool + 4);
    let mut node: u32 = get_from_memory(sentinel);
    while node != sentinel {
        let task: u32 = get_from_memory(node + 8);
        let worker: u32 = get_from_memory(task + task_offsets::WORKER);
        if worker != 0 && get_from_memory::<u32>(worker + CURRENT_TASK_OFFSET) != 0 {
            let current: u32 = get_from_memory(worker + CURRENT_TASK_OFFSET);
            save_to_memory(current + task_offsets::WORKER, 0u32);
            save_to_memory(worker + CURRENT_TASK_OFFSET, 0u32);
        }
        unsafe { OPERATOR_DELETE.original()(task) };
        node = get_from_memory(node);
    }
    vanilla_list::clear(sentinel);
}

#[detour_mod]
mod maint_detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const i32, staff_type: *const i32) -> *const i32 {
        ZTMaint(this as u32).construct(staff_type as u32) as *const i32
    }

    /// The body `ZTGuest` and `ZTMaint` share (`0x0042201e`).
    #[detour(F_ROUTINE)]
    unsafe extern "thiscall" fn f_routine(this: *const u32, done: *const bool) -> bool {
        ZTMaint::f_routine(this as u32, done)
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update(this: *const i32, elapsed: u32) {
        ZTMaint(this as u32).update(elapsed);
    }

    #[detour(UPDATE_GOALS)]
    unsafe extern "thiscall" fn update_goals(this: *const i32) {
        ZTMaint(this as u32).update_goals();
    }

    #[detour(INIT_STATUS_VARS)]
    unsafe extern "thiscall" fn init_status_vars(this: *const i32) {
        ZTMaint(this as u32).init_status_vars();
    }

    #[detour(IS_TASK_AVAILABLE)]
    unsafe extern "thiscall" fn is_task_available(this: *const i32, index: u32) -> u32 {
        ZTMaint(this as u32).is_task_available(index) as u32
    }

    #[detour(SET_NEW_TASK)]
    unsafe extern "thiscall" fn set_new_task(this: *const i32, task: u32) {
        ZTMaint(this as u32).set_new_task(task);
    }

    #[detour(FINISH_TASK)]
    unsafe extern "fastcall" fn finish_task(this: *const c_void) {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(hook) = *super::live_support::intercept::FINISH_TASK.lock().unwrap() {
            if hook(this as u32) {
                return;
            }
        }
        ZTMaint(this as u32).finish_task();
    }

    #[detour(IS_TARGETED)]
    unsafe extern "thiscall" fn is_targeted(this: *const i32, tile: i32) -> u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(result) = (*super::live_support::intercept::IS_TARGETED.lock().unwrap())
            .and_then(|hook| hook(this as u32, tile as u32))
        {
            return u32::from(result);
        }
        ZTMaint(this as u32).is_targeted(tile as u32) as u32
    }

    #[detour(IS_MATCHING_ENTITY_IN_WORLD)]
    unsafe extern "thiscall" fn is_matching_entity_in_world(this: *const i32, name: *const c_void, param_2: bool) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(result) = (*super::live_support::intercept::IS_MATCHING_ENTITY_IN_WORLD.lock().unwrap())
            .and_then(|hook| hook(this as u32, name as u32, u32::from(param_2)))
        {
            return result;
        }
        ZTMaint(this as u32).is_matching_entity_in_world(name as *const u8, param_2)
    }

    #[detour(FIND_CLOSEST_ENTITY)]
    unsafe extern "thiscall" fn find_closest_entity(
        this: *const i32,
        pos: *const c_void,
        name: *const c_void,
        in_exhibit: bool,
        habitat: *const c_void,
    ) -> *const u32 {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(result) = (*super::live_support::intercept::FIND_CLOSEST_ENTITY.lock().unwrap())
            .and_then(|hook| hook(this as u32, pos as u32, name as u32, in_exhibit, habitat as u32))
        {
            return result as *const u32;
        }
        ZTMaint(this as u32).find_closest_entity(pos as *const i32, name as *const u8, in_exhibit, habitat as u32) as *const u32
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map(this: *const i32, param: bool) {
        ZTMaint(this as u32).remove_from_map(param);
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save(this: *const i32, file: *const u32) -> bool {
        ZTMaint(this as u32).save(file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load(this: *const i32, file: *const u32, version: u32) -> bool {
        ZTMaint(this as u32).load(file, version)
    }

    #[detour(DESTRUCTOR_BODY_0X50200F)]
    unsafe extern "thiscall" fn destructor(this: *const i32) -> *const i32 {
        ZTMaint(this as u32).destruct() as *const i32
    }

    #[detour(DESTRUCTOR)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const i32, flags: u8) -> *const u32 {
        ZTMaint(this as u32).destruct();
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this as *const u32
    }

    #[detour(TRASH_IN_TILE)]
    unsafe extern "cdecl" fn trash_in_tile(tile: *const u32) -> i32 {
        super::trash_in_tile(tile as u32)
    }

    #[detour(GET_FENCE_LIST)]
    unsafe extern "cdecl" fn get_fence_list(out: *const c_void) -> *const c_void {
        super::get_fence_list(out as u32) as *const c_void
    }

    #[detour(UPDATE_FENCE_LIST)]
    unsafe extern "cdecl" fn update_fence_list(force: i8) {
        super::update_fence_list(force != 0);
    }

    #[detour(FIND_FENCE_TO_FIX_ON_TILE)]
    unsafe extern "stdcall" fn find_fence_to_fix_on_tile(tile: *const u32, out_wear: *const i32) -> u32 {
        super::find_fence_to_fix_on_tile(tile as u32, out_wear as u32)
    }

    #[detour(GET_EVENTS)]
    unsafe extern "thiscall" fn pool_get_events(this: *const i32, out: u32) {
        super::pool_get_events(this as u32, out);
    }

    #[detour(LISTEN)]
    unsafe extern "thiscall" fn pool_listen(this: *const i32) {
        super::pool_listen(this as u32);
    }

    #[detour(CLEAR)]
    unsafe extern "thiscall" fn pool_clear(this: *const c_void) {
        super::pool_clear(this as u32);
    }

    /// `ZTMaint::doConditionals` (`0x00439c6e`): `ZTStaff`'s.
    #[detour(DO_CONDITIONALS)]
    unsafe extern "thiscall" fn do_conditionals(this: *const i32) {
        ZTStaff(this as u32).do_conditionals();
    }

    #[detour(GET_TERRAIN_COST)]
    unsafe extern "thiscall" fn get_terrain_cost(this: *const i32, tile: *const u32) -> i32 {
        ZTStaff(this as u32).get_terrain_cost(tile as u32)
    }

    #[detour(GET_GOAL_TEXT)]
    unsafe extern "thiscall" fn get_goal_text(this: *const i32, out: *const c_void) -> *const u32 {
        ZTMaint(this as u32).get_goal_text(out as u32) as *const u32
    }

    /// Live-test access to the real vanilla bodies.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use std::ffi::c_void;

        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor and destructors.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_BODY_0X50200F_DETOUR.disable().expect("disable ZTMaint destructor detour");
                super::DESTRUCTOR_DETOUR.disable().expect("disable ZTMaint destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_BODY_0X50200F_DETOUR.enable().expect("enable ZTMaint destructor detour");
                super::DESTRUCTOR_DETOUR.enable().expect("enable ZTMaint destructor detour");
            }
            result
        }

        pub(crate) fn f_routine(this: u32, done: *const bool) -> bool {
            unsafe { super::F_ROUTINE_DETOUR.call(this as *const u32, done) }
        }

        pub(crate) fn constructor(this: u32, staff_type: u32) -> u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const i32, staff_type as *const i32) as u32 }
        }

        pub(crate) fn update(this: u32, elapsed: u32) {
            unsafe { super::UPDATE_DETOUR.call(this as *const i32, elapsed) }
        }

        pub(crate) fn update_goals(this: u32) {
            unsafe { super::UPDATE_GOALS_DETOUR.call(this as *const i32) }
        }

        pub(crate) fn init_status_vars(this: u32) {
            unsafe { super::INIT_STATUS_VARS_DETOUR.call(this as *const i32) }
        }

        pub(crate) fn is_task_available(this: u32, index: u32) -> u32 {
            unsafe { super::IS_TASK_AVAILABLE_DETOUR.call(this as *const i32, index) }
        }

        pub(crate) fn set_new_task(this: u32, task: u32) {
            unsafe { super::SET_NEW_TASK_DETOUR.call(this as *const i32, task) }
        }

        pub(crate) fn finish_task(this: u32) {
            unsafe { super::FINISH_TASK_DETOUR.call(this as *const c_void) }
        }

        pub(crate) fn is_targeted(this: u32, tile: u32) -> u32 {
            unsafe { super::IS_TARGETED_DETOUR.call(this as *const i32, tile as i32) }
        }

        pub(crate) fn is_matching_entity_in_world(this: u32, name: *const u8, param_2: u32) -> u32 {
            u32::from(unsafe { super::IS_MATCHING_ENTITY_IN_WORLD_DETOUR.call(this as *const i32, name as *const c_void, param_2 != 0) })
        }

        pub(crate) fn find_closest_entity(this: u32, pos: *const c_void, name: *const c_void, in_exhibit: bool, habitat: *const c_void) -> *const u32 {
            unsafe { super::FIND_CLOSEST_ENTITY_DETOUR.call(this as *const i32, pos, name, in_exhibit, habitat) }
        }

        pub(crate) fn remove_from_map(this: u32, param: bool) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const i32, param) }
        }

        pub(crate) fn save(this: u32, file: *const u32) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const i32, file) }
        }

        pub(crate) fn load(this: u32, file: *const u32, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const i32, file, version) }
        }

        pub(crate) fn find_fence_to_fix_on_tile(tile: u32, out_wear: u32) -> u32 {
            unsafe { super::FIND_FENCE_TO_FIX_ON_TILE_DETOUR.call(tile as *const u32, out_wear as *const i32) }
        }

        pub(crate) fn pool_get_events(pool: u32, out: u32) {
            unsafe { super::GET_EVENTS_DETOUR.call(pool as *const i32, out) }
        }

        pub(crate) fn pool_listen(pool: u32) {
            unsafe { super::LISTEN_DETOUR.call(pool as *const i32) }
        }

        pub(crate) fn pool_clear(pool: u32) {
            unsafe { super::CLEAR_DETOUR.call(pool as *const c_void) }
        }
    }
}

/// Installs `ZTMaint`'s detours. Called once at DLL load (via `lib.rs`) and before the `ZTMAINT_*` tests in
/// `reimplementation_tests::init`.
pub fn init() {
    if let Err(e) = unsafe { maint_detours::init_detours() } {
        error!("Failed to initialise ztmaint detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use crate::util::function_at;
    use openzt_detour::generated::{standalone::OPERATOR_NEW, ztmaint::DESTRUCTOR};

    use super::{ZTMaint, MAINT_SIZE, MAINT_TYPE_TAG_RVA};
    use crate::{
        globals::{get_module_base, globals},
        util::get_from_memory,
    };

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        super::maint_detours::status()
    }

    /// The first `ZTMaintType` the live world holds, if any.
    pub fn find_maint_type() -> Option<u32> {
        let world = globals().ztworldmgr();
        let tag = get_module_base("zoo.exe") as u32 + MAINT_TYPE_TAG_RVA;
        let mut slot = world.entity_type_array_start;
        while slot != world.entity_type_array_end {
            let ty: u32 = get_from_memory(slot);
            slot += 4;
            if ty == 0 {
                continue;
            }
            let vtable: u32 = get_from_memory(ty);
            let is_cast_class = unsafe { function_at::<extern "thiscall" fn(u32, u32) -> bool>(get_from_memory::<u32>(vtable + 0x1c)) };
            if is_cast_class(ty, tag) {
                return Some(ty);
            }
        }
        None
    }

    /// Zeroed worker-sized memory from vanilla's allocator, unconstructed.
    pub fn allocate_zeroed_maint() -> ZTMaint {
        let memory = unsafe { OPERATOR_NEW.original()(MAINT_SIZE) } as u32;
        unsafe { std::ptr::write_bytes(memory as *mut u8, 0, MAINT_SIZE as usize) };
        ZTMaint(memory)
    }

    /// A zeroed worker built by the real vanilla constructor over `maint_type`.
    pub fn build_standalone_maint(maint_type: u32) -> ZTMaint {
        let worker = allocate_zeroed_maint();
        real::constructor(worker.0, maint_type);
        worker
    }

    /// Tears a worker down through the scalar-deleting destructor.
    pub fn destroy_standalone_maint(worker: ZTMaint) {
        unsafe { DESTRUCTOR.vanilla()(worker.0 as *const i32, 1) };
    }

    /// Exposes [`ZTMaint::gather_candidates`] to the live test suite.
    pub fn gather_candidates(worker: ZTMaint, pos: *const i32, name: *const u8, in_exhibit: bool, habitat: u32) -> (Vec<u32>, i32) {
        worker.gather_candidates(pos, name, in_exhibit, habitat)
    }

    pub(crate) use super::maint_detours::test_real as real;

    pub mod intercept {
        use std::sync::Mutex;

        pub static FINISH_TASK: Mutex<Option<fn(u32) -> bool>> = Mutex::new(None);
        pub static IS_TARGETED: Mutex<Option<fn(u32, u32) -> Option<bool>>> = Mutex::new(None);
        pub static IS_MATCHING_ENTITY_IN_WORLD: Mutex<Option<fn(u32, u32, u32) -> Option<bool>>> = Mutex::new(None);
        pub static FIND_CLOSEST_ENTITY: Mutex<Option<fn(u32, u32, u32, bool, u32) -> Option<u32>>> = Mutex::new(None);
        /// Fills the out vector in place of [`crate::ztmaint::get_fence_list`].
        pub static GET_FENCE_LIST: Mutex<Option<fn(u32)>> = Mutex::new(None);
    }
}

#[cfg(test)]
mod tests {
    use super::fence_queue_key;

    #[test]
    fn fence_queue_key_splits_column_row_and_edge() {
        let key = |x: i32, y: i32, edge: i32| (x * 64) * 0x25990 + (y * 64) * 16 + edge;
        for (x, y, edge) in [(0, 0, 0), (1, 2, 4), (63, 63, 6), (17, 0, 2)] {
            assert_eq!(fence_queue_key(key(x, y, edge)), (x, y, edge));
        }
    }
}
