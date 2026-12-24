//! The constructors and destructors of `BFWorldMgr` and `ZTWorldMgr`. Every container, sound and animation in the
//! object is allocated and freed through vanilla's allocators.
//!
//! `BFMap`'s constructor (`0x4625af`) and destructor (`0x57cf19`) stay vanilla. The destructor releases the game's
//! shared water animation sets as well as the map.

use std::ffi::c_void;

use openzt_detour::{
    generated::{
        bfmap::CONSTRUCTOR as BFMAP_CONSTRUCTOR,
        bfworldmgr::{CONSTRUCTOR as BFWORLD_CONSTRUCTOR, DESTRUCTOR as BFWORLD_DESTRUCTOR},
        gxlleanimset::ACQUIRE as ANIM_SET_ACQUIRE,
        msvc_std_vectorgxmixerlink::PUSH_BACK_0X40DFE1 as PUSH_LINK,
        standalone::OPERATOR_DELETE,
        ztcheat::CLEAR as ZTCHEAT_CLEAR,
        ztworldmgr::{CONSTRUCTOR as WORLD_CONSTRUCTOR, DESTRUCTOR_0 as WORLD_DESTRUCTOR},
    },
    FunctionDef,
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use super::BFWorldMgr;
use crate::{
    bfinifile, gxlleanim, gxmixer,
    globals::get_module_base,
    sound::{sndsound, Sound},
    std_trees, std_vectors,
    util::{function_at, get_from_memory, ref_from_memory, save_to_memory},
    vanilla_rbtree::{rb_increment, rb_tree_clear, rb_tree_destroy, MAP_NODE_SIZE},
    vanilla_string::VanillaString,
};

/// `BFMap::~BFMap`, which has no `generated.rs` entry.
const BFMAP_DESTRUCTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32)> = FunctionDef::new(0x0057_cf19);

const BF_WORLD_MGR_VTABLE_RVA: u32 = 0x0063_0c50 - 0x40_0000;
const ZT_WORLD_MGR_VTABLE_RVA: u32 = 0x0063_0cac - 0x40_0000;
/// The `BFEventListenerInterface` base's vtable at `+0xb0`, then `ZTWorldMgr`'s override of it.
const LISTENER_VTABLE_RVA: u32 = 0x0063_21a4 - 0x40_0000;
const WORLD_LISTENER_VTABLE_RVA: u32 = 0x0063_50e8 - 0x40_0000;
const SOUND_MANAGER_RVA: u32 = 0x0063_80a8 - 0x40_0000;
const SMILE_ANI_RVA: u32 = 0x0064_44ac - 0x40_0000;
const FROWN_ANI_RVA: u32 = 0x0064_4490 - 0x40_0000;
const SMILE_WAV_RVA: u32 = 0x0064_44dc - 0x40_0000;
const FROWN_WAV_RVA: u32 = 0x0064_44c8 - 0x40_0000;
/// The `std::map` of trick sounds `playTrickSound` fills, `{head, size}`.
pub(crate) const TRICK_SOUND_MAP_RVA: u32 = 0x0064_eb78 - 0x40_0000;

const BFMAP: u32 = 0x8;
const TYPES: u32 = 0x80;
const TYPE_TREE_A: u32 = 0x8c;
const TYPE_VECTOR: u32 = 0x98;
const TYPE_TREE_B: u32 = 0xa4;
const LISTENER: u32 = 0xb0;
const EVENTS: u32 = 0xb4;
const EVENT_SIZE: u32 = 0x1c;
const SMILE_MIXER: u32 = 0xc0;
const FROWN_MIXER: u32 = 0x128;
const SMILE_ANIMS: u32 = 0x190;
const FROWN_ANIMS: u32 = 0x1b8;
const SMILE_SOUND: u32 = 0x1e0;
const FROWN_SOUND: u32 = 0x1e8;
const ANIMATED_WATER: u32 = 0x1f0;
const WATER_EFFECT_TYPE: u32 = 0x1f4;
const WATER_EFFECTS: u32 = 0x1f8;
const PLAY_TIME: u32 = 0x204;
const AMBIENT_EFFECTS: u32 = 0x20c;
const PAIR_SIZE: u32 = 8;
const WATER_EFFECT_COUNT: u32 = 100;
/// An animation set's vector of `GXLLEAnim`s.
const SET_ANIMS: u32 = 0x10;

