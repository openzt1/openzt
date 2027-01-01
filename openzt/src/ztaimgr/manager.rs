//! Manager lifecycle and bookkeeping: `update`, `save`, `load`, `create`, construction and destruction, `checkPath`, `callDone`, `removeEntities`, `getPath`.


use super::*;
use crate::{
    bfentity::geometry::{tile_at, world_map},
    gxlleanim::ANIM_SIZE,
    util::virtual_method,
    vanilla_list::NodeList,
};

pub(super) fn read_global_pointer(rva: u32) -> u32 {
    get_from_memory::<u32>(get_module_base("zoo.exe") as u32 + rva)
}

/// `BFAIMgr::update(dt)`: advances the tick accumulator, flushes the path cache on its interval, removes
/// flagged entities, ticks every entity and pumps the event manager. A zero divisor is a divide fault in
/// vanilla; here it skips the tick instead. The removals behaviour functions asked for are made last.
pub unsafe fn bfaimgr_update(this: u32, dt: u32) {
    let divisor = get_from_memory::<u32>(this + OFFSET_AI_TICK_DIVISOR);
    if divisor == 0 {
        return;
    }
    let base = get_module_base("zoo.exe") as u32;
    let total = dt.wrapping_add(get_from_memory::<u32>(this + OFFSET_AI_TICK_REMAINDER));
    save_to_memory(this + OFFSET_AI_TICK_REMAINDER, total % divisor);
    let ticks = get_from_memory::<u32>(this + OFFSET_AI_TICK_COUNT).wrapping_add(total / divisor);
    save_to_memory(this + OFFSET_AI_TICK_COUNT, ticks);
    if ticks >= get_from_memory::<u32>(base + RVA_PATH_CACHE_NEXT_FLUSH) {
        failure_cache::flush(this);
        let interval = get_from_memory::<u32>(base + RVA_PATH_CACHE_FLUSH_INTERVAL);
        save_to_memory(base + RVA_PATH_CACHE_NEXT_FLUSH, get_from_memory::<u32>(this + OFFSET_AI_TICK_COUNT).wrapping_add(interval));
    }
    let world = read_global_pointer(RVA_GLOBAL_WORLD_MGR);
    unsafe { call_entity_virtual(this, AI_VTABLE_REMOVE_ENTITIES) };
    let count = (get_from_memory::<u32>(world + WORLD_ENTITY_END).wrapping_sub(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN)) as i32) >> 2;
    for index in 0..count.max(0) as u32 {
        let entity = get_from_memory::<u32>(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN) + index * 4);
        if entity != 0 {
            unsafe { call_virtual_args(entity, ENTITY_VTABLE_UPDATE, [dt]) };
        }
    }
    crate::bfeventmgr::update(this + OFFSET_EVENT_MGR);
    crate::scripting::behaviors::remove_deferred();
}

/// `ZTAIMgr::update(dt)`: pumps the maintenance task pool and the show manager, then the base update.
pub unsafe fn ztaimgr_update(this: u32, dt: u32) {
    let base = get_module_base("zoo.exe") as u32;
    unsafe { ZTMAINTTASKPOOL_LISTEN.hooked()((base + RVA_MAINT_TASK_POOL) as *const i32) };
    let show_mgr = read_global_pointer(RVA_GLOBAL_SHOW_MGR);
    unsafe { call_entity_virtual(show_mgr, SHOW_MGR_VTABLE_UPDATE) };
    unsafe { bfaimgr_update(this, dt) };
}

/// `BFAIMgr::save(file)`: writes the tick remainder and counter, then the event manager. Every write is
/// attempted; the result is true only if all succeed.
pub unsafe fn bfaimgr_save(this: u32, file: *const i8) -> bool {
    let write = |offset: u32| unsafe { WRITE_BYTES_TO_FILE.hooked()((this + offset) as *const u32, 4, 1, file) == 1 };
    let first = write(OFFSET_AI_TICK_REMAINDER);
    let second = write(OFFSET_AI_TICK_COUNT);
    let events = crate::bfeventmgr::save(this + OFFSET_EVENT_MGR, file);
    events && first && second
}

