//! `ZTHelicopter`: the rescue helicopter, the last `ZTStaff` subclass (`ZTStaff` -> `ZTUnit` -> `BFUnit` -> `BFEntity`).
//!
//! Vanilla-layout-compatible (style 1): a helicopter is a heap entity (`0x2ac` bytes) that un-ported `ZTUnit`/`BFEntity`
//! code and the vanilla `ZTGoalHeli*` classes read by raw offset, so this module reads and writes it in place. The
//! helicopter's own fields start at `0x294`, where [`ZTStaff`]'s end; see [`heli_offsets`]. The object owns one
//! allocation, the rotor `SNDSound` at `+0x2a0`, which `startLoopSound`/`stopLoopSound` create and release through the
//! sound manager's own allocator; nothing here frees through Rust's allocator.
//!
//! The constructor registers the helicopter in the map's shadow set (`BFMap::addShadow`, the tree at `BFMap + 0x68`) and
//! the destructor removes it, so every live helicopter is in that set.

use openzt_detour::generated::{
    bfentity::{SET_BS as BFENTITY_SET_BS, SET_DIRECTION as BFENTITY_SET_DIRECTION, SET_WORLD_POS as BFENTITY_SET_WORLD_POS, UPDATE as BFENTITY_UPDATE},
    bfcoggoal::SET as BFCOGGOAL_SET,
    standalone::{OPERATOR_DELETE, OPERATOR_NEW},
    zthelicopter::{
        CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, DO_AMBIENT_ANIMS, DONE_TRANQ, GET_GOAL_TEXT, GET_IDLE_ANIM_SYMBOL, GET_MOVE_ANIM, GET_NEXT_POS, INIT, INIT_AFTER_LOAD, INIT_STATUS_VARS, LOAD, SAVE, SET_BUILDING_GOAL, SET_DEST_TILE,
        SET_MODE, SET_WORLD_DEST, START_LOOP_SOUND, STOP_LOOP_SOUND, UPDATE, UPDATE_GOALS, UPDATE_LOOP_SOUND, VALIDATE_BUILDING, VALIDATE_POSITION,
        VALIDATE_TANK_POSITION,
    },
    zthelicoptertype::{GET_FLY_ANIM_SYMBOL, GET_IDLE_ANIM_SYMBOL_AIR, GET_IDLE_ANIM_SYMBOL_GROUND},
    ztbuilding::{GET_SLOT_FACING, GET_SLOT_LOC, USER_DATA_CHANGED},
    zttankexhibit::GET_TANK_HEIGHT,
    ztunit::VALIDATE_POSITION as ZTUNIT_VALIDATE_POSITION,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfmap;
use crate::{
    bfentity::new_owned_name,
    bfunit::BFUnit,
    globals::{get_module_base, globals},
    util::{function_at, ftol_low32, ftol_low32_f64, get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    ztkeeper::{call_slot_0, call_slot_1, call_slot_2, read_field, write_field},
    ztmegatilemgr::entity_type_matches,
    ztbuilding::building_offsets,
    ztstaff::{construct_text, game_string, staff_offsets, world_animal, ZTStaff, ENTITY_NAME_OFFSET},
    localisation::{self, game::Arg},
    vanilla_string::c_string_bytes,
    ztunit::{unit_offsets, ZTUnit},
};

/// A `ZTHelicopter` is this many bytes (`ZTHelicopterType::createEntity` allocates `0x2ac`).
pub const HELICOPTER_SIZE: u32 = 0x2ac;

/// Vtable address of `ZTHelicopter` (`0x0062f0b4`) as an RVA from the `zoo.exe` base.
pub const HELICOPTER_VTABLE_RVA: u32 = 0x0022_f0b4;

/// Class tag (RVA) the entity type's `isCastClass` takes to test for a helicopter type (`DAT_00638790`).
pub const HELICOPTER_TYPE_TAG_RVA: u32 = 0x0023_8790;

/// The vanilla layout of a `ZTHelicopter`.
#[repr(C)]
#[allow(dead_code)]
pub struct ZTHelicopterLayout {
    staff: crate::ztstaff::ZTStaffLayout,
    /// Id of the helibase building, 0 for none.
    pub helibase: u32,
    /// Flight mode, 0 when landed.
    pub mode: u32,
    pub heading: i32,
    pub sound: u32,
    pub sound_fading: u32,
    pub fade_position: i32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTHelicopterLayout>() == HELICOPTER_SIZE as usize);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, helibase) == 0x294);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, mode) == 0x298);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, heading) == 0x29c);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, sound) == 0x2a0);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, sound_fading) == 0x2a4);
    assert!(std::mem::offset_of!(ZTHelicopterLayout, fade_position) == 0x2a8);
};

/// Offsets of the `ZTHelicopter` fields, from the start of the unit.
pub mod heli_offsets {
    /// Id of the helibase building the helicopter belongs to, `0` for none (`getHelibase` on macOS). Saved first.
    pub const HELIBASE: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, helibase) as u32;
    /// Flight mode: `0` landed or spinning down, non-zero flying. `setMode` writes it; saved second.
    pub const MODE: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, mode) as u32;
    /// A heading `getNextPos` writes out; `-1` after `initStatusVars`. Saved third.
    pub const HEADING: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, heading) as u32;
    /// The rotor `SNDSound*`, `0` while no loop is playing.
    pub const SOUND: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, sound) as u32;
    /// Byte set while the rotor sound is fading.
    pub const SOUND_FADING: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, sound_fading) as u32;
    /// Position in the rotor fade, `0..=4000` ms.
    pub const FADE_POSITION: u32 = std::mem::offset_of!(super::ZTHelicopterLayout, fade_position) as u32;
}

/// `GLOBAL_ZTWorldMgr` as an RVA from the `zoo.exe` base; its `BFMap` starts at `+0x8`.
const WORLD_MGR_RVA: u32 = 0x0023_8040;
const WORLD_MAP_OFFSET: u32 = 0x8;
/// `ZTHelicopter` fields inherited from `ZTUnit`: set to `1` by `init`.
const UNIT_INIT_FLAG_OFFSET: u32 = 0x1bc;
/// `ZTHelicopterType`'s block that the unit's behaviour set links to, and the byte that says it is present.
const TYPE_BLOCK_OFFSET: u32 = 0x80;
const TYPE_BLOCK_GATE_OFFSET: u32 = 0x84;
/// Vtable slot of the `SNDSound` method `initAfterLoad` calls with `0` after restarting the loop.
const SOUND_SLOT_RESET_FADE: u32 = 0x4c;
/// Save version above which `load` reads the helicopter's three own dwords.
const VERSION_OWN_FIELDS_AFTER: u32 = 0x4a;


