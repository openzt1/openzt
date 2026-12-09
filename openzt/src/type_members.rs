//! Reimplementation of the twelve concrete entity-type `loadTypeMembers` boot loaders
//! (`type-config-loaders-plan.md` stage 8).
//!
//! Each `loadTypeMembers` scans `BFResource::find` for its class's `.cfg` manifests (and, for
//! scenery, buildings and animals, its `.ucs`/`.ucb`/`.uca` user-content files), checks whether
//! each `(class, type, subtype)` is already registered in `GLOBAL_ZTWorldMgr` via
//! `BFEntityType::checkType`, and either updates the existing type via `BFEntityType::setType`
//! or allocates a new instance with vanilla's `operator_new`, constructs it through its
//! `.hooked()` constructor, and registers it via `BFWorldMgr::addType` (vtable `+0x8`).
//!
//! Ported detours (12):
//! - `ZTAmbientType::loadTypeMembers` (`0x0051ca20`)
//! - `ZTFoodType::loadTypeMembers` (`0x004653d6`)
//! - `ZTPathType::loadTypeMembers` (`0x00465a0a`)
//! - `ZTGuestType::loadTypeMembers` (`0x005213de`)
//! - `ZTRubbleType::loadTypeMembers` (`0x0051ce38`)
//! - `ZTTankFilterType::loadTypeMembers` (`0x0051d8b0`)
//! - `ZTFenceType::loadTypeMembers` (`0x004606f3`)
//! - `ZTTankWallType::loadTypeMembers` (`0x0051d2fe`)
//! - `ZTSceneryType::loadTypeMembers` (`0x0051b091`)
//! - `ZTBuildingType::loadTypeMembers` (`0x0045e8f2`)
//! - `ZTAnimalType::loadTypeMembers` (`0x004be6ff`)
//! - `ZTStaffType::loadTypeMembers` (`0x0051b581`)
//!
//! Left vanilla (per stage 0 decision):
//! - `ZTItem::loadTypeMembers` (`0x00464b90`): `ZTItem` has no per-class plan and zero types in
//!   the stock install, so no live fixture or snapshot can cover it.
//!
//! Deliberate safety improvements over vanilla:
//! - `ZTAnimalType::loadTypeMembers` null-guards `animal` before reading `cNameID` (`+0x1ec`)
//!   when inserting into the global animal-ID map (`0x6386e0`); vanilla dereferences null if
//!   `isCastClass` fails.
//! - On duplicate `.uca` files in `ZTAnimalType::loadTypeMembers`, vanilla's `"f"` and `"y"`
//!   `setType` branches pass a dangling pointer (`local_4e4`) from the already-freed `.cfg`
//!   `ScratchConfig`, so `BFConfigFile::attempt` fails and leaves the existing config intact.
//!   The port passes `""` (`STR_EMPTY_RVA`) instead: safe (no use-after-free) and preserves the
//!   exact same behavior (leaves the existing config intact while updating `typeString`).
//! - `strip_uc_stem` bounds-checks the 4-byte extension strip instead of writing `*(end - 4) = 0`
//!   unchecked on paths shorter than 4 bytes.

use std::sync::atomic::{AtomicBool, Ordering};

use openzt_detour::generated::{
    bfconfigfile::{GET_KEYS, GET_STRING},
    bfentitytype::{CHECK_TYPE, SET_TYPE},
    bfresource::{FIND_0 as RESOURCE_FIND_PREFIX_SUFFIX, FIND_1 as RESOURCE_FIND_SUFFIX},
    standalone::OPERATOR_NEW,
    ztambienttype::{CONSTRUCTOR as ZTAMBIENTTYPE_CTOR, LOAD_TYPE_MEMBERS as AMBIENT_LOAD_TYPE_MEMBERS},
    ztanimaltype::{CONSTRUCTOR as ZTANIMALTYPE_CTOR, LOAD_TYPE_MEMBERS as ANIMAL_LOAD_TYPE_MEMBERS},
    ztbuildingtype::{CONSTRUCTOR as ZTBUILDINGTYPE_CTOR, LOAD_TYPE_MEMBERS as BUILDING_LOAD_TYPE_MEMBERS},
    ztfencetype::{CONSTRUCTOR as ZTFENCETYPE_CTOR, LOAD_TYPE_MEMBERS as FENCE_LOAD_TYPE_MEMBERS},
    ztfoodtype::{CONSTRUCTOR as ZTFOODTYPE_CTOR, LOAD_TYPE_MEMBERS as FOOD_LOAD_TYPE_MEMBERS},
    ztguesttype::{CONSTRUCTOR as ZTGUESTTYPE_CTOR, LOAD_TYPE_MEMBERS as GUEST_LOAD_TYPE_MEMBERS},
    ztguidetype::CONSTRUCTOR as ZTGUIDETYPE_CTOR,
    zthelicoptertype::CONSTRUCTOR as ZTHELICOPTERTYPE_CTOR,
    ztkeepertype::CONSTRUCTOR as ZTKEEPERTYPE_CTOR,
    ztmainttype::CONSTRUCTOR as ZTMAINTTYPE_CTOR,
    ztpathtype::{CONSTRUCTOR as ZTPATHTYPE_CTOR, LOAD_TYPE_MEMBERS as PATH_LOAD_TYPE_MEMBERS},
    ztrubbletype::{CONSTRUCTOR as ZTRUBBLETYPE_CTOR, LOAD_TYPE_MEMBERS as RUBBLE_LOAD_TYPE_MEMBERS},
    ztscenerytype::{CONSTRUCTOR as ZTSCENERYTYPE_CTOR, LOAD_TYPE_MEMBERS as SCENERY_LOAD_TYPE_MEMBERS},
    ztstafftype::LOAD_TYPE_MEMBERS as STAFF_LOAD_TYPE_MEMBERS,
    zttankfiltertype::{CONSTRUCTOR as ZTTANKFILTERTYPE_CTOR, LOAD_TYPE_MEMBERS as TANKFILTER_LOAD_TYPE_MEMBERS},
    zttankwalltype::LOAD_TYPE_MEMBERS as TANKWALL_LOAD_TYPE_MEMBERS,
};
use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::vanilla_rbtree::{rb_map_find_or_insert, rb_tree_clear, walk_nodes};
use crate::vanilla_string::{c_string_bytes, object_bytes, VanillaString};