/// The vanilla layout of a `ZTAIMgr` (a `BFAIMgr` with no saved fields of its own). The names from `+0xd4` on that quote a
/// key are the `[AI]` configuration values `initAIParams` loads.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct BFAIMgrLayout {
    vtable: u32,
    _gap_4: [u8; 0x4],
    /// The `BFEventListenerInterface` table.
    pub listener: u32,
    _gap_c: [u8; 0x4],
    /// Embedded `BFPathFinder`.
    pub pathfinder: [u8; 0x90],
    /// Embedded `BFEventMgr`.
    pub event_mgr: crate::bfeventmgr::BFEventMgrLayout,
    _gap_cc: [u8; 0x4],
    pub anim_set: u32,
    /// `BaseX`: the extra added to a random-walk roll.
    pub base_x: i32,
    pub base_y: i32,
    /// `RandomX`: the range of a random-walk roll.
    pub random_x: i32,
    pub random_y: i32,
    /// `mAITick`.
    pub tick_length: i32,
    pub tick_remainder: u32,
    /// AI clock, in ticks.
    pub clock: u32,
    /// `mAIHowOften`.
    pub how_often: i32,
    pub show_ai_info: i32,
    pub show_name: i32,
    /// Also draws a building's map grid position.
    pub show_position: i32,
    pub show_status_vars: i32,
    /// Non-zero lets AI information be toggled on selected units.
    pub show_selected: i32,
    pub show_function_call: i32,
    pub show_events: i32,
    /// `AIInfoNth`: every nth unit shows AI information.
    pub ai_info_nth: i32,
    pub show_frame: i32,
    pub show_goal: i32,
    pub variable_unit_speeds: i32,
    pub allow_diagonal_moves: u8,
    _gap_121: [u8; 0x3],
    /// `mStatusPeriod`; entities spread their ids over it.
    pub status_period: i32,
    /// `mGoalPeriod`.
    pub goal_period: i32,
    pub path_cache: u32,
    pub path_cache_size: u32,
    pub path_cache_flag: u8,
    _gap_135: [u8; 0x3],
    /// `ZTAIMgr` from here: `AnimalResetInterval`.
    pub animal_reset_interval: i32,
    pub guest_reset_interval: i32,
    /// `mRandomXGuest`.
    pub guest_random_x: i32,
    pub guest_random_y: i32,
    /// `mRandomXStaff`.
    pub staff_random_x: i32,
    pub staff_random_y: i32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<BFAIMgrLayout>() == 0x150);
    assert!(std::mem::offset_of!(BFAIMgrLayout, listener) == 0x8);
    assert!(std::mem::offset_of!(BFAIMgrLayout, pathfinder) == 0x10);
    assert!(std::mem::offset_of!(BFAIMgrLayout, event_mgr) == 0xa0);
    assert!(std::mem::offset_of!(BFAIMgrLayout, anim_set) == 0xd0);
    assert!(std::mem::offset_of!(BFAIMgrLayout, base_x) == 0xd4);
    assert!(std::mem::offset_of!(BFAIMgrLayout, base_y) == 0xd8);
    assert!(std::mem::offset_of!(BFAIMgrLayout, random_x) == 0xdc);
    assert!(std::mem::offset_of!(BFAIMgrLayout, random_y) == 0xe0);
    assert!(std::mem::offset_of!(BFAIMgrLayout, tick_length) == 0xe4);
    assert!(std::mem::offset_of!(BFAIMgrLayout, tick_remainder) == 0xe8);
    assert!(std::mem::offset_of!(BFAIMgrLayout, clock) == 0xec);
    assert!(std::mem::offset_of!(BFAIMgrLayout, how_often) == 0xf0);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_ai_info) == 0xf4);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_name) == 0xf8);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_position) == 0xfc);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_status_vars) == 0x100);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_selected) == 0x104);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_function_call) == 0x108);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_events) == 0x10c);
    assert!(std::mem::offset_of!(BFAIMgrLayout, ai_info_nth) == 0x110);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_frame) == 0x114);
    assert!(std::mem::offset_of!(BFAIMgrLayout, show_goal) == 0x118);
    assert!(std::mem::offset_of!(BFAIMgrLayout, variable_unit_speeds) == 0x11c);
    assert!(std::mem::offset_of!(BFAIMgrLayout, allow_diagonal_moves) == 0x120);
    assert!(std::mem::offset_of!(BFAIMgrLayout, status_period) == 0x124);
    assert!(std::mem::offset_of!(BFAIMgrLayout, goal_period) == 0x128);
    assert!(std::mem::offset_of!(BFAIMgrLayout, path_cache) == 0x12c);
    assert!(std::mem::offset_of!(BFAIMgrLayout, path_cache_size) == 0x130);
    assert!(std::mem::offset_of!(BFAIMgrLayout, path_cache_flag) == 0x134);
    assert!(std::mem::offset_of!(BFAIMgrLayout, animal_reset_interval) == 0x138);
    assert!(std::mem::offset_of!(BFAIMgrLayout, guest_reset_interval) == 0x13c);
    assert!(std::mem::offset_of!(BFAIMgrLayout, guest_random_x) == 0x140);
    assert!(std::mem::offset_of!(BFAIMgrLayout, guest_random_y) == 0x144);
    assert!(std::mem::offset_of!(BFAIMgrLayout, staff_random_x) == 0x148);
    assert!(std::mem::offset_of!(BFAIMgrLayout, staff_random_y) == 0x14c);
};

/// Offsets of the AI manager fields, from [`BFAIMgrLayout`].
pub(crate) mod aimgr_offsets {
    use super::BFAIMgrLayout;
    use std::mem::offset_of;