/// `DX8SndMgr`'s global (`GLOBAL_DX8SndMgr`, `0x006380a8`) as an RVA; one dereference gives the manager.
const DX8_SND_MGR_RVA: u32 = 0x0023_80a8;
/// `SNDSound`'s vtable (`0x00630bc0`) as an RVA; a sound is `{vtable, 0}` (8 bytes) until `attempt` loads it.
const SNDSOUND_VTABLE_RVA: u32 = 0x0023_0bc0;
const SNDSOUND_SIZE: u32 = 8;
/// `SNDSound` vtable offsets.
mod sound_slots {
    pub const DESTRUCTOR: u32 = 0x00;
    pub const ATTEMPT: u32 = 0x08;
    pub const VALID: u32 = 0x14;
    pub const UPDATE_POSITION: u32 = 0x30;
    pub const PLAY_LOOPED: u32 = 0x34;
    pub const SET_VOLUME: u32 = 0x40;
    pub const SET_BASE_ATTENUATION: u32 = 0x48;
    pub const SET_FADE_ATTENUATION: u32 = 0x4c;
    pub const IS_PLAYING: u32 = 0x50;
    pub const STOP: u32 = 0x60;
}
/// `ZTHelicopterType` fields: the rotor sound's name id and attenuation (past the `BFEntityType` base).
const TYPE_LOOP_SOUND_NAME: u32 = 0x1f4;
const TYPE_LOOP_SOUND_ATTENUATION: u32 = 0x1f8;
/// Fade attenuation `startLoopSound` sets, and the full length of the rotor fade in ms.
const LOOP_FADE_ATTENUATION: u32 = 3000;
const FADE_FULL: i32 = 4000;
/// The two floats `updateLoopSound` scales the fade position by (`DAT_00635038` = 1/4000, `DAT_00635034` = 3000.0).
const FADE_SCALE_RVA: u32 = 0x0023_5038;
const FADE_RANGE_RVA: u32 = 0x0023_5034;
/// `BFEntity` fields: the sound position, the behaviour set's name string, the "ambient blocked" byte, the queued call.
const SOUND_POSITION: u32 = 0xb4;
const BS_NAME_BEGIN: u32 = 0x54;
const BS_NAME_END: u32 = 0x58;
const AMBIENT_BLOCK_FLAG: u32 = 0x6d;
const QUEUED_NAME_BEGIN: u32 = 0xdc;
const QUEUED_NAME_END: u32 = 0xe0;
/// `BFUnit` destination (`+0x1dc`), and the unit's slot in its helibase (`+0x24d`).
const DESTINATION: u32 = 0x1dc;
const BUILDING_SLOT: u32 = 0x24d;
/// `ZTWorldMgr` vtable slot `getEntity(id, flag)`.
const WORLD_GET_ENTITY_SLOT: u32 = 0x24;
/// `isCastClass` tag of `ZTBuilding` (`CAST_ZTBuilding`) as an RVA.
const BUILDING_TAG_RVA: u32 = 0x0023_8680;
/// Unit vtable slots the helicopter calls.
mod unit_slots {
    pub const ADD_TO_MAP: u32 = 0x74;
    pub const REMOVE_FROM_MAP: u32 = 0x78;
    pub const SET_WORLD_DEST: u32 = 0x1a4;
    pub const SET_HEIGHT_ABOVE_TERRAIN: u32 = 0x1cc;
    pub const GET_MIN_HEIGHT: u32 = 0x1d0;
    pub const GET_MAX_HEIGHT: u32 = 0x1d4;
    pub const GOAL_SET: u32 = 0x1d8;
    pub const GET_TANK: u32 = 0x250;
}
/// The goal `setBuildingGoal` sets: the helicopter is sitting in a building slot.
const GOAL_IN_BUILDING: u32 = 0x6a;
/// Behaviour sets that fly the helicopter straight up or down; `getNextPos` leaves those to `BFUnit`.
const BS_ASCEND: &[u8] = b"bAscend";
const BS_DESCEND: &[u8] = b"bDescend";
const BS_IDLE_GROUND: &[u8] = b"bIdleGround";
const BS_IDLE_AIR: &[u8] = b"bIdleAir";
/// `setBS` arguments for the idle behaviour: call flag, force, clear mode.
const IDLE_CALL_FLAG: i8 = 1;
const IDLE_CLEAR_MODE: i32 = 2;
/// A map tile is `1 << TILE_SHIFT` world units wide.
const TILE_SHIFT: u32 = 6;
/// The `BFTile` byte whose `0x20` bit marks a tank tile.
const TILE_FLAGS_OFFSET: u32 = 0x85;
const TILE_TANK_FLAG: u8 = 0x20;
/// A building tile's quadrant pointers start here; a quadrant is `1 << QUADRANT_SHIFT` units wide.
const TILE_QUADRANTS_OFFSET: u32 = 0x4;
const QUADRANT_SHIFT: u32 = 5;
const TILE_SIZE_UNITS: i32 = 0x40;
/// `BFEntity` height above the terrain.
const HEIGHT_OFFSET: u32 = 0x120;
/// Height-above-terrain units per tank height level, as a shift.
const TANK_HEIGHT_SHIFT: u32 = 4;

/// One of `ZTHelicopterType`'s lazily built symbol strings: a static `{begin, end, capacity}` string, the bit that
/// says it is built, the text it copies and the `atexit` function that frees it, all as vanilla's own.
#[derive(Clone, Copy)]
pub(crate) struct LazySymbol {
    pub(crate) guard_rva: u32,
    pub(crate) string_rva: u32,
    pub(crate) text_rva: u32,
    pub(crate) destructor: u32,
}

/// `getIdleAnimSymbolGround` (`0x005068e4`), `getIdleAnimSymbolAir` (`0x0048c344`) and `getFlyAnimSymbol`
/// (`0x0061a2b4`).
pub(crate) const IDLE_GROUND_SYMBOL: LazySymbol =
    LazySymbol { guard_rva: 0x0064_e62c - 0x40_0000, string_rva: 0x0064_e610 - 0x40_0000, text_rva: 0x0063_87d4 - 0x40_0000, destructor: 0x0047_d4dc };
pub(crate) const IDLE_AIR_SYMBOL: LazySymbol =
    LazySymbol { guard_rva: 0x0064_e694 - 0x40_0000, string_rva: 0x0064_e688 - 0x40_0000, text_rva: 0x0063_90bc - 0x40_0000, destructor: 0x0047_d54e };
pub(crate) const FLY_SYMBOL: LazySymbol =
    LazySymbol { guard_rva: 0x0065_4d24 - 0x40_0000, string_rva: 0x0065_4d28 - 0x40_0000, text_rva: 0x0065_2564 - 0x40_0000, destructor: 0x0061_a36e };

/// The C runtime's `atexit`, which has no `generated.rs` entry.
pub(crate) use openzt_detour::generated::msvc_crt::ATEXIT;

/// The address of the symbol's string, building it on the first call.
pub(crate) fn lazy_symbol(symbol: LazySymbol) -> u32 {
    let base = get_module_base("zoo.exe") as u32;
    let guard: u8 = get_from_memory(base + symbol.guard_rva);
    let string = base + symbol.string_rva;
    if guard & 1 == 0 {
        save_to_memory(base + symbol.guard_rva, guard | 1);
        let text = base + symbol.text_rva;
        let length = crate::vanilla_string::c_string_bytes(text).len() as u32;
        crate::vanilla_string::construct_range(string, text, text + length);
        unsafe { ATEXIT.original()(symbol.destructor as i32) };
    }
    string
}