fn address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `BFWorldMgr::BFWorldMgr` (`0x0046285b`): the map, two empty type trees and two empty vectors. Returns `this`.
pub(crate) fn construct_bf_world_mgr(this: u32) -> u32 {
    save_to_memory(this + 0x4, 0u8);
    crate::bfmgr::destruct(this);
    unsafe { BFMAP_CONSTRUCTOR.original()((this + BFMAP) as *const u32) };
    save_to_memory(this + TYPES, [0u32; 3]);
    // Both trees' comparator bytes are the top byte of `this`, left on vanilla's stack.
    std_trees::construct_tree24(this + TYPE_TREE_A, (this >> 24) as u8);
    save_to_memory(this + TYPE_VECTOR, [0u32; 3]);
    std_trees::construct_tree24(this + TYPE_TREE_B, (this >> 24) as u8);
    save_to_memory(this, address(BF_WORLD_MGR_VTABLE_RVA));
    this
}

/// `BFWorldMgr`'s destructor without the free (`0x0057d085`, and `0x005fe9b2`'s body): the type containers, the map,
/// then `BFMgr`'s vtable. The entity types themselves are the caller's.
pub(crate) fn destruct_bf_world_mgr(this: u32) {
    rb_tree_destroy(this + TYPE_TREE_B, MAP_NODE_SIZE);
    std_vectors::free_buffer(this + TYPE_VECTOR, std_vectors::WORD_SIZE);
    rb_tree_destroy(this + TYPE_TREE_A, MAP_NODE_SIZE);
    std_vectors::free_buffer(this + TYPES, std_vectors::WORD_SIZE);
    unsafe { BFMAP_DESTRUCTOR.original()((this + BFMAP) as *const u32) };
    crate::bfmgr::destruct(this);
}

/// Loads the animation set at `set`, whose words the constructor has not written yet.
fn construct_anim_set(set: u32, name_rva: u32) {
    save_to_memory(set + SET_ANIMS, [0u32; 3]);
    save_to_memory(set + 0x1c, 0u32);
    save_to_memory(set + 0x20, 0u32);
    save_to_memory(set + 0x24, [0u8; 2]);
    unsafe { ANIM_SET_ACQUIRE.original()(set as *const c_void, address(name_rva) as *const u8) };
}

fn destruct_anim_set(set: u32) {
    gxlleanim::release_set(set);
    let mut anim: u32 = get_from_memory(set + SET_ANIMS);
    while anim != get_from_memory::<u32>(set + SET_ANIMS + 4) {
        gxlleanim::destruct_anim(anim);
        anim += gxlleanim::ANIM_SIZE;
    }
    std_vectors::free_buffer(set + SET_ANIMS, gxlleanim::ANIM_SIZE);
}

/// Makes `mixer`'s base links the single animation set `set`, through temporaries as vanilla does.
fn set_single_link(mixers: [(u32, u32); 2]) {
    let mut links = [[0u32; 3]; 2];
    let mut vectors = [[0u32; 3]; 2];
    for (index, (_, set)) in mixers.into_iter().enumerate() {
        let link = links[index].as_mut_ptr() as u32;
        gxmixer::construct_link(link, set, 0, 0);
        unsafe { PUSH_LINK.original()(vectors[index].as_mut_ptr(), link as *const i32) };
    }
    for (index, (mixer, _)) in mixers.into_iter().enumerate() {
        gxmixer::set_base(mixer, vectors[index].as_mut_ptr() as u32, false);
    }
    for (mixer, _) in mixers {
        unsafe { gxmixer::update(mixer, 0, 0) };
    }
    for index in [1, 0] {
        std_vectors::mixer_links_destroy(vectors[index].as_mut_ptr() as u32);
        std_vectors::mixer_link_release(links[index].as_mut_ptr() as u32);
    }
}

/// `ZTWorldMgr::ZTWorldMgr` (`0x004611d4`). Returns `this`.
pub(crate) fn construct_zt_world_mgr(this: u32) -> u32 {
    construct_bf_world_mgr(this);
    save_to_memory(this + LISTENER, address(LISTENER_VTABLE_RVA));
    save_to_memory(this + EVENTS, [0u32; 3]);
    gxmixer::construct(this + SMILE_MIXER);
    gxmixer::construct(this + FROWN_MIXER);
    construct_anim_set(this + SMILE_ANIMS, SMILE_ANI_RVA);
    construct_anim_set(this + FROWN_ANIMS, FROWN_ANI_RVA);
    for (sound, name_rva) in [(this + SMILE_SOUND, SMILE_WAV_RVA), (this + FROWN_SOUND, FROWN_WAV_RVA)] {
        let manager: u32 = get_from_memory(address(SOUND_MANAGER_RVA));
        sndsound::construct(sound);
        Sound(sound).attempt(manager, address(name_rva) as *const i8);
    }
    save_to_memory(this + ANIMATED_WATER, 0u8);
    save_to_memory(this + WATER_EFFECT_TYPE, 0u32);
    save_to_memory(this + WATER_EFFECTS, [0u32; 3]);
    save_to_memory(this + AMBIENT_EFFECTS, [0u32; 3]);
    save_to_memory(this, address(ZT_WORLD_MGR_VTABLE_RVA));
    save_to_memory(this + LISTENER, address(WORLD_LISTENER_VTABLE_RVA));
    unsafe { ref_from_memory::<BFWorldMgr>(this as *const u32) }.sort_types();

    set_single_link([(this + SMILE_MIXER, this + SMILE_ANIMS), (this + FROWN_MIXER, this + FROWN_ANIMS)]);
    Sound(this + SMILE_SOUND).set_base_attenuation(1200);
    Sound(this + FROWN_SOUND).set_base_attenuation(1000);

    // `resize(100, {0, 0})` of the empty water effect vector.
    let bytes = WATER_EFFECT_COUNT * PAIR_SIZE;
    let effects = std_vectors::allocate(bytes);
    unsafe { std::ptr::write_bytes(effects as *mut u8, 0, bytes as usize) };
    save_to_memory(this + WATER_EFFECTS, [effects, effects + bytes, effects + bytes]);

    let section = VanillaString::new("AI");
    let key = VanillaString::new("animatedwater");
    if bfinifile::read(section.as_ptr() as u32, key.as_ptr() as u32, 1) != 0 {
        save_to_memory(this + ANIMATED_WATER, 1u8);
    }
    save_to_memory(this + PLAY_TIME, [0u32; 2]);
    this
}