    pub const LISTENER: u32 = offset_of!(BFAIMgrLayout, listener) as u32;
    pub const PATHFINDER: u32 = offset_of!(BFAIMgrLayout, pathfinder) as u32;
    pub const EVENT_MGR: u32 = offset_of!(BFAIMgrLayout, event_mgr) as u32;
    pub const ANIM_SET: u32 = offset_of!(BFAIMgrLayout, anim_set) as u32;
    pub const BASE_X: u32 = offset_of!(BFAIMgrLayout, base_x) as u32;
    pub const BASE_Y: u32 = offset_of!(BFAIMgrLayout, base_y) as u32;
    pub const RANDOM_X: u32 = offset_of!(BFAIMgrLayout, random_x) as u32;
    pub const RANDOM_Y: u32 = offset_of!(BFAIMgrLayout, random_y) as u32;
    pub const TICK_LENGTH: u32 = offset_of!(BFAIMgrLayout, tick_length) as u32;
    pub const TICK_REMAINDER: u32 = offset_of!(BFAIMgrLayout, tick_remainder) as u32;
    pub const CLOCK: u32 = offset_of!(BFAIMgrLayout, clock) as u32;
    pub const HOW_OFTEN: u32 = offset_of!(BFAIMgrLayout, how_often) as u32;
    pub const SHOW_AI_INFO: u32 = offset_of!(BFAIMgrLayout, show_ai_info) as u32;
    pub const SHOW_NAME: u32 = offset_of!(BFAIMgrLayout, show_name) as u32;
    pub const SHOW_POSITION: u32 = offset_of!(BFAIMgrLayout, show_position) as u32;
    pub const SHOW_STATUS_VARS: u32 = offset_of!(BFAIMgrLayout, show_status_vars) as u32;
    pub const SHOW_SELECTED: u32 = offset_of!(BFAIMgrLayout, show_selected) as u32;
    pub const SHOW_FUNCTION_CALL: u32 = offset_of!(BFAIMgrLayout, show_function_call) as u32;
    pub const SHOW_EVENTS: u32 = offset_of!(BFAIMgrLayout, show_events) as u32;
    pub const AI_INFO_NTH: u32 = offset_of!(BFAIMgrLayout, ai_info_nth) as u32;
    pub const SHOW_FRAME: u32 = offset_of!(BFAIMgrLayout, show_frame) as u32;
    pub const SHOW_GOAL: u32 = offset_of!(BFAIMgrLayout, show_goal) as u32;
    pub const VARIABLE_UNIT_SPEEDS: u32 = offset_of!(BFAIMgrLayout, variable_unit_speeds) as u32;
    pub const ALLOW_DIAGONAL_MOVES: u32 = offset_of!(BFAIMgrLayout, allow_diagonal_moves) as u32;
    pub const STATUS_PERIOD: u32 = offset_of!(BFAIMgrLayout, status_period) as u32;
    pub const GOAL_PERIOD: u32 = offset_of!(BFAIMgrLayout, goal_period) as u32;
    pub const PATH_CACHE: u32 = offset_of!(BFAIMgrLayout, path_cache) as u32;
    pub const PATH_CACHE_SIZE: u32 = offset_of!(BFAIMgrLayout, path_cache_size) as u32;
    pub const PATH_CACHE_FLAG: u32 = offset_of!(BFAIMgrLayout, path_cache_flag) as u32;
    pub const ANIMAL_RESET_INTERVAL: u32 = offset_of!(BFAIMgrLayout, animal_reset_interval) as u32;
    pub const GUEST_RESET_INTERVAL: u32 = offset_of!(BFAIMgrLayout, guest_reset_interval) as u32;
    pub const GUEST_RANDOM_X: u32 = offset_of!(BFAIMgrLayout, guest_random_x) as u32;
    pub const GUEST_RANDOM_Y: u32 = offset_of!(BFAIMgrLayout, guest_random_y) as u32;
    pub const STAFF_RANDOM_X: u32 = offset_of!(BFAIMgrLayout, staff_random_x) as u32;
    pub const STAFF_RANDOM_Y: u32 = offset_of!(BFAIMgrLayout, staff_random_y) as u32;
}

/// `BFWorldMgr` entity type vector begin/end, and the `BFWorldMgr` vtable slot run first when loading.
pub(super) const WORLD_TYPES_BEGIN: u32 = 0x98;
pub(super) const WORLD_TYPES_END: u32 = 0x9c;
pub(super) const WORLD_VTABLE_PRE_LOAD: u32 = 0x4;
/// `BFEntityType` vtable slots: `loadData`, returning a success byte, then `loadResources`.
pub(super) const TYPE_VTABLE_LOAD_DATA: u32 = 0x10;
pub(super) const TYPE_VTABLE_LOAD_RESOURCES: u32 = 0x58;
/// Entity vtable slots run for each entity on load: `(0, 0)` reset, no-argument refresh, `(1, 0, 1)` unit fixup.
pub(super) const ENTITY_VTABLE_RESET: u32 = 0x110;
pub(super) const ENTITY_VTABLE_LOAD_REFRESH: u32 = 0x10c;
pub(super) const ENTITY_VTABLE_UNIT_FIXUP: u32 = 0x198;
/// Entity fields touched on a full load: a byte vector's begin/end (`+0xdc`/`+0xe0`) and a flag byte (`+0xe8`).
pub(super) const OFFSET_ENTITY_VECTOR_BEGIN: u32 = 0xdc;
pub(super) const OFFSET_ENTITY_VECTOR_END: u32 = 0xe0;
pub(super) const OFFSET_ENTITY_FLAG: u32 = 0xe8;

/// `BFAIMgr::loadData(full)`: post-load pass over the world. When `full`, runs the world managers pre-load
/// step first. Every entity type loads its configuration again (the results ANDed over the low bytes) and its
/// resources, then every entity is
/// reset and, on a full load, has its byte vector truncated, its flag set, is refreshed, and gets the unit
/// fixup if its type is a `ZTUnitType`. The `this` pointer is unused.
pub unsafe fn bfaimgr_load_data(full: bool) -> bool {
    let world = read_global_pointer(RVA_GLOBAL_WORLD_MGR);
    let mut ok = true;
    if full {
        unsafe { call_virtual_args(world, WORLD_VTABLE_PRE_LOAD, [0]) };
    }
    let mut cursor = get_from_memory::<u32>(world + WORLD_TYPES_BEGIN);
    while cursor != get_from_memory::<u32>(world + WORLD_TYPES_END) {
        let entity_type = get_from_memory::<u32>(cursor);
        if entity_type != 0 {
            ok &= unsafe { call_virtual_args(entity_type, TYPE_VTABLE_LOAD_DATA, []) } & 0xff != 0;
        }
        cursor += 4;
    }
    cursor = get_from_memory::<u32>(world + WORLD_TYPES_BEGIN);
    while cursor != get_from_memory::<u32>(world + WORLD_TYPES_END) {
        unsafe { call_virtual_args(get_from_memory::<u32>(cursor), TYPE_VTABLE_LOAD_RESOURCES, []) };
        cursor += 4;
    }
    // Before the entities copy from their types.
    if cfg!(feature = "experimental") {
        crate::scripting::type_writes::types_reloaded();
    }
    cursor = get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN);
    while cursor != get_from_memory::<u32>(world + WORLD_ENTITY_END) {
        let entity = get_from_memory::<u32>(cursor);
        if entity != 0 {
            unsafe { call_virtual_args(entity, ENTITY_VTABLE_RESET, [0, 0]) };
            if full {
                let begin = get_from_memory::<u32>(entity + OFFSET_ENTITY_VECTOR_BEGIN);
                if begin != get_from_memory::<u32>(entity + OFFSET_ENTITY_VECTOR_END) {
                    save_to_memory(begin, 0u8);
                    save_to_memory(entity + OFFSET_ENTITY_VECTOR_END, begin);
                }
                save_to_memory(entity + OFFSET_ENTITY_FLAG, 1u8);
                unsafe { call_virtual_args(entity, ENTITY_VTABLE_LOAD_REFRESH, []) };
                let entity_type = get_from_memory::<u32>(entity + OFFSET_ENTITY_TYPE);
                let tag = get_module_base("zoo.exe") as u32 + RVA_TAG_ZTUNITTYPE;
                if unsafe { call_virtual_args(entity_type, TYPE_VTABLE_IS_CAST_CLASS, [tag]) } & 0xff != 0 {
                    unsafe { call_virtual_args(entity, ENTITY_VTABLE_UNIT_FIXUP, [1, 0, 1]) };
                }
            }
        }
        cursor += 4;
    }
    ok
}

