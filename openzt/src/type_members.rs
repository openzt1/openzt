//! Reimplementation of the twelve concrete entity-type `loadTypeMembers` boot loaders
//! (`type-config-loaders-plan.md` stage 8; refactored to a data-driven shared driver in
//! `type-loaders-followup-plan.md` stage 4).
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
//! Ported separately in `ztitem.rs` (`type-loaders-followup-plan.md` stage 5):
//! - `ZTItem::loadTypeMembers` (`0x00464b90`): `ZTItem` is a standalone 48-byte item record stored
//!   in its own global `std::map<std::string, ZTItem*>` (`DAT_006390c8`), not a `BFEntityType`.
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
    bfentitytype::SET_TYPE,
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
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::bfentitytype::check_type as check_entity_type;
use crate::ztscenerysubtypes::construct_tank_wall_type;
use crate::bfunittype::ScratchConfig;
use crate::globals::get_module_base;
use crate::pool_vec::PoolVec;
use crate::provenance;
use crate::resource_manager::vanilla_lookup;
use crate::util::{function_at, get_from_memory, low_byte_bool, save_to_memory, virtual_method};
use crate::std_trees::TREE20_NODE_SIZE;
use crate::vanilla_rbtree::{rb_map_find_or_insert, rb_tree_clear, rb_tree_destroy, walk_nodes};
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

// ---------------------------------------------------------------------------
// Narrow low-level helpers
// ---------------------------------------------------------------------------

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
        vanilla_lookup::find(set.words.as_ptr() as u32, Some(rva(prefix_rva)), rva(suffix_rva));
        set
    }

    unsafe fn find_suffix(suffix_rva: u32) -> Self {
        let set = Self { words: Box::new([0; 3]) };
        vanilla_lookup::find(set.words.as_ptr() as u32, None, rva(suffix_rva));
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
        rb_tree_destroy(self.words.as_mut_ptr() as u32, TREE20_NODE_SIZE);
    }
}

/// Reads `BFConfigFile::getKeys(config, section_cstr)` and returns the `const char*` pointers
/// (which remain owned by `config` until `config.release()`).
unsafe fn config_keys(config: &ScratchConfig, section_cstr: *const u8) -> Vec<u32> {
    let mut keys = PoolVec::four_byte_elements();
    crate::bfconfigfile::get_keys(config.address(), keys.out_pointer() as u32, section_cstr as u32);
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
    crate::bfconfigfile::get_string(config.address(), section_cstr, key_cstr, &raw mut out_ptr as u32);
    out_ptr as *const u8
}

