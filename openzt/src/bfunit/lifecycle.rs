//! `BFUnit`'s construction, teardown, persistence and map membership.
//!
//! Every allocation stays in vanilla's pool, because vanilla code grows and frees the same objects: the path-step
//! sentinel and nodes, the `BFBSCall` and move-target strings, the entity's `vector<BFEvent>` and the ambient entries.
//!
//! `+0x211` is set once the unit has been placed as an entity rather than as a unit; `addToMap` and `removeFromMap`
//! choose the matching `BFMap` pair by it.
//!
//! Vanilla faults in `initAmbientAnims` on a unit without an entity type and in `init` on a unit type while
//! `ZTAIMgr` is null; the port does nothing in the first case and skips the manager's settings in the second.

use std::ffi::CStr;

use openzt_detour::generated::{
    bfcoggoal::{CONSTRUCTOR as BFCOGGOAL_CONSTRUCTOR, DESTRUCTOR as BFCOGGOAL_DESTRUCTOR, LOAD as BFCOGGOAL_LOAD, SAVE as BFCOGGOAL_SAVE},
    bfentity::{INIT as BFENTITY_INIT, MORPH as BFENTITY_MORPH},
    bfmap::TILE_TO_WORLD,
    bfunit::{ADD_TO_MAP, CLEAR_STATE_VARIABLES, CONSTRUCTOR, DESTRUCTOR_0, DESTRUCTOR_1, INIT, INIT_AFTER_LOAD, INIT_AMBIENT_ANIMS, LOAD, MORPH, REMOVE_FROM_MAP, SAVE},
    poolalloc::{ALLOCATE as POOL_ALLOCATE, DEALLOCATE as POOL_DEALLOCATE, DEALLOCATE_N_28},
    standalone::OPERATOR_DELETE,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::bs_call;
use super::{bfunit_offsets, map, movement::MoveMod, no_position, BFUnit, ENTITY_TYPE, GLOBAL_ZTAIMGR, MOVE_MODE_PATH, ROTATION, UNIT_TYPE_TAG_RVA};
use crate::{
    bfmap::occupancy,
    bfentity::{construct_entity, destroy_entity, load_entity, save_entity},
    bfscriptmgr::{read_file_bytes, read_file_string, write_file_bytes, write_file_string, RawString},
    std_vectors,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_string::{c_string_bytes, VanillaString},
    ztaimgr::{make_link, release_anim, LinkVector, TargetList, VanillaPool},
    ztmegatilemgr::entity_type_matches,
};

const BFUNIT_VTABLE: u32 = 0x0062_fd58;
/// A path-step list node, the sentinel included.
const PATH_NODE_SIZE: u32 = 20;
/// The move-target string's first capacity.
const NAME_CAPACITY: u32 = 8;
const EVENTS: u32 = 0x4;
const EVENT_SIZE: i32 = 0x1c;
const EVENTS_RESERVED: u32 = 100;
const MIXER: u32 = 0x74;
const ENTITY_NAME_BEGIN: u32 = crate::bfentity::NAME;
const ENTITY_NAME_END: u32 = 0x10c;
const ENTITY_ID: u32 = crate::bfentity::ID;
/// The footprint's tile count, written by `addToMap`.
const FOOTPRINT_AREA: u32 = 0x150;
/// The entity type's ambient list, its config block and the word that says the block is there.
const TYPE_AMBIENT_LIST: u32 = 0x4;
const TYPE_CONFIG: u32 = 0x80;
const TYPE_CONFIG_PRESENT: u32 = 0x84;
const TYPE_FIELD_128: u32 = 0x128;
/// Key names `initAmbientAnims` reads from the section: the level ranges and the behavior-set names.
const INT_LIST_KEY: u32 = 0x0063_938c;
const STRING_LIST_KEY: u32 = 0x0063_9388;
const DEFAULT_AMBIENT_SECTION: &CStr = c"AmbientAnims";
const AMBIENT_ENTRY_SIZE: u32 = 0x14;

const SLOT_CREATE_NAME: u32 = 0x20;
const SLOT_GET_IDLE_ANIM: u32 = 0x8c;
const SLOT_GET_FOOTPRINT: u32 = 0x94;
const SLOT_RESET_MOVE_ANIM: u32 = 0x138;
const TYPE_SLOT_AMBIENT: u32 = 0x14;

/// A tile's offset to its centre, `tileToWorld`'s second input.
const TILE_CENTRE: [i32; 3] = [0x20, 0x20, 0];

/// Save files older than this carry the world destination as a tile.
const FIRST_VERSION_WITH_WORLD_DESTINATION: u32 = 0x4b;
/// Saved bytes above this at `+0x204` are discarded.
const FIELD_204_LIMIT: u8 = 10;

/// Which parts of a unit a save of `version` carries, apart from the `BFEntity` part every version has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct LoadGates {
    moving_flags: bool,
    movement: bool,
    path_step_height: bool,
    guest_speed_variation: bool,
    placed_as_entity: bool,
    vertical_direction_and_move_mod: bool,
    move_target: bool,
    anim_speed: bool,
}