/// Allocation size of a `ZTAIMgr`, its vtable and `BFEventListenerInterface` table (RVAs), and the vtable slot
/// of `initAIParams`.
pub(super) const ZTAIMGR_SIZE: u32 = 0x150;
pub(super) const RVA_ZTAIMGR_VTABLE: u32 = 0x0023_5324;
pub(super) const RVA_ZTAIMGR_LISTENER_TABLE: u32 = 0x0023_2288;
pub(super) const AI_VTABLE_INIT_AI_PARAMS: u32 = 0x38;

/// `ZTAIMgr::create()`: allocates the `0x150`-byte manager through vanilla `operator new` (vanilla frees it
/// with the matching delete), runs the `BFAIMgr` constructor, installs the `ZTAIMgr` vtable and listener
/// table, and runs `initAIParams` through the vtable. Returns the manager, or `0` if allocation failed.
pub unsafe fn ztaimgr_create() -> u32 {
    let this = unsafe { OPERATOR_NEW.original()(ZTAIMGR_SIZE) } as u32;
    if this == 0 {
        return 0;
    }
    unsafe { BFAIMGR_CONSTRUCTOR.hooked()(this as *const u32) };
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory(this, base + RVA_ZTAIMGR_VTABLE);
    save_to_memory(this + 8, base + RVA_ZTAIMGR_LISTENER_TABLE);
    unsafe { call_virtual_args(this, AI_VTABLE_INIT_AI_PARAMS, []) };
    this
}

/// `BFAIMgr`'s vtable and listener table (RVAs), and the `BFMgr` vtable its destructor restores.
pub(super) const RVA_BFAIMGR_VTABLE: u32 = 0x0023_536c;
pub(super) const RVA_BFAIMGR_LISTENER_TABLE: u32 = 0x0023_2270;
pub(super) const RVA_BFMGR_VTABLE: u32 = 0x0023_55c0;
/// Manager fields the constructor and destructor touch: the `GXLLEAnimSet` pointer, the embedded `BFEventMgr`
/// (`+0xa0`; second event vector `+0xac`, listener tree `+0xc0`), and the path cache (`+0x12c`: head, size at
/// `+0x130`, one flag byte at `+0x134`).
pub(super) const OFFSET_ANIM_SET: u32 = aimgr_offsets::ANIM_SET;
pub(super) const OFFSET_EVENT_VECTOR_B: u32 = 0xac;
pub(super) const OFFSET_LISTENER_TREE: u32 = 0xc0;
pub(super) const OFFSET_PATH_CACHE_SIZE: u32 = aimgr_offsets::PATH_CACHE_SIZE;
pub(super) const OFFSET_PATH_CACHE_FLAG: u32 = aimgr_offsets::PATH_CACHE_FLAG;
/// Pool freelist bucket for sizes `9..=0x18` (`DAT_00638008`): tree heads of `0x14`/`0x18` bytes.
pub(super) const RVA_POOL_FREELIST_BUCKET_2: u32 = 0x0023_8008;
/// `GXLLEAnimSet` allocation size. Its animations are at `+0x10` begin, `+0x14` end, `+0x18` capacity end.
pub(super) const ANIM_SET_SIZE: u32 = 0x28;
pub(super) const PATH_CACHE_HEAD_SIZE: u32 = 0x18;

/// `BFAIMgr::BFAIMgr()` (`0x00525e90`): constructs the embedded `BFPathFinder` and `BFEventMgr`, builds the empty
/// path-cache tree (head from `PoolAlloc`, size `0`), installs the `BFAIMgr` vtable and listener table (the
/// `BFMgr` ones vanilla writes first are overwritten before anything reads them), allocates a zeroed
/// `GXLLEAnimSet` (`0x28` bytes, `operator new`) into `+0xd0`, and runs `BFAIMgr::init`. A failed allocation
/// stores a null set. `+0x134` is a stale stack byte in vanilla; it is zeroed here.
pub unsafe fn bfaimgr_construct(this: u32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory(this + 0x4, 0u8);
    crate::bfpathfinder::construct(this + OFFSET_PATHFINDER, 0, 2);
    crate::bfeventmgr::construct(this + OFFSET_EVENT_MGR);
    let head = unsafe { POOLALLOC_ALLOCATE.original()(PATH_CACHE_HEAD_SIZE) } as u32;
    save_to_memory(this + OFFSET_PATH_CACHE, head);
    save_to_memory(this + OFFSET_PATH_CACHE_SIZE, 0u32);
    save_to_memory(this + OFFSET_PATH_CACHE_FLAG, 0u8);
    failure_cache::discard(this);
    save_to_memory(head, 0u8);
    save_to_memory(head + 4, 0u32);
    save_to_memory(head + 8, head);
    save_to_memory(head + 0xc, head);
    save_to_memory(this, base + RVA_BFAIMGR_VTABLE);
    save_to_memory(this + 8, base + RVA_BFAIMGR_LISTENER_TABLE);
    let anim_set = unsafe { OPERATOR_NEW.original()(ANIM_SET_SIZE) } as u32;
    if anim_set != 0 {
        for offset in (0x10..=0x20).step_by(4) {
            save_to_memory(anim_set + offset, 0u32);
        }
        save_to_memory(anim_set + 0x24, 0u8);
        save_to_memory(anim_set + 0x25, 0u8);
    }
    save_to_memory(this + OFFSET_ANIM_SET, anim_set);
    unsafe { bfaimgr_init(this) };
    this
}