/// `BFEntityType::checkType(&class_str, type_cstr, subtype_cstr)`.
#[inline]
unsafe fn check_type(class_str: &VanillaString, type_cstr: u32, subtype_cstr: u32) -> u32 {
    unsafe { check_entity_type(class_str.as_ptr() as u32, type_cstr, subtype_cstr) }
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
///
/// Deliberate safety fix over vanilla: bounds-checks `path.len() >= 4` instead of writing
/// `*(end - 4) = 0` unchecked on paths shorter than 4 bytes.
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
pub(crate) type TypeCtor = unsafe fn(u32, &VanillaString, &VanillaString, *const u8) -> u32;

// ---------------------------------------------------------------------------
// Data-driven `loadTypeMembers` descriptor and shared driver
// ---------------------------------------------------------------------------

/// How `ok` is initialized and updated as `.cfg` manifests are processed.
#[derive(Clone, Copy)]
pub(crate) enum OkPolicy {
    /// Starts `false`; flips to `true` whenever any `.cfg` `attempt` succeeds.
    AnyAttemptSucceeded,
    /// Starts `true`; flips to `false` if any `.cfg` `attempt` fails.
    AllAttemptsSucceeded,
    /// Starts `false`; flips to `true` on every `.cfg` file seen regardless of `attempt` (`ZTStaffType`).
    AnyFileSeen,
}

/// How `.cfg` sections and keys map to `(type_name, check_subtype, ctor_subtype, ai_path)`.
#[derive(Clone, Copy)]
pub(crate) enum ManifestLayout {
    /// 1-level manifest `[<class>]`: `type = <class>`, `ctor_subtype = key`, `ai = get(<class>, key)`.
    /// When `check_empty_subtype` is `true` (`ZTAmbientType`), `checkType` receives `""` while the
    /// constructor receives `key`.
    OneLevelClassAsType { check_empty_subtype: bool },
    /// 1-level manifest `[<class>]`: `type = key`, `subtype = ""`, `ai = get(<class>, key)` (`ZTGuestType`).
    OneLevelKeyAsType,
    /// 2-level manifest `[<class>]` -> `[<outer>]`: `type = outer`, `subtype = inner`, `ai = get(outer, inner)`.
    TwoLevel,
    /// 1-level `[<class>]` with subtype expansion: optionally checks global `[subtypes]` first,
    /// falling back to `[<key>/subtypes]`, and defaulting to `empty_fallback_rva` when empty.
    KeyWithSubtypes { check_global_subtypes: bool, empty_fallback_rva: u32 },
}

/// Allocation size and constructor selection for a newly-created entity type.
#[derive(Clone, Copy)]
pub(crate) enum TypeFactory {
    Single { size: u32, ctor: TypeCtor },
    /// Dispatches `(size, ctor)` from the type key bytes; returns `None` to skip unknown keys (`ZTStaffType`).
    Dispatch(fn(&[u8]) -> Option<(u32, TypeCtor)>),
}

/// Source of the type-name C string for `.ucs`/`.ucb` user-content entries.
#[derive(Clone, Copy)]
pub(crate) enum UcTypeSource {
    /// Static C string literal RVA (e.g. `"other"` for `.ucs`).
    LiteralRva(u32),
    /// Startup `CAST_*` `std::string` global RVA whose first dword is its C string pointer (e.g. `CAST_BUILDING` for `.ucb`).
    ClassTagRva(u32),
}

/// How user-content files (`.ucs`/`.ucb`/`.uca`) map their stripped stem to `(type, subtype)`.
#[derive(Clone, Copy)]
pub(crate) enum UserContentMode {
    /// `.ucs` / `.ucb`: stem is the subtype; `type_source` is the type name; `setType` passes `&class_str`.
    StemAsSubtype { type_source: UcTypeSource },
    /// `.uca`: stem is the type name, expanded over `(subtype_rva, is_primary)` pairs. Only primary
    /// entries (`"m"`) call `call_startup_progress()` and pass `file_ptr` to `setType`; non-primary
    /// entries (`"f"`, `"y"`) pass `""` to safely preserve vanilla's failed-attempt behavior.
    StemAsTypeWithSubtypes(&'static [(u32, bool)]),
}

/// Optional user-content pass run when `ok` is `true` after the `.cfg` pass.
#[derive(Clone, Copy)]
pub(crate) struct UserContentSpec {
    pub(crate) suffix_rva: u32,
    pub(crate) mode: UserContentMode,
}

/// Extra post-creation / post-update registration behavior.
#[derive(Clone, Copy)]
pub(crate) enum PostRegister {
    /// Standard: calls `BFWorldMgr::addType` on new instances; no-op on `setType` updates.
    AddTypeOnly,
    /// `ZTAnimalType`: calls `register_animal_type` (adds new instances and inserts `cNameID -> ptr`
    /// into the global animal-ID map `0x6386e0` for both new and updated types).
    AnimalIdMap,
}

/// Complete declarative description of one entity-type class's `loadTypeMembers` boot loader.
pub(crate) struct TypeMembersDescriptor {
    pub(crate) class_tag_rva: u32,
    pub(crate) manifest_prefix_rva: u32,
    pub(crate) manifest_suffix_rva: u32,
    pub(crate) layout: ManifestLayout,
    pub(crate) ok_policy: OkPolicy,
    pub(crate) null_world_return: bool,
    pub(crate) with_startup: bool,
    pub(crate) factory: TypeFactory,
    pub(crate) user_content: Option<UserContentSpec>,
    pub(crate) pre_load: Option<unsafe fn()>,
    pub(crate) post_register: PostRegister,
}

/// Clears `ZTAnimalType`'s global animal-ID map (`0x6386e0`) unconditionally before checking `GLOBAL_ZTWorldMgr`.
unsafe fn clear_animal_id_map() {
    rb_tree_clear(rva(ANIMAL_ID_MAP_RVA), ANIMAL_ID_MAP_NODE_SIZE);
}

/// Registers a newly-created or updated `ZTAnimalType` with `world_mgr` (if `is_new`) and records
/// `map[animal->cNameID] = animal` in the global animal-ID map (`0x6386e0`).
///
/// Deliberate safety fix over vanilla: null-guards `registered` and checks `isCastClass` before
/// reading `cNameID` (`+0x1ec`); vanilla dereferences null if `isCastClass` fails.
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

#[inline]
unsafe fn finish_register(post: PostRegister, world: u32, ty: u32, is_new: bool) {
    match post {
        PostRegister::AddTypeOnly => {
            if is_new && ty != 0 {
                unsafe { add_type(world, ty) };
            }
        }
        PostRegister::AnimalIdMap => unsafe { register_animal_type(world, ty, is_new) },
    }
}

/// Allocates, constructs and registers one entity type from `(type_str, subtype_str, ai_ptr)`. Returns the type, or `0`
/// if none was made.
unsafe fn create_and_register(
    desc: &TypeMembersDescriptor,
    world: u32,
    type_key_bytes: Option<&[u8]>,
    type_str: &VanillaString,
    sub_str: &VanillaString,
    ai_ptr: *const u8,
    with_startup: bool,
) -> u32 {
    let factory = match desc.factory {
        TypeFactory::Single { size, ctor } => Some((size, ctor)),
        TypeFactory::Dispatch(dispatch) => type_key_bytes.and_then(dispatch),
    };
    let Some((size, ctor)) = factory else {
        return 0;
    };
    if with_startup {
        unsafe { call_startup_progress() };
    }
    let mem = unsafe { allocate_type(size) };
    let ty = if mem != 0 { unsafe { ctor(mem, type_str, sub_str, ai_ptr) } } else { 0 };
    unsafe { finish_register(desc.post_register, world, ty, true) };
    ty
}

/// Records which declarations of the manifest at `file_ptr` the type `ty` takes: `needs` holds `(section, key)` C strings.
fn record_provenance(ty: u32, file_ptr: u32, needs: &[(u32, u32)]) {
    if cfg!(feature = "experimental") && ty != 0 {
        let needs: Vec<_> = needs.iter().map(|&(section, key)| (c_string_bytes(section), c_string_bytes(key))).collect();
        provenance::record_type(ty, &c_string_bytes(file_ptr), &needs);
    }
}

struct ManifestEntry {
    type_cstr: u32,
    check_sub_cstr: u32,
    ctor_sub_cstr: u32,
    ai_ptr: *const u8,
    set_uses_class_str: bool,
}

/// Processes one manifest entry `(type_cstr, check_subtype_cstr, ctor_subtype_cstr, ai_ptr)`. Returns the type it made
/// or updated, or `0`.
unsafe fn process_manifest_entry(desc: &TypeMembersDescriptor, world: u32, class_str: &VanillaString, entry: ManifestEntry) -> u32 {
    let existing = unsafe { check_type(class_str, entry.type_cstr, entry.check_sub_cstr) };
    if existing == 0 {
        let key_bytes = matches!(desc.factory, TypeFactory::Dispatch(_)).then(|| c_string_bytes(entry.type_cstr));
        let type_str = string_from_cstr(entry.type_cstr);
        let sub_str = string_from_cstr(entry.ctor_sub_cstr);
        unsafe { create_and_register(desc, world, key_bytes.as_deref(), &type_str, &sub_str, entry.ai_ptr, desc.with_startup) }
    } else {
        if entry.set_uses_class_str {
            unsafe { set_type(existing, class_str, entry.ai_ptr) };
        } else {
            let type_str = string_from_cstr(entry.type_cstr);
            unsafe { set_type(existing, &type_str, entry.ai_ptr) };
        }
        unsafe { finish_register(desc.post_register, world, existing, false) };
        existing
    }
}

/// Runs the optional user-content (`.ucs`/`.ucb`/`.uca`) pass after a successful `.cfg` pass.
unsafe fn run_user_content_pass(desc: &TypeMembersDescriptor, uc: &UserContentSpec, world: u32, class_str: &VanillaString) {
    let uc_files = unsafe { ResourceSet::find_suffix(uc.suffix_rva) };
    for file_ptr in uc_files.path_ptrs() {
        let path_bytes = c_string_bytes(file_ptr);
        let Some(stem_bytes) = strip_uc_stem(&path_bytes) else {
            continue;
        };
        let mut stem_nul = stem_bytes.clone();
        stem_nul.push(0);

        match uc.mode {
            UserContentMode::StemAsSubtype { type_source } => {
                let type_cstr = match type_source {
                    UcTypeSource::LiteralRva(lit_rva) => rva(lit_rva),
                    UcTypeSource::ClassTagRva(tag_rva) => get_from_memory::<u32>(rva(tag_rva)),
                };
                let existing = unsafe { check_type(class_str, type_cstr, stem_nul.as_ptr() as u32) };
                let ty = if existing == 0 {
                    let type_str = string_from_cstr(type_cstr);
                    let stem_str = VanillaString::from_bytes(&stem_bytes);
                    unsafe { create_and_register(desc, world, None, &type_str, &stem_str, file_ptr as *const u8, false) }
                } else {
                    unsafe {
                        set_type(existing, class_str, file_ptr as *const u8);
                        finish_register(desc.post_register, world, existing, false);
                    }
                    existing
                };
                record_provenance(ty, file_ptr, &[]);
            }
            UserContentMode::StemAsTypeWithSubtypes(subtypes) => {
                for &(sub_rva, is_primary) in subtypes {
                    let sub_cstr = rva(sub_rva);
                    let existing = unsafe { check_type(class_str, stem_nul.as_ptr() as u32, sub_cstr) };
                    let ty = if existing == 0 {
                        let stem_str = VanillaString::from_bytes(&stem_bytes);
                        let sub_str = string_from_cstr(sub_cstr);
                        unsafe { create_and_register(desc, world, None, &stem_str, &sub_str, file_ptr as *const u8, is_primary) }
                    } else {
                        let stem_str = VanillaString::from_bytes(&stem_bytes);
                        // Only the `"m"` branch (`is_primary == true`) passes `file_ptr` in vanilla;
                        // `"f"` and `"y"` pass a stale pointer from the `.cfg` pass whose `attempt`
                        // fails. Passing `""` is memory-safe and preserves the same behavior.
                        let set_path = if is_primary { file_ptr as *const u8 } else { rva(STR_EMPTY_RVA) as *const u8 };
                        unsafe {
                            set_type(existing, &stem_str, set_path);
                            finish_register(desc.post_register, world, existing, false);
                        }
                        existing
                    };
                    record_provenance(ty, file_ptr, &[]);
                }
            }
        }
    }
}

/// Shared boot-loader driver for all `loadTypeMembers` implementations described by `desc`.
pub(crate) unsafe fn load_type_members(desc: &TypeMembersDescriptor) -> bool {
    if let Some(pre) = desc.pre_load {
        unsafe { pre() };
    }
    let world = world_mgr();
    if world == 0 {
        return desc.null_world_return;
    }

    let class_str = class_tag_string(desc.class_tag_rva);
    let class_cstr = class_str.words()[0];
    let files = unsafe { ResourceSet::find_prefix_suffix(desc.manifest_prefix_rva, desc.manifest_suffix_rva) };
    let mut ai_path = [0u8; 512];
    let mut ok = matches!(desc.ok_policy, OkPolicy::AllAttemptsSucceeded);

    for file_ptr in files.path_ptrs() {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let mut path_nul = c_string_bytes(file_ptr);
        path_nul.push(0);

        if unsafe { config.attempt(&path_nul) } {
            match desc.layout {
                ManifestLayout::OneLevelClassAsType { check_empty_subtype } => {
                    let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
                    for key_ptr in keys {
                        let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                        // When `check_empty_subtype` is true (`ZTAmbientType`), vanilla passes `""`
                        // as subtype to `checkType` while the constructor receives `key_ptr`.
                        let check_sub = if check_empty_subtype { rva(STR_EMPTY_RVA) } else { key_ptr };
                        let ty = unsafe {
                            process_manifest_entry(
                                desc,
                                world,
                                &class_str,
                                ManifestEntry {
                                    type_cstr: class_cstr,
                                    check_sub_cstr: check_sub,
                                    ctor_sub_cstr: key_ptr,
                                    ai_ptr,
                                    set_uses_class_str: true,
                                },
                            )
                        };
                        record_provenance(ty, file_ptr, &[(class_cstr, key_ptr)]);
                    }
                }
                ManifestLayout::OneLevelKeyAsType => {
                    let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
                    let empty_cstr = rva(STR_EMPTY_RVA);
                    for key_ptr in keys {
                        let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                        let ty = unsafe {
                            process_manifest_entry(
                                desc,
                                world,
                                &class_str,
                                ManifestEntry {
                                    type_cstr: key_ptr,
                                    check_sub_cstr: empty_cstr,
                                    ctor_sub_cstr: empty_cstr,
                                    ai_ptr,
                                    set_uses_class_str: false,
                                },
                            )
                        };
                        record_provenance(ty, file_ptr, &[(class_cstr, key_ptr)]);
                    }
                }
                ManifestLayout::TwoLevel => {
                    let outer_keys = unsafe { config_keys(&config, class_cstr as *const u8) };
                    for outer_ptr in outer_keys {
                        let inner_keys = unsafe { config_keys(&config, outer_ptr as *const u8) };
                        for inner_ptr in inner_keys {
                            let ai_ptr = unsafe { config_get_string(&config, outer_ptr, inner_ptr, &mut ai_path) };
                            let ty = unsafe {
                                process_manifest_entry(
                                    desc,
                                    world,
                                    &class_str,
                                    ManifestEntry {
                                        type_cstr: outer_ptr,
                                        check_sub_cstr: inner_ptr,
                                        ctor_sub_cstr: inner_ptr,
                                        ai_ptr,
                                        set_uses_class_str: false,
                                    },
                                )
                            };
                            record_provenance(ty, file_ptr, &[(class_cstr, outer_ptr), (outer_ptr, inner_ptr)]);
                        }
                    }
                }
                ManifestLayout::KeyWithSubtypes { check_global_subtypes, empty_fallback_rva } => {
                    let keys = unsafe { config_keys(&config, class_cstr as *const u8) };
                    let global_subtypes = if check_global_subtypes {
                        unsafe { config_keys(&config, rva(STR_SUBTYPES_RVA) as *const u8) }
                    } else {
                        Vec::new()
                    };
                    let has_global_subtypes = !global_subtypes.is_empty();

                    for key_ptr in keys {
                        let own_section = concat_cstr_suffix(key_ptr, STR_SLASH_SUBTYPES_RVA);
                        let per_key_subtypes = (!has_global_subtypes).then(|| unsafe { config_keys(&config, own_section.as_ptr()) });
                        let subtype_section = if has_global_subtypes { rva(STR_SUBTYPES_RVA) } else { own_section.as_ptr() as u32 };
                        let subtypes = per_key_subtypes.as_ref().unwrap_or(&global_subtypes);
                        let count = subtypes.len().max(1);

                        for j in 0..count {
                            let ai_ptr = unsafe { config_get_string(&config, class_cstr, key_ptr, &mut ai_path) };
                            let sub_ptr = if subtypes.is_empty() { rva(empty_fallback_rva) } else { subtypes[j] };
                            let ty = unsafe {
                                process_manifest_entry(
                                    desc,
                                    world,
                                    &class_str,
                                    ManifestEntry {
                                        type_cstr: key_ptr,
                                        check_sub_cstr: sub_ptr,
                                        ctor_sub_cstr: sub_ptr,
                                        ai_ptr,
                                        set_uses_class_str: false,
                                    },
                                )
                            };
                            let needs = [(class_cstr, key_ptr), (subtype_section, sub_ptr)];
                            record_provenance(ty, file_ptr, &needs[..if subtypes.is_empty() { 1 } else { 2 }]);
                        }
                    }
                }
            }
            if matches!(desc.ok_policy, OkPolicy::AnyAttemptSucceeded) {
                ok = true;
            }
        } else if matches!(desc.ok_policy, OkPolicy::AllAttemptsSucceeded) {
            ok = false;
        }
        if matches!(desc.ok_policy, OkPolicy::AnyFileSeen) {
            // Vanilla (`ZTStaffType`) sets `ok = true` on every `.cfg` iteration regardless of `attempt`.
            ok = true;
        }

        unsafe {
            config.release();
            config.tear_down();
        }
    }

    if ok
        && let Some(uc) = &desc.user_content
    {
        unsafe { run_user_content_pass(desc, uc, world, &class_str) };
    }

    ok
}

// ---------------------------------------------------------------------------
// Constructor adapters & staff subclass dispatch
// ---------------------------------------------------------------------------

macro_rules! hooked_ctor {
    ($fn_name:ident, $def:ident, $this_ty:ty) => {
        unsafe fn $fn_name(mem: u32, ty: &VanillaString, sub: &VanillaString, path: *const u8) -> u32 {
            unsafe { $def.hooked()(mem as $this_ty, ty.as_ptr(), sub.as_ptr() as *const i32, path) as u32 }
        }
    };
}

hooked_ctor!(ctor_ambient, ZTAMBIENTTYPE_CTOR, *const u32);
hooked_ctor!(ctor_food, ZTFOODTYPE_CTOR, *const u32);
hooked_ctor!(ctor_path, ZTPATHTYPE_CTOR, *const u32);
hooked_ctor!(ctor_guest, ZTGUESTTYPE_CTOR, *const u32);
hooked_ctor!(ctor_rubble, ZTRUBBLETYPE_CTOR, *const u32);
hooked_ctor!(ctor_tank_filter, ZTTANKFILTERTYPE_CTOR, *const u32);
hooked_ctor!(ctor_fence, ZTFENCETYPE_CTOR, *const u32);
hooked_ctor!(ctor_scenery, ZTSCENERYTYPE_CTOR, *const u32);
hooked_ctor!(ctor_building, ZTBUILDINGTYPE_CTOR, *const u32);
hooked_ctor!(ctor_animal, ZTANIMALTYPE_CTOR, *const u32);
hooked_ctor!(ctor_keeper, ZTKEEPERTYPE_CTOR, *const u32);
hooked_ctor!(ctor_guide, ZTGUIDETYPE_CTOR, *const u32);
hooked_ctor!(ctor_maint, ZTMAINTTYPE_CTOR, *const i32);
hooked_ctor!(ctor_helicopter, ZTHELICOPTERTYPE_CTOR, *const u32);

unsafe fn ctor_tank_wall(mem: u32, ty: &VanillaString, sub: &VanillaString, path: *const u8) -> u32 {
    unsafe { construct_tank_wall_type(mem, ty.as_ptr() as u32, sub.as_ptr() as u32, path as u32) }
}

/// Dispatches `ZTStaffType`'s concrete subclass size and constructor from the manifest key name.
fn dispatch_staff_factory(key_bytes: &[u8]) -> Option<(u32, TypeCtor)> {
    if key_bytes == c_string_bytes(rva(STR_KEEPER_RVA))
        || key_bytes == c_string_bytes(rva(STR_SCIENT_RVA))
        || key_bytes == c_string_bytes(rva(STR_TRAINER_RVA))
    {
        Some((KEEPER_TYPE_SIZE, ctor_keeper))
    } else if key_bytes == c_string_bytes(rva(STR_TOUR_RVA)) {
        Some((GUIDE_TYPE_SIZE, ctor_guide))
    } else if key_bytes == c_string_bytes(rva(STR_MAINT_RVA)) {
        Some((MAINT_TYPE_SIZE, ctor_maint))
    } else if key_bytes == c_string_bytes(rva(STR_HELICOPTER_RVA)) {
        Some((HELICOPTER_TYPE_SIZE, ctor_helicopter))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Per-class descriptors (12)
// ---------------------------------------------------------------------------

const UCA_SUBTYPES: &[(u32, bool)] = &[(STR_SUBTYPE_M_RVA, true), (STR_SUBTYPE_F_RVA, false), (STR_SUBTYPE_Y_RVA, false)];

const AMBIENT_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_AMBIENT_RVA,
    manifest_prefix_rva: STR_AMBIENT_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::OneLevelClassAsType { check_empty_subtype: true },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: AMBIENT_TYPE_SIZE, ctor: ctor_ambient },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const FOOD_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_FOOD_RVA,
    manifest_prefix_rva: STR_FOOD_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::OneLevelClassAsType { check_empty_subtype: false },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: FOOD_TYPE_SIZE, ctor: ctor_food },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const PATH_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_PATH_RVA,
    manifest_prefix_rva: STR_PATHS_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::OneLevelClassAsType { check_empty_subtype: false },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: false,
    factory: TypeFactory::Single { size: PATH_TYPE_SIZE, ctor: ctor_path },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const GUEST_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_GUEST_RVA,
    manifest_prefix_rva: STR_GUESTS_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::OneLevelKeyAsType,
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: GUEST_TYPE_SIZE, ctor: ctor_guest },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const RUBBLE_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_RUBBLE_RVA,
    manifest_prefix_rva: STR_RUBBLE_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::TwoLevel,
    ok_policy: OkPolicy::AllAttemptsSucceeded,
    null_world_return: true,
    with_startup: false,
    factory: TypeFactory::Single { size: RUBBLE_TYPE_SIZE, ctor: ctor_rubble },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const TANK_FILTER_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_TANKFILTER_RVA,
    manifest_prefix_rva: STR_FILTER_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::TwoLevel,
    ok_policy: OkPolicy::AllAttemptsSucceeded,
    null_world_return: true,
    with_startup: false,
    factory: TypeFactory::Single { size: TANK_FILTER_TYPE_SIZE, ctor: ctor_tank_filter },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const FENCE_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_FENCE_RVA,
    manifest_prefix_rva: STR_FENCES_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::KeyWithSubtypes { check_global_subtypes: true, empty_fallback_rva: STR_SUBTYPE_F_RVA },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: FENCE_TYPE_SIZE, ctor: ctor_fence },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const TANK_WALL_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_TANKWALL_RVA,
    manifest_prefix_rva: STR_TWALL_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::KeyWithSubtypes { check_global_subtypes: true, empty_fallback_rva: STR_SUBTYPE_F_RVA },
    ok_policy: OkPolicy::AllAttemptsSucceeded,
    null_world_return: false,
    with_startup: false,
    factory: TypeFactory::Single { size: TANK_WALL_TYPE_SIZE, ctor: ctor_tank_wall },
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const SCENERY_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_SCENERY_RVA,
    manifest_prefix_rva: STR_SCENER_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::TwoLevel,
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: SCENERY_TYPE_SIZE, ctor: ctor_scenery },
    user_content: Some(UserContentSpec {
        suffix_rva: STR_UCS_SUFFIX_RVA,
        mode: UserContentMode::StemAsSubtype { type_source: UcTypeSource::LiteralRva(STR_OTHER_RVA) },
    }),
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const BUILDING_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_BUILDING_RVA,
    manifest_prefix_rva: STR_BLDG_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::OneLevelClassAsType { check_empty_subtype: false },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: BUILDING_TYPE_SIZE, ctor: ctor_building },
    user_content: Some(UserContentSpec {
        suffix_rva: STR_UCB_SUFFIX_RVA,
        mode: UserContentMode::StemAsSubtype { type_source: UcTypeSource::ClassTagRva(CAST_BUILDING_RVA) },
    }),
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

