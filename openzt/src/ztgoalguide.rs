//! Tour guide viewing-area & duties main goals (`ZTGoalGuideVA`, `ZTGoalGuideDuties`),
//! both `BFGoal` subclasses (`0x18` bytes: `BFGoal` + `ZTGuide*` at `+0x14`) built by `ZTGoalFactory::create`.
//!
//! Vanilla-layout-compatible (style 1): the vanilla `BFCogGoal` allocates, runs, and frees these objects through
//! their vtables, so each class keeps its layout (`0x18` bytes) and vtable and the Rust bodies run in place.
//!
//! Note: `ZTGoalGuideVA::getType` is ICF-merged with `ZTGoalGuestVA::getType` (`0x0058ce66`, returning `0x76` / `118`),
//! which is already detoured in `ztgoalguest.rs`.

use openzt_detour::{
    generated::{
        bfentity::{GET_TILE as BFENTITY_GET_TILE, SET_BSNEW as BFENTITY_SET_BSNEW},
        bfunit::{GET_PATH_1 as BFUNIT_GET_PATH_TILE, GO_TO_DEST_1 as BFUNIT_GO_TO_DEST_MOVING},
        ztgoalguideduties::{
            CHECK_DONE as GUIDE_DUTIES_CHECK_DONE, CONSTRUCTOR as GUIDE_DUTIES_CONSTRUCTOR,
            GET_TYPE as GUIDE_DUTIES_GET_TYPE, INIT as GUIDE_DUTIES_INIT,
        },
        ztgoalguideva::{
            CHECK_DONE as GUIDE_VA_CHECK_DONE, COMPLETE as GUIDE_VA_COMPLETE, CONSTRUCTOR as GUIDE_VA_CONSTRUCTOR,
            DECIDE as GUIDE_VA_DECIDE,
        },
        ztguide::{
            GET_NEEDIEST_VA as ZTGUIDE_GET_NEEDIEST_VA, RELEASE_GUESTS as ZTGUIDE_RELEASE_GUESTS,
            TRIGGER_NEARBY_GUESTS as ZTGUIDE_TRIGGER_NEARBY_GUESTS,
        },
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfgoal::{BFGoal, ZT_GOAL_SIZE},
    globals::get_module_base,
    util::{get_from_memory, low_byte_bool, ref_from_memory, save_to_memory, virtual_method},
    vanilla_string::{self, VanillaString},
};

/// Both goals are `0x18` bytes (`BFGoal` + `ZTGuide*` at `+0x14`).
pub const GUIDE_GOAL_SIZE: u32 = ZT_GOAL_SIZE as u32;

/// Vtable RVAs (`va - 0x00400000`).
pub const GUIDE_VA_VTABLE_RVA: u32 = 0x0023_3b24;
pub const GUIDE_DUTIES_VTABLE_RVA: u32 = 0x0023_45c4;

/// Goal type IDs.
pub const GUIDE_DUTIES_GOAL_TYPE: i32 = 0x77; // 119

/// Local `FunctionDef` overrides for scalar-deleting destructors mistyped as `void` in `generated.rs`.
/// Both have been retyped in Ghidra (`/zoo.exe`); remove once `generated.rs` is regenerated.
const GUIDE_VA_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0058_ab32);
const GUIDE_DUTIES_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, u8) -> *const u32> =
    FunctionDef::new(0x0058_aa40);

/// Shared `ZTGoal*` field offsets (`+0x00..+0x10` are `BFGoal`'s).
pub mod goal_offsets {
    pub const UNIT: u32 = 0x4;
    pub const COG_GOAL: u32 = 0x8;
    pub const ID: u32 = 0xc;
    pub const ABORTED: u32 = 0x10;
    /// `ZTGuide*`, or `0` if `unit` is null or not a `ZTGuide`.
    pub const GUIDE: u32 = 0x14;
}

/// Data RVAs in `zoo.exe`.
const RVA_RNG_STATE: u32 = 0x0023_8060;
const RVA_TAG_ZTGUIDE: u32 = 0x0023_8770;

/// Entity / unit / guide / viewing-area field offsets.
const ENTITY_BS_NAME: u32 = 0x54;
const ENTITY_TYPE: u32 = 0x128;

const UNIT_FLAG_20C: u32 = 0x20c;
const GUIDE_GUEST_LIST_HEAD_294: u32 = 0x294;
const GUIDE_RELEASED_NEARBY_2A0: u32 = 0x2a0;

const VA_TILES_BEGIN_40: u32 = 0x40;
const VA_TILES_END_44: u32 = 0x44;