/// Returns a tree head of the `0x14`/`0x18` size class to vanilla's pool freelist (null is skipped).
pub(super) fn pool_free_bucket_2(node: u32) {
    if node == 0 {
        return;
    }
    let freelist = get_module_base("zoo.exe") as u32 + RVA_POOL_FREELIST_BUCKET_2;
    save_to_memory(node, get_from_memory::<u32>(freelist));
    save_to_memory(freelist, node);
}

/// `BFAIMgr::~BFAIMgr()` (`0x0050374b`): drops back to the `BFAIMgr` vtable, releases and frees the
/// `GXLLEAnimSet` (`release`, the element destructor loop over what `release` left, the element buffer through
/// `PoolAlloc::deallocate_n_28`, then `operator delete`), clears the path cache and returns its head to the
/// freelist, runs the inlined `BFEventMgr` teardown (listener tree cleared and its head freed, both event
/// vectors), destroys the `BFPathFinder`, and ends on the `BFMgr` vtable.
pub unsafe fn bfaimgr_destruct(this: u32) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    save_to_memory(this, base + RVA_BFAIMGR_VTABLE);
    save_to_memory(this + 8, base + RVA_BFAIMGR_LISTENER_TABLE);
    let anim_set = get_from_memory::<u32>(this + OFFSET_ANIM_SET);
    if anim_set != 0 {
        crate::gxlleanim::release_set(anim_set);
        let begin = get_from_memory::<u32>(anim_set + 0x10);
        let end = get_from_memory::<u32>(anim_set + 0x14);
        let mut element = begin;
        while element != end {
            crate::gxlleanim::destruct_anim(element);
            element += ANIM_SIZE;
        }
        let capacity = (get_from_memory::<u32>(anim_set + 0x18).wrapping_sub(begin) as i32) / ANIM_SIZE as i32;
        unsafe { DEALLOCATE_N_28.original()(begin as *const u32, capacity) };
        unsafe { OPERATOR_DELETE.original()(anim_set) };
    }
    failure_cache::discard(this);
    crate::vanilla_rbtree::rb_tree_clear(this + OFFSET_PATH_CACHE, PATH_CACHE_NODE_SIZE);
    pool_free_bucket_2(get_from_memory::<u32>(this + OFFSET_PATH_CACHE));
    crate::vanilla_rbtree::rb_tree_destroy(this + OFFSET_LISTENER_TREE, crate::std_trees::TREE20_NODE_SIZE);
    crate::std_vectors::free_buffer(this + OFFSET_EVENT_VECTOR_B, crate::std_vectors::EVENT_SIZE);
    crate::std_vectors::free_buffer(this + OFFSET_EVENT_MGR, crate::std_vectors::EVENT_SIZE);
    crate::bfpathfinder::destruct(this + OFFSET_PATHFINDER);
    save_to_memory(this, base + RVA_BFMGR_VTABLE);
    this
}

/// `BFAIMgr`'s deleting destructor (`0x00503857`, vtable slot 0): runs the destructor, then frees the object
/// with `operator delete` when bit 0 of `flags` is set. Returns `this`.
pub unsafe fn bfaimgr_deleting_destruct(this: u32, flags: u8) -> u32 {
    unsafe { bfaimgr_destruct(this) };
    if flags & 1 != 0 {
        unsafe { OPERATOR_DELETE.original()(this) };
    }
    this
}

/// `BFAIMgr`'s embedded `BFPathFinder` (`+0x10`): the map pointer, map row count and tile count it is pointed at
/// before a search, and its search-node limit (`+0x4c` of the manager is the limit `checkPath` restores).
pub(super) const OFFSET_PATHFINDER: u32 = aimgr_offsets::PATHFINDER;
pub(crate) const PATHFINDER_MAP: u32 = 0x8;
pub(crate) const PATHFINDER_MAP_ROWS: u32 = 0xc;
pub(crate) const PATHFINDER_TILE_COUNT: u32 = 0x10;
pub(super) const OFFSET_PATH_NODE_LIMIT: u32 = 0x4c;
/// The pathfinder's diagonal-moves word (`+0x4c` of the pathfinder, `+0x5c` of the manager).
pub(crate) const PATHFINDER_DIAGONAL_MOVES: u32 = 0x4c;
/// The pathfinder's result list head pointer (`+0x70` of the pathfinder, `+0x80` of the manager).
pub(super) const OFFSET_PATH_RESULT: u32 = 0x80;
/// Node limit `checkPath` searches with.
pub(super) const CHECK_PATH_NODE_LIMIT: u32 = 100;
/// `BFWorldMgr` map block (`+0x8`) and its column and row counts (`+0x2c`/`+0x30` into it).
pub(super) const WORLD_MAP: u32 = 0x8;
pub(super) const MAP_COLUMNS: u32 = 0x2c;
pub(super) const MAP_ROWS: u32 = 0x30;
/// Offset of the position inside a `BFTile`, and the `BFPathFinder` vtable slot `findPath`.
pub(super) const TILE_POSITION: u32 = 0x34;
pub(super) const PATHFINDER_VTABLE_FIND_PATH: u32 = 0x0;