impl LoadGates {
    const fn for_version(version: u32) -> Self {
        Self {
            moving_flags: version > 0xf,
            movement: version > 0x22,
            path_step_height: version > 0x53,
            guest_speed_variation: version > 0x2d,
            placed_as_entity: version > 0x3d,
            vertical_direction_and_move_mod: version > 0x53,
            move_target: version > 0x54,
            anim_speed: version > 0x61,
        }
    }
}

/// The `+0x200` word `init` gives a unit type's instance. `allowed` is false for an instance `init` was told not to
/// enrol; otherwise the word is `1` when the type asks for it and the manager enables it, and `0` again for ids the
/// manager's `modulus` leaves a remainder for.
fn initial_field_200(allowed: bool, type_asks: bool, manager_enables: bool, id: u32, modulus: u32) -> u32 {
    if !allowed || (modulus != 0 && (id as i32).wrapping_rem(modulus as i32) != 0) {
        return 0;
    }
    u32::from(type_asks && manager_enables)
}

impl BFUnit {
    fn address(self, offset: u32) -> u32 {
        self.0 + offset
    }

    fn virtual_idle_anim_forced(self, force: u32) -> u32 {
        let idle = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, u32) -> u32>(self.0, SLOT_GET_IDLE_ANIM) };
        unsafe { idle(self.0, force) }
    }

    /// Makes `anim` the mixer's only animation and restarts it.
    fn restart_with(self, anim: u32) {
        let link = make_link(anim, 0, 0);
        {
            let vector = LinkVector::with(&link);
            unsafe {
                crate::gxmixer::set_base(self.address(MIXER), vector.ptr(), true);
                crate::gxmixer::total_clear(self.address(MIXER));
            }
        }
        release_anim(link[0]);
    }

    /// `BFUnit::BFUnit(entityType)` (`0x004f568c`): builds a unit in place over `entity_type`.
    ///
    /// # Safety
    /// `self` addresses [`super::BF_UNIT_SIZE`] writable bytes that hold no live unit.
    pub unsafe fn construct(self, entity_type: u32) {
        unsafe { construct_entity(self.0, entity_type) };
        self.write(bfunit_offsets::PATH_LIST, 0u32);
        let sentinel = unsafe { POOL_ALLOCATE.hooked()(PATH_NODE_SIZE) } as u32;
        save_to_memory(sentinel, sentinel);
        save_to_memory(sentinel + 4, sentinel);
        self.write(bfunit_offsets::PATH_LIST, sentinel);
        unsafe { BFCOGGOAL_CONSTRUCTOR.hooked()(self.address(bfunit_offsets::COG_GOAL) as *const u32) };
        self.write(bfunit_offsets::MOVE_MODE, 0u32);
        self.write(bfunit_offsets::MOVE_OWNER, 0u32);
        self.write(bfunit_offsets::MOVE_OBJECT, 0u32);
        // The call takes the string by value and frees it.
        let name = VanillaString::from_bytes(b"").release();
        bs_call::construct(self.address(bfunit_offsets::BS_CALL), name[0], name[1], name[2], 1);
        self.write(bfunit_offsets::DESTINATION, [0i32; 3]);
        let buffer = unsafe { POOL_ALLOCATE.hooked()(NAME_CAPACITY) } as u32;
        save_to_memory(buffer, 0u8);
        self.write(bfunit_offsets::MOVE_TARGET_BEGIN, buffer);
        self.write(bfunit_offsets::MOVE_TARGET_END, buffer);
        self.write(bfunit_offsets::MOVE_TARGET_CAPACITY, buffer + NAME_CAPACITY);
        self.write(0, BFUNIT_VTABLE);
        self.write(bfunit_offsets::FIELD_158, 0u32);
        self.write(bfunit_offsets::COG_GOAL_OWNER, self.0);
        self.write(bfunit_offsets::MOVE_OWNER, self.0);
        self.write(bfunit_offsets::MOVE_MODE, MOVE_MODE_PATH);
    }

    /// `BFUnit::~BFUnit` (`0x004f9c33`): tears the unit down without freeing it.
    ///
    /// # Safety
    /// `self` is a constructed unit that nothing uses afterwards.
    pub unsafe fn destruct(self) {
        self.write(0, BFUNIT_VTABLE);
        let free_string = |begin_offset: u32| {
            let begin: u32 = self.read(begin_offset);
            if begin != 0 {
                let capacity: u32 = self.read(begin_offset + 8);
                unsafe { POOL_DEALLOCATE.hooked()(begin as *const u32, capacity.wrapping_sub(begin)) };
            }
        };
        free_string(bfunit_offsets::MOVE_TARGET_BEGIN);
        free_string(bfunit_offsets::BS_CALL);
        MoveMod::of_unit(self.0).delete_object();
        unsafe { BFCOGGOAL_DESTRUCTOR.hooked()(self.address(bfunit_offsets::COG_GOAL) as *const u32) };
        unsafe { TargetList::of_unit(self.0).clear(&mut VanillaPool) };
        let sentinel: u32 = self.read(bfunit_offsets::PATH_LIST);
        if sentinel != 0 {
            unsafe { POOL_DEALLOCATE.hooked()(sentinel as *const u32, PATH_NODE_SIZE) };
        }
        unsafe { destroy_entity(self.0) };
    }

    /// The scalar deleting destructor (`0x006022e9`): [`Self::destruct`], then frees the memory when `flags & 1`.
    ///
    /// # Safety
    /// As [`Self::destruct`]; with the flag set the memory came from vanilla's `operator new`.
    pub unsafe fn delete(self, flags: u8) {
        unsafe { self.destruct() };
        if flags & 1 != 0 {
            unsafe { OPERATOR_DELETE.hooked()(self.0) };
        }
    }

    /// Gives the entity's `vector<BFEvent>` room for [`EVENTS_RESERVED`] events.
    fn reserve_events(self) {
        let begin: u32 = self.read(EVENTS);
        let end: u32 = self.read(EVENTS + 4);
        let capacity: u32 = self.read(EVENTS + 8);
        let count = |from: u32, to: u32| (to.wrapping_sub(from) as i32) / EVENT_SIZE;
        if count(begin, capacity) as u32 >= EVENTS_RESERVED {
            return;
        }
        let size = count(begin, end);
        let bytes = EVENTS_RESERVED * EVENT_SIZE as u32;
        let buffer = if begin == 0 {
            unsafe { POOL_ALLOCATE.hooked()(bytes) as u32 }
        } else {
            let copy = std_vectors::events_allocate_and_copy(EVENTS_RESERVED, begin, end);
            unsafe { DEALLOCATE_N_28.hooked()(begin as *const u32, count(begin, capacity)) };
            copy
        };
        self.write(EVENTS, buffer);
        self.write(EVENTS + 4, buffer.wrapping_add((size * EVENT_SIZE) as u32));
        self.write(EVENTS + 8, buffer + bytes);
    }

    /// `BFUnit::init(flag)` (`0x004f59e7`): `BFEntity::init`, then the unit's movement state and, for a unit type,
    /// its AI enrolment and idle animation.
    pub fn init(self, flag: bool) {
        unsafe { BFENTITY_INIT.hooked()(self.0 as *const u32, flag) };
        self.reserve_events();
        self.write(bfunit_offsets::TRAVEL_DIRECTION, self.read::<i32>(ROTATION));
        self.write(bfunit_offsets::VERTICAL_DIRECTION, 0i32);
        self.write(bfunit_offsets::DESTINATION, no_position());
        self.write(bfunit_offsets::MOVING, 0u8);
        self.write(bfunit_offsets::FINISHED, 0u8);
        self.write(bfunit_offsets::STEP_REMAINDER, 0u32);
        self.write(bfunit_offsets::SPEED, 0u32);
        self.write(bfunit_offsets::ANIM_SPEED_PERCENT, 100u16);
        self.write(bfunit_offsets::GUEST_SPEED_VARIATION, 0u8);
        self.write(bfunit_offsets::COG_INVALID, 0u8);
        self.write(bfunit_offsets::TURN_COSTS_EXTRA, 0u8);
        self.write(bfunit_offsets::IGNORES_BLOCKING, 0u8);
        self.write(bfunit_offsets::PLACED_AS_ENTITY, 0u8);
        let entity_type: u32 = self.read(ENTITY_TYPE);
        if entity_type == 0 || !unsafe { entity_type_matches(self.0, UNIT_TYPE_TAG_RVA) } {
            return;
        }
        let manager: u32 = get_from_memory(GLOBAL_ZTAIMGR);
        let manager_word = |offset: u32| if manager == 0 { 0 } else { get_from_memory::<u32>(manager + offset) };
        let ai_info_shown = initial_field_200(
            !flag,
            get_from_memory::<u32>(entity_type + TYPE_FIELD_128) != 0,
            manager_word(crate::ztaimgr::manager::aimgr_offsets::SHOW_AI_INFO) != 0,
            self.read(ENTITY_ID),
            manager_word(crate::ztaimgr::manager::aimgr_offsets::AI_INFO_NTH),
        );
        self.write(bfunit_offsets::AI_INFO_SHOWN, ai_info_shown);

        // Vanilla calls this slot of the type and ignores the answer.
        let notify_type = || {
            let method = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.read(ENTITY_TYPE), TYPE_SLOT_AMBIENT) };
            unsafe { method(self.read(ENTITY_TYPE)) };
        };
        let anim = self.virtual_idle_anim_forced(1);
        if anim != 0 {
            self.restart_with(anim);
        } else {
            notify_type();
        }
        notify_type();
    }

    /// `BFUnit::initAfterLoad` (`0x0059518e`): restarts the movement animation of a moving unit.
    pub fn init_after_load(self) {
        if self.read::<u8>(bfunit_offsets::MOVING) != 0 {
            let reset = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.0, SLOT_RESET_MOVE_ANIM) };
            unsafe { reset(self.0) };
        }
    }

    /// `BFUnit::morph(type, flag)` (`0x00602929`): `BFEntity::morph`, then the new type's idle animation.
    pub fn morph(self, entity_type: u32, flag: bool) {
        unsafe { BFENTITY_MORPH.hooked()(self.0 as *const u32, entity_type as *const u32, flag) };
        let anim = self.virtual_idle_anim_forced(0);
        if anim != 0 {
            self.restart_with(anim);
        }
    }

    /// `BFUnit::clearStateVariables` (`0x0046ad24`).
    pub fn clear_state_variables_base(self) {
        self.write(bfunit_offsets::FINISHED, 0u8);
    }

    /// `BFUnit::addToMap` (`0x00412cdc`): names an unnamed unit, records its footprint area and adds it to the map,
    /// as an entity when it was one before and as a unit otherwise.
    pub fn add_to_map(self) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::add_to_map(self.0) {
            return answer;
        }
        if self.read::<u32>(ENTITY_NAME_BEGIN) == self.read::<u32>(ENTITY_NAME_END) {
            let create_name = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32)>(self.0, SLOT_CREATE_NAME) };
            unsafe { create_name(self.0) };
        }
        let footprint = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32, *mut u32, u32) -> u32>(self.0, SLOT_GET_FOOTPRINT) };
        let mut out = [0u32; 4];
        let size = unsafe { footprint(self.0, out.as_mut_ptr(), 0) };
        self.write(FOOTPRINT_AREA, get_from_memory::<u32>(size).wrapping_mul(get_from_memory::<u32>(size + 4)));
        if self.read::<u8>(bfunit_offsets::PLACED_AS_ENTITY) != 0 && occupancy::add_entity(map() as u32, self.0) {
            return true;
        }
        self.write(bfunit_offsets::PLACED_AS_ENTITY, 0u8);
        occupancy::add_unit(map() as u32, self.0)
    }

    /// `BFUnit::removeFromMap(keep)` (`0x00427873`): undoes [`Self::add_to_map`]; `keep` is unused.
    pub fn remove_from_map(self, _keep: bool) {
        #[cfg(feature = "reimplementation-tests")]
        if super::live_support::intercept::remove_from_map(self.0, _keep) {
            return;
        }
        if self.read::<u8>(bfunit_offsets::PLACED_AS_ENTITY) == 0 {
            occupancy::remove_unit(map() as u32, self.0);
        } else {
            occupancy::remove_entity(map() as u32, self.0);
        }
    }

    /// `BFUnit::save(file)` (`0x00478252`). Every write is attempted whatever came before.
    pub fn save(self, file: u32) -> bool {
        let signed = file as *const i8;
        let write = |address: u32, size: u32| unsafe { write_file_bytes(address as *const u8, size, signed) };
        let at = |offset: u32| self.address(offset);
        let mut ok = write(at(bfunit_offsets::FINISHED), 1);
        ok &= write(at(bfunit_offsets::MOVING), 1);
        ok &= write(at(bfunit_offsets::SPEED), 4);
        ok &= write(at(bfunit_offsets::COG_INVALID), 1);
        ok &= write(at(bfunit_offsets::TURN_COSTS_EXTRA), 1);
        ok &= write(at(bfunit_offsets::AI_INFO_SHOWN), 4);
        ok &= low_byte_bool(unsafe { BFCOGGOAL_SAVE.hooked()(at(bfunit_offsets::COG_GOAL) as *const u32, signed) });
        ok &= write(at(bfunit_offsets::TRAVEL_DIRECTION), 4);
        ok &= write(at(bfunit_offsets::DESTINATION), 0xc);
        ok &= write(at(bfunit_offsets::STEP_REMAINDER), 4);
        ok &= bs_call::save(at(bfunit_offsets::BS_CALL), file);

        let steps = TargetList::of_unit(self.0).positions();
        let count = steps.len() as u32;
        ok &= write(&count as *const u32 as u32, 4);
        for step in &steps {
            for word in step {
                ok &= write(word as *const i32 as u32, 4);
            }
        }

        ok &= write(at(bfunit_offsets::GUEST_SPEED_VARIATION), 1);
        ok &= write(at(bfunit_offsets::PLACED_AS_ENTITY), 1);
        ok &= write(at(bfunit_offsets::VERTICAL_DIRECTION), 4);
        ok &= MoveMod::of_unit(self.0).save(file);
        ok &= unsafe { write_file_string(signed, at(bfunit_offsets::MOVE_TARGET_BEGIN) as *const RawString) };
        ok &= write(at(bfunit_offsets::ANIM_SPEED_PERCENT), 2);
        let base = unsafe { save_entity(self.0, signed) };
        base & ok
    }

    /// `BFUnit::load(file, version)` (`0x004547cc`). A failure ends the load at the next checkpoint: after the
    /// movement block's first reads, its destination words, its path count and each path step, and before `BFEntity`'s
    /// part. A save older than [`FIRST_VERSION_WITH_WORLD_DESTINATION`] carries the destination as a tile.
    pub fn load(self, file: u32, version: u32) -> bool {
        #[cfg(feature = "reimplementation-tests")]
        if let Some(answer) = super::live_support::intercept::load(self.0, version) {
            return answer;
        }
        let bytes = file as *const u8;
        let words = file as *const u32;
        let read = |address: u32, size: u32| unsafe { read_file_bytes(address as *mut u8, size, bytes) };
        let at = |offset: u32| self.address(offset);
        let gates = LoadGates::for_version(version);
        let mut ok = true;
        if gates.moving_flags {
            ok &= read(at(bfunit_offsets::FINISHED), 1);
            ok &= read(at(bfunit_offsets::MOVING), 1);
        }
        if gates.movement {
            ok &= read(at(bfunit_offsets::SPEED), 4);
            ok &= read(at(bfunit_offsets::COG_INVALID), 1);
            ok &= read(at(bfunit_offsets::TURN_COSTS_EXTRA), 1);
            ok &= read(at(bfunit_offsets::AI_INFO_SHOWN), 4);
            ok &= unsafe { BFCOGGOAL_LOAD.hooked()(at(bfunit_offsets::COG_GOAL) as *const u32, words, version) };
            if !ok {
                return false;
            }
            ok &= read(at(bfunit_offsets::TRAVEL_DIRECTION), 4);
            // The three words double as the destination tile of old saves and as each path step read below.
            let mut position = no_position();
            let position_at = position.as_mut_ptr() as u32;
            if version < FIRST_VERSION_WITH_WORLD_DESTINATION {
                ok &= read(position_at, 4);
                ok &= read(position_at + 4, 4);
                let tile: [i32; 3] = get_from_memory(position_at);
                let mut world = [0i32; 3];
                let result = unsafe { TILE_TO_WORLD.hooked()(map(), world.as_mut_ptr(), tile.as_ptr(), TILE_CENTRE.as_ptr()) };
                self.write(bfunit_offsets::DESTINATION, get_from_memory::<[i32; 3]>(result));
            } else {
                ok &= read(at(bfunit_offsets::DESTINATION), 0xc);
            }
            ok &= read(at(bfunit_offsets::STEP_REMAINDER), 4);
            if !ok {
                return false;
            }
            ok &= bs_call::load(at(bfunit_offsets::BS_CALL), file, version);
            let mut count = 0i32;
            ok &= read(std::ptr::addr_of_mut!(count) as u32, 4);
            if !ok {
                return false;
            }
            let steps = TargetList::of_unit(self.0);
            unsafe { steps.clear(&mut VanillaPool) };
            for _ in 0..count.max(0) {
                ok &= read(position_at, 4);
                ok &= read(position_at + 4, 4);
                if gates.path_step_height {
                    ok &= read(position_at + 8, 4);
                }
                if !ok {
                    return false;
                }
                unsafe { steps.push_back(&mut VanillaPool, get_from_memory(position_at)) };
            }
        }
        if gates.guest_speed_variation {
            ok &= read(at(bfunit_offsets::GUEST_SPEED_VARIATION), 1);
            if self.read::<u8>(bfunit_offsets::GUEST_SPEED_VARIATION) > FIELD_204_LIMIT {
                self.write(bfunit_offsets::GUEST_SPEED_VARIATION, 0u8);
            }
        }
        if gates.placed_as_entity {
            ok &= read(at(bfunit_offsets::PLACED_AS_ENTITY), 1);
        }
        if gates.vertical_direction_and_move_mod {
            ok &= read(at(bfunit_offsets::VERTICAL_DIRECTION), 4);
            ok &= MoveMod::of_unit(self.0).load(file, version);
        }
        if gates.move_target {
            ok &= unsafe { read_file_string(bytes, at(bfunit_offsets::MOVE_TARGET_BEGIN) as *const RawString) };
        }
        if gates.anim_speed {
            ok &= read(at(bfunit_offsets::ANIM_SPEED_PERCENT), 2);
        }
        if !ok {
            return false;
        }
        unsafe { load_entity(self.0, bytes, version) }
    }

    /// `BFUnit::initAmbientAnims(list, section)` (`0x004f5465`): fills an empty ambient list (the entity type's own
    /// when `list` is null) from the type's config `section` (`AmbientAnims` when null), which holds one name and two
    /// levels per entry.
    pub fn init_ambient_anims(self, list: u32, section: *const i8) {
        let entity_type: u32 = self.read(ENTITY_TYPE);
        if entity_type == 0 {
            return;
        }
        let list = if list == 0 { entity_type + TYPE_AMBIENT_LIST } else { list };
        let section = if section.is_null() { DEFAULT_AMBIENT_SECTION.as_ptr() } else { section };
        let config = if get_from_memory::<u32>(entity_type + TYPE_CONFIG_PRESENT) == 0 { 0 } else { entity_type + TYPE_CONFIG };
        let length = (get_from_memory::<u32>(list + 4).wrapping_sub(get_from_memory(list)) as i32) / AMBIENT_ENTRY_SIZE as i32;
        if length != 0 || config == 0 {
            return;
        }
        let mut levels = [0u32; 3];
        let mut names = [0u32; 3];
        crate::bfconfigfile::get_int_list(config, levels.as_mut_ptr() as u32, section as u32, INT_LIST_KEY);
        crate::bfconfigfile::get_string_list(config, names.as_mut_ptr() as u32, section as u32, STRING_LIST_KEY);
        let level_count = (levels[1].wrapping_sub(levels[0]) as i32) >> 2;
        let name_count = (names[1].wrapping_sub(names[0]) as i32) >> 2;
        if level_count != 0 && name_count != 0 && level_count == name_count.wrapping_mul(2) {
            for index in 0..name_count as u32 {
                let name = VanillaString::from_bytes(&c_string_bytes(get_from_memory(names[0] + index * 4)));
                let [begin, end, capacity] = name.words();
                let entry = [get_from_memory(levels[0] + index * 8), get_from_memory(levels[0] + index * 8 + 4), begin, end, capacity];
                let tail: u32 = get_from_memory(list + 4);
                if tail == get_from_memory::<u32>(list + 8) {
                    std_vectors::ambient_insert_n(list, tail, entry.as_ptr() as u32, 1);
                } else {
                    std_vectors::ambient_construct(tail, entry.as_ptr() as u32);
                    save_to_memory(list + 4, get_from_memory::<u32>(list + 4) + AMBIENT_ENTRY_SIZE);
                }
            }
        }
        // Vanilla calls this slot of the type after parsing and ignores the answer.
        let notify = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> u32>(self.read(ENTITY_TYPE), TYPE_SLOT_AMBIENT) };
        unsafe { notify(self.read(ENTITY_TYPE)) };
        std_vectors::free_buffer(names.as_ptr() as u32, std_vectors::WORD_SIZE);
        std_vectors::free_buffer(levels.as_ptr() as u32, std_vectors::WORD_SIZE);
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn constructor(this: *const u32, entity_type: u32) -> *const u32 {
        unsafe { BFUnit(this as u32).construct(entity_type) };
        this
    }

    /// Callers ignore `EAX`.
    #[detour(DESTRUCTOR_0)]
    unsafe extern "thiscall" fn destructor(this: *const u32) -> *const u32 {
        unsafe { BFUnit(this as u32).destruct() };
        this
    }

    #[detour(DESTRUCTOR_1)]
    unsafe extern "thiscall" fn deleting_destructor(this: *const u32, flags: u8) -> *const u32 {
        unsafe { BFUnit(this as u32).delete(flags) };
        this
    }

    #[detour(INIT)]
    unsafe extern "thiscall" fn init_unit(this: *const u32, flag: bool) {
        BFUnit(this as u32).init(flag)
    }

    #[detour(INIT_AFTER_LOAD)]
    unsafe extern "thiscall" fn init_after_load(this: *const u32, _version: u32) -> u32 {
        BFUnit(this as u32).init_after_load();
        1
    }

    #[detour(MORPH)]
    unsafe extern "thiscall" fn morph(this: *const u32, entity_type: *const u32, flag: bool) {
        BFUnit(this as u32).morph(entity_type as u32, flag)
    }

    #[detour(CLEAR_STATE_VARIABLES)]
    unsafe extern "thiscall" fn clear_state_variables(this: *const u32) {
        BFUnit(this as u32).clear_state_variables_base()
    }

    #[detour(ADD_TO_MAP)]
    unsafe extern "thiscall" fn add_to_map(this: *const u32) -> bool {
        BFUnit(this as u32).add_to_map()
    }

    #[detour(REMOVE_FROM_MAP)]
    unsafe extern "thiscall" fn remove_from_map(this: *const u32, keep: bool) {
        BFUnit(this as u32).remove_from_map(keep)
    }

    #[detour(SAVE)]
    unsafe extern "thiscall" fn save(this: *const u32, file: *const u32) -> bool {
        BFUnit(this as u32).save(file as u32)
    }

    #[detour(LOAD)]
    unsafe extern "thiscall" fn load(this: *const u32, file: *const u32, version: u32) -> bool {
        BFUnit(this as u32).load(file as u32, version)
    }

    #[detour(INIT_AMBIENT_ANIMS)]
    unsafe extern "thiscall" fn init_ambient_anims(this: *const u32, list: *const u32, section: *const i8) {
        BFUnit(this as u32).init_ambient_anims(list as u32, section)
    }

    /// Real vanilla bodies for the live battery's "real" pole, valid in every profile.
    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        pub(crate) fn constructor(this: u32, entity_type: u32) {
            unsafe { super::CONSTRUCTOR_DETOUR.call(this as *const u32, entity_type) };
        }
        pub(crate) fn destructor(this: u32) {
            crate::bfunit::movement::delete_own_object(this);
            unsafe { super::DESTRUCTOR_0_DETOUR.call(this as *const u32) };
        }
        pub(crate) fn deleting_destructor(this: u32, flags: u8) {
            crate::bfunit::movement::delete_own_object(this);
            unsafe { super::DESTRUCTOR_1_DETOUR.call(this as *const u32, flags) };
        }
        /// Runs `body` with `.vanilla()` reaching vanilla's own constructor and destructors.
        pub(crate) fn with_vanilla_lifecycle<R>(body: impl FnOnce() -> R) -> R {
            unsafe {
                super::CONSTRUCTOR_DETOUR.disable().expect("disable constructor detour");
                super::DESTRUCTOR_0_DETOUR.disable().expect("disable unit destructor detour");
                super::DESTRUCTOR_1_DETOUR.disable().expect("disable unit deleting destructor detour");
            }
            let result = body();
            unsafe {
                super::CONSTRUCTOR_DETOUR.enable().expect("enable constructor detour");
                super::DESTRUCTOR_0_DETOUR.enable().expect("enable unit destructor detour");
                super::DESTRUCTOR_1_DETOUR.enable().expect("enable unit deleting destructor detour");
            }
            result
        }
        pub(crate) fn init(this: u32, flag: bool) {
            unsafe { super::INIT_DETOUR.call(this as *const u32, flag) }
        }
        pub(crate) fn init_after_load(this: u32, version: u32) -> u32 {
            unsafe { super::INIT_AFTER_LOAD_DETOUR.call(this as *const u32, version) }
        }
        pub(crate) fn morph(this: u32, entity_type: u32, flag: bool) {
            unsafe { super::MORPH_DETOUR.call(this as *const u32, entity_type as *const u32, flag) }
        }
        pub(crate) fn clear_state_variables(this: u32) {
            unsafe { super::CLEAR_STATE_VARIABLES_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn add_to_map(this: u32) -> bool {
            unsafe { super::ADD_TO_MAP_DETOUR.call(this as *const u32) }
        }
        pub(crate) fn remove_from_map(this: u32, keep: bool) {
            unsafe { super::REMOVE_FROM_MAP_DETOUR.call(this as *const u32, keep) }
        }
        pub(crate) fn save(this: u32, file: u32) -> bool {
            crate::bfunit::movement::with_vanilla_movement(|| unsafe { super::SAVE_DETOUR.call(this as *const u32, file as *const u32) })
        }
        pub(crate) fn load(this: u32, file: u32, version: u32) -> bool {
            crate::bfunit::movement::with_vanilla_movement(|| unsafe { super::LOAD_DETOUR.call(this as *const u32, file as *const u32, version) })
        }
        pub(crate) fn init_ambient_anims(this: u32, list: u32, section: *const i8) {
            unsafe { super::INIT_AMBIENT_ANIMS_DETOUR.call(this as *const u32, list as *const u32, section) }
        }
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfunit lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use detours::test_real;

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_parts_switch_on_at_their_versions() {
        let at = LoadGates::for_version;
        assert!(!at(0xf).moving_flags && at(0x10).moving_flags);
        assert!(!at(0x22).movement && at(0x23).movement);
        assert!(!at(0x2d).guest_speed_variation && at(0x2e).guest_speed_variation);
        assert!(!at(0x3d).placed_as_entity && at(0x3e).placed_as_entity);
        assert!(!at(0x53).path_step_height && at(0x54).path_step_height);
        assert!(!at(0x53).vertical_direction_and_move_mod && at(0x54).vertical_direction_and_move_mod);
        assert!(!at(0x54).move_target && at(0x55).move_target);
        assert!(!at(0x61).anim_speed && at(0x62).anim_speed);
    }

    #[test]
    fn enrolment_needs_the_type_the_manager_and_a_multiple_of_the_modulus() {
        assert_eq!(initial_field_200(true, true, true, 10, 0), 1);
        assert_eq!(initial_field_200(true, true, true, 10, 5), 1);
        assert_eq!(initial_field_200(true, true, true, 11, 5), 0);
        assert_eq!(initial_field_200(true, false, true, 10, 5), 0);
        assert_eq!(initial_field_200(true, true, false, 10, 5), 0);
        assert_eq!(initial_field_200(false, true, true, 10, 5), 0);
        assert_eq!(initial_field_200(true, true, true, 0x8000_0000, u32::MAX), 1);
    }
}