/// Vtable slot offsets.
const ENTITY_TYPE_SLOT_IS_CAST_CLASS: u32 = 0x1c;
const UNIT_SLOT_CLEAR_GOAL: u32 = 0x174;
const UNIT_SLOT_SET_GOAL_TILE: u32 = 0x2d8;
const GUIDE_SLOT_FALLBACK_310: u32 = 0x310;

fn base() -> u32 {
    get_module_base("zoo.exe") as u32
}

fn entity_casts_to(entity: u32, tag_rva: u32) -> bool {
    if entity == 0 {
        return false;
    }
    let entity_type = get_from_memory::<u32>(entity + ENTITY_TYPE);
    if entity_type == 0 {
        return false;
    }
    let f = unsafe {
        virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(entity_type, ENTITY_TYPE_SLOT_IS_CAST_CLASS)
    };
    low_byte_bool(unsafe { f(entity_type, base() + tag_rva) })
}

/// Advance vanilla's inline MSVC LCG (`DAT_00638060 = state * 0x343fd + 0x269ec3`) and return `(state >> 16) & 0x7fff`.
fn vanilla_rand() -> u32 {
    let addr = base() + RVA_RNG_STATE;
    let state = get_from_memory::<u32>(addr).wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    save_to_memory(addr, state);
    ((state as i32) >> 16) as u32 & 0x7fff
}

fn construct_guide_goal(this: u32, unit: u32, goal_id: i32, vtable_rva: u32) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.construct_subclass(vtable_rva, unit, goal_id);
    let stored_unit = get_from_memory::<u32>(this + goal_offsets::UNIT);
    let guide = if entity_casts_to(stored_unit, RVA_TAG_ZTGUIDE) { stored_unit } else { 0 };
    save_to_memory(this + goal_offsets::GUIDE, guide);
    this
}

fn destruct_guide_goal(this: u32, flags: u8) -> u32 {
    let goal = unsafe { ref_from_memory::<BFGoal>(this as *const u32) };
    goal.scalar_deleting_destruct(flags) as u32
}

/// Thin live-memory handle over a vanilla `ZTGoalGuideVA` instance.
#[derive(Clone, Copy, Debug)]
pub struct GuideVAGoal(pub u32);

impl GuideVAGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guide(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUIDE)
    }

    /// `ZTGoalGuideVA::ZTGoalGuideVA(unit, goal_id)` (`0x0058a9ad`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_guide_goal(this, unit, goal_id, GUIDE_VA_VTABLE_RVA)
    }

    /// Scalar-deleting destructor `ZTGoalGuideVA::~ZTGoalGuideVA(flags)` (`0x0058ab32`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_guide_goal(this, flags)
    }

    /// `ZTGoalGuideVA::checkDone()` (`0x0058cf00`).
    pub fn check_done(self) {
        let guide = self.guide();
        if guide == 0 {
            return;
        }
        if get_from_memory::<u8>(guide + GUIDE_RELEASED_NEARBY_2A0) == 0
            && get_from_memory::<u8>(guide + UNIT_FLAG_20C) != 0
        {
            unsafe { ZTGUIDE_RELEASE_GUESTS.hooked()(guide as *const u32, 100) };
            let guide = self.guide();
            unsafe { ZTGUIDE_TRIGGER_NEARBY_GUESTS.hooked()(guide as *const u32) };
            let guide = self.guide();
            save_to_memory(guide + GUIDE_RELEASED_NEARBY_2A0, 1u8);
        }
        let goal_tile = self.as_bf_goal().virtual_get_goal_tile();
        let guide = self.guide();
        let cur_tile = unsafe { BFENTITY_GET_TILE.hooked()(guide as *const u32) } as u32;
        if cur_tile == goal_tile {
            self.as_bf_goal().virtual_set_done(true);
        }
    }

    /// `ZTGoalGuideVA::decide()` (`0x0058cf31`).
    pub fn decide(self) {
        if self.as_bf_goal().virtual_get_goal_tile() != 0 {
            return;
        }
        let guide = self.guide();
        if guide == 0 {
            return;
        }
        let mut habitat_out: u32 = 0;
        let va = unsafe {
            ZTGUIDE_GET_NEEDIEST_VA.hooked()(guide as *const u32, &mut habitat_out as *mut u32 as u32)
        } as u32;
        if va != 0 {
            let begin = get_from_memory::<u32>(va + VA_TILES_BEGIN_40);
            let end = get_from_memory::<u32>(va + VA_TILES_END_44);
            let count = (end.wrapping_sub(begin) as i32) >> 2;
            if count > 0 {
                let idx = vanilla_rand() % (count as u32);
                let tile = get_from_memory::<u32>(begin + idx * 4);
                if tile != 0 {
                    let guide = self.guide();
                    let has_path = unsafe {
                        BFUNIT_GET_PATH_TILE.hooked()(guide as *const u32, tile as *const u32, false)
                    };
                    if has_path {
                        let guide = self.guide();
                        let moved = unsafe { BFUNIT_GO_TO_DEST_MOVING.hooked()(guide as *const u32, false, 1) };
                        if moved {
                            let guide = self.guide();
                            let set_goal_tile = unsafe {
                                virtual_method::<unsafe extern "thiscall" fn(u32, u32, u32)>(
                                    guide,
                                    UNIT_SLOT_SET_GOAL_TILE,
                                )
                            };
                            unsafe { set_goal_tile(guide, tile, 1) };
                            // Vanilla builds a stripped debug string ("Going to viewing area of habitat <name>"
                            // or "Going to viewing area") and passes it to ::nullsub; omitted.
                            return;
                        }
                    }
                }
            }
        }
        let guide = self.guide();
        let fallback = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32)>(guide, GUIDE_SLOT_FALLBACK_310)
        };
        unsafe { fallback(guide) };
    }

    /// `ZTGoalGuideVA::complete()` (`0x0058ad88`).
    pub fn complete(self) {
        self.as_bf_goal().virtual_clear_target();
        let guide = self.guide();
        if guide == 0 {
            return;
        }
        let head = get_from_memory::<u32>(guide + GUIDE_GUEST_LIST_HEAD_294);
        if head != 0 {
            let mut cur = get_from_memory::<u32>(head);
            let mut count: i32 = 0;
            while cur != head && cur != 0 {
                cur = get_from_memory::<u32>(cur);
                count = count.wrapping_add(1);
            }
            if count > 0 {
                self.as_bf_goal().virtual_reset(GUIDE_DUTIES_GOAL_TYPE, 0, 0);
                return;
            }
        }
        let clear_goal = unsafe {
            virtual_method::<unsafe extern "thiscall" fn(u32)>(guide, UNIT_SLOT_CLEAR_GOAL)
        };
        unsafe { clear_goal(guide) };
    }
}