/// `BFAIMgr::checkPath(from, to, unit)`: whether a path exists. Points the pathfinder at the world map, runs a
/// 100-node `findPath` (virtual) between the two tile positions, restores the node limit and reports whether the
/// pathfinder's result list is non-empty. Vanilla copies the result list into a temporary pool list before
/// counting it, then frees the copy; the copy has no other effect, so the port tests the source list directly.
/// The result is the low byte only (`AL`), like the vanilla function.
pub unsafe fn bfaimgr_check_path(this: u32, from: u32, to: u32, unit: u32) -> u32 {
    let world = read_global_pointer(RVA_GLOBAL_WORLD_MGR);
    let finder = this + OFFSET_PATHFINDER;
    let map = world.wrapping_add(WORLD_MAP);
    if map != 0 {
        save_to_memory(finder + PATHFINDER_MAP, map);
        let rows = get_from_memory::<u32>(map + MAP_ROWS);
        save_to_memory(finder + PATHFINDER_MAP_ROWS, rows);
        let columns = get_from_memory::<u32>(map + MAP_COLUMNS);
        save_to_memory(finder + PATHFINDER_TILE_COUNT, columns.wrapping_mul(rows));
    }
    let saved_limit = get_from_memory::<u32>(this + OFFSET_PATH_NODE_LIMIT);
    crate::bfpathfinder::set_node_max(finder, CHECK_PATH_NODE_LIMIT);
    unsafe { call_virtual_args(finder, PATHFINDER_VTABLE_FIND_PATH, [from + TILE_POSITION, to + TILE_POSITION, unit, 0]) };
    crate::bfpathfinder::set_node_max(finder, saved_limit);
    let list = get_from_memory::<u32>(this + OFFSET_PATH_RESULT);
    u32::from(get_from_memory::<u32>(list) != list)
}

/// `BFEntity` fields `callDone` reads: the flag byte at `+0xf8`, the embedded `GXMixer` at `+0x74`, and inside the
/// mixer the flag byte at `+0x60` and the two dwords at `+0x28`/`+0x18` that `callDone` compares.
pub(super) const OFFSET_ENTITY_CALL_DONE_FLAG: u32 = 0xf8;
pub(super) const OFFSET_ENTITY_MIXER: u32 = 0x74;
pub(super) const MIXER_FLAG: u32 = 0x60;
pub(super) const MIXER_CURSOR: u32 = 0x28;
pub(super) const MIXER_END: u32 = 0x18;

/// `BFAIMgr::callDone(entity)`: true when the entity is flagged and its animation mixer has run out of
/// animations (the cursor equals its end, or `GXMixer::getAnim` finds none).
pub unsafe fn bfaimgr_call_done(entity: u32) -> bool {
    if entity == 0 || get_from_memory::<u8>(entity + OFFSET_ENTITY_CALL_DONE_FLAG) == 0 {
        return false;
    }
    let mixer = entity + OFFSET_ENTITY_MIXER;
    if get_from_memory::<u8>(mixer + MIXER_FLAG) == 0 {
        return false;
    }
    if get_from_memory::<u32>(mixer + MIXER_CURSOR) == get_from_memory::<u32>(mixer + MIXER_END) {
        return true;
    }
    (unsafe { crate::gxmixer::get_anim(mixer) }) == 0
}

/// Entity vtable slots `removeEntities` tests and clears: `isRemoved`, `isRemovedUndo` and `setIsRemoved(a, b)`.
pub(super) const ENTITY_VTABLE_IS_REMOVED: u32 = 0xac;
pub(super) const ENTITY_VTABLE_IS_REMOVED_UNDO: u32 = 0xb0;
pub(super) const ENTITY_VTABLE_SET_IS_REMOVED: u32 = 0xa8;
/// `BFAIMgr` vtable slot `removeEntity(entity)`.
pub(super) const AI_VTABLE_REMOVE_ENTITY: u32 = 0x44;

/// `BFAIMgr::removeEntities()`: sweeps the world's entity list. An entity flagged removed is handed to the
/// manager's `removeEntity` (which takes it out of the list, so the index and count step back), unless it is
/// flagged undo-removed, in which case the world removes it without destroying it and the flag is cleared.
/// The count is taken once; the list pointer is re-read for every entity.
pub unsafe fn bfaimgr_remove_entities(this: u32) {
    let world = read_global_pointer(RVA_GLOBAL_WORLD_MGR);
    let mut count = (get_from_memory::<u32>(world + WORLD_ENTITY_END).wrapping_sub(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN)) as i32) >> 2;
    let mut index: i32 = 0;
    if count <= 0 {
        return;
    }
    loop {
        let entity = get_from_memory::<u32>(get_from_memory::<u32>(world + WORLD_ENTITY_BEGIN).wrapping_add((index as u32).wrapping_mul(4)));
        if entity != 0 && unsafe { call_virtual_args(entity, ENTITY_VTABLE_IS_REMOVED, []) } & 0xff != 0 {
            if unsafe { call_virtual_args(entity, ENTITY_VTABLE_IS_REMOVED_UNDO, []) } & 0xff == 0 {
                unsafe { call_virtual_args(this, AI_VTABLE_REMOVE_ENTITY, [entity]) };
                index -= 1;
                count -= 1;
            } else {
                let current_world = read_global_pointer(RVA_GLOBAL_WORLD_MGR);
                unsafe { call_virtual_args(current_world, WORLD_MGR_VTABLE_REMOVE_ENTITY, [entity, 0]) };
                unsafe { call_virtual_args(entity, ENTITY_VTABLE_SET_IS_REMOVED, [0, 0]) };
            }
        }
        index += 1;
        if index >= count {
            break;
        }
    }
}