/// Goals `updateGoals` sets on the cog goal: rescue the escaped animal (priority `3`, target `+0x290`) or idle.
const GOAL_RESCUE: i32 = 0x6f;
const GOAL_IDLE: i32 = 0x67;
const GOAL_RESCUE_PRIORITY: i32 = 3;
/// Static data (`0x00639360`) `BFCogGoal::set` takes as its fourth argument.
const COG_GOAL_DATA_RVA: u32 = 0x0023_9360;

/// A helicopter in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZTHelicopter(pub u32);

impl ZTHelicopter {
    fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }

    /// The live world's `BFMap`, `0` before the world manager exists.
    fn world_map() -> u32 {
        let world: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA);
        if world == 0 {
            0
        } else {
            world + WORLD_MAP_OFFSET
        }
    }

    /// `ZTHelicopter::ZTHelicopter` (`0x004e56e9`): the `ZTStaff` constructor, the helicopter vtable, registration in the
    /// map's shadow set, and the rotor sound state cleared. `+0x294`..`+0x29c` are left as `ZTStaff`'s constructor
    /// found them (zero from `operator new`'s callers). A missing world manager skips the registration (vanilla
    /// dereferences it).
    pub fn construct(self, helicopter_type: u32) {
        ZTStaff(self.0).construct(helicopter_type);
        self.write(0, get_module_base("zoo.exe") as u32 + HELICOPTER_VTABLE_RVA);
        let map = Self::world_map();
        if map != 0 {
            bfmap::add_shadow(map, self.0);
        }
        self.write(heli_offsets::SOUND, 0u32);
        self.write(heli_offsets::SOUND_FADING, 0u8);
        self.write(heli_offsets::FADE_POSITION, 0u32);
    }

    /// `ZTHelicopter::~ZTHelicopter` (`0x004a08bf`, non-deleting): restores the helicopter vtable, removes the unit from
    /// the map's shadow set, stops the rotor sound, then runs the `ZTStaff` destructor. Returns what that returns.
    pub fn destruct(self) -> *const u32 {
        self.write(0, get_module_base("zoo.exe") as u32 + HELICOPTER_VTABLE_RVA);
        let map = Self::world_map();
        if map != 0 {
            bfmap::remove_shadow(map, self.0);
        }
        self.stop_loop_sound();
        ZTStaff(self.0).destruct()
    }

    /// `ZTHelicopter::init` (`0x004e5629`): `ZTUnit::init`, then `+0x1bc` is set to `1`.
    pub fn init(self, flag: bool) {
        ZTUnit(self.0).init(flag);
        self.write(UNIT_INIT_FLAG_OFFSET, 1u32);
    }

    /// `ZTHelicopter::initStatusVars` (`0x004e5656`): the `ZTStaff` reset; the unit's behaviour set is bound to the unit
    /// itself (`+0x64`) and to the type's `+0x80` block (`+0x68`, null when the type's `+0x84` is clear; inlined
    /// `BFBehaviorSet::setEntity`); the unit is marked not moving; `setMode(0)`; the heading becomes `-1` and the
    /// helibase `0`. A unit with no type skips the binding (vanilla reads through the null type and faults).
    pub fn init_status_vars(self) {
        ZTStaff(self.0).init_status_vars();
        let entity_type: u32 = self.read(unit_offsets::ENTITY_TYPE);
        if entity_type != 0 {
            self.write(unit_offsets::SELF_POINTER, self.0);
            let block = if get_from_memory::<u32>(entity_type + TYPE_BLOCK_GATE_OFFSET) == 0 { 0 } else { entity_type + TYPE_BLOCK_OFFSET };
            self.write(unit_offsets::TYPE_BLOCK_POINTER, block);
        }
        BFUnit(self.0).set_moving(0, 0);
        self.set_mode(0);
        self.write(heli_offsets::HEADING, -1i32);
        self.write(heli_offsets::HELIBASE, 0u32);
    }

    /// `ZTHelicopter::initAfterLoad` (`0x00482cf1`): a helicopter that was flying restarts its rotor loop
    /// (`startLoopSound`), resets the sound's fade through its virtual `+0x4c` (argument `0`) and clears the fade
    /// state; then `ZTStaff::initAfterLoad`, whose result is returned. When the loop could not be started (no sound
    /// object) the virtual call is skipped (vanilla dereferences the null sound).
    pub fn init_after_load(self, param: u32) -> bool {
        if self.read::<u32>(heli_offsets::MODE) != 0 {
            self.start_loop_sound();
            let sound: u32 = self.read(heli_offsets::SOUND);
            if sound != 0 {
                let reset = unsafe { virtual_method::<extern "thiscall" fn(u32, u32)>(sound, SOUND_SLOT_RESET_FADE) };
                reset(sound, 0);
            }
            self.write(heli_offsets::SOUND_FADING, 0u8);
            self.write(heli_offsets::FADE_POSITION, 0u32);
        }
        ZTStaff(self.0).init_after_load(param)
    }

    /// `ZTHelicopter::save` (`0x0061a0af`): `+0x294`, `+0x298`, `+0x29c`, then the `ZTStaff` data. Every write and the
    /// `ZTStaff` save run even after a failure; the result is their conjunction.
    pub fn save(self, file: *const u32) -> bool {
        let mut ok = write_field(self.0 + heli_offsets::HELIBASE, 4, file);
        ok &= write_field(self.0 + heli_offsets::MODE, 4, file);
        ok &= write_field(self.0 + heli_offsets::HEADING, 4, file);
        let staff_ok = ZTStaff(self.0).save(file);
        staff_ok && ok
    }

    /// `ZTHelicopter::load` (`0x0046b1dd`): above save version `0x4a` the three dwords `save` wrote are read; a failed read
    /// returns before `ZTStaff::load` runs. Earlier saves only have the `ZTStaff` data.
    pub fn load(self, file: *const u32, version: u32) -> bool {
        let mut ok = true;
        if version > VERSION_OWN_FIELDS_AFTER {
            ok = read_field(self.0 + heli_offsets::HELIBASE, 4, file);
            ok &= read_field(self.0 + heli_offsets::MODE, 4, file);
            ok &= read_field(self.0 + heli_offsets::HEADING, 4, file);
            if !ok {
                return false;
            }
        }
        ZTStaff(self.0).load(file, version) && ok
    }
}


/// Three world coordinates.
type Position = [i32; 3];

/// `value / 64` rounded toward zero, as the compiler emits (`(v + (v >> 31 & 0x3f)) >> 6`).
fn world_to_tile_trunc(value: i32) -> i32 {
    value.wrapping_add((value >> 31) & ((1 << TILE_SHIFT) - 1)) >> TILE_SHIFT
}

impl ZTHelicopter {
    fn read_i32(self, offset: u32) -> i32 {
        self.read(offset)
    }