/// `GLOBAL_ZTWorldMgr` pointer cell (`0x00638040`) as an RVA from the `zoo.exe` base.
const GLOBAL_WORLD_MGR_RVA: u32 = 0x0023_8040;
/// `nullStartup` progress callback pointer cell (`0x00638140`) as an RVA.
const STARTUP_CALLBACK_RVA: u32 = 0x0023_8140;
/// `ZTAnimalType`'s global `std::map<u32, ZTAnimalType*>` (`0x006386e0`), 24-byte nodes.
const ANIMAL_ID_MAP_RVA: u32 = 0x0023_86e0;
const ANIMAL_ID_MAP_NODE_SIZE: u32 = 0x18;
/// `ZTAnimalType::cNameID` offset (`+0x1ec`) used as the key in `ANIMAL_ID_MAP_RVA`.
const ANIMAL_NAME_ID_OFFSET: u32 = 0x1ec;

/// `BFWorldMgr::addType` vtable slot (`+0x8`).
const WORLD_MGR_ADD_TYPE_SLOT: u32 = 0x8;
/// `BFEntityType::isCastClass` vtable slot (`+0x18`).
const ENTITY_TYPE_IS_CAST_CLASS_SLOT: u32 = 0x18;

/// `msvc_std::tree20::destroy` (`0x004f21c8`, renamed from `BFTile::meth_0x4f21c8`).
const TREE20_DESTROY_ADDRESS: u32 = 0x004f_21c8;

/// `ZTTankWallType::ZTTankWallType` (`0x0051d7dc`): named in live Ghidra, absent from `generated.rs`.
const ZTTANKWALLTYPE_CTOR: FunctionDef<unsafe extern "thiscall" fn(*const u32, *const u32, *const i32, *const u8) -> *const u32> =
    FunctionDef::new(0x0051_d7dc);

// Instance sizes passed to vanilla's `operator_new`.
const AMBIENT_TYPE_SIZE: u32 = 0x120;
const FOOD_TYPE_SIZE: u32 = 0x16c;
const PATH_TYPE_SIZE: u32 = 0x178;
const GUEST_TYPE_SIZE: u32 = 0x2e8;
const RUBBLE_TYPE_SIZE: u32 = 0x170;
const TANK_FILTER_TYPE_SIZE: u32 = 0x1a4;
const FENCE_TYPE_SIZE: u32 = 0x1a4;
const TANK_WALL_TYPE_SIZE: u32 = 0x1c4;
const SCENERY_TYPE_SIZE: u32 = 0x168;
const BUILDING_TYPE_SIZE: u32 = 0x254;
const ANIMAL_TYPE_SIZE: u32 = 0x49c;
const KEEPER_TYPE_SIZE: u32 = 0x218;
const GUIDE_TYPE_SIZE: u32 = 0x20c;
const MAINT_TYPE_SIZE: u32 = 0x214;
const HELICOPTER_TYPE_SIZE: u32 = 0x1fc;

// Startup-populated `CAST_*` `std::string` class-tag globals (RVAs).
const CAST_FENCE_RVA: u32 = 0x0023_8660;
const CAST_SCENERY_RVA: u32 = 0x0023_8670;
const CAST_BUILDING_RVA: u32 = 0x0023_8680;
const CAST_ANIMAL_RVA: u32 = 0x0023_8690;
const CAST_PATH_RVA: u32 = 0x0023_86a0;
const CAST_FOOD_RVA: u32 = 0x0023_86c0;
const CAST_GUEST_RVA: u32 = 0x0023_8700;
const CAST_STAFF_RVA: u32 = 0x0023_8710;
const CAST_TANKWALL_RVA: u32 = 0x0023_8720;
const CAST_AMBIENT_RVA: u32 = 0x0023_8740;
const CAST_TANKFILTER_RVA: u32 = 0x0023_87a0;
const CAST_RUBBLE_RVA: u32 = 0x0023_9100;

// String literal RVAs in `zoo.exe` (audited via `openzt/scripts/audit_data_constants.py`).
const STR_EMPTY_RVA: u32 = 0x0023_8084; // ""
const STR_FOOD_RVA: u32 = 0x0023_8844; // "food"
const STR_OTHER_RVA: u32 = 0x0023_8828; // "other"
const STR_SUBTYPE_F_RVA: u32 = 0x0023_9014; // "f"
const STR_SUBTYPE_Y_RVA: u32 = 0x0023_901c; // "y"
const STR_SUBTYPE_M_RVA: u32 = 0x0023_9020; // "m"
const STR_ANIMAL_RVA: u32 = 0x0023_9300; // "animal"
const STR_KEEPER_RVA: u32 = 0x0023_9308; // "keeper"
const STR_TRAINER_RVA: u32 = 0x0023_e324; // "trainer"
const STR_SCIENT_RVA: u32 = 0x0023_e32c; // "scient"
const STR_STAFF_RVA: u32 = 0x0023_e430; // "staff"
const STR_FILTER_RVA: u32 = 0x0023_f554; // "filter"
const STR_CFG_SUFFIX_RVA: u32 = 0x0023_f624; // ".cfg"
const STR_SLASH_SUBTYPES_RVA: u32 = 0x0023_f62c; // "/subtypes"
const STR_SUBTYPES_RVA: u32 = 0x0023_f638; // "subtypes"
const STR_UCS_SUFFIX_RVA: u32 = 0x0023_f660; // ".ucs"
const STR_UCB_SUFFIX_RVA: u32 = 0x0023_f668; // ".ucb"
const STR_UCA_SUFFIX_RVA: u32 = 0x0023_f670; // ".uca"
const STR_GUESTS_RVA: u32 = 0x0023_f688; // "guests"
const STR_SCENER_RVA: u32 = 0x0023_f690; // "scener"
const STR_PATHS_RVA: u32 = 0x0024_1608; // "paths"
const STR_FENCES_RVA: u32 = 0x0024_1610; // "fences"
const STR_BLDG_RVA: u32 = 0x0024_1624; // "bldg"
const STR_TOUR_RVA: u32 = 0x0024_326c; // "tour"
const STR_MAINT_RVA: u32 = 0x0024_3274; // "maint"
const STR_AMBIENT_RVA: u32 = 0x0024_327c; // "ambient"
const STR_RUBBLE_RVA: u32 = 0x0024_3284; // "rubble"
const STR_HELICOPTER_RVA: u32 = 0x0024_328c; // "helicopter"
const STR_TWALL_RVA: u32 = 0x0024_3298; // "twall"