const ANIMAL_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_ANIMAL_RVA,
    manifest_prefix_rva: STR_ANIMAL_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::KeyWithSubtypes { check_global_subtypes: true, empty_fallback_rva: STR_EMPTY_RVA },
    ok_policy: OkPolicy::AnyAttemptSucceeded,
    null_world_return: false,
    with_startup: true,
    factory: TypeFactory::Single { size: ANIMAL_TYPE_SIZE, ctor: ctor_animal },
    user_content: Some(UserContentSpec {
        suffix_rva: STR_UCA_SUFFIX_RVA,
        mode: UserContentMode::StemAsTypeWithSubtypes(UCA_SUBTYPES),
    }),
    pre_load: Some(clear_animal_id_map),
    post_register: PostRegister::AnimalIdMap,
};

const STAFF_DESC: TypeMembersDescriptor = TypeMembersDescriptor {
    class_tag_rva: CAST_STAFF_RVA,
    manifest_prefix_rva: STR_STAFF_RVA,
    manifest_suffix_rva: STR_CFG_SUFFIX_RVA,
    layout: ManifestLayout::KeyWithSubtypes { check_global_subtypes: false, empty_fallback_rva: STR_EMPTY_RVA },
    ok_policy: OkPolicy::AnyFileSeen,
    null_world_return: false,
    with_startup: false,
    factory: TypeFactory::Dispatch(dispatch_staff_factory),
    user_content: None,
    pre_load: None,
    post_register: PostRegister::AddTypeOnly,
};

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

