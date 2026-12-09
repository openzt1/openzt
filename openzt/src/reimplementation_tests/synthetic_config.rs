//! Synthetic config fixture for loader tests (stage 0 of `orchestrator/plans/type-loaders-followup-plan.md`).
//!
//! ## Resource visibility
//!
//! - `BFConfigFile::attempt(path)` (`0x409ac0`) calls `BFResource::attempt`, which is already hooked by
//!   `resource_manager::hooks::zoo_bf_resource_attempt` (wired in `reimplementation_tests::init()`). Any file
//!   registered via `add_ztfile_from_memory` is therefore immediately visible to `BFConfigFile::attempt`.
//! - `BFResource::find` (`0x4b41f2` / `0x4bf910`) delegates to `BFResourceMgr::find` (`0x4b9a40` / `0x4bf92b`),
//!   which only walks vanilla's `BFResourceDir`/`BFResourceZip` list and does not consult `LazyResourceMap`.
//! - This test-only module hooks `BFResourceMgr::FIND_0` (`0x4b9a40`) and `BFResourceMgr::FIND_1` (`0x4bf92b`) —
//!   the narrowest layer below `BFResource::find` so both vanilla callers and `type_members.rs` (which calls
//!   `BFResource::FIND_*.original()`) see active [`SyntheticConfig`] paths. When no [`SyntheticConfig`] is live,
//!   both hooks take a single atomic-zero fast path and do nothing.

use std::{
    ffi::{c_void, CStr, CString},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        LazyLock, Mutex,
    },
};

use openzt_detour::generated::{
    bfconfigfile::ATTEMPT_0 as CONFIG_ATTEMPT,
    bfresourcemgr::{FIND_0 as RES_MGR_FIND_0, FIND_1 as RES_MGR_FIND_1},
};
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    bfunittype::ScratchConfig,
    globals::{get_module_base, globals},
    reimplementation_tests::tests::{
        bfentitytype_config::{class_fixture_vtable, clone_type_words, Seeds},
        ztanimaltype_config::{clone_animal, live_animals},
        ztbuildingtype_config::{clone_building, live_buildings, user_type_vtable as building_user_type_vtable, Start as BuildingStart},
        ztscenerytype_config::{clone_family_type, LiveType},
        ztunittypes_config::{clone_type as clone_unit_type, live_types_of},
    },
    resource_manager::{
        lazyresourcemap::{add_ztfile_from_memory, remove_resource},
        ztfile::{ZTFile, ZTFileType},
    },
    util::{function_at, get_from_memory, save_to_memory},
    vanilla_string::c_string_bytes,
    ztunittypes::TypeClass,
};

/// `OOAnalyzer::BFTile::meth_0x4ba0ce` (`0x004ba0ce`): `msvc_std::set_cstr::insert` used by
/// `BFResourceMgr::find` to insert a `const char*` into its `PoolAlloc`-backed RB-tree.
const SET_CSTR_INSERT_RVA: u32 = 0x000b_a0ce;

const SCENERY_VTABLE_RVA: u32 = 0x0023_03f4;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const ENTITY_TYPE_BYTES: usize = 0x100;
const UNIT_TYPE_BYTES: usize = 0x128;
const SCENERY_TYPE_BYTES: u32 = 0x168;

const SYNTH_MOD_ID: &str = "openzt_synthetic_test";

struct ActiveSynthetic {
    id: u64,
    path_lower: String,
    /// Leaked NUL-terminated lowercase path (`CString::into_raw`), matching `ztfile_to_raw_resource`'s
    /// lifetime posture so any vanilla `std::set<const char*>` holding this pointer never dangles.
    c_ptr: *const u8,
}

// SAFETY: `c_ptr` points to an immutable leaked NUL-terminated C string.
unsafe impl Send for ActiveSynthetic {}

static INITIALISED: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_COUNT: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_SYNTHETICS: LazyLock<Mutex<Vec<ActiveSynthetic>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