#[inline]
fn rva(offset: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + offset
}

#[inline]
fn world_mgr() -> u32 {
    get_from_memory::<u32>(rva(GLOBAL_WORLD_MGR_RVA))
}

#[inline]
unsafe fn call_startup_progress() {
    let cb = get_from_memory::<u32>(rva(STARTUP_CALLBACK_RVA));
    if cb != 0 {
        let f: unsafe extern "cdecl" fn() = unsafe { function_at(cb) };
        unsafe { f() };
    }
}

/// Vanilla `BFResource::find` result set (`std::set<const char*>`), destroyed via vanilla's
/// `msvc_std::tree20::destroy` (`0x4f21c8`) on drop.
struct ResourceSet {
    words: Box<[u32; 3]>,
}

impl ResourceSet {
    unsafe fn find_prefix_suffix(prefix_rva: u32, suffix_rva: u32) -> Self {
        let set = Self { words: Box::new([0; 3]) };
        unsafe {
            RESOURCE_FIND_PREFIX_SUFFIX.original()(
                set.words.as_ptr() as *const std::ffi::c_void,
                rva(prefix_rva),
                rva(suffix_rva),
            );
        }
        set
    }

    unsafe fn find_suffix(suffix_rva: u32) -> Self {
        let set = Self { words: Box::new([0; 3]) };
        unsafe {
            RESOURCE_FIND_SUFFIX.original()(set.words.as_ptr() as *const std::ffi::c_void, rva(suffix_rva));
        }
        set
    }

    /// Collects the `const char*` filename pointers in RB-tree in-order sequence.
    fn path_ptrs(&self) -> Vec<u32> {
        let head = self.words[0];
        if head == 0 {
            return Vec::new();
        }
        walk_nodes(head).map(|node| get_from_memory::<u32>(node + 0x10)).collect()
    }
}

impl Drop for ResourceSet {
    fn drop(&mut self) {
        let destroy: unsafe extern "thiscall" fn(u32) = unsafe { function_at(TREE20_DESTROY_ADDRESS) };
        unsafe { destroy(self.words.as_ptr() as u32) };
    }
}

/// Reads `BFConfigFile::getKeys(config, section_cstr)` and returns the `const char*` pointers
/// (which remain owned by `config` until `config.release()`).
unsafe fn config_keys(config: &ScratchConfig, section_cstr: *const u8) -> Vec<u32> {
    let mut keys = PoolVec::four_byte_elements();
    unsafe { GET_KEYS.original()(config.address() as *const u32, keys.out_pointer() as *const u32, section_cstr) };
    let begin = keys.begin();
    let end = keys.end();
    if begin == 0 || end <= begin {
        return Vec::new();
    }
    (begin..end).step_by(4).map(get_from_memory::<u32>).collect()
}

/// Reads `BFConfigFile::getString(config, section, key, &out_ptr)`. Vanilla overwrites `out_ptr`
/// with the config-owned C string pointer when the key exists, leaving it pointing at `buf`
/// (initialized to `""`) when absent.
unsafe fn config_get_string(config: &ScratchConfig, section_cstr: u32, key_cstr: u32, buf: &mut [u8; 512]) -> *const u8 {
    buf[0] = 0;
    let mut out_ptr: u32 = buf.as_mut_ptr() as u32;
    unsafe {
        GET_STRING.original()(
            config.address() as *const u32,
            section_cstr as *const u32,
            key_cstr as *const u32,
            (&mut out_ptr as *mut u32) as *const u32,
        );
    }
    out_ptr as *const u8
}

/// Calls `BFEntityType::checkType(&class_str, type_cstr, subtype_cstr)`.
#[inline]
unsafe fn check_type(class_str: &VanillaString, type_cstr: u32, subtype_cstr: u32) -> u32 {
    unsafe { CHECK_TYPE.original()(class_str.as_ptr() as u32, type_cstr as *const u32, subtype_cstr as *const u32) }
}

/// Calls `BFEntityType::setType(existing, &type_name, ai_path_cstr)`.
#[inline]
unsafe fn set_type(existing: u32, type_name: &VanillaString, ai_path_cstr: *const u8) {
    unsafe { SET_TYPE.hooked()(existing as *const u32, type_name.as_ptr(), ai_path_cstr as *const i8) };
}

/// Calls `BFWorldMgr::addType` through `world_mgr`'s vtable (`+0x8`).
#[inline]
unsafe fn add_type(world: u32, entity_type: u32) -> u32 {
    let add: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(world, WORLD_MGR_ADD_TYPE_SLOT) };
    unsafe { add(world, entity_type) }
}

/// Allocates `size` bytes via vanilla's `operator_new` (`0x402a5a`, `.hooked()` so boot-time
/// hooks such as `alloc_poison` observe the allocation just as they do for vanilla callers).
#[inline]
unsafe fn allocate_type(size: u32) -> u32 {
    unsafe { OPERATOR_NEW.hooked()(size) as u32 }
}

/// Constructs a `VanillaString` from a NUL-terminated C string pointer.
#[inline]
fn string_from_cstr(cstr: u32) -> VanillaString {
    VanillaString::from_bytes(&c_string_bytes(cstr))
}

/// Constructs a `VanillaString` holding a copy of the startup `CAST_*` class tag at `tag_rva`.
#[inline]
fn class_tag_string(tag_rva: u32) -> VanillaString {
    VanillaString::from_bytes(&object_bytes(rva(tag_rva)))
}

/// Strips the 4-byte extension (`.ucs`/`.ucb`/`.uca`) and any leading path up to and including
/// the last `'/'` (matching vanilla's `*(end - 4) = 0`, `rfind("/")`, `erase(0, pos + 1)` when
/// `pos > 0`). Returns `None` if the input path is empty.
fn strip_uc_stem(path: &[u8]) -> Option<Vec<u8>> {
    if path.is_empty() {
        return None;
    }
    let without_ext = if path.len() >= 4 { &path[..path.len() - 4] } else { path };
    let stem = match without_ext.iter().rposition(|&b| b == b'/') {
        Some(pos) if pos > 0 => &without_ext[pos + 1..],
        _ => without_ext,
    };
    Some(stem.to_vec())
}