fn call_virtual(object: u32, slot: u32) {
    let target: u32 = get_from_memory(get_from_memory::<u32>(object) + slot);
    unsafe { function_at::<unsafe extern "thiscall" fn(u32)>(target)(object) };
}

fn delete_virtual(object: u32) {
    let target: u32 = get_from_memory(get_from_memory::<u32>(object));
    unsafe { function_at::<unsafe extern "thiscall" fn(u32, u8)>(target)(object, 1) };
}

/// Stops (vtable `+0x60`) and deletes every trick sound, then empties the map.
fn destroy_trick_sounds() {
    let map = address(TRICK_SOUND_MAP_RVA);
    let mut node: u32 = get_from_memory(get_from_memory::<u32>(map) + 0x8);
    while node != get_from_memory::<u32>(map) {
        call_virtual(get_from_memory(node + 0x14), 0x60);
        let sound: u32 = get_from_memory(node + 0x14);
        if sound != 0 {
            delete_virtual(sound);
        }
        node = rb_increment(node);
    }
    rb_tree_clear(map, MAP_NODE_SIZE);
}

/// `ZTWorldMgr::~ZTWorldMgr` (`0x0057cce9`): the cheats, trick sounds and item types, the manager's own containers,
/// sounds and animations, then the `BFWorldMgr` base. The object's own memory is the caller's.
pub(crate) fn destruct_zt_world_mgr(this: u32) {
    save_to_memory(this, address(ZT_WORLD_MGR_VTABLE_RVA));
    save_to_memory(this + LISTENER, address(WORLD_LISTENER_VTABLE_RVA));
    unsafe { ZTCHEAT_CLEAR.original()() };
    destroy_trick_sounds();
    crate::ztitem::unload_type_members();
    std_vectors::free_buffer(this + AMBIENT_EFFECTS, PAIR_SIZE);
    std_vectors::free_buffer(this + WATER_EFFECTS, PAIR_SIZE);
    sndsound::destruct(this + FROWN_SOUND, 0);
    sndsound::destruct(this + SMILE_SOUND, 0);
    destruct_anim_set(this + FROWN_ANIMS);
    destruct_anim_set(this + SMILE_ANIMS);
    unsafe {
        crate::bfentity::destroy_mixer(this + FROWN_MIXER);
        crate::bfentity::destroy_mixer(this + SMILE_MIXER);
    }
    std_vectors::free_buffer(this + EVENTS, EVENT_SIZE);
    destruct_bf_world_mgr(this);
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(BFWORLD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn bf_world_mgr_constructor(this: *const u32) -> *const u32 {
        construct_bf_world_mgr(this as u32) as *const u32
    }

    #[detour(BFWORLD_DESTRUCTOR)]
    unsafe extern "thiscall" fn bf_world_mgr_destructor(this: *const u32, delete_flag: u32) -> *const u32 {
        destruct_bf_world_mgr(this as u32);
        if delete_flag & 1 != 0 {
            unsafe { OPERATOR_DELETE.original()(this as u32) };
        }
        this
    }

    #[detour(WORLD_CONSTRUCTOR)]
    unsafe extern "thiscall" fn zt_world_mgr_constructor(this: *const u32) -> *const u32 {
        construct_zt_world_mgr(this as u32) as *const u32
    }

    #[detour(WORLD_DESTRUCTOR)]
    unsafe extern "thiscall" fn zt_world_mgr_destructor(this: *const u32) -> *const u32 {
        destruct_zt_world_mgr(this as u32);
        this
    }
}

pub(super) fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise world manager lifecycle detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(super) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