    fn sndmgr() -> u32 {
        get_from_memory(get_module_base("zoo.exe") as u32 + DX8_SND_MGR_RVA)
    }

    /// The unit's `ZTHelicopterType` when it has one (`isCastClass` of the helicopter type tag).
    pub(crate) fn helicopter_type(self) -> Option<u32> {
        let entity_type: u32 = self.read(unit_offsets::ENTITY_TYPE);
        if entity_type == 0 {
            return None;
        }
        let vtable: u32 = get_from_memory(entity_type);
        let is_cast_class = unsafe { function_at::<extern "thiscall" fn(u32, u32) -> u32>(get_from_memory::<u32>(vtable + 0x1c)) };
        let tag = get_module_base("zoo.exe") as u32 + HELICOPTER_TYPE_TAG_RVA;
        low_byte_bool(is_cast_class(entity_type, tag)).then_some(entity_type)
    }

    /// `ZTHelicopter::setMode` (`0x00506990`): records the mode; landing flags the rotor fade-out, any other mode starts
    /// the rotor loop.
    pub fn set_mode(self, mode: i32) {
        if self.read_i32(heli_offsets::MODE) == mode {
            return;
        }
        self.write(heli_offsets::MODE, mode);
        if mode == 0 {
            self.write(heli_offsets::SOUND_FADING, 1u8);
        } else {
            self.start_loop_sound();
        }
    }