/// Concatenates `<cstr><suffix>` as a NUL-terminated byte vector (for `<key>/subtypes`).
fn concat_cstr_suffix(cstr: u32, suffix_rva: u32) -> Vec<u8> {
    let mut out = c_string_bytes(cstr);
    out.extend(c_string_bytes(rva(suffix_rva)));
    out.push(0);
    out
}

/// Calls a standard 4-argument entity-type constructor `(this, &type_name, &subtype, ai_path_cstr)`.
type TypeCtor = unsafe fn(u32, &VanillaString, &VanillaString, *const u8) -> u32;

// ---------------------------------------------------------------------------
// 1. ZTAmbientType::loadTypeMembers (0x0051ca20)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn ambient_load_type_members() -> bool {
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let class_str = class_tag_string(CAST_AMBIENT_RVA);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(STR_AMBIENT_RVA, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = false;

    for file_ptr in files.path_ptrs() {
        let file_bytes = c_string_bytes(file_ptr);
        let mut path_nul = file_bytes;
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            for key_ptr in keys {
                let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                // Vanilla passes `""` as subtype to `checkType` here, while the constructor takes `key_ptr`.
                let existing = unsafe { check_type(&class_str, class_cstr, rva(STR_EMPTY_RVA)) };
                if existing == 0 {
                    unsafe { call_startup_progress() };
                    let mem = unsafe { allocate_type(AMBIENT_TYPE_SIZE) };
                    let ty = if mem != 0 {
                        let key_str = string_from_cstr(key_ptr);
                        let type_str = string_from_cstr(class_cstr);
                        unsafe { ZTAMBIENTTYPE_CTOR.hooked()(mem as *const u32, type_str.as_ptr(), key_str.as_ptr() as *const i32, ai_ptr) as u32 }
                    } else {
                        0
                    };
                    if ty != 0 {
                        unsafe { add_type(world, ty) };
                    }
                } else {
                    unsafe { set_type(existing, &class_str, ai_ptr) };
                }
            }
            ok = true;
        }
    }

    drop(files);
    drop(class_str);
    unsafe {
        config.release();
        config.tear_down();
    }
    ok
}

// ---------------------------------------------------------------------------
// 2. ZTFoodType::loadTypeMembers (0x004653d6) & 3. ZTPathType::loadTypeMembers (0x00465a0a)
// ---------------------------------------------------------------------------

unsafe fn load_one_level_per_file(
    class_tag_rva: u32,
    prefix_rva: u32,
    type_size: u32,
    with_startup: bool,
    ctor: TypeCtor,
) -> bool {
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let class_str = class_tag_string(class_tag_rva);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(prefix_rva, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = false;

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            for key_ptr in keys {
                let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                let existing = unsafe { check_type(&class_str, class_cstr, key_ptr) };
                if existing == 0 {
                    if with_startup {
                        unsafe { call_startup_progress() };
                    }
                    let mem = unsafe { allocate_type(type_size) };
                    let ty = if mem != 0 {
                        let key_str = string_from_cstr(key_ptr);
                        let type_str = string_from_cstr(class_cstr);
                        unsafe { ctor(mem, &type_str, &key_str, ai_ptr) }
                    } else {
                        0
                    };
                    if ty != 0 {
                        unsafe { add_type(world, ty) };
                    }
                } else {
                    unsafe { set_type(existing, &class_str, ai_ptr) };
                }
            }
            ok = true;
        }
        unsafe {
            config.release();
            config.tear_down();
        }
    }

    ok
}