unsafe fn insert_matching_synthetics(out_set: *const c_void, prefix: Option<&[u8]>, suffix: &[u8]) {
    if ACTIVE_COUNT.load(Ordering::Acquire) == 0 || out_set.is_null() {
        return;
    }
    let insert: unsafe extern "thiscall" fn(*const c_void, *mut [u32; 2], *const *const u8) -> *mut [u32; 2] =
        unsafe { function_at(module_address(SET_CSTR_INSERT_RVA)) };

    let prefix_lower: Option<Vec<u8>> = prefix.filter(|p| !p.is_empty()).map(|p| p.iter().map(|b| b.to_ascii_lowercase()).collect());
    let suffix_lower: Vec<u8> = suffix.iter().map(|b| b.to_ascii_lowercase()).collect();

    let matching_ptrs: Vec<*const u8> = {
        let guard = ACTIVE_SYNTHETICS.lock().unwrap();
        guard
            .iter()
            .filter(|entry| {
                let bytes = entry.path_lower.as_bytes();
                let suffix_ok = suffix_lower.is_empty() || bytes.ends_with(&suffix_lower);
                let prefix_ok = match &prefix_lower {
                    Some(p) => bytes.starts_with(p),
                    None => true,
                };
                suffix_ok && prefix_ok
            })
            .map(|entry| entry.c_ptr)
            .collect()
    };

    for ptr in matching_ptrs {
        let mut out_pair = [0u32; 2];
        let key_ptr = ptr;
        unsafe { insert(out_set, &mut out_pair, &key_ptr) };
    }
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(RES_MGR_FIND_0)]
    unsafe extern "thiscall" fn find_prefix_suffix(this_ptr: *const u32, out_set: *const c_void, prefix: u32, suffix: u32) -> *const c_void {
        let result = unsafe { RES_MGR_FIND_0_DETOUR.call(this_ptr, out_set, prefix, suffix) };
        if ACTIVE_COUNT.load(Ordering::Acquire) != 0 {
            let prefix_bytes = if prefix != 0 { c_string_bytes(prefix) } else { Vec::new() };
            let suffix_bytes = if suffix != 0 { c_string_bytes(suffix) } else { Vec::new() };
            unsafe { insert_matching_synthetics(result, Some(&prefix_bytes), &suffix_bytes) };
        }
        result
    }

    #[detour(RES_MGR_FIND_1)]
    unsafe extern "thiscall" fn find_suffix(this_ptr: *const u32, out_set: *const c_void, suffix: u32) -> *const c_void {
        let result = unsafe { RES_MGR_FIND_1_DETOUR.call(this_ptr, out_set, suffix) };
        if ACTIVE_COUNT.load(Ordering::Acquire) != 0 {
            let suffix_bytes = if suffix != 0 { c_string_bytes(suffix) } else { Vec::new() };
            unsafe { insert_matching_synthetics(result, None, &suffix_bytes) };
        }
        result
    }

    pub(super) fn enabled_status() -> Vec<(&'static str, bool)> {
        vec![
            ("BFResourceMgr::find(prefix, suffix)", RES_MGR_FIND_0_DETOUR.is_enabled()),
            ("BFResourceMgr::find(suffix)", RES_MGR_FIND_1_DETOUR.is_enabled()),
        ]
    }
}

pub(crate) fn init() {
    INITIALISED.store(true, Ordering::SeqCst);
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to install synthetic_config BFResourceMgr::find detours: {e:?}");
    }
}

pub(crate) fn initialised() -> bool {
    INITIALISED.load(Ordering::SeqCst)
}

pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::enabled_status()
}

/// An in-memory config file registered into `LazyResourceMap` and the test-only `BFResourceMgr::find` hook.
///
/// Unregisters from both on drop. Any vanilla `BFConfigFile` parsed from it is left leaked (hazard 4).
pub(crate) struct SyntheticConfig {
    id: u64,
    path: String,
    path_cstr: CString,
}

impl SyntheticConfig {
    /// Registers `text` under a unique `.cfg` path (`openzt_synth/synth_<n>.cfg`).
    pub(crate) fn new(text: &str) -> Self {
        Self::with_extension("cfg", text)
    }