    /// `ZTHelicopter::startLoopSound` (`0x0048d645`): with no rotor sound yet, creates one (an 8-byte `SNDSound` from
    /// vanilla's allocator), loads the type's loop sound through the sound manager and, when that works, sets its
    /// attenuation and fade attenuation (`3000`), starts it looping at the helicopter's position and marks the fade as
    /// running from full. A unit without a helicopter type does nothing (vanilla dereferences the null type).
    pub fn start_loop_sound(self) {
        if self.read::<u32>(heli_offsets::SOUND) != 0 {
            return;
        }
        let Some(entity_type) = self.helicopter_type() else {
            return;
        };
        let sound = unsafe { OPERATOR_NEW.original()(SNDSOUND_SIZE) } as u32;
        if sound == 0 {
            return;
        }
        save_to_memory(sound, get_module_base("zoo.exe") as u32 + SNDSOUND_VTABLE_RVA);
        save_to_memory(sound + 4, 0u32);
        self.write(heli_offsets::SOUND, sound);
        let name_id: u32 = get_from_memory(entity_type + TYPE_LOOP_SOUND_NAME);
        let attempt = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(sound, sound_slots::ATTEMPT) };
        if !low_byte_bool(attempt(sound, Self::sndmgr(), name_id)) {
            return;
        }
        let attenuation: u32 = get_from_memory(entity_type + TYPE_LOOP_SOUND_ATTENUATION);
        call_slot_1(sound, sound_slots::SET_BASE_ATTENUATION, attenuation);
        call_slot_1(sound, sound_slots::SET_FADE_ATTENUATION, LOOP_FADE_ATTENUATION);
        call_slot_1(sound, sound_slots::PLAY_LOOPED, self.0 + SOUND_POSITION);
        call_slot_0(sound, sound_slots::IS_PLAYING);
        self.write(heli_offsets::SOUND_FADING, 1u8);
        self.write(heli_offsets::FADE_POSITION, FADE_FULL);
    }

    /// `ZTHelicopter::stopLoopSound` (`0x004a0894`): a rotor sound that is valid and playing is stopped, deleted through
    /// its own destructor and cleared; any other state is left alone.
    pub fn stop_loop_sound(self) {
        let sound: u32 = self.read(heli_offsets::SOUND);
        if sound == 0 || !low_byte_bool(call_slot_0(sound, sound_slots::VALID)) || !low_byte_bool(call_slot_0(sound, sound_slots::IS_PLAYING)) {
            return;
        }
        call_slot_0(sound, sound_slots::STOP);
        let sound: u32 = self.read(heli_offsets::SOUND);
        if sound != 0 {
            call_slot_1(sound, sound_slots::DESTRUCTOR, 1);
        }
        self.write(heli_offsets::SOUND, 0u32);
    }

    /// `ZTHelicopter::updateLoopSound` (`0x005067f0`): with a rotor sound, keeps it at the helicopter's position while it
    /// plays, and while fading moves the fade position by `elapsed` (up when landed, down when flying) within
    /// `0..=4000`, sets the fade attenuation to `trunc(position * (1/4000) * 3000)` and the volume to `0`. A fade that
    /// reaches `0` ends; one that reaches `4000` stops the loop.
    pub fn update_loop_sound(self, elapsed: i32) {
        let sound: u32 = self.read(heli_offsets::SOUND);
        if sound == 0 {
            return;
        }
        if low_byte_bool(call_slot_0(sound, sound_slots::VALID)) && low_byte_bool(call_slot_0(sound, sound_slots::IS_PLAYING)) {
            call_slot_1(sound, sound_slots::UPDATE_POSITION, self.0 + SOUND_POSITION);
        }
        if self.read::<u8>(heli_offsets::SOUND_FADING) == 0 {
            return;
        }
        let direction: i32 = if self.read_i32(heli_offsets::MODE) != 0 { -1 } else { 1 };
        let position = self.read_i32(heli_offsets::FADE_POSITION).wrapping_add(direction.wrapping_mul(elapsed)).clamp(0, FADE_FULL);
        self.write(heli_offsets::FADE_POSITION, position);
        let base = get_module_base("zoo.exe") as u32;
        let (scale, range): (f32, f32) = (get_from_memory(base + FADE_SCALE_RVA), get_from_memory(base + FADE_RANGE_RVA));
        let attenuation = ftol_low32_f64(position as f64 * scale as f64 * range as f64);
        call_slot_1(sound, sound_slots::SET_FADE_ATTENUATION, attenuation as u32);
        call_slot_1(sound, sound_slots::SET_VOLUME, 0);
        if direction == -1 {
            if position == 0 {
                self.write(heli_offsets::SOUND_FADING, 0u8);
            }
        } else if position == FADE_FULL {
            self.stop_loop_sound();
        }
    }

    /// `ZTHelicopter::update` (`0x005067d5`): `BFEntity::update`, then the rotor sound. It skips the `ZTUnit` and
    /// `ZTStaff` updates.
    pub fn update(self, elapsed: u32) {
        unsafe { BFENTITY_UPDATE.hooked()(self.0 as *const u32, elapsed) };
        self.update_loop_sound(elapsed as i32);
    }

    /// `ZTHelicopter::doAmbientAnims` (`0x00506900`): while no behaviour call is queued and ambients are not blocked,
    /// starts `bIdleGround` (landed) or `bIdleAir` (flying).
    pub fn do_ambient_anims(self) {
        if self.read::<u8>(AMBIENT_BLOCK_FLAG) != 0 || self.read::<u32>(QUEUED_NAME_BEGIN) != self.read::<u32>(QUEUED_NAME_END) {
            return;
        }
        let name = if self.read_i32(heli_offsets::MODE) == 0 { BS_IDLE_GROUND } else { BS_IDLE_AIR };
        unsafe {
            let words = new_owned_name(name);
            BFENTITY_SET_BS.hooked()(
                self.0 as *const u32,
                words.begin as *const u32,
                words.end as *const u32,
                words.capacity as *const u32,
                IDLE_CALL_FLAG,
                0,
                IDLE_CLEAR_MODE,
            );
        }
    }

    /// The helibase building: the entity with the id at `+0x294` when it exists and is a `ZTBuilding`.
    pub fn get_helibase(self) -> Option<u32> {
        let id: u32 = self.read(heli_offsets::HELIBASE);
        if id == 0 {
            return None;
        }
        let world: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + WORLD_MGR_RVA);
        if world == 0 {
            return None;
        }
        let get_entity = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(world, WORLD_GET_ENTITY_SLOT) };
        let entity = get_entity(world, id, 1);
        if entity == 0 || !unsafe { entity_type_matches(entity, BUILDING_TAG_RVA) } {
            return None;
        }
        Some(entity)
    }

    pub(crate) fn behavior_set_is(self, name: &[u8]) -> bool {
        let (begin, end): (u32, u32) = (self.read(BS_NAME_BEGIN), self.read(BS_NAME_END));
        if end.wrapping_sub(begin) as usize != name.len() {
            return false;
        }
        name.iter().enumerate().all(|(i, byte)| get_from_memory::<u8>(begin + i as u32) == *byte)
    }

    /// `ZTHelicopter::setWorldDest` (`0x0048bf41`): `BFUnit::setWorldDest`, then the heading toward the destination
    /// (nearest of the eight directions of the offset from the helicopter) is stored at `+0x29c`.
    pub fn set_world_dest(self, position: u32) {
        BFUnit(self.0).set_world_dest(position);
        let target: Position = get_from_memory(position);
        let current: Position = self.read(unit_offsets::POS_X);
        let delta = [target[0].wrapping_sub(current[0]), target[1].wrapping_sub(current[1]), target[2].wrapping_sub(current[2])];
        let direction = bfmap::nearest_direction_of_offset(delta[0], delta[1]);
        self.write(heli_offsets::HEADING, direction);
    }

    /// `ZTHelicopter::setDestTile` (`0x0061a117`): `BFUnit::setDestTile`, then the destination is put at the flight
    /// height (the mean of the type's minimum and maximum heights) above the terrain and set again through the virtual
    /// `setWorldDest`.
    pub fn set_dest_tile(self, tile: u32) {
        BFUnit(self.0).set_dest_tile(tile);
        let mut destination: Position = self.read(DESTINATION);
        let maximum = call_slot_0(self.0, unit_slots::GET_MAX_HEIGHT) as i32;
        let minimum = call_slot_0(self.0, unit_slots::GET_MIN_HEIGHT) as i32;
        let height = minimum.wrapping_add(maximum) / 2;
        crate::bfmap::set_height_above_terrain(Self::world_map(), destination.as_mut_ptr() as u32, height);
        call_slot_1(self.0, unit_slots::SET_WORLD_DEST, destination.as_ptr() as u32);
    }

    /// `ZTHelicopter::getNextPos` (`0x0048c0c6`): while the `bAscend`/`bDescend` behaviours run, `BFUnit::getNextPos`.
    /// Otherwise the next position is `step` units on towards the destination in the plane (the height is kept), then
    /// raised or lowered by at most half a step to bring the height above the terrain (less the tank depth over a
    /// tank) into the type's `[min, max]` band; below the terrain it climbs a full step instead. The direction written
    /// is always the stored heading (`+0x29c`).
    pub fn get_next_pos(self, out: u32, direction_out: u32, step: u32) {
        if self.behavior_set_is(BS_ASCEND) || self.behavior_set_is(BS_DESCEND) {
            BFUnit(self.0).get_next_pos(out, direction_out, step);
        } else {
            self.plan_flight_step(out, step);
        }
        save_to_memory(direction_out, self.read::<u32>(heli_offsets::HEADING));
    }

    fn plan_flight_step(self, out: u32, step: u32) {
        let map = Self::world_map();
        let current: Position = self.read(unit_offsets::POS_X);
        let destination: Position = self.read(DESTINATION);
        let (dx, dy) = (destination[0].wrapping_sub(current[0]), destination[1].wrapping_sub(current[1]));
        let squared = dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx));
        // The root rounds to single precision before the truncation, as on the game's x87.
        let distance = ftol_low32((squared as f64).sqrt() as f32) as u32;
        let (move_x, move_y) = if distance > step {
            (dx.wrapping_mul(step as i32).wrapping_div(distance as i32), dy.wrapping_mul(step as i32).wrapping_div(distance as i32))
        } else {
            (dx, dy)
        };
        let mut next: Position = [current[0].wrapping_add(move_x), current[1].wrapping_add(move_y), current[2]];
        let mut height = bfmap::height_above_terrain(map, next);
        let tile = bfmap::get_tile_at(map, world_to_tile_trunc(next[0]), world_to_tile_trunc(next[1]));
        if tile != 0 && get_from_memory::<u8>(tile + TILE_FLAGS_OFFSET) & TILE_TANK_FLAG != 0 {
            let tank = globals().zthabitatmgr().get_tank(tile);
            if tank != 0 {
                let tank_height = unsafe { GET_TANK_HEIGHT.hooked()(tank as *const u32) } as i32;
                height = height.wrapping_add(tank_height.wrapping_neg().wrapping_shl(TANK_HEIGHT_SHIFT));
            }
        }
        let minimum = call_slot_0(self.0, unit_slots::GET_MIN_HEIGHT) as i32;
        let maximum = call_slot_0(self.0, unit_slots::GET_MAX_HEIGHT) as i32;
        let (rise, fall) = (minimum.wrapping_sub(height), height.wrapping_sub(maximum));
        let half_step = (step >> 1) as i32;
        if height < 0 {
            next = [current[0], current[1], current[2].wrapping_add(step as i32)];
        } else if rise > 0 {
            next[2] = next[2].wrapping_add(half_step.min(rise));
        } else if fall > 0 {
            next[2] = next[2].wrapping_sub(half_step.min(fall));
        }
        save_to_memory(out, next);
    }

    /// `ZTHelicopter::validateTankPosition` (`0x005067be`): over a tank, a helicopter lower than the tank's depth
    /// (height level * 16) is raised to it with the virtual `setHeightAboveTerrain`.
    pub fn validate_tank_position(self) {
        let tank = call_slot_1(self.0, unit_slots::GET_TANK, 0);
        if tank == 0 {
            return;
        }
        let depth = (unsafe { GET_TANK_HEIGHT.hooked()(tank as *const u32) } as i32).wrapping_shl(TANK_HEIGHT_SHIFT);
        if depth > self.read_i32(HEIGHT_OFFSET) {
            call_slot_1(self.0, unit_slots::SET_HEIGHT_ABOVE_TERRAIN, depth as u32);
        }
    }

    /// `ZTHelicopter::validatePosition` (`0x005066ff`): a landed helicopter with a helibase is pinned to its slot in the
    /// building first; then `ZTUnit::validatePosition`. A flying one only gets the latter. (Vanilla also asks the
    /// building for the slot's facing and ignores it.)
    pub fn validate_position(self, snap: bool) {
        if self.read_i32(heli_offsets::MODE) == 0 {
            if let Some(helibase) = self.get_helibase() {
                let slot = self.read::<u8>(BUILDING_SLOT) as u32;
                let mut scratch = [0u32; 3];
                let result = unsafe { GET_SLOT_LOC.hooked()(helibase as *const u32, scratch.as_mut_ptr(), slot) } as u32;
                unsafe { GET_SLOT_FACING.hooked()(helibase as *const u32, slot) };
                let location: Position = get_from_memory(result);
                unsafe { BFENTITY_SET_WORLD_POS.hooked()(self.0 as *const u32, location.as_ptr() as *const glam::IVec3) };
            }
        }
        unsafe { ZTUNIT_VALIDATE_POSITION.hooked()(self.0 as *const u32, snap) };
    }

    /// `ZTHelicopter::setBuildingGoal` (`0x0048cf57`): sets the in-building goal `0x6a`, remembers `slot`, finds the
    /// building under the position `(x, y)` inside `tile`, makes it the helibase and moves the helicopter into the
    /// building's slot (removed from and re-added to the map around the move). With no building there nothing past
    /// the slot is changed (vanilla dereferences null).
    pub fn set_building_goal(self, tile: u32, slot: i32, x: i32, y: i32) {
        call_slot_2(self.0, unit_slots::GOAL_SET, GOAL_IN_BUILDING, 0);
        self.write(BUILDING_SLOT, slot as u8);
        let Some(building) = Self::building_at(tile, x, y) else {
            return;
        };
        self.write(heli_offsets::HELIBASE, get_from_memory::<u32>(building + unit_offsets::ENTITY_ID));
        let mut scratch = [0u32; 3];
        let result = unsafe { GET_SLOT_LOC.hooked()(building as *const u32, scratch.as_mut_ptr(), slot as u32) } as u32;
        let location: Position = get_from_memory(result);
        let facing = unsafe { GET_SLOT_FACING.hooked()(building as *const u32, slot as u32) };
        call_slot_1(self.0, unit_slots::REMOVE_FROM_MAP, 0);
        unsafe {
            BFENTITY_SET_WORLD_POS.hooked()(self.0 as *const u32, location.as_ptr() as *const glam::IVec3);
            BFENTITY_SET_DIRECTION.hooked()(self.0 as *const u32, facing);
        }
        call_slot_0(self.0, unit_slots::ADD_TO_MAP);
    }

    /// `ZTHelicopter::doneTranq` (`0x0048c434`): with a helibase, its counter (`+0x19c`) goes up by one and the building's
    /// `userDataChanged` runs.
    pub fn done_tranq(self) {
        let Some(helibase) = self.get_helibase() else {
            return;
        };
        let count: i32 = get_from_memory(helibase + building_offsets::TYPE_STATE);
        save_to_memory(helibase + building_offsets::TYPE_STATE, count.wrapping_add(1));
        unsafe { USER_DATA_CHANGED.hooked()(helibase as *const u32) };
    }

    /// `ZTHelicopter::validateBuilding` (`0x00482d12`): looks the helibase up and does nothing with it.
    pub fn validate_building(self) {}

    /// `ZTHelicopter::getGoalText` (`0x0048c9ef`): the escaped animal being rescued (goal `0x6f`), or the flight goal.
    pub fn get_goal_text(self, out: u32) -> u32 {
        let text = match self.read::<u32>(unit_offsets::GOAL_ID) {
            0x6f => match world_animal(self.read(staff_offsets::ESCAPED_ANIMAL)) {
                Some(animal) => localisation::game::text(0x2844, || vec![Arg::Text("name", c_string_bytes(get_from_memory(animal + ENTITY_NAME_OFFSET)))]),
                None => Vec::new(),
            },
            GOAL_IN_BUILDING => game_string(0x284c),
            0x68 => game_string(0x284d),
            0x69 => game_string(0x284e),
            0x67 => game_string(0x284f),
            _ => Vec::new(),
        };
        construct_text(out, &text)
    }

    /// `ZTHelicopter::updateGoals` (`0x00506807`): with no helibase the unit is removed. Otherwise, when it has no goal
    /// (`+0x170` is `0`), the cog goal is set to the rescue goal on the animal `foundEscapedAnimal` chose (`+0x290`) or,
    /// when there is none, the idle goal; then `ZTUnit::updateGoals`.
    pub fn update_goals(self) {
        if self.get_helibase().is_none() {
            ZTUnit(self.0).set_is_removed(1);
            return;
        }
        if self.read::<u32>(unit_offsets::GOAL_ID) == 0 {
            let cog_goal = (self.0 + unit_offsets::COG_GOAL) as *const u32;
            let data = (get_module_base("zoo.exe") as u32 + COG_GOAL_DATA_RVA) as *const u32;
            if ZTStaff(self.0).found_escaped_animal() {
                let target: i32 = self.read(staff_offsets::ESCAPED_ANIMAL);
                unsafe { BFCOGGOAL_SET.hooked()(cog_goal, GOAL_RESCUE, GOAL_RESCUE_PRIORITY, target, data, std::ptr::null()) };
            } else {
                unsafe { BFCOGGOAL_SET.hooked()(cog_goal, GOAL_IDLE, 0, 0, data, std::ptr::null()) };
            }
        }
        ZTUnit(self.0).update_goals();
    }

    /// `ZTHelicopter::getIdleAnimSymbol` (`0x00506894`): the type's idle animation symbol, the ground one while landed and
    /// the air one while flying (a static string; its address is returned).
    pub fn get_idle_anim_symbol(self) -> u32 {
        lazy_symbol(if self.read_i32(heli_offsets::MODE) == 0 { IDLE_GROUND_SYMBOL } else { IDLE_AIR_SYMBOL })
    }

    /// `ZTHelicopter::getMoveAnim` (`0x0061a192`): the animation named by the type's fly symbol, `0` when that symbol is
    /// empty. (Vanilla searches with a copy of the symbol string; the symbol itself is searched here.)
    pub fn get_move_anim(self) -> u32 {
        let symbol = lazy_symbol(FLY_SYMBOL);
        if get_from_memory::<u32>(symbol) == get_from_memory::<u32>(symbol + 4) {
            return 0;
        }
        unsafe { crate::bfentity::leaves::find_anim(self.0, symbol as *const std::ffi::c_void) as u32 }
    }

    /// The `ZTBuilding` in the quadrant of `tile` holding the in-tile position `(x, y)` (each `0..0x40`), if any.
    fn building_at(tile: u32, x: i32, y: i32) -> Option<u32> {
        if tile == 0 || !(0..TILE_SIZE_UNITS).contains(&x) || !(0..TILE_SIZE_UNITS).contains(&y) {
            return None;
        }
        let quadrant = ((x >> QUADRANT_SHIFT) * 2 + (y >> QUADRANT_SHIFT)) as u32;
        let entity: u32 = get_from_memory(tile + TILE_QUADRANTS_OFFSET + quadrant * 4);
        (entity != 0 && unsafe { entity_type_matches(entity, BUILDING_TAG_RVA) }).then_some(entity)
    }
}