pub(crate) unsafe fn food_load_type_members() -> bool {
    unsafe {
        load_one_level_per_file(CAST_FOOD_RVA, STR_FOOD_RVA, FOOD_TYPE_SIZE, true, |mem, ty, sub, path| {
            ZTFOODTYPE_CTOR.hooked()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

pub(crate) unsafe fn path_load_type_members() -> bool {
    unsafe {
        load_one_level_per_file(CAST_PATH_RVA, STR_PATHS_RVA, PATH_TYPE_SIZE, false, |mem, ty, sub, path| {
            ZTPATHTYPE_CTOR.hooked()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

// ---------------------------------------------------------------------------
// 4. ZTGuestType::loadTypeMembers (0x005213de)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn guest_load_type_members() -> bool {
    let world = world_mgr();
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let mut ok = false;

    if world != 0 {
        let class_str = class_tag_string(CAST_GUEST_RVA);
        let class_cstr = class_str.words()[0];
        let files = unsafe { ResourceSet::find_prefix_suffix(STR_GUESTS_RVA, STR_CFG_SUFFIX_RVA) };
        let mut ai_path = [0u8; 512];

        for file_ptr in files.path_ptrs() {
            let mut path_nul = c_string_bytes(file_ptr);
            path_nul.push(0);
            if unsafe { config.attempt(&path_nul) } {
                let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
                for key_ptr in keys {
                    let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                    let existing = unsafe { check_type(&class_str, key_ptr, rva(STR_EMPTY_RVA)) };
                    if existing == 0 {
                        unsafe { call_startup_progress() };
                        let mem = unsafe { allocate_type(GUEST_TYPE_SIZE) };
                        let ty = if mem != 0 {
                            let key_str = string_from_cstr(key_ptr);
                            let empty_str = VanillaString::from_bytes(b"");
                            unsafe { ZTGUESTTYPE_CTOR.hooked()(mem as *const u32, key_str.as_ptr(), empty_str.as_ptr() as *const i32, ai_ptr) as u32 }
                        } else {
                            0
                        };
                        if ty != 0 {
                            unsafe { add_type(world, ty) };
                        }
                    } else {
                        let key_str = string_from_cstr(key_ptr);
                        unsafe { set_type(existing, &key_str, ai_ptr) };
                    }
                }
                ok = true;
            }
        }
    }

    unsafe {
        config.release();
        config.tear_down();
    }
    ok
}

// ---------------------------------------------------------------------------
// 5. ZTRubbleType (0x0051ce38) & 6. ZTTankFilterType (0x0051d8b0)
// ---------------------------------------------------------------------------

/// Shared 2-level loader for `ZTRubbleType` and `ZTTankFilterType`: `ok` starts `true` (even when
/// `GLOBAL_ZTWorldMgr` is null) and flips to `false` if any `.cfg` `attempt` fails.
unsafe fn load_two_level_all_ok(class_tag_rva: u32, prefix_rva: u32, type_size: u32, ctor: TypeCtor) -> bool {
    let world = world_mgr();
    if world == 0 {
        return true;
    }
    let class_str = class_tag_string(class_tag_rva);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(prefix_rva, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = true;

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let outer_keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            for outer_ptr in outer_keys {
                let inner_keys = unsafe { config_keys(&config, outer_ptr as *const u8) };
                for inner_ptr in inner_keys {
                    let ai_ptr = unsafe { config_get_string(&config, outer_ptr, inner_ptr, &mut ai_path) };
                    let existing = unsafe { check_type(&class_str, outer_ptr, inner_ptr) };
                    if existing == 0 {
                        let mem = unsafe { allocate_type(type_size) };
                        let ty = if mem != 0 {
                            let outer_str = string_from_cstr(outer_ptr);
                            let inner_str = string_from_cstr(inner_ptr);
                            unsafe { ctor(mem, &outer_str, &inner_str, ai_ptr) }
                        } else {
                            0
                        };
                        if ty != 0 {
                            unsafe { add_type(world, ty) };
                        }
                    } else {
                        let outer_str = string_from_cstr(outer_ptr);
                        unsafe { set_type(existing, &outer_str, ai_ptr) };
                    }
                }
            }
        } else {
            ok = false;
        }
        unsafe {
            config.release();
            config.tear_down();
        }
    }

    ok
}

pub(crate) unsafe fn rubble_load_type_members() -> bool {
    unsafe {
        load_two_level_all_ok(CAST_RUBBLE_RVA, STR_RUBBLE_RVA, RUBBLE_TYPE_SIZE, |mem, ty, sub, path| {
            ZTRUBBLETYPE_CTOR.hooked()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

pub(crate) unsafe fn tank_filter_load_type_members() -> bool {
    unsafe {
        load_two_level_all_ok(CAST_TANKFILTER_RVA, STR_FILTER_RVA, TANK_FILTER_TYPE_SIZE, |mem, ty, sub, path| {
            ZTTANKFILTERTYPE_CTOR.hooked()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

// ---------------------------------------------------------------------------
// 7. ZTFenceType (0x004606f3) & 8. ZTTankWallType (0x0051d2fe)
// ---------------------------------------------------------------------------

/// Shared `[subtypes]` / `<key>/subtypes` loader for `ZTFenceType` and `ZTTankWallType`.
/// When neither global `[subtypes]` nor `<key>/subtypes` has entries, both classes default the
/// subtype to `"f"` (`STR_SUBTYPE_F_RVA`).
unsafe fn load_with_subtypes(
    class_tag_rva: u32,
    prefix_rva: u32,
    type_size: u32,
    ok_starts_true: bool,
    with_startup: bool,
    ctor: TypeCtor,
) -> bool {
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let class_str = class_tag_string(class_tag_rva);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(prefix_rva, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = ok_starts_true;

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            let global_subtypes = unsafe { config_keys(&config, rva(STR_SUBTYPES_RVA) as *const u8) };
            let has_global_subtypes = !global_subtypes.is_empty();

            for key_ptr in keys {
                let per_key_subtypes = if has_global_subtypes {
                    None
                } else {
                    let section = concat_cstr_suffix(key_ptr, STR_SLASH_SUBTYPES_RVA);
                    Some(unsafe { config_keys(&config, section.as_ptr()) })
                };
                let subtypes = per_key_subtypes.as_ref().unwrap_or(&global_subtypes);
                let count = subtypes.len().max(1);

                for j in 0..count {
                    let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                    let sub_ptr = if subtypes.is_empty() { rva(STR_SUBTYPE_F_RVA) } else { subtypes[j] };
                    let existing = unsafe { check_type(&class_str, key_ptr, sub_ptr) };
                    if existing == 0 {
                        if with_startup {
                            unsafe { call_startup_progress() };
                        }
                        let mem = unsafe { allocate_type(type_size) };
                        let ty = if mem != 0 {
                            let key_str = string_from_cstr(key_ptr);
                            let sub_str = string_from_cstr(sub_ptr);
                            unsafe { ctor(mem, &key_str, &sub_str, ai_ptr) }
                        } else {
                            0
                        };
                        if ty != 0 {
                            unsafe { add_type(world, ty) };
                        }
                    } else {
                        let key_str = string_from_cstr(key_ptr);
                        unsafe { set_type(existing, &key_str, ai_ptr) };
                    }
                }
            }
            if !ok_starts_true {
                ok = true;
            }
        } else if ok_starts_true {
            ok = false;
        }
        unsafe {
            config.release();
            config.tear_down();
        }
    }

    ok
}

pub(crate) unsafe fn fence_load_type_members() -> bool {
    unsafe {
        load_with_subtypes(CAST_FENCE_RVA, STR_FENCES_RVA, FENCE_TYPE_SIZE, false, true, |mem, ty, sub, path| {
            ZTFENCETYPE_CTOR.hooked()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

pub(crate) unsafe fn tank_wall_load_type_members() -> bool {
    unsafe {
        load_with_subtypes(CAST_TANKWALL_RVA, STR_TWALL_RVA, TANK_WALL_TYPE_SIZE, true, false, |mem, ty, sub, path| {
            ZTTANKWALLTYPE_CTOR.original()(mem as *const u32, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32
        })
    }
}

// ---------------------------------------------------------------------------
// 9. ZTSceneryType::loadTypeMembers (0x0051b091)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn scenery_load_type_members() -> bool {
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let class_str = class_tag_string(CAST_SCENERY_RVA);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(STR_SCENER_RVA, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = false;

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let outer_keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            for outer_ptr in outer_keys {
                let inner_keys = unsafe { config_keys(&config, outer_ptr as *const u8) };
                for inner_ptr in inner_keys {
                    let ai_ptr = unsafe { config_get_string(&config, outer_ptr, inner_ptr, &mut ai_path) };
                    let existing = unsafe { check_type(&class_str, outer_ptr, inner_ptr) };
                    if existing == 0 {
                        unsafe { call_startup_progress() };
                        let mem = unsafe { allocate_type(SCENERY_TYPE_SIZE) };
                        let ty = if mem != 0 {
                            let outer_str = string_from_cstr(outer_ptr);
                            let inner_str = string_from_cstr(inner_ptr);
                            unsafe { ZTSCENERYTYPE_CTOR.hooked()(mem as *const u32, outer_str.as_ptr(), inner_str.as_ptr() as *const i32, ai_ptr) as u32 }
                        } else {
                            0
                        };
                        if ty != 0 {
                            unsafe { add_type(world, ty) };
                        }
                    } else {
                        let outer_str = string_from_cstr(outer_ptr);
                        unsafe { set_type(existing, &outer_str, ai_ptr) };
                    }
                }
            }
            ok = true;
        }
        unsafe {
            config.release();
            config.tear_down();
        }
    }

    if ok {
        let ucs_files = unsafe { ResourceSet::find_suffix(STR_UCS_SUFFIX_RVA) };
        let other_cstr = rva(STR_OTHER_RVA);
        for file_ptr in ucs_files.path_ptrs() {
            let path_bytes = c_string_bytes(file_ptr);
            let Some(stem_bytes) = strip_uc_stem(&path_bytes) else {
                continue;
            };
            let mut stem_nul = stem_bytes.clone();
            stem_nul.push(0);
            let existing = unsafe { check_type(&class_str, other_cstr, stem_nul.as_ptr() as u32) };
            if existing == 0 {
                let mem = unsafe { allocate_type(SCENERY_TYPE_SIZE) };
                let ty = if mem != 0 {
                    let other_str = string_from_cstr(other_cstr);
                    let stem_str = VanillaString::from_bytes(&stem_bytes);
                    unsafe { ZTSCENERYTYPE_CTOR.hooked()(mem as *const u32, other_str.as_ptr(), stem_str.as_ptr() as *const i32, file_ptr as *const u8) as u32 }
                } else {
                    0
                };
                if ty != 0 {
                    unsafe { add_type(world, ty) };
                }
            } else {
                unsafe { set_type(existing, &class_str, file_ptr as *const u8) };
            }
        }
    }

    ok
}

// ---------------------------------------------------------------------------
// 10. ZTBuildingType::loadTypeMembers (0x0045e8f2)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn building_load_type_members() -> bool {
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let class_str = class_tag_string(CAST_BUILDING_RVA);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(STR_BLDG_RVA, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = false;

    for file_ptr in files.path_ptrs() {
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            for key_ptr in keys {
                let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                let existing = unsafe { check_type(&class_str, class_cstr, key_ptr) };
                if existing == 0 {
                    unsafe { call_startup_progress() };
                    let mem = unsafe { allocate_type(BUILDING_TYPE_SIZE) };
                    let ty = if mem != 0 {
                        let type_str = string_from_cstr(class_cstr);
                        let key_str = string_from_cstr(key_ptr);
                        unsafe { ZTBUILDINGTYPE_CTOR.hooked()(mem as *const u32, type_str.as_ptr(), key_str.as_ptr() as *const i32, ai_ptr) as u32 }
                    } else {
                        0
                    };
                    if ty != 0 {
                        unsafe { add_type(world, ty) };
                    }
                } else {
                    unsafe { set_type(existing, &class_str, ai_ptr) };
                }
            }
            ok = true;
        }
    }

    if ok {
        let ucb_files = unsafe { ResourceSet::find_suffix(STR_UCB_SUFFIX_RVA) };
        let bldg_tag_cstr = get_from_memory::<u32>(rva(CAST_BUILDING_RVA));
        for file_ptr in ucb_files.path_ptrs() {
            let path_bytes = c_string_bytes(file_ptr);
            let Some(stem_bytes) = strip_uc_stem(&path_bytes) else {
                continue;
            };
            let mut stem_nul = stem_bytes.clone();
            stem_nul.push(0);
            let existing = unsafe { check_type(&class_str, bldg_tag_cstr, stem_nul.as_ptr() as u32) };
            if existing == 0 {
                let mem = unsafe { allocate_type(BUILDING_TYPE_SIZE) };
                let ty = if mem != 0 {
                    let type_str = string_from_cstr(bldg_tag_cstr);
                    let stem_str = VanillaString::from_bytes(&stem_bytes);
                    unsafe { ZTBUILDINGTYPE_CTOR.hooked()(mem as *const u32, type_str.as_ptr(), stem_str.as_ptr() as *const i32, file_ptr as *const u8) as u32 }
                } else {
                    0
                };
                if ty != 0 {
                    unsafe { add_type(world, ty) };
                }
            } else {
                unsafe { set_type(existing, &class_str, file_ptr as *const u8) };
            }
        }
    }

    drop(files);
    drop(class_str);
    unsafe {
        config.release();
        config.tear_down();
    }
    ok
}

// ---------------------------------------------------------------------------
// 11. ZTAnimalType::loadTypeMembers (0x004be6ff)
// ---------------------------------------------------------------------------

/// Registers a newly-created or updated `ZTAnimalType` with `world_mgr` (if `is_new`) and records
/// `map[animal->cNameID] = animal` in the global animal-ID map (`0x6386e0`).
unsafe fn register_animal_type(world: u32, ty: u32, is_new: bool) {
    if ty == 0 {
        return;
    }
    let registered = if is_new { unsafe { add_type(world, ty) } } else { ty };
    if registered == 0 {
        return;
    }
    let is_cast: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(registered, ENTITY_TYPE_IS_CAST_CLASS_SLOT) };
    if !low_byte_bool(unsafe { is_cast(registered, rva(CAST_ANIMAL_RVA)) }) {
        return;
    }
    let name_id = get_from_memory::<u32>(registered + ANIMAL_NAME_ID_OFFSET);
    let node = rb_map_find_or_insert(rva(ANIMAL_ID_MAP_RVA), name_id);
    save_to_memory::<u32>(node + 0x14, registered);
}

pub(crate) unsafe fn animal_load_type_members() -> bool {
    // Vanilla clears the global animal-ID map unconditionally before checking `GLOBAL_ZTWorldMgr`.
    rb_tree_clear(rva(ANIMAL_ID_MAP_RVA), ANIMAL_ID_MAP_NODE_SIZE);
    let world = world_mgr();
    if world == 0 {
        return false;
    }
    let class_str = class_tag_string(CAST_ANIMAL_RVA);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(STR_ANIMAL_RVA, STR_CFG_SUFFIX_RVA) };
    let mut ai_path = [0u8; 512];
    let mut ok = false;

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);
        if unsafe { config.attempt(&path_nul) } {
            let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
            let global_subtypes = unsafe { config_keys(&config, rva(STR_SUBTYPES_RVA) as *const u8) };
            let has_global_subtypes = !global_subtypes.is_empty();

            for key_ptr in keys {
                let per_key_subtypes = if has_global_subtypes {
                    None
                } else {
                    let section = concat_cstr_suffix(key_ptr, STR_SLASH_SUBTYPES_RVA);
                    Some(unsafe { config_keys(&config, section.as_ptr()) })
                };
                let subtypes = per_key_subtypes.as_ref().unwrap_or(&global_subtypes);
                let count = subtypes.len().max(1);

                for j in 0..count {
                    let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                    let sub_ptr = if subtypes.is_empty() { rva(STR_EMPTY_RVA) } else { subtypes[j] };
                    let existing = unsafe { check_type(&class_str, key_ptr, sub_ptr) };
                    if existing == 0 {
                        unsafe { call_startup_progress() };
                        let mem = unsafe { allocate_type(ANIMAL_TYPE_SIZE) };
                        let ty = if mem != 0 {
                            let key_str = string_from_cstr(key_ptr);
                            let sub_str = string_from_cstr(sub_ptr);
                            unsafe { ZTANIMALTYPE_CTOR.hooked()(mem as *const u32, key_str.as_ptr(), sub_str.as_ptr() as *const i32, ai_ptr) as u32 }
                        } else {
                            0
                        };
                        unsafe { register_animal_type(world, ty, true) };
                    } else {
                        let key_str = string_from_cstr(key_ptr);
                        unsafe {
                            set_type(existing, &key_str, ai_ptr);
                            register_animal_type(world, existing, false);
                        }
                    }
                }
            }
            ok = true;
        }
        unsafe {
            config.release();
            config.tear_down();
        }
    }

    if ok {
        let uca_files = unsafe { ResourceSet::find_suffix(STR_UCA_SUFFIX_RVA) };
        let uca_subtypes = [(STR_SUBTYPE_M_RVA, true), (STR_SUBTYPE_F_RVA, false), (STR_SUBTYPE_Y_RVA, false)];
        for file_ptr in uca_files.path_ptrs() {
            let path_bytes = c_string_bytes(file_ptr);
            let Some(stem_bytes) = strip_uc_stem(&path_bytes) else {
                continue;
            };
            let mut stem_nul = stem_bytes.clone();
            stem_nul.push(0);
            for (sub_rva, with_startup) in uca_subtypes {
                let sub_cstr = rva(sub_rva);
                let existing = unsafe { check_type(&class_str, stem_nul.as_ptr() as u32, sub_cstr) };
                if existing == 0 {
                    if with_startup {
                        unsafe { call_startup_progress() };
                    }
                    let mem = unsafe { allocate_type(ANIMAL_TYPE_SIZE) };
                    let ty = if mem != 0 {
                        let stem_str = VanillaString::from_bytes(&stem_bytes);
                        let sub_str = string_from_cstr(sub_cstr);
                        unsafe { ZTANIMALTYPE_CTOR.hooked()(mem as *const u32, stem_str.as_ptr(), sub_str.as_ptr() as *const i32, file_ptr as *const u8) as u32 }
                    } else {
                        0
                    };
                    unsafe { register_animal_type(world, ty, true) };
                } else {
                    let stem_str = VanillaString::from_bytes(&stem_bytes);
                    // Only the `"m"` branch (`with_startup == true`) passes `file_ptr` in vanilla;
                    // `"f"` and `"y"` pass a stale pointer from the `.cfg` pass whose `attempt`
                    // fails. Passing `""` is memory-safe and preserves the same behavior.
                    let set_path = if with_startup { file_ptr as *const u8 } else { rva(STR_EMPTY_RVA) as *const u8 };
                    unsafe {
                        set_type(existing, &stem_str, set_path);
                        register_animal_type(world, existing, false);
                    }
                }
            }
        }
    }

    ok
}

// ---------------------------------------------------------------------------
// 12. ZTStaffType::loadTypeMembers (0x0051b581)
// ---------------------------------------------------------------------------

pub(crate) unsafe fn staff_load_type_members() -> bool {
    let world = world_mgr();
    let config = unsafe { ScratchConfig::new_empty() };
    unsafe { config.release() };
    let mut ok = false;

    if world != 0 {
        let files = unsafe { ResourceSet::find_prefix_suffix(STR_STAFF_RVA, STR_CFG_SUFFIX_RVA) };
        let mut ai_path = [0u8; 512];
        let keeper_name = c_string_bytes(rva(STR_KEEPER_RVA));
        let scient_name = c_string_bytes(rva(STR_SCIENT_RVA));
        let trainer_name = c_string_bytes(rva(STR_TRAINER_RVA));
        let tour_name = c_string_bytes(rva(STR_TOUR_RVA));
        let maint_name = c_string_bytes(rva(STR_MAINT_RVA));
        let heli_name = c_string_bytes(rva(STR_HELICOPTER_RVA));

        for file_ptr in files.path_ptrs() {
            let mut path_nul = c_string_bytes(file_ptr);
            path_nul.push(0);
            if unsafe { config.attempt(&path_nul) } {
                let class_str = class_tag_string(CAST_STAFF_RVA);
                let class_cstr = class_str.words()[0];
                let keys = unsafe { config_keys(&config, class_cstr as *const u8) };

                for key_ptr in keys {
                    let key_bytes = c_string_bytes(key_ptr);
                    let section = concat_cstr_suffix(key_ptr, STR_SLASH_SUBTYPES_RVA);
                    let subtypes = unsafe { config_keys(&config, section.as_ptr()) };
                    let count = subtypes.len().max(1);

                    for j in 0..count {
                        let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                        let sub_ptr = if subtypes.is_empty() { rva(STR_EMPTY_RVA) } else { subtypes[j] };
                        let existing = unsafe { check_type(&class_str, key_ptr, sub_ptr) };
                        if existing == 0 {
                            let (size, kind): (u32, u8) = if key_bytes == keeper_name || key_bytes == scient_name || key_bytes == trainer_name {
                                (KEEPER_TYPE_SIZE, 1)
                            } else if key_bytes == tour_name {
                                (GUIDE_TYPE_SIZE, 2)
                            } else if key_bytes == maint_name {
                                (MAINT_TYPE_SIZE, 3)
                            } else if key_bytes == heli_name {
                                (HELICOPTER_TYPE_SIZE, 4)
                            } else {
                                (0, 0)
                            };
                            if kind != 0 {
                                let mem = unsafe { allocate_type(size) };
                                let ty = if mem != 0 {
                                    let key_str = string_from_cstr(key_ptr);
                                    let sub_str = string_from_cstr(sub_ptr);
                                    match kind {
                                        1 => unsafe {
                                            ZTKEEPERTYPE_CTOR.hooked()(mem as *const u32, key_str.as_ptr(), sub_str.as_ptr() as *const i32, ai_ptr) as u32
                                        },
                                        2 => unsafe {
                                            ZTGUIDETYPE_CTOR.hooked()(mem as *const u32, key_str.as_ptr(), sub_str.as_ptr() as *const i32, ai_ptr) as u32
                                        },
                                        3 => unsafe {
                                            ZTMAINTTYPE_CTOR.hooked()(mem as *const i32, key_str.as_ptr(), sub_str.as_ptr() as *const i32, ai_ptr) as u32
                                        },
                                        _ => unsafe {
                                            ZTHELICOPTERTYPE_CTOR.hooked()(mem as *const u32, key_str.as_ptr(), sub_str.as_ptr() as *const i32, ai_ptr)
                                                as u32
                                        },
                                    }
                                } else {
                                    0
                                };
                                if ty != 0 {
                                    unsafe { add_type(world, ty) };
                                }
                            }
                        } else {
                            let key_str = string_from_cstr(key_ptr);
                            unsafe { set_type(existing, &key_str, ai_ptr) };
                        }
                    }
                }
            }
            // Vanilla sets `ok = true` on every `.cfg` iteration regardless of `attempt`.
            ok = true;
        }
    }

    unsafe {
        config.release();
        config.tear_down();
    }
    ok
}

// ---------------------------------------------------------------------------
// Detours and wiring
// ---------------------------------------------------------------------------

#[detour_mod]
mod detours {
    use super::*;

    #[detour(AMBIENT_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn ambient_load_type_members_detour() -> bool {
        unsafe { ambient_load_type_members() }
    }

    #[detour(FOOD_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn food_load_type_members_detour() -> bool {
        unsafe { food_load_type_members() }
    }

    #[detour(PATH_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn path_load_type_members_detour() -> bool {
        unsafe { path_load_type_members() }
    }

    #[detour(GUEST_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn guest_load_type_members_detour() -> bool {
        unsafe { guest_load_type_members() }
    }

    #[detour(RUBBLE_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn rubble_load_type_members_detour() -> bool {
        unsafe { rubble_load_type_members() }
    }

    #[detour(TANKFILTER_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn tank_filter_load_type_members_detour() -> bool {
        unsafe { tank_filter_load_type_members() }
    }

    #[detour(FENCE_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn fence_load_type_members_detour() -> bool {
        unsafe { fence_load_type_members() }
    }

    #[detour(TANKWALL_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn tank_wall_load_type_members_detour() -> bool {
        unsafe { tank_wall_load_type_members() }
    }

    #[detour(SCENERY_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn scenery_load_type_members_detour() -> bool {
        unsafe { scenery_load_type_members() }
    }

    #[detour(BUILDING_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn building_load_type_members_detour() -> bool {
        unsafe { building_load_type_members() }
    }

    #[detour(ANIMAL_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn animal_load_type_members_detour() -> bool {
        unsafe { animal_load_type_members() }
    }

    #[detour(STAFF_LOAD_TYPE_MEMBERS)]
    unsafe extern "stdcall" fn staff_load_type_members_detour() -> bool {
        unsafe { staff_load_type_members() }
    }

    #[cfg(feature = "reimplementation-tests")]
    pub(crate) mod test_real {
        use super::*;

        pub(crate) fn ambient() -> bool {
            unsafe { AMBIENT_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn food() -> bool {
            unsafe { FOOD_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn path() -> bool {
            unsafe { PATH_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn guest() -> bool {
            unsafe { GUEST_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn rubble() -> bool {
            unsafe { RUBBLE_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn tank_filter() -> bool {
            unsafe { TANKFILTER_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn fence() -> bool {
            unsafe { FENCE_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn tank_wall() -> bool {
            unsafe { TANKWALL_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn scenery() -> bool {
            unsafe { SCENERY_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn building() -> bool {
            unsafe { BUILDING_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn animal() -> bool {
            unsafe { ANIMAL_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }
        pub(crate) fn staff() -> bool {
            unsafe { STAFF_LOAD_TYPE_MEMBERS_DETOUR.call() }
        }

        pub(crate) fn status() -> Vec<(&'static str, bool)> {
            vec![
                ("ZTAmbientType::loadTypeMembers", AMBIENT_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTFoodType::loadTypeMembers", FOOD_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTPathType::loadTypeMembers", PATH_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTGuestType::loadTypeMembers", GUEST_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTRubbleType::loadTypeMembers", RUBBLE_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTTankFilterType::loadTypeMembers", TANKFILTER_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTFenceType::loadTypeMembers", FENCE_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTTankWallType::loadTypeMembers", TANKWALL_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTSceneryType::loadTypeMembers", SCENERY_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTBuildingType::loadTypeMembers", BUILDING_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTAnimalType::loadTypeMembers", ANIMAL_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
                ("ZTStaffType::loadTypeMembers", STAFF_LOAD_TYPE_MEMBERS_DETOUR.is_enabled()),
            ]
        }
    }
}

static INIT_CALLED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    INIT_CALLED.store(true, Ordering::SeqCst);
    if let Err(err) = unsafe { detours::init_detours() } {
        error!("Error initializing type_members detours: {:?}", err);
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    pub(crate) fn init_ran() -> bool {
        INIT_CALLED.load(Ordering::SeqCst)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        detours::test_real::status()
    }

    pub(crate) use detours::test_real;
}

#[cfg(test)]
mod tests {
    use super::strip_uc_stem;

    #[test]
    fn strip_uc_stem_handles_paths_and_short_names() {
        assert_eq!(strip_uc_stem(b""), None);
        assert_eq!(strip_uc_stem(b"objects/foo.ucs"), Some(b"foo".to_vec()));
        assert_eq!(strip_uc_stem(b"a/b/my_bldg.ucb"), Some(b"my_bldg".to_vec()));
        assert_eq!(strip_uc_stem(b"plain.uca"), Some(b"plain".to_vec()));
        assert_eq!(strip_uc_stem(b"/leading.ucs"), Some(b"/leading".to_vec()));
        assert_eq!(strip_uc_stem(b".ucs"), Some(b"".to_vec()));
        assert_eq!(strip_uc_stem(b"ab"), Some(b"ab".to_vec()));
    }
}