/// `BFAIMgr`'s failure cache, a map from destination `(x << 16 | y & 0xffff)` to a signed count.
///
/// A destination that fails to path counts up; at the threshold (`DAT_00639532`, `5`) the entry flips to the negated
/// threshold and the next requests for that destination are refused without searching, each counting the entry back up
/// towards zero, where it is erased. A success counts an existing entry down and erases it at zero.
///
/// The entries live in a Rust map per manager. Every vanilla reader of the `+0x12c` tree (constructor, destructor,
/// `update`, `getPath`) is ported, so the vanilla-shaped tree stays empty on a port-run manager. Only vanilla's own
/// `getPath` body, run by the tests' real pole, fills it; `flush` empties both.
pub(super) mod failure_cache {
    use std::{
        collections::{BTreeMap, HashMap},
        sync::Mutex,
    };

    use super::*;

    /// The failure count at which an entry flips to refusing requests.
    const THRESHOLD_RVA: u32 = 0x0023_9532;

    static CACHES: Mutex<Option<HashMap<u32, BTreeMap<u32, i8>>>> = Mutex::new(None);

    fn threshold() -> i8 {
        get_from_memory(get_module_base("zoo.exe") as u32 + THRESHOLD_RVA)
    }

    fn with_cache<R>(manager: u32, f: impl FnOnce(&mut BTreeMap<u32, i8>) -> R) -> R {
        let mut guard = CACHES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        f(guard.get_or_insert_with(HashMap::new).entry(manager).or_default())
    }

    /// A request for a refused destination: counts the entry up and drops it at zero. Answers whether the request is
    /// refused.
    pub(in super::super) fn refuses(manager: u32, key: u32) -> bool {
        with_cache(manager, |cache| match cache.get_mut(&key) {
            Some(value) if *value < 0 => {
                *value = value.wrapping_add(1);
                if *value == 0 {
                    cache.remove(&key);
                }
                true
            }
            _ => false,
        })
    }

    /// A search that failed for this destination.
    pub(in super::super) fn record_failure(manager: u32, key: u32) {
        let limit = threshold();
        with_cache(manager, |cache| match cache.get_mut(&key) {
            None => {
                cache.insert(key, 1);
            }
            Some(value) => {
                *value = value.wrapping_add(1);
                if *value == limit {
                    *value = limit.wrapping_neg();
                }
            }
        });
    }

    /// A search that succeeded for this destination.
    pub(in super::super) fn record_success(manager: u32, key: u32) {
        with_cache(manager, |cache| {
            if let Some(value) = cache.get_mut(&key) {
                *value = value.wrapping_sub(1);
                if *value == 0 {
                    cache.remove(&key);
                }
            }
        });
    }

    /// Drops the manager's entries (its constructor and destructor).
    pub(in super::super) fn discard(manager: u32) {
        let mut guard = CACHES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(caches) = guard.as_mut() {
            caches.remove(&manager);
        }
    }

    /// Empties the cache, and the vanilla-shaped tree a real-pole `getPath` may have filled.
    pub(crate) fn flush(manager: u32) {
        with_cache(manager, BTreeMap::clear);
        crate::vanilla_rbtree::rb_tree_clear(manager + OFFSET_PATH_CACHE, PATH_CACHE_NODE_SIZE);
    }

    /// Every entry as `(destination key, value)`, in key order.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn entries(manager: u32) -> Vec<(u32, i8)> {
        with_cache(manager, |cache| cache.iter().map(|(&key, &value)| (key, value)).collect())
    }

    /// Every entry of the vanilla-shaped tree at `+0x12c`, in key order: what vanilla's own `getPath` body leaves.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) fn vanilla_entries(manager: u32) -> Vec<(u32, i8)> {
        fn walk(node: u32, out: &mut Vec<(u32, i8)>) {
            if node == 0 {
                return;
            }
            walk(get_from_memory(node + 8), out);
            out.push((get_from_memory(node + 0x10), get_from_memory(node + 0x14)));
            walk(get_from_memory(node + 0xc), out);
        }
        let mut out = Vec::new();
        walk(get_from_memory::<u32>(get_from_memory::<u32>(manager + OFFSET_PATH_CACHE) + 4), &mut out);
        out
    }
}

/// `BFUnit` fields and vtable slots `getPath` uses: the unit's path list (`+0x154`, a pool list of positions), its
/// movement state (`+0x1bc`, `2` stands still), the slot that prices stepping onto a tile, the slot that adopts a
/// destination, and the one that sets a path flag.
const UNIT_PATH_LIST: u32 = crate::ztunit::unit_offsets::PATH_LIST;
const UNIT_STATE: u32 = 0x1bc;
const UNIT_STANDING_STILL: u32 = 2;
const UNIT_VTABLE_GOAL_COST: u32 = 0x164;
const UNIT_VTABLE_SET_DESTINATION: u32 = 0x1a0;
const UNIT_VTABLE_SET_PATH_FLAG: u32 = 0x1a8;
/// `BFTile` flag byte and the bit that marks a tank tile.
const TILE_FLAGS: u32 = 0x85;
const TILE_TANK_BIT: u8 = 0x20;
/// The cache only counts failures at most this far (`|dx| + |dy|`) from the start; `DAT_00639510`, set on first use to
/// the map width.
const RVA_FAILURE_DISTANCE_LIMIT: u32 = 0x0023_9510;

fn read_position(address: u32) -> [i32; 3] {
    [get_from_memory(address), get_from_memory(address + 4), get_from_memory(address + 8)]
}