#[detour_mod]
mod lazy_symbol_detours {
    use super::*;

    #[detour(GET_IDLE_ANIM_SYMBOL_GROUND)]
    unsafe extern "stdcall" fn get_idle_anim_symbol_ground() -> *const u32 {
        lazy_symbol(IDLE_GROUND_SYMBOL) as *const u32
    }

    #[detour(GET_IDLE_ANIM_SYMBOL_AIR)]
    unsafe extern "stdcall" fn get_idle_anim_symbol_air() -> *const u32 {
        lazy_symbol(IDLE_AIR_SYMBOL) as *const u32
    }

    #[detour(GET_FLY_ANIM_SYMBOL)]
    unsafe extern "stdcall" fn get_fly_anim_symbol() -> *const u32 {
        lazy_symbol(FLY_SYMBOL) as *const u32
    }
}

#[detour_mod]
mod helicopter_detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, helicopter_type: *const u32) -> *const u32 {
        ZTHelicopter(this as u32).construct(helicopter_type as u32);
        this
    }

    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        ZTHelicopter(this as u32).destruct()
    }

    /// The scalar-deleting destructor (the only one the vtable reaches): destroys, then frees when bit 0 of `flags` is
    /// set.
    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const u32, flags: u8) -> *const u32 {
        ZTHelicopter(this as u32).destruct();
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init(this: *const u32, flag: bool) {
        ZTHelicopter(this as u32).init(flag);
    }

    #[detour(INIT_STATUS_VARS)]
    unsafe extern "thiscall" fn init_status_vars(this: *const u32) {
        ZTHelicopter(this as u32).init_status_vars();
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save(this: *const u32, file: *const u32) -> bool {
        ZTHelicopter(this as u32).save(file)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load(this: *const u32, file: *const u32, version: u32) -> bool {
        ZTHelicopter(this as u32).load(file, version)
    }

    #[detour(SET_MODE)]
    unsafe extern "thiscall" fn set_mode(this: *const u32, mode: i32) {
        ZTHelicopter(this as u32).set_mode(mode);
    }

    #[detour(START_LOOP_SOUND)]
    unsafe extern "thiscall" fn start_loop_sound(this: *const u32) {
        ZTHelicopter(this as u32).start_loop_sound();
    }

    #[detour(STOP_LOOP_SOUND)]
    unsafe extern "thiscall" fn stop_loop_sound(this: *const u32) {
        ZTHelicopter(this as u32).stop_loop_sound();
    }

    #[detour(UPDATE_LOOP_SOUND)]
    unsafe extern "thiscall" fn update_loop_sound(this: *const u32, elapsed: i32) {
        ZTHelicopter(this as u32).update_loop_sound(elapsed);
    }

    #[detour(UPDATE)]
    unsafe extern "thiscall" fn update(this: *const u32, elapsed: u32) {
        ZTHelicopter(this as u32).update(elapsed);
    }

    #[detour(DO_AMBIENT_ANIMS)]
    unsafe extern "thiscall" fn do_ambient_anims(this: *const u32, _entries: *const u32) {
        ZTHelicopter(this as u32).do_ambient_anims();
    }

    #[detour(SET_WORLD_DEST)]
    unsafe extern "thiscall" fn set_world_dest(this: *const u32, position: *const glam::IVec3) {
        ZTHelicopter(this as u32).set_world_dest(position as u32);
    }

    #[detour(SET_DEST_TILE)]
    unsafe extern "thiscall" fn set_dest_tile(this: *const u32, tile: *const u32) {
        ZTHelicopter(this as u32).set_dest_tile(tile as u32);
    }

    #[detour(GET_NEXT_POS)]
    unsafe extern "thiscall" fn get_next_pos(this: *const u32, out: *const glam::IVec3, direction: *const u32, step: u32) {
        ZTHelicopter(this as u32).get_next_pos(out as u32, direction as u32, step);
    }

    #[detour(VALIDATE_TANK_POSITION)]
    unsafe extern "thiscall" fn validate_tank_position(this: *const u32) {
        ZTHelicopter(this as u32).validate_tank_position();
    }

    #[detour(VALIDATE_POSITION)]
    unsafe extern "thiscall" fn validate_position(this: *const u32, snap: bool) {
        ZTHelicopter(this as u32).validate_position(snap);
    }

    #[detour(SET_BUILDING_GOAL)]
    unsafe extern "thiscall" fn set_building_goal(this: *const u32, tile: *const u32, slot: i32, position: glam::IVec3) {
        ZTHelicopter(this as u32).set_building_goal(tile as u32, slot, position.x, position.y);
    }

    #[detour(DONE_TRANQ)]
    unsafe extern "thiscall" fn done_tranq(this: *const u32) {
        ZTHelicopter(this as u32).done_tranq();
    }

    #[detour(VALIDATE_BUILDING)]
    unsafe extern "thiscall" fn validate_building(this: *const u32, _flag_out: *const bool, _flag: bool) {
        ZTHelicopter(this as u32).validate_building();
    }

    #[detour(UPDATE_GOALS)]
    unsafe extern "thiscall" fn update_goals(this: *const u32) {
        ZTHelicopter(this as u32).update_goals();
    }

    #[detour(GET_MOVE_ANIM)]
    unsafe extern "thiscall" fn get_move_anim(this: *const u32) -> u32 {
        ZTHelicopter(this as u32).get_move_anim()
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load(this: *const u32, version: u32) -> bool {
        ZTHelicopter(this as u32).init_after_load(version)
    }

    #[detour(GET_IDLE_ANIM_SYMBOL)]
    unsafe extern "thiscall" fn get_idle_anim_symbol(this: *const u32) -> *const u32 {
        ZTHelicopter(this as u32).get_idle_anim_symbol() as *const u32
    }

    #[detour(GET_GOAL_TEXT)]
    unsafe extern "thiscall" fn get_goal_text(this: *const u32, out: *const std::ffi::c_void) -> *const u32 {
        ZTHelicopter(this as u32).get_goal_text(out as u32) as *const u32
    }

    /// Live-test access to the real vanilla bodies.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, helicopter_type: u32) -> *const u32 {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, helicopter_type as *const u32) }
        }

        pub(crate) fn destructor(this: u32, flags: u8) -> *const u32 {
            unsafe { super::DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) }
        }

        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor and destructors.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable ZTHelicopter destructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable ZTHelicopter destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable ZTHelicopter destructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable ZTHelicopter destructor detour");
            }
            result
        }

        pub(crate) fn init(this: u32, flag: bool) {
            unsafe { super::INIT_DETOUR.call(this as *const u32, flag) }
        }

        pub(crate) fn init_status_vars(this: u32) {
            unsafe { super::INIT_STATUS_VARS_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn save(this: u32, file: *const u32) -> bool {
            unsafe { super::SAVE_DETOUR.call(this as *const u32, file) }
        }

        pub(crate) fn load(this: u32, file: *const u32, version: u32) -> bool {
            unsafe { super::LOAD_DETOUR.call(this as *const u32, file, version) }
        }

        pub(crate) fn set_mode(this: u32, mode: i32) {
            unsafe { super::SET_MODE_DETOUR.call(this as *const u32, mode) }
        }

        pub(crate) fn start_loop_sound(this: u32) {
            unsafe { super::START_LOOP_SOUND_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn stop_loop_sound(this: u32) {
            unsafe { super::STOP_LOOP_SOUND_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn update_loop_sound(this: u32, elapsed: i32) {
            unsafe { super::UPDATE_LOOP_SOUND_DETOUR.call(this as *const u32, elapsed) }
        }

        pub(crate) fn update(this: u32, elapsed: u32) {
            unsafe { super::UPDATE_DETOUR.call(this as *const u32, elapsed) }
        }

        pub(crate) fn do_ambient_anims(this: u32) {
            unsafe { super::DO_AMBIENT_ANIMS_DETOUR.call(this as *const u32, std::ptr::null()) }
        }

        pub(crate) fn set_world_dest(this: u32, position: u32) {
            unsafe { super::SET_WORLD_DEST_DETOUR.call(this as *const u32, position as *const glam::IVec3) }
        }

        pub(crate) fn set_dest_tile(this: u32, tile: u32) {
            unsafe { super::SET_DEST_TILE_DETOUR.call(this as *const u32, tile as *const u32) }
        }

        pub(crate) fn get_next_pos(this: u32, out: u32, direction: u32, step: u32) {
            unsafe { super::GET_NEXT_POS_DETOUR.call(this as *const u32, out as *const glam::IVec3, direction as *const u32, step) }
        }

        pub(crate) fn validate_tank_position(this: u32) {
            unsafe { super::VALIDATE_TANK_POSITION_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn validate_position(this: u32, snap: bool) {
            unsafe { super::VALIDATE_POSITION_DETOUR.call(this as *const u32, snap) }
        }

        pub(crate) fn done_tranq(this: u32) {
            unsafe { super::DONE_TRANQ_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn update_goals(this: u32) {
            unsafe { super::UPDATE_GOALS_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn get_move_anim(this: u32) -> u32 {
            unsafe { super::GET_MOVE_ANIM_DETOUR.call(this as *const u32) }
        }

        pub(crate) fn init_after_load(this: u32, version: u32) -> bool {
            unsafe { super::INIT_AFTER_LOAD_DETOUR.call(this as *const u32, version) }
        }

        pub(crate) fn get_idle_anim_symbol(this: u32) -> u32 {
            unsafe { super::GET_IDLE_ANIM_SYMBOL_DETOUR.call(this as *const u32) as u32 }
        }

        pub(crate) fn set_building_goal(this: u32, tile: u32, slot: i32, x: i32, y: i32, z: i32) {
            unsafe { super::SET_BUILDING_GOAL_DETOUR.call(this as *const u32, tile as *const u32, slot, glam::IVec3::new(x, y, z)) }
        }
    }
}

/// Installs `ZTHelicopter`'s detours. Called once at DLL load (via `lib.rs`) and before the `ZTHELICOPTER_*` tests in
/// `reimplementation_tests::init`.
pub fn init() {
    if let Err(e) = unsafe { lazy_symbol_detours::init_detours() } {
        error!("Failed to initialise zthelicopter symbol detours: {e}");
    }
    if let Err(e) = unsafe { helicopter_detours::init_detours() } {
        error!("Failed to initialise zthelicopter detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::{standalone::OPERATOR_NEW, zthelicopter::DESTRUCTOR_1 as DESTRUCTOR};

    use super::{function_at, get_from_memory, helicopter_detours::test_real, ZTHelicopter, HELICOPTER_SIZE, HELICOPTER_TYPE_TAG_RVA};
    use crate::globals::{get_module_base, globals};

    pub fn detour_status() -> Vec<(&'static str, bool)> {
        super::helicopter_detours::status()
    }

    /// The first `ZTHelicopterType` the live world holds, if any.
    pub fn find_helicopter_type() -> Option<u32> {
        let world = globals().ztworldmgr();
        let tag = get_module_base("zoo.exe") as u32 + HELICOPTER_TYPE_TAG_RVA;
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

    /// Zeroed helicopter-sized memory from vanilla's allocator, unconstructed.
    pub fn allocate_zeroed_helicopter() -> ZTHelicopter {
        let memory = unsafe { OPERATOR_NEW.original()(HELICOPTER_SIZE) } as u32;
        unsafe { std::ptr::write_bytes(memory as *mut u8, 0, HELICOPTER_SIZE as usize) };
        ZTHelicopter(memory)
    }

    /// A helicopter built by the real vanilla constructor over `helicopter_type`. It is registered in the world's shadow
    /// set until destroyed.
    pub fn build_standalone_helicopter(helicopter_type: u32) -> ZTHelicopter {
        let helicopter = allocate_zeroed_helicopter();
        test_real::constructor(helicopter.0, helicopter_type);
        helicopter
    }

    /// A helicopter built by the Rust constructor.
    pub fn build_standalone_helicopter_port(helicopter_type: u32) -> ZTHelicopter {
        let helicopter = allocate_zeroed_helicopter();
        helicopter.construct(helicopter_type);
        helicopter
    }

    /// Tears a helicopter down through the real scalar-deleting destructor, which also frees the memory. The rotor sound
    /// pointer must be `0` or a real sound.
    pub fn destroy_standalone_helicopter(helicopter: ZTHelicopter) {
        test_real::destructor(helicopter.0, 1);
    }

    /// The scalar-deleting destructor through its address, so the Rust detour runs. Returns what it returns.
    pub fn destroy_through_hook(helicopter: ZTHelicopter) -> u32 {
        unsafe { DESTRUCTOR.hooked()(helicopter.0 as *const u32, 1) as u32 }
    }

    /// The real `initAfterLoad` body, through the trampoline.
    pub fn real_init_after_load(helicopter: u32, param: u32) -> bool {
        test_real::init_after_load(helicopter, param)
    }

    /// The real `getIdleAnimSymbol` body, through the trampoline.
    pub fn real_get_idle_anim_symbol(helicopter: u32) -> u32 {
        test_real::get_idle_anim_symbol(helicopter)
    }

    /// The number of entries in the world map's shadow set.
    pub fn shadow_count() -> u32 {
        let map = super::ZTHelicopter::world_map();
        get_from_memory(map + 0x6c)
    }

    pub(crate) use super::helicopter_detours::test_real as real;
}