/// Thin live-memory handle over a vanilla `ZTGoalGuideDuties` instance.
#[derive(Clone, Copy, Debug)]
pub struct GuideDutiesGoal(pub u32);

impl GuideDutiesGoal {
    fn as_bf_goal(self) -> &'static BFGoal {
        unsafe { ref_from_memory::<BFGoal>(self.0 as *const u32) }
    }

    fn guide(self) -> u32 {
        get_from_memory::<u32>(self.0 + goal_offsets::GUIDE)
    }

    /// `ZTGoalGuideDuties::ZTGoalGuideDuties(unit, goal_id)` (`0x0058ab6c`).
    pub fn construct(this: u32, unit: u32, goal_id: i32) -> u32 {
        construct_guide_goal(this, unit, goal_id, GUIDE_DUTIES_VTABLE_RVA)
    }

    /// Scalar-deleting destructor `ZTGoalGuideDuties::~ZTGoalGuideDuties(flags)` (`0x0058aa40`).
    pub fn destruct(this: u32, flags: u8) -> u32 {
        destruct_guide_goal(this, flags)
    }

    /// `ZTGoalGuideDuties::getType()` (`0x0058a858`).
    pub fn get_type(self) -> i32 {
        GUIDE_DUTIES_GOAL_TYPE
    }

    /// `ZTGoalGuideDuties::init()` (`0x0058ac9c`).
    pub fn init(self) -> bool {
        let guide = self.guide();
        if guide == 0 {
            return false;
        }
        let words = VanillaString::new("bSpeak").release();
        let ok = unsafe {
            BFENTITY_SET_BSNEW.hooked()(
                guide as *const u32,
                words[0] as *const u32,
                words[1] as *const u32,
                words[2] as *const u32,
                0,
                1,
                2,
            )
        };
        if !ok {
            return false;
        }
        // Vanilla builds and immediately frees the stripped debug string "Starting to do VA duties"; omitted.
        let guide = self.guide();
        let tile = unsafe { BFENTITY_GET_TILE.hooked()(guide as *const u32) } as u32;
        self.as_bf_goal().virtual_set_goal_tile(tile);
        true
    }

    /// `ZTGoalGuideDuties::checkDone()` (`0x0058a85e`).
    pub fn check_done(self) {
        let guide = self.guide();
        if guide == 0 {
            return;
        }
        if vanilla_string::object_bytes(guide + ENTITY_BS_NAME).as_slice() != b"bSpeak" {
            self.as_bf_goal().virtual_set_done(true);
        }
    }
}

#[detour_mod]
mod guide_goal_detours {
    use super::*;