/// Replaces `destination`'s positions with `source`'s the way `list::operator=` does: overwrites node by node, then
/// erases the surplus or appends the rest.
fn assign_path(destination: u32, source: u32) {
    let (destination_list, source_list) = (NodeList::path_steps(destination), NodeList::path_steps(source));
    let mut source_nodes = source_list.nodes().peekable();
    let mut surplus = Vec::new();
    for node in destination_list.nodes() {
        match source_nodes.next() {
            Some(from) => {
                for offset in [8u32, 12, 16] {
                    save_to_memory(node + offset, get_from_memory::<u32>(from + offset));
                }
            }
            None => surplus.push(node),
        }
    }
    for node in surplus {
        crate::vanilla_list::unlink_and_free(node);
    }
    for from in source_nodes {
        crate::vanilla_list::insert_path_step(destination, from + 8);
    }
}

/// `BFAIMgr::getPath(from, to, unit, flag)` (`0x0043cea4`, vtable slot `+0x18`): looks for a path for `unit` between two
/// grid positions and leaves it in the unit's path list. With `flag` set a failed search that still got somewhere
/// answers true with the path to the nearest point it reached.
///
/// Refuses before searching when either tile is off the map, when the destination is in the failure cache's refusing
/// state, when the unit cannot afford the destination tile, or when no neighbour of either end can be stepped
/// to or from. Afterwards it settles the failure cache and tells the unit about the destination it adopted.
pub unsafe fn bfaimgr_get_path(this: u32, from: u32, to: u32, unit: u32, flag: bool) -> bool {
    let Some(map) = world_map() else {
        return false;
    };
    let (start, goal) = (read_position(from), read_position(to));
    let (start_tile, goal_tile) = (tile_at(map, start[0], start[1]), tile_at(map, goal[0], goal[1]));
    if start_tile == 0 || goal_tile == 0 {
        return false;
    }
    let tank = get_from_memory::<u8>(start_tile + TILE_FLAGS) & TILE_TANK_BIT != 0 || get_from_memory::<u8>(goal_tile + TILE_FLAGS) & TILE_TANK_BIT != 0;
    let key = ((goal[0] as u32) << 16) | (goal[1] as u32 & 0xffff);
    let distance = goal[0].wrapping_sub(start[0]).wrapping_abs().wrapping_add(goal[1].wrapping_sub(start[1]).wrapping_abs());
    let limit_address = get_module_base("zoo.exe") as u32 + RVA_FAILURE_DISTANCE_LIMIT;
    if get_from_memory::<u32>(limit_address) == 0 {
        save_to_memory(limit_address, get_from_memory::<u32>(map + MAP_COLUMNS));
    }
    let limit: i32 = get_from_memory(limit_address);
    let cache = this;
    if failure_cache::refuses(cache, key) {
        return false;
    }

    let unit_list: u32 = get_from_memory(unit + UNIT_PATH_LIST);
    if start == goal || (start_tile == goal_tile && get_from_memory::<u32>(unit + UNIT_STATE) == UNIT_STANDING_STILL) {
        NodeList::path_steps(unit_list).clear();
        crate::vanilla_list::insert_path_step(unit_list, from);
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_VTABLE_SET_DESTINATION)(unit, to) };
        return true;
    }

    let goal_cost = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> i32>(unit, UNIT_VTABLE_GOAL_COST)(unit, goal_tile) };
    if goal_cost >= crate::bfmap::max_cost() || !crate::bfmap::validate_neighbors_to_me(map, goal, unit, tank) || !crate::bfmap::validate_neighbors(map, start, unit, tank) {
        return false;
    }

    let finder = this + OFFSET_PATHFINDER;
    save_to_memory(finder + PATHFINDER_MAP, map);
    let rows = get_from_memory::<u32>(map + MAP_ROWS);
    save_to_memory(finder + PATHFINDER_MAP_ROWS, rows);
    save_to_memory(finder + PATHFINDER_TILE_COUNT, get_from_memory::<u32>(map + MAP_COLUMNS).wrapping_mul(rows));
    save_to_memory(finder + PATHFINDER_DIAGONAL_MOVES, u32::from(crate::bfmap::corner_cutting(this, unit)));
    let mut found = unsafe { crate::bfpathfinder::find_path(finder, start, goal, unit, flag) };
    assign_path(unit_list, get_from_memory(this + OFFSET_PATH_RESULT));

    let steps = NodeList::path_steps(unit_list);
    if steps.is_empty() {
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_VTABLE_SET_PATH_FLAG)(unit, 0) };
        if distance <= limit {
            failure_cache::record_failure(cache, key);
        }
        return false;
    }
    if found {
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_VTABLE_SET_DESTINATION)(unit, to) };
        failure_cache::record_success(cache, key);
        return true;
    }
    if flag {
        unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32)>(unit, UNIT_VTABLE_SET_DESTINATION)(unit, steps.last() + 8) };
        found = true;
    }
    if distance <= limit / 2 {
        failure_cache::record_failure(cache, key);
    }
    found
}

/// `BFAIMgr` vtable slot of the tile-pointer `getPath` overload's target, the position-based `getPath`.
pub(super) const AI_VTABLE_GET_PATH: u32 = 0x18;

/// `BFAIMgr::getPath(from, to, unit, flag)` for tiles: forwards to the position-based `getPath` through the
/// manager's vtable with both tiles replaced by their positions.
pub unsafe fn bfaimgr_get_path_tiles(this: u32, from: u32, to: u32, unit: u32, flag: bool) -> bool {
    low_byte_bool(unsafe { call_virtual_args(this, AI_VTABLE_GET_PATH, [from + TILE_POSITION, to + TILE_POSITION, unit, u32::from(flag)]) })
}

/// `ZTUnit` field `fPlaySetTank` compares against `4` to choose which parameter to play.
pub(super) const UNIT_TANK_SELECTOR_OFFSET: u32 = 0x258;
/// Byte size of one `BFFunctionCall` parameter.
pub(super) const CALL_PARAM_SIZE: u32 = 0xc;