    /// Registers `text` under a unique path with the given extension (e.g. `"cfg"`, `"ucs"`, `"ucb"`, `"uca"`).
    pub(crate) fn with_extension(ext: &str, text: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let ext = ext.trim_start_matches('.');
        let path = format!("openzt_synth/synth_{id}.{ext}");
        Self::register(id, &path, text.as_bytes())
    }

    /// Registers `text` at an explicit virtual resource path (lowercased, `/` separators).
    pub(crate) fn at_path(path: &str, text: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        Self::register(id, path, text.as_bytes())
    }

    /// Registers raw bytes (e.g. Windows-1252 `.ai`/`.cfg` contents) at an explicit path.
    pub(crate) fn from_bytes(path: &str, bytes: &[u8]) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        Self::register(id, path, bytes)
    }

    /// Registers raw bytes under a unique `.cfg` path.
    pub(crate) fn new_bytes(bytes: &[u8]) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = format!("openzt_synth/synth_{id}.cfg");
        Self::register(id, &path, bytes)
    }

    fn register(id: u64, raw_path: &str, bytes: &[u8]) -> Self {
        let path = raw_path.replace('\\', "/").to_lowercase();
        let file_type = ZTFileType::try_from(Path::new(&path)).unwrap_or(ZTFileType::Cfg);
        let ztfile = ZTFile::RawBytes(bytes.to_vec().into_boxed_slice(), file_type, bytes.len() as u32);
        add_ztfile_from_memory(SYNTH_MOD_ID, path.clone(), ztfile)
            .unwrap_or_else(|e| panic!("SyntheticConfig failed to register '{path}': {e}"));

        let path_cstr = CString::new(path.as_str()).expect("synthetic config path contains interior NUL");
        let leaked_c_ptr = CString::new(path.as_str()).unwrap().into_raw() as *const u8;
        {
            let mut guard = ACTIVE_SYNTHETICS.lock().unwrap();
            guard.push(ActiveSynthetic { id, path_lower: path.clone(), c_ptr: leaked_c_ptr });
            ACTIVE_COUNT.store(guard.len(), Ordering::Release);
        }

        Self { id, path, path_cstr }
    }

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn path_cstr(&self) -> &CStr {
        &self.path_cstr
    }

    /// Runs real vanilla `BFConfigFile::attempt(config_addr, self.path_cstr())`.
    pub(crate) unsafe fn attempt_into(&self, config_addr: u32) -> bool {
        unsafe { CONFIG_ATTEMPT.original()(config_addr as *const u32, self.path_cstr.as_ptr()) }
    }

    /// Parses this synthetic file into a fresh vanilla `BFConfigFile` via real `BFConfigFile::attempt`.
    /// Returns the 3-dword `BFConfigFile` header (`[head, count, flag]`), leaving the vanilla tree
    /// leaked on purpose (hazard 4: never free vanilla pool allocations through Rust).
    pub(crate) fn parse_into_fresh_config(&self) -> Option<[u32; 3]> {
        let config = unsafe { ScratchConfig::new_empty() };
        unsafe { config.release() };
        let ok = unsafe { self.attempt_into(config.address()) };
        let addr = config.address();
        let words = [get_from_memory::<u32>(addr), get_from_memory::<u32>(addr + 4), get_from_memory::<u32>(addr + 8)];
        // Leak the `ScratchConfig` wrapper so Drop/tear_down never frees the vanilla config tree.
        std::mem::forget(config);
        ok.then_some(words)
    }
}

impl Drop for SyntheticConfig {
    fn drop(&mut self) {
        {
            let mut guard = ACTIVE_SYNTHETICS.lock().unwrap();
            guard.retain(|entry| entry.id != self.id);
            ACTIVE_COUNT.store(guard.len(), Ordering::Release);
        }
        remove_resource(&self.path);
    }
}