    #[detour(GUIDE_VA_CONSTRUCTOR)]
    unsafe extern "thiscall" fn guide_va_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GuideVAGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GUIDE_VA_DESTRUCTOR)]
    unsafe extern "thiscall" fn guide_va_destruct(this: *const u32, flags: u8) -> *const u32 {
        GuideVAGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GUIDE_VA_CHECK_DONE)]
    unsafe extern "thiscall" fn guide_va_check_done(this: *const u32) {
        GuideVAGoal(this as u32).check_done();
    }

    #[detour(GUIDE_VA_DECIDE)]
    unsafe extern "thiscall" fn guide_va_decide(this: *const u32) {
        GuideVAGoal(this as u32).decide();
    }

    #[detour(GUIDE_VA_COMPLETE)]
    unsafe extern "thiscall" fn guide_va_complete(this: *const u32) {
        GuideVAGoal(this as u32).complete();
    }

    #[detour(GUIDE_DUTIES_CONSTRUCTOR)]
    unsafe extern "thiscall" fn guide_duties_construct(this: *const u32, unit: *const u32, goal_id: i32) -> *const u32 {
        GuideDutiesGoal::construct(this as u32, unit as u32, goal_id) as *const u32
    }

    #[detour(GUIDE_DUTIES_DESTRUCTOR)]
    unsafe extern "thiscall" fn guide_duties_destruct(this: *const u32, flags: u8) -> *const u32 {
        GuideDutiesGoal::destruct(this as u32, flags) as *const u32
    }

    #[detour(GUIDE_DUTIES_GET_TYPE)]
    unsafe extern "thiscall" fn guide_duties_get_type(this: *const u32) -> i32 {
        GuideDutiesGoal(this as u32).get_type()
    }

    #[detour(GUIDE_DUTIES_INIT)]
    unsafe extern "thiscall" fn guide_duties_init(this: *const u32) -> bool {
        GuideDutiesGoal(this as u32).init()
    }

    #[detour(GUIDE_DUTIES_CHECK_DONE)]
    unsafe extern "thiscall" fn guide_duties_check_done(this: *const u32) {
        GuideDutiesGoal(this as u32).check_done();
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod live_support {
        use super::*;

        pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTGoalGuideVA::ZTGoalGuideVA", GUIDE_VA_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuideVA::~ZTGoalGuideVA", GUIDE_VA_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuideVA::checkDone", GUIDE_VA_CHECK_DONE_DETOUR.is_enabled()),
                ("ZTGoalGuideVA::decide", GUIDE_VA_DECIDE_DETOUR.is_enabled()),
                ("ZTGoalGuideVA::complete", GUIDE_VA_COMPLETE_DETOUR.is_enabled()),
                ("ZTGoalGuideDuties::ZTGoalGuideDuties", GUIDE_DUTIES_CONSTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuideDuties::~ZTGoalGuideDuties", GUIDE_DUTIES_DESTRUCTOR_DETOUR.is_enabled()),
                ("ZTGoalGuideDuties::getType", GUIDE_DUTIES_GET_TYPE_DETOUR.is_enabled()),
                ("ZTGoalGuideDuties::init", GUIDE_DUTIES_INIT_DETOUR.is_enabled()),
                ("ZTGoalGuideDuties::checkDone", GUIDE_DUTIES_CHECK_DONE_DETOUR.is_enabled()),
            ]
        }

        pub(crate) fn real_guide_va_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GUIDE_VA_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_guide_va_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GUIDE_VA_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_guide_va_check_done(this: u32) {
            unsafe { GUIDE_VA_CHECK_DONE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guide_va_decide(this: u32) {
            unsafe { GUIDE_VA_DECIDE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guide_va_complete(this: u32) {
            unsafe { GUIDE_VA_COMPLETE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guide_duties_construct(this: u32, unit: u32, goal_id: i32) -> u32 {
            unsafe { GUIDE_DUTIES_CONSTRUCTOR_DETOUR.call(this as *const u32, unit as *const u32, goal_id) as u32 }
        }

        pub(crate) fn real_guide_duties_destruct(this: u32, flags: u8) -> u32 {
            unsafe { GUIDE_DUTIES_DESTRUCTOR_DETOUR.call(this as *const u32, flags) as u32 }
        }

        pub(crate) fn real_guide_duties_get_type(this: u32) -> i32 {
            unsafe { GUIDE_DUTIES_GET_TYPE_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guide_duties_init(this: u32) -> bool {
            unsafe { GUIDE_DUTIES_INIT_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn real_guide_duties_check_done(this: u32) {
            unsafe { GUIDE_DUTIES_CHECK_DONE_DETOUR.call(this as *const u32) }
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { guide_goal_detours::init_detours() } {
        error!("Failed to initialise ZTGoalGuideVA/ZTGoalGuideDuties detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use guide_goal_detours::live_support;