pub(crate) unsafe fn ambient_load_type_members() -> bool {
    unsafe { load_type_members(&AMBIENT_DESC) }
}

pub(crate) unsafe fn food_load_type_members() -> bool {
    unsafe { load_type_members(&FOOD_DESC) }
}

pub(crate) unsafe fn path_load_type_members() -> bool {
    unsafe { load_type_members(&PATH_DESC) }
}

pub(crate) unsafe fn guest_load_type_members() -> bool {
    unsafe { load_type_members(&GUEST_DESC) }
}

pub(crate) unsafe fn rubble_load_type_members() -> bool {
    unsafe { load_type_members(&RUBBLE_DESC) }
}

pub(crate) unsafe fn tank_filter_load_type_members() -> bool {
    unsafe { load_type_members(&TANK_FILTER_DESC) }
}

pub(crate) unsafe fn fence_load_type_members() -> bool {
    unsafe { load_type_members(&FENCE_DESC) }
}

pub(crate) unsafe fn tank_wall_load_type_members() -> bool {
    unsafe { load_type_members(&TANK_WALL_DESC) }
}

pub(crate) unsafe fn scenery_load_type_members() -> bool {
    unsafe { load_type_members(&SCENERY_DESC) }
}

pub(crate) unsafe fn building_load_type_members() -> bool {
    unsafe { load_type_members(&BUILDING_DESC) }
}

pub(crate) unsafe fn animal_load_type_members() -> bool {
    unsafe { load_type_members(&ANIMAL_DESC) }
}

pub(crate) unsafe fn staff_load_type_members() -> bool {
    unsafe { load_type_members(&STAFF_DESC) }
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