// ------------------------------------------------------------------------------------------------------------------
// Synthetic entity-type clone helpers
// ------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SyntheticTypeClass {
    Entity,
    Unit,
    Scenery,
    Building,
    Animal,
    Guest,
    Staff,
    Keeper,
    Maint,
    Guide,
    Helicopter,
    Custom { live: u32, size_bytes: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SyntheticSeeds {
    pub(crate) base: Seeds,
    pub(crate) word_seed: u32,
    pub(crate) force_user_type: bool,
}

impl Default for SyntheticSeeds {
    fn default() -> Self {
        Self::live()
    }
}

impl SyntheticSeeds {
    pub(crate) const fn live() -> Self {
        Self { base: Seeds::Live, word_seed: 0x3c3c_0000, force_user_type: false }
    }

    pub(crate) const fn flipped() -> Self {
        Self { base: Seeds::Flipped, word_seed: 0x5a5a_0000, force_user_type: false }
    }

    pub(crate) const fn with_word_seed(mut self, word_seed: u32) -> Self {
        self.word_seed = word_seed;
        self
    }

    pub(crate) const fn with_user_type(mut self, force_user_type: bool) -> Self {
        self.force_user_type = force_user_type;
        self
    }
}

fn first_live_with_vtable(vtable_rva: u32) -> Option<u32> {
    let vtable = module_address(vtable_rva);
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let ty = get_from_memory::<u32>(slot);
        slot += 4;
        if ty != 0 && get_from_memory::<u32>(ty) == vtable && get_from_memory::<u32>(ty + 0x84) != 0 {
            return Some(ty);
        }
    }
    None
}

fn first_any_live_type() -> Option<u32> {
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let ty = get_from_memory::<u32>(slot);
        slot += 4;
        if ty != 0 && get_from_memory::<u32>(ty + 0x84) != 0 {
            return Some(ty);
        }
    }
    None
}

fn resolve_donor(class: SyntheticTypeClass, live_override: Option<u32>) -> u32 {
    if let Some(live) = live_override {
        return live;
    }
    match class {
        SyntheticTypeClass::Entity => first_any_live_type().expect("no live BFEntityType loaded"),
        SyntheticTypeClass::Unit => first_live_with_vtable(ANIMAL_VTABLE_RVA).expect("no live BFUnitType loaded"),
        SyntheticTypeClass::Scenery => first_live_with_vtable(SCENERY_VTABLE_RVA).expect("no live ZTSceneryType loaded"),
        SyntheticTypeClass::Building => live_buildings().first().expect("no live ZTBuildingType loaded").address,
        SyntheticTypeClass::Animal => *live_animals().first().expect("no live ZTAnimalType loaded"),
        SyntheticTypeClass::Guest => *live_types_of(TypeClass::Guest).first().expect("no live ZTGuestType loaded"),
        SyntheticTypeClass::Staff => *live_types_of(TypeClass::Staff).first().expect("no live ZTStaffType loaded"),
        SyntheticTypeClass::Keeper => *live_types_of(TypeClass::Keeper).first().expect("no live ZTKeeperType loaded"),
        SyntheticTypeClass::Maint => *live_types_of(TypeClass::Maint).first().expect("no live ZTMaintType loaded"),
        SyntheticTypeClass::Guide => *live_types_of(TypeClass::Guide).first().expect("no live ZTGuideType loaded"),
        SyntheticTypeClass::Helicopter => *live_types_of(TypeClass::Helicopter).first().expect("no live ZTHelicopterType loaded"),
        SyntheticTypeClass::Custom { live, .. } => live,
    }
}

fn clone_for_class(class: SyntheticTypeClass, live: u32, seeds: SyntheticSeeds) -> u32 {
    match class {
        SyntheticTypeClass::Entity => clone_type_words(live, seeds.base, ENTITY_TYPE_BYTES / 4),
        SyntheticTypeClass::Unit => {
            let this = clone_type_words(live, seeds.base, UNIT_TYPE_BYTES / 4);
            save_to_memory::<u32>(this, class_fixture_vtable(get_from_memory::<u32>(live)));
            this
        }
        SyntheticTypeClass::Scenery => {
            let live_type = LiveType { address: live, label: "scenery", size: SCENERY_TYPE_BYTES, class_kind: None };
            clone_family_type(&live_type, seeds.base)
        }
        SyntheticTypeClass::Building => {
            let live_type = LiveType { address: live, label: "building", size: 0x254, class_kind: None };
            let this = clone_building(&live_type, seeds.base, BuildingStart::Fresh);
            if seeds.force_user_type {
                save_to_memory::<u32>(this, building_user_type_vtable(get_from_memory::<u32>(live)));
            }
            this
        }
        SyntheticTypeClass::Animal => {
            let clone = clone_animal(live, seeds.force_user_type, seeds.word_seed);
            let ptr = clone.ptr();
            // Leak the Box backing the clone (hazard 4: vanilla owns the constructed strings/trees/trick_list).
            std::mem::forget(clone);
            ptr
        }
        SyntheticTypeClass::Guest => clone_unit_type(TypeClass::Guest, live, seeds.word_seed),
        SyntheticTypeClass::Staff => clone_unit_type(TypeClass::Staff, live, seeds.word_seed),
        SyntheticTypeClass::Keeper => clone_unit_type(TypeClass::Keeper, live, seeds.word_seed),
        SyntheticTypeClass::Maint => clone_unit_type(TypeClass::Maint, live, seeds.word_seed),
        SyntheticTypeClass::Guide => clone_unit_type(TypeClass::Guide, live, seeds.word_seed),
        SyntheticTypeClass::Helicopter => clone_unit_type(TypeClass::Helicopter, live, seeds.word_seed),
        SyntheticTypeClass::Custom { size_bytes, .. } => {
            let this = clone_type_words(live, seeds.base, size_bytes / 4);
            save_to_memory::<u32>(this, class_fixture_vtable(get_from_memory::<u32>(live)));
            this
        }
    }
}

fn install_config_words(this: u32, words: [u32; 3]) {
    for (i, word) in words.into_iter().enumerate() {
        save_to_memory::<u32>(this + 0x80 + i as u32 * 4, word);
    }
}

/// Builds one cloned entity type of `class` backed by a synthetic config parsed through real vanilla
/// `BFConfigFile::attempt`, runs `f(this)`, leaks the clone (hazard 4), and unregisters the synthetic file.
pub(crate) fn with_synthetic_type<R>(
    class: SyntheticTypeClass,
    config_text: &str,
    seeds: SyntheticSeeds,
    f: impl FnOnce(u32) -> R,
) -> R {
    with_synthetic_type_from_live(class, None, config_text.as_bytes(), seeds, f)
}

/// Like [`with_synthetic_type`], with an optional explicit live donor and raw config bytes.
pub(crate) fn with_synthetic_type_from_live<R>(
    class: SyntheticTypeClass,
    live_override: Option<u32>,
    config_bytes: &[u8],
    seeds: SyntheticSeeds,
    f: impl FnOnce(u32) -> R,
) -> R {
    let synth = SyntheticConfig::new_bytes(config_bytes);
    let config_words = synth
        .parse_into_fresh_config()
        .unwrap_or_else(|| panic!("BFConfigFile::attempt failed on synthetic config '{}'", synth.path()));
    let donor = resolve_donor(class, live_override);
    let this = clone_for_class(class, donor, seeds);
    install_config_words(this, config_words);
    f(this)
}

/// Builds a pair of identical clones (`real_this`, `port_this`) sharing one synthetic `BFConfigFile` parsed
/// through real vanilla `BFConfigFile::attempt`, runs `f(real_this, port_this)`, leaks both clones (hazard 4),
/// and unregisters the synthetic file.
pub(crate) fn with_synthetic_type_pair<R>(
    class: SyntheticTypeClass,
    live_override: Option<u32>,
    config_bytes: &[u8],
    seeds: SyntheticSeeds,
    f: impl FnOnce(u32, u32) -> R,
) -> R {
    let synth = SyntheticConfig::new_bytes(config_bytes);
    let config_words = synth
        .parse_into_fresh_config()
        .unwrap_or_else(|| panic!("BFConfigFile::attempt failed on synthetic config '{}'", synth.path()));
    let donor = resolve_donor(class, live_override);
    let real_this = clone_for_class(class, donor, seeds);
    let port_this = clone_for_class(class, donor, seeds);
    install_config_words(real_this, config_words);
    install_config_words(port_this, config_words);
    f(real_this, port_this)
}
