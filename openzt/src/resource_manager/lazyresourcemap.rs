//! Map of every resource openzt serves to the game, loaded lazily from `.ztd` archives or registered in memory.
//!
//! An entry is `LazyZipFile` (known, not loaded), `LoadedZipFile` (loaded from its archive; can revert to lazy) or
//! `Custom` (registered in memory; never reverts). Keys are lowercase; the public functions lowercase their argument.
//!
//! ## Who holds a resource
//!
//! `ref_count` counts the game's holders of a resource's `BFResourcePtr`. Vanilla's addref is inline
//! (`*num_refs += 1`) in each `BFResource::setHandle` clone, so the count is kept by hand:
//! - the `ATTEMPT`/`PREPARE` lookup in `hooks.rs` takes one reference (`get_file_ptr`) and stores the pointer in the
//!   handle without calling `setHandle`, so there is no second count;
//! - the `setHandle` clone at `0x402ded`, which the `vector<GXLLEAnim>` copy, assign, insert and erase code calls, is
//!   detoured: a new, different pointer takes one reference and the previous one is released;
//! - every `DELREF_*` detour releases one reference, never below zero.
//!
//! The other six `setHandle` clones are only called from their own handle class's `release`, `attempt` and `prepare`,
//! so they never copy a handle.
//!
//! Rust code that reads or patches a resource takes no lasting reference. `get_file` copies the bytes out; the patch
//! helpers hold a temporary reference (`increment_ref_ptr`/`deref_resource_ptr`) for the length of the call, because
//! anything their modifier looks up can trigger an unload pass. Nothing else keeps a `BFResourcePtr` address across a
//! call; `peek_file_ptr` is for code that finishes with the address before it next looks anything up.
//!
//! ## Who frees what
//!
//! The map owns the `BFResourcePtr` allocation and the data it points to; the game only borrows them.
//! - Every data buffer is a `Box<[u8]>` made by `alloc_text_data`/`alloc_binary_data` in `ztfile.rs` and freed by the
//!   matching `free_*_data`: `content_size` bytes for binary types, `content_size + 1` (a trailing NUL) for text types.
//!   Anything that changes `data_ptr` changes `content_size` with it, and never frees a buffer another way.
//! - Removing or replacing an entry that has holders retires it: it leaves the map and is freed when its last holder
//!   releases it, so the game never reads freed memory. The release detours are keyed by pointer for that reason, since
//!   a retired resource, or its replacement, shares its name with another. Without holders it is freed at once.
//! - Registering the pointer the map already holds keeps it.
//!
//! ## Accounting and unloading
//!
//! `TOTAL_LOADED_BYTES` counts the bytes of loaded and custom resources. Each entry records what it added
//! (`accounted_bytes`) and every subtract uses that, saturating, so a patch changing `content_size` cannot make the
//! counter drift or wrap. Above `max_memory_mb`, one pass under one lock unloads the least recently used unreferenced
//! `LoadedZipFile` entries until the total is at or under `target_memory_mb`, then stale entries
//! (`stale_timeout_seconds`) up to a per-pass limit. Custom, referenced, protected and modified entries are never unloaded.
//!
//! ## Patched resources
//!
//! `replace_resource_data` installs a patch's new buffer, marks the resource modified, moves its share of the counter to
//! the new size and frees the previous buffer once nothing holds the resource (otherwise when the last holder
//! releases it; a vanilla animation can keep pointers into its buffer). The archive no longer holds what the game
//! should see, so a modified resource never reverts to lazy.

use std::{
    collections::{HashMap, HashSet},
    ffi::CString,
    path::Path,
    slice,
    sync::atomic::{AtomicU32, AtomicU64, Ordering},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::Context;
use std::sync::LazyLock;
use tracing::{error, info, trace};

use super::ztd::ZtdArchive;
use crate::{
    resource_manager::{
        bfresourcemgr::BFResourcePtr,
        ztfile::{free_binary_data, free_text_data, ztfile_to_raw_resource, ZTFile, ZTFileType},
    },
    util::{ref_from_memory, ZTString},
    write_live,
};

static LAZY_RESOURCE_MAP: LazyLock<Mutex<HashMap<String, LazyResource>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static TOTAL_LOADED_BYTES: AtomicU64 = AtomicU64::new(0);

/// Resources removed or replaced while the game still held them, keyed by `BFResourcePtr` address. They are out of
/// the name-keyed map, so nothing new can reach them, and are freed when their last holder releases them.
/// Lock order: `LAZY_RESOURCE_MAP`, then this; the release path takes them one at a time.
static RETIRED_RESOURCES: LazyLock<Mutex<HashMap<u32, RetiredResource>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

struct RetiredResource {
    filename: String,
    type_: ZTFileType,
    ref_count: Arc<AtomicU32>,
    superseded: Vec<SupersededData>,
}

/// A data buffer a patch replaced. The game may still read it (a vanilla animation can keep pointers into its
/// buffer), so it is freed only once the resource has no holders.
struct SupersededData {
    data_ptr: u32,
    content_size: u32,
    text: bool,
}

impl SupersededData {
    fn free(self) {
        if self.text {
            unsafe { free_text_data(self.data_ptr, self.content_size) };
        } else {
            unsafe { free_binary_data(self.data_ptr, self.content_size) };
        }
    }
}

fn free_superseded(superseded: &mut Vec<SupersededData>) {
    for data in std::mem::take(superseded) {
        data.free();
    }
}

/// Stale entries one unload pass may remove beyond what reaching the target needs.
const MAX_STALE_UNLOADS_PER_PASS: usize = 64;
/// Time one unload pass may spend on those extra stale entries. Reaching the target is never cut short.
const STALE_UNLOAD_BUDGET: Duration = Duration::from_millis(2);

fn count_loaded(bytes: u64) {
    TOTAL_LOADED_BYTES.fetch_add(bytes, Ordering::Relaxed);
}

/// Subtracts without wrapping: the counter must never read as nearly `u64::MAX`, which would make the cache look full.
fn uncount_loaded(bytes: u64) {
    let _ = TOTAL_LOADED_BYTES.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| Some(current.saturating_sub(bytes)));
}

// Track files that originated from disabled ZTDs
// Used to log errors only when vanilla actually tries to load them
static DISABLED_ZTD_FILES: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

struct LazyResourceMap {}

#[derive(Clone)]
enum ResourceBacking {
    LazyZipFile { archive: Arc<Mutex<ZtdArchive>> },
    LoadedZipFile { archive: Arc<Mutex<ZtdArchive>>, data: u32 },
    Custom { data: u32 },
}

struct ConcreteResource {
    archive_name: Option<String>,
    filename: String,
    type_: ZTFileType,
    data: u32,
}

struct LazyResource {
    pub backing: ResourceBacking,
    pub filename: String,
    pub type_: ZTFileType,
    last_accessed: Instant,
    ref_count: Arc<AtomicU32>,
    /// Bytes this entry added to `TOTAL_LOADED_BYTES`, 0 while it is lazy. Every subtract uses this value, not the
    /// resource's current `content_size`, which a patch can change after the resource was counted.
    accounted_bytes: u64,
    /// Set once a patch replaced the data. The original can no longer be reloaded from the archive, so a modified
    /// resource is never unloaded.
    modified: bool,
    /// Buffers a patch replaced while the game held the resource; freed when the last holder releases it.
    superseded: Vec<SupersededData>,
}

fn backing_data(backing: &ResourceBacking) -> Option<u32> {
    match backing {
        ResourceBacking::LoadedZipFile { data, .. } | ResourceBacking::Custom { data } => Some(*data),
        ResourceBacking::LazyZipFile { .. } => None,
    }
}

impl LazyResourceMap {
    fn remove(file_name: String) -> Option<()> {
        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        let value = binding.remove(&file_name)?;
        uncount_loaded(value.accounted_bytes);
        LazyResourceMap::dispose(value);
        Some(())
    }

    /// Gets rid of an entry that left the map. Its data is freed now, or retired if the game still holds it.
    fn dispose(mut resource: LazyResource) {
        let Some(data) = backing_data(&resource.backing) else {
            return;
        };
        let holders = resource.ref_count.load(Ordering::Relaxed);
        if holders == 0 {
            Self::free_data(&resource.filename, resource.type_, data);
            free_superseded(&mut resource.superseded);
            return;
        }
        trace!("Retiring resource: {} ({} holders)", resource.filename, holders);
        RETIRED_RESOURCES.lock().unwrap().insert(
            data,
            RetiredResource {
                filename: resource.filename,
                type_: resource.type_,
                ref_count: resource.ref_count,
                superseded: std::mem::take(&mut resource.superseded),
            },
        );
    }

    /// Frees the `BFResourcePtr` at `data` and the bytes it owns (see the data ownership notes in `ztfile.rs`).
    fn free_data(filename: &str, type_: ZTFileType, data: u32) {
        let bf_resource_ptr = unsafe { Box::from_raw(data as *mut BFResourcePtr) };

        trace!("Dropping resource: {} (type: {:?}, size: {} bytes)", filename, type_, bf_resource_ptr.content_size);

        if type_.is_text() {
            unsafe { free_text_data(bf_resource_ptr.data_ptr, bf_resource_ptr.content_size) };
        } else {
            unsafe { free_binary_data(bf_resource_ptr.data_ptr, bf_resource_ptr.content_size) };
        }
        drop(bf_resource_ptr);
    }

    fn insert_lazy(file_name: String, archive: Arc<Mutex<ZtdArchive>>) {
        let file_type = match ZTFileType::try_from(Path::new(&file_name)) {
            Ok(file_type) => file_type,
            Err(e) => {
                // Skip logging errors for known vanilla Zoo Tycoon files with unsupported types
                let known_vanilla_files = ["objects/ddogstnd/fancyblg_icons.zip", "bfupdateres.h"];
                if !known_vanilla_files.iter().any(|&f| file_name.eq_ignore_ascii_case(f)) {
                    error!("Error inserting file: {} error: {}", file_name, e);
                }
                return;
            }
        };

        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        if let Some(existing) = binding.insert(
            file_name.clone().to_ascii_lowercase(),
            LazyResource {
                backing: ResourceBacking::LazyZipFile { archive },
                filename: file_name.clone(),
                type_: file_type,
                last_accessed: Instant::now(),
                ref_count: Arc::new(AtomicU32::new(0)),
                accounted_bytes: 0,
                modified: false,
                superseded: Vec::new(),
            },
        ) {
            uncount_loaded(existing.accounted_bytes);
            LazyResourceMap::dispose(existing);
        }
    }

    fn insert_custom(file_name: String, file_type: ZTFileType, data: u32) {
        let bytes = unsafe { &*(data as *const BFResourcePtr) }.content_size as u64;
        let key = file_name.to_ascii_lowercase();

        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        let mut existing = binding.remove(&key);
        // Registering the pointer the map already holds must not free it, and keeps what is known about it.
        let same_pointer = existing.as_ref().is_some_and(|e| backing_data(&e.backing) == Some(data));
        let (ref_count, modified, superseded) = match existing.as_mut() {
            Some(e) if same_pointer => (e.ref_count.clone(), e.modified, std::mem::take(&mut e.superseded)),
            _ => (Arc::new(AtomicU32::new(0)), false, Vec::new()),
        };

        count_loaded(bytes);
        binding.insert(
            key,
            LazyResource {
                backing: ResourceBacking::Custom { data },
                filename: file_name,
                type_: file_type,
                last_accessed: Instant::now(),
                ref_count,
                accounted_bytes: bytes,
                modified,
                superseded,
            },
        );

        if let Some(existing) = existing {
            uncount_loaded(existing.accounted_bytes);
            if !same_pointer {
                LazyResourceMap::dispose(existing);
            }
        }
    }

    /// Look a resource up, loading it if needed, and take a reference on it.
    fn get(key: &str) -> anyhow::Result<Option<ConcreteResource>> {
        Self::lookup(key, true)
    }

    /// Look a resource up, loading it if needed, without taking a reference. For Rust-side readers
    /// that copy or patch the data and keep no pointer afterwards.
    fn peek(key: &str) -> anyhow::Result<Option<ConcreteResource>> {
        Self::lookup(key, false)
    }

    fn lookup(key: &str, take_ref: bool) -> anyhow::Result<Option<ConcreteResource>> {
        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        let lowercase_key = key.to_ascii_lowercase();
        let Some(resource) = binding.get_mut(&lowercase_key) else {
            info!("LazyResource not found: {}", lowercase_key);
            return Ok(None);
        };

        // Update last accessed time
        resource.last_accessed = Instant::now();

        // Track if we're loading a new resource (for triggering auto-unload)
        let was_lazy = matches!(resource.backing, ResourceBacking::LazyZipFile { .. });

        // Clone the fields we need before potentially dropping the binding
        let filename = resource.filename.clone();
        let type_ = resource.type_;

        // TODO: Use std::mem::take/replace to avoid cloning
        let (archive_name, data) = match resource.backing.clone() {
            ResourceBacking::LazyZipFile { archive } => {
                let mut binding = archive.lock().unwrap();
                let archive_name = binding.name().to_string();
                let mut file = binding.by_name(&filename).with_context(|| format!("Error finding file in archive: {}", filename))?;
                let mut file_buffer = vec![0u8; file.size() as usize].into_boxed_slice();

                file.read_exact(&mut file_buffer).with_context(|| format!("Error reading file: {}", filename))?;

                let ztfile = ZTFile::builder()
                    .file_name(filename.clone())
                    .file_size(file_buffer.len() as u32)
                    .type_(type_)
                    .raw_data(file_buffer)
                    .build();
                let data = ztfile_to_raw_resource(&archive_name, filename.clone(), ztfile)?;
                resource.backing = ResourceBacking::LoadedZipFile {
                    archive: archive.clone(),
                    data: data.2,
                };
                (Some(archive_name.clone()), data.2)
            }
            ResourceBacking::LoadedZipFile { archive, data } => {
                let binding = archive.lock().unwrap();
                (Some(binding.name().to_string()), data)
            }
            ResourceBacking::Custom { data } => (None, data),
        };

        // Count the resource now that it is loaded
        if was_lazy {
            let bytes = unsafe { &*(data as *const BFResourcePtr) }.content_size as u64;
            resource.accounted_bytes = bytes;
            count_loaded(bytes);
        }

        // The reference is taken only once the load has succeeded, so a failed load leaves nothing to release
        if take_ref {
            resource.ref_count.fetch_add(1, Ordering::Relaxed);
        }

        if was_lazy {
            // Trigger auto-unload check after loading new resource; the one just loaded stays
            drop(binding); // Release lock before calling unload
            Self::maybe_unload_resources(Some(&lowercase_key));
        }

        Ok(Some(ConcreteResource {
            archive_name: archive_name.clone(),
            filename,
            type_,
            data,
        }))
    }

    fn loaded_len() -> usize {
        let binding = LAZY_RESOURCE_MAP.lock().unwrap();
        binding
            .values()
            .filter(|x| matches!(x.backing, ResourceBacking::LoadedZipFile { .. } | ResourceBacking::Custom { .. }))
            .count()
    }

    fn not_loaded_len() -> usize {
        let binding = LAZY_RESOURCE_MAP.lock().unwrap();
        binding.values().filter(|x| matches!(x.backing, ResourceBacking::LazyZipFile { .. })).count()
    }

    fn len() -> usize {
        let binding = LAZY_RESOURCE_MAP.lock().unwrap();
        binding.len()
    }

    fn contains_key(key: &str) -> bool {
        let binding = LAZY_RESOURCE_MAP.lock().unwrap();
        binding.contains_key(&key.to_ascii_lowercase())
    }

    fn file_names() -> Vec<String> {
        let binding = LAZY_RESOURCE_MAP.lock().unwrap();
        binding.keys().cloned().collect()
    }

    /// Reverts one loaded resource to its archive (LoadedZipFile -> LazyZipFile) and frees its data.
    /// Returns the bytes it had counted, or `None` if it is not loaded or still referenced.
    fn unload_locked(resource: &mut LazyResource) -> Option<u64> {
        let (data, archive) = match &resource.backing {
            ResourceBacking::LoadedZipFile { data, archive } => (*data, archive.clone()),
            _ => return None,
        };

        if resource.modified {
            trace!("Skipping unload for {} (patched)", resource.filename);
            return None;
        }

        let ref_count = resource.ref_count.load(Ordering::Relaxed);
        if ref_count > 0 {
            trace!("Skipping unload for {} (has {} active refs)", resource.filename, ref_count);
            return None;
        }

        let freed = resource.accounted_bytes;
        trace!("Unloading resource: {} (size: {} bytes)", resource.filename, freed);

        resource.backing = ResourceBacking::LazyZipFile { archive };
        resource.accounted_bytes = 0;
        Self::free_data(&resource.filename, resource.type_, data);
        uncount_loaded(freed);

        Some(freed)
    }

    /// Unload a single resource. Only unloads if the resource's ref_count is 0.
    fn unload_resource(key: &str) -> Option<u64> {
        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        Self::unload_locked(binding.get_mut(key)?)
    }

    /// Unload all loaded resources back to their archives. Only unloads resources with ref_count == 0.
    fn unload_all_loaded() -> UnloadResult {
        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
        let mut count = 0usize;
        let mut total_size = 0u64;

        for resource in binding.values_mut() {
            if let Some(size) = Self::unload_locked(resource) {
                count += 1;
                total_size += size;
            }
        }

        info!("Unloaded {} resources (freed {} bytes, {} MB)", count, total_size, total_size / (1024 * 1024));

        UnloadResult { count, total_size }
    }

    /// Automatic unloading when the cache is over its maximum. `protect` is a lowercase key that must stay loaded.
    fn maybe_unload_resources(protect: Option<&str>) {
        use crate::resource_manager::mod_config::get_openzt_config;

        let config = get_openzt_config();
        Self::unload_pass(
            config.resource_cache.max_memory_mb as u64 * 1024 * 1024,
            config.resource_cache.target_memory_mb as u64 * 1024 * 1024,
            Duration::from_secs(config.resource_cache.stale_timeout_seconds),
            MAX_STALE_UNLOADS_PER_PASS,
            STALE_UNLOAD_BUDGET,
            protect,
        );
    }

    /// One unload pass, under a single lock. When over `max_bytes` it unloads the least recently used unreferenced
    /// resources until the total is at or under `target_bytes`, which is never cut short. It then also unloads
    /// resources not used for `stale_timeout`, so the cache does not climb straight back over the maximum, at most
    /// `max_stale_unloads` of them and for at most `stale_budget`; the rest wait for the next pass.
    /// Custom resources count toward the total but are never unloaded.
    fn unload_pass(max_bytes: u64, target_bytes: u64, stale_timeout: Duration, max_stale_unloads: usize, stale_budget: Duration, protect: Option<&str>) {
        let current_size = TOTAL_LOADED_BYTES.load(Ordering::Relaxed);
        if current_size <= max_bytes {
            return;
        }

        let started = Instant::now();
        let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();

        let unloadable = |key: &str, resource: &LazyResource| {
            protect != Some(key)
                && matches!(resource.backing, ResourceBacking::LoadedZipFile { .. })
                && !resource.modified
                && resource.ref_count.load(Ordering::Relaxed) == 0
        };

        // Age and size of every candidate, oldest first. Only the age at which the target is reached is needed,
        // so the second walk unloads by age and needs no key copies.
        let mut candidates: Vec<(Instant, u64)> = binding
            .iter()
            .filter(|(key, resource)| unloadable(key, resource))
            .map(|(_, resource)| (resource.last_accessed, resource.accounted_bytes))
            .collect();
        candidates.sort_unstable_by_key(|(accessed, _)| *accessed);

        let mut remaining = current_size;
        let mut target_cutoff: Option<Instant> = None;
        for (accessed, bytes) in &candidates {
            if remaining <= target_bytes {
                break;
            }
            remaining = remaining.saturating_sub(*bytes);
            target_cutoff = Some(*accessed);
        }
        let stale_cutoff = started.checked_sub(stale_timeout);

        let (mut count, mut freed, mut stale_count, mut budget_hit) = (0usize, 0u64, 0usize, false);
        for (key, resource) in binding.iter_mut() {
            if !unloadable(key, resource) {
                continue;
            }
            let accessed = resource.last_accessed;
            let for_target = target_cutoff.is_some_and(|cutoff| accessed <= cutoff);
            let stale = !for_target && stale_cutoff.is_some_and(|cutoff| accessed <= cutoff);
            if !for_target && !stale {
                continue;
            }
            if stale && (stale_count >= max_stale_unloads || started.elapsed() >= stale_budget) {
                budget_hit = true;
                continue;
            }
            if let Some(size) = Self::unload_locked(resource) {
                count += 1;
                freed += size;
                if stale {
                    stale_count += 1;
                }
            }
        }

        if count > 0 {
            info!(
                "Auto-unloaded {} resources ({} stale beyond the target; freed {} bytes, {} MB; {} bytes left, target {}){}",
                count,
                stale_count,
                freed,
                freed / (1024 * 1024),
                TOTAL_LOADED_BYTES.load(Ordering::Relaxed),
                target_bytes,
                if budget_hit { "; stale unloading hit its per-pass budget" } else { "" }
            );
        }
    }
}

pub fn check_file(file_name: &str) -> bool {
    LazyResourceMap::contains_key(&file_name.to_lowercase())
}

/// Pointer to a resource's `BFResourcePtr`, taking a reference the game releases through the
/// `DELREF_*` detours. Only the `ATTEMPT`/`PREPARE` hook lookup may use this.
pub fn get_file_ptr(file_name: &str) -> Option<u32> {
    if let Ok(Some(resource)) = LazyResourceMap::get(&file_name.to_lowercase()) {
        Some(resource.data)
    } else {
        None
    }
}

/// Like `get_file_ptr` but takes no reference, for Rust code that does not keep the pointer
/// across a call that can unload or replace the resource.
pub fn peek_file_ptr(file_name: &str) -> Option<u32> {
    if let Ok(Some(resource)) = LazyResourceMap::peek(&file_name.to_lowercase()) {
        Some(resource.data)
    } else {
        None
    }
}

pub fn get_file(file_name: &str) -> Option<(String, Box<[u8]>)> {
    match LazyResourceMap::peek(file_name) {
        Ok(Some(file)) => {
            let resource_ptr = unsafe { ref_from_memory::<BFResourcePtr>(file.data) };
            let tmp_slice = unsafe { slice::from_raw_parts(resource_ptr.data_ptr as *const _, resource_ptr.content_size as usize) };
            let mut new_slice = vec![0; resource_ptr.content_size as usize];
            new_slice.copy_from_slice(tmp_slice);
            Some((resource_ptr.bf_zip_name.copy_to_string(), new_slice.into_boxed_slice()))
        }
        Ok(None) => {
            info!("File not found: {}", file_name);
            None
        }
        Err(e) => {
            info!("Error getting file: {} error: {}", file_name, e);
            None
        }
    }
}

/// Unloads one loaded resource back to its archive; `None` when it is referenced, not loaded or unknown.
#[cfg(any(feature = "reimplementation-tests", feature = "integration-tests"))]
pub(crate) fn unload_resource_by_name(file_name: &str) -> Option<u64> {
    LazyResourceMap::unload_resource(&file_name.to_lowercase())
}

pub fn get_file_names() -> Vec<String> {
    LazyResourceMap::file_names()
}

pub fn get_num_resources() -> usize {
    LazyResourceMap::len()
}

pub fn add_ztfile(path: &Path, file_name: String, ztfile: ZTFile) -> anyhow::Result<()> {
    let ztd_path = path.to_str().with_context(|| format!("Failed to convert path to string: {}", path.display()))?;
    let (file_name, type_, data) = ztfile_to_raw_resource(ztd_path, file_name, ztfile)?;
    LazyResourceMap::insert_custom(file_name, type_, data);
    Ok(())
}

/// Add a ZTFile from memory/in-memory source, using mod_id as the source identifier
///
/// This is used when resources come from in-memory file maps rather than
/// filesystem paths, such as when patch source files are read from .ztd archives.
pub fn add_ztfile_from_memory(mod_id: &str, file_name: String, ztfile: ZTFile) -> anyhow::Result<()> {
    // Use the mod_id as the ztd_path for tracking
    let ztd_path = format!("zip::openzt_mods/{}", mod_id);
    let (file_name, type_, data) = ztfile_to_raw_resource(&ztd_path, file_name, ztfile)?;
    LazyResourceMap::insert_custom(file_name, type_, data);
    Ok(())
}

pub fn add_lazy(file_name: String, archive: Arc<Mutex<ZtdArchive>>) {
    LazyResourceMap::insert_lazy(file_name, archive);
}

pub fn remove_resource(file_name: &str) -> bool {
    LazyResourceMap::remove(file_name.to_lowercase()).is_some()
}

/// Update or insert a resource in the resource map
///
/// This is more efficient than calling remove_resource() + add_ztfile() as it only
/// acquires the lock once and atomically replaces the resource if it exists.
///
/// # Arguments
/// * `file_name` - The resource file name (will be lowercased for case-insensitive lookup)
/// * `file_type` - The type of the file
/// * `data` - Pointer to the resource data
pub fn update_resource(file_name: String, file_type: ZTFileType, data: u32) {
    LazyResourceMap::insert_custom(file_name, file_type, data)
}

/// Cache statistics for resource management
pub struct CacheStats {
    pub loaded_resources: usize,
    pub total_memory_bytes: u64,
    pub total_memory_mb: u64,
}

/// Result of unloading resources
pub struct UnloadResult {
    pub count: usize,
    pub total_size: u64,
}

/// Unload all loaded resources, freeing memory
///
/// Returns the number of resources unloaded and the total size freed in bytes.
pub fn unload_all_resources() -> UnloadResult {
    info!("Unloading all loaded resources");
    LazyResourceMap::unload_all_loaded()
}

/// Get current cache statistics
pub fn get_cache_stats() -> CacheStats {
    let binding = LAZY_RESOURCE_MAP.lock().unwrap();

    // Count loaded resources (both LoadedZipFile and Custom)
    let loaded_count = binding
        .values()
        .filter(|r| matches!(r.backing, ResourceBacking::LoadedZipFile { .. } | ResourceBacking::Custom { .. }))
        .count();

    // Use global counter for total size (includes custom resources)
    let total_size = TOTAL_LOADED_BYTES.load(Ordering::Relaxed);

    CacheStats {
        loaded_resources: loaded_count,
        total_memory_bytes: total_size,
        total_memory_mb: total_size / (1024 * 1024),
    }
}

/// Increment the reference count for a resource
///
/// This should be called when a resource is acquired for use.
/// Resources with ref_count > 0 will not be unloaded.
pub fn increment_ref(file_name: &str) -> bool {
    let lowercase_key = file_name.to_lowercase();
    let binding = LAZY_RESOURCE_MAP.lock().unwrap();
    if let Some(resource) = binding.get(&lowercase_key) {
        resource.ref_count.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

/// Decrement the reference count for a resource
///
/// This should be called when a resource is released.
/// Returns the new ref count (0 means the resource can now be unloaded).
pub fn decrement_ref(file_name: &str) -> Option<u32> {
    let lowercase_key = file_name.to_lowercase();
    let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
    binding.get_mut(&lowercase_key).map(release_holder)
}

/// Get the current reference count for a resource
///
/// Returns None if the resource doesn't exist.
pub fn get_ref_count(file_name: &str) -> Option<u32> {
    let lowercase_key = file_name.to_lowercase();
    let binding = LAZY_RESOURCE_MAP.lock().unwrap();
    binding.get(&lowercase_key).map(|r| r.ref_count.load(Ordering::Relaxed))
}

/// Adds one holder to the resource at `resource_ptr`, whether it is in the map or retired. A pointer the map does not
/// own (a vanilla-allocated resource, or one already freed) is ignored.
pub fn increment_ref_ptr(resource_ptr: u32) -> bool {
    if let Some(retired) = RETIRED_RESOURCES.lock().unwrap().get(&resource_ptr) {
        retired.ref_count.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    let key = unsafe { ref_from_memory::<BFResourcePtr>(resource_ptr) }.bf_resource_name.copy_to_string().to_lowercase();
    let binding = LAZY_RESOURCE_MAP.lock().unwrap();
    match binding.get(&key) {
        Some(resource) if backing_data(&resource.backing) == Some(resource_ptr) => {
            resource.ref_count.fetch_add(1, Ordering::Relaxed);
            true
        }
        _ => false,
    }
}

/// Releases one holder of the resource at `resource_ptr`. This is what the game's `delref` detours call.
///
/// A retired resource is freed when its last holder releases it. For one still in the map the count drops, and
/// the resource becomes unloadable at 0. The count never goes below 0, and a pointer the map does not own
/// (a vanilla-allocated resource, or one the map replaced under the same name) is ignored.
pub fn deref_resource_ptr(resource_ptr: u32) -> bool {
    {
        let mut retired = RETIRED_RESOURCES.lock().unwrap();
        if let Some(entry) = retired.get(&resource_ptr) {
            let remaining = saturating_decrement(&entry.ref_count);
            trace!("Released retired resource: {} (remaining holders: {})", entry.filename, remaining);
            if remaining == 0 {
                let mut entry = retired.remove(&resource_ptr).expect("entry was just found");
                drop(retired);
                LazyResourceMap::free_data(&entry.filename, entry.type_, resource_ptr);
                free_superseded(&mut entry.superseded);
            }
            return true;
        }
    }

    let key = unsafe { ref_from_memory::<BFResourcePtr>(resource_ptr) }.bf_resource_name.copy_to_string().to_lowercase();
    let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
    match binding.get_mut(&key) {
        Some(resource) if backing_data(&resource.backing) == Some(resource_ptr) => {
            let remaining = release_holder(resource);
            trace!("Dereferenced resource: {} (new count: {})", key, remaining);
            true
        }
        _ => false,
    }
}

/// Drops one holder of a resource in the map. When the last one lets go, the buffers a patch replaced meanwhile are freed.
fn release_holder(resource: &mut LazyResource) -> u32 {
    let remaining = saturating_decrement(&resource.ref_count);
    if remaining == 0 {
        free_superseded(&mut resource.superseded);
    }
    remaining
}

/// Replaces the data of the loaded resource `file_name` with `new_data`, a buffer from `alloc_text_data` (text types) or
/// `alloc_binary_data` holding `new_size` bytes of content. The map takes ownership of `new_data`.
///
/// The resource is marked modified, so it is never unloaded (the archive no longer holds what the game should see), and its
/// share of the byte counter follows the new size. The previous buffer is freed now if nothing holds the resource, otherwise
/// when the last holder releases it.
pub(crate) fn replace_resource_data(file_name: &str, new_data: u32, new_size: u32) -> anyhow::Result<()> {
    let key = file_name.to_ascii_lowercase();
    let mut binding = LAZY_RESOURCE_MAP.lock().unwrap();
    let resource = binding.get_mut(&key).with_context(|| format!("File not found: {}", file_name))?;
    let resource_ptr = backing_data(&resource.backing).with_context(|| format!("File is not loaded: {}", file_name))?;

    let file = unsafe { ref_from_memory::<BFResourcePtr>(resource_ptr) };
    let previous = SupersededData {
        data_ptr: file.data_ptr,
        content_size: file.content_size,
        text: resource.type_.is_text(),
    };
    write_live!(file, data_ptr, new_data);
    write_live!(file, content_size, new_size);

    uncount_loaded(resource.accounted_bytes);
    resource.accounted_bytes = new_size as u64;
    count_loaded(resource.accounted_bytes);
    resource.modified = true;

    if resource.ref_count.load(Ordering::Relaxed) == 0 {
        previous.free();
    } else {
        resource.superseded.push(previous);
    }
    Ok(())
}

/// Decrements without going below 0 and returns the new value.
fn saturating_decrement(count: &AtomicU32) -> u32 {
    match count.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| Some(current.saturating_sub(1))) {
        Ok(previous) | Err(previous) => previous.saturating_sub(1),
    }
}

/// Number of removed resources still waiting for their last holder.
#[cfg(any(test, feature = "reimplementation-tests"))]
pub(crate) fn retired_len() -> usize {
    RETIRED_RESOURCES.lock().unwrap().len()
}

pub const DISABLED_ARCHIVE_NAME: &str = "<disabled>";

/// Create an empty resource (zero-length content)
/// Used for disabling specific file types from ZTDs
///
/// # Arguments
/// * `filename` - The resource file name
/// * `file_type` - The type of the file
pub fn create_empty_resource(filename: String, file_type: ZTFileType) -> anyhow::Result<()> {
    let lowercase_filename = filename.to_lowercase();

    let ztfile = if file_type.is_text() {
        ZTFile::Text(CString::new("")?, file_type, 0)
    } else {
        ZTFile::RawBytes(Box::default(), file_type, 0)
    };
    let (lowercase_filename, file_type, data) = ztfile_to_raw_resource(DISABLED_ARCHIVE_NAME, lowercase_filename, ztfile)?;

    LazyResourceMap::insert_custom(lowercase_filename, file_type, data);
    Ok(())
}

/// Check if a file is already loaded in the resource map
///
/// # Arguments
/// * `file_name` - The file name to check (case-insensitive)
///
/// # Returns
/// * `true` if the file exists in the resource map
/// * `false` if the file is not in the resource map
pub fn check_file_loaded(file_name: &str) -> bool {
    LAZY_RESOURCE_MAP.lock().unwrap().contains_key(&file_name.to_lowercase())
}

/// Mark a file as originating from a disabled ZTD
///
/// This is used to track files from disabled ZTDs so that we can log
/// appropriate errors only when the vanilla game actually tries to load them.
///
/// # Arguments
/// * `file_name` - The file name to mark (case-insensitive)
pub fn mark_disabled_ztd_file(file_name: &str) {
    DISABLED_ZTD_FILES.lock().unwrap().insert(file_name.to_lowercase());
}

/// Check if a file originated from a disabled ZTD
///
/// This is used to detect when vanilla is trying to load a file from a disabled ZTD.
///
/// # Arguments
/// * `file_name` - The file name to check (case-insensitive)
///
/// # Returns
/// * `true` if the file was marked as coming from a disabled ZTD
/// * `false` otherwise
pub fn is_disabled_ztd_file(file_name: &str) -> bool {
    DISABLED_ZTD_FILES.lock().unwrap().contains(&file_name.to_lowercase())
}

#[cfg(test)]
mod tests {
    //! Tests for the ownership, accounting and unloading rules in the module doc.
    //!
    //! The map and the byte counter are process-global, so every test holds `TEST_LOCK` and starts from an empty map
    //! and a zero counter (the previous contents are leaked on purpose: a failed test may leave them in any state).

    use std::{
        alloc::{GlobalAlloc, Layout, System},
        fs::File,
        io::Write,
        sync::{
            atomic::{AtomicBool, AtomicUsize},
            MutexGuard,
        },
    };

    use super::*;
    use crate::write_live;
    use openzt_configparser::ini::Ini;

    static TEST_LOCK: Mutex<()> = Mutex::new(());
    static ARCHIVE_COUNTER: AtomicU32 = AtomicU32::new(0);

    /// Reports whether one watched heap address has been freed, so a test can tell "this allocation was freed" without
    /// reading freed memory. Only allocations the watched test itself made can match the address while they are live.
    struct FreeWatch;

    static WATCHED_ADDRESS: AtomicUsize = AtomicUsize::new(0);
    static WATCHED_FREED: AtomicBool = AtomicBool::new(false);

    unsafe impl GlobalAlloc for FreeWatch {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            if ptr as usize == WATCHED_ADDRESS.load(Ordering::Relaxed) {
                WATCHED_FREED.store(true, Ordering::Relaxed);
            }
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            if ptr as usize == WATCHED_ADDRESS.load(Ordering::Relaxed) {
                WATCHED_FREED.store(true, Ordering::Relaxed);
            }
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: FreeWatch = FreeWatch;

    fn watch_for_free(address: u32) {
        WATCHED_FREED.store(false, Ordering::Relaxed);
        WATCHED_ADDRESS.store(address as usize, Ordering::Relaxed);
    }

    fn watched_was_freed() -> bool {
        WATCHED_FREED.load(Ordering::Relaxed)
    }

    struct Fixture {
        _guard: MutexGuard<'static, ()>,
    }

    impl Fixture {
        fn new() -> Self {
            let guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let mut map = LAZY_RESOURCE_MAP.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::forget(std::mem::take(&mut *map));
            std::mem::forget(std::mem::take(&mut *RETIRED_RESOURCES.lock().unwrap_or_else(|e| e.into_inner())));
            TOTAL_LOADED_BYTES.store(0, Ordering::Relaxed);
            Fixture { _guard: guard }
        }
    }

    fn counter() -> u64 {
        TOTAL_LOADED_BYTES.load(Ordering::Relaxed)
    }

    fn bf(ptr: u32) -> &'static BFResourcePtr {
        unsafe { &*(ptr as *const BFResourcePtr) }
    }

    fn resource_bytes(ptr: u32) -> Vec<u8> {
        let resource = bf(ptr);
        unsafe { slice::from_raw_parts(resource.data_ptr as *const u8, resource.content_size as usize) }.to_vec()
    }

    /// Writes a stored (uncompressed) zip with the given files and opens it as a `ZtdArchive`.
    fn make_archive(files: &[(&str, &[u8])]) -> Arc<Mutex<ZtdArchive>> {
        let path = std::env::temp_dir().join(format!(
            "openzt_lrm_test_{}_{}.ztd",
            std::process::id(),
            ARCHIVE_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
        Arc::new(Mutex::new(ZtdArchive::new(&path).unwrap()))
    }

    /// Registers a text resource the way `add_ztfile` does and returns its `BFResourcePtr` address.
    fn add_custom_text(name: &str, type_: ZTFileType, text: &str) -> u32 {
        let ztfile = ZTFile::builder()
            .file_name(name.to_string())
            .file_size(text.len() as u32)
            .type_(type_)
            .cstring_data(CString::new(text).unwrap())
            .build();
        let (file_name, type_, ptr) = ztfile_to_raw_resource("test.ztd", name.to_string(), ztfile).unwrap();
        LazyResourceMap::insert_custom(file_name, type_, ptr);
        ptr
    }

    /// Registers a binary resource the way `add_ztfile` does and returns its `BFResourcePtr` address.
    fn add_custom_bytes(name: &str, type_: ZTFileType, bytes: &[u8]) -> u32 {
        let ztfile = ZTFile::builder()
            .file_name(name.to_string())
            .file_size(bytes.len() as u32)
            .type_(type_)
            .raw_data(bytes.to_vec().into_boxed_slice())
            .build();
        let (file_name, type_, ptr) = ztfile_to_raw_resource("test.ztd", name.to_string(), ztfile).unwrap();
        LazyResourceMap::insert_custom(file_name, type_, ptr);
        ptr
    }

    /// Simulates a patch (`modify_ztfile*`) changing the size a resource reports.
    fn patch_content_size(ptr: u32, new_size: u32) {
        write_live!(bf(ptr), content_size, new_size);
    }

    fn lazy_entry(name: &str, bytes: &[u8]) -> Arc<Mutex<ZtdArchive>> {
        let archive = make_archive(&[(name, bytes)]);
        LazyResourceMap::insert_lazy(name.to_string(), archive.clone());
        archive
    }

    #[test]
    fn custom_resource_is_counted_and_removed() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_basic.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        assert_eq!(counter(), 8);
        assert!(LazyResourceMap::remove("lrm_basic.cfg".to_string()).is_some());
        assert_eq!(counter(), 0);
        assert!(!check_file("lrm_basic.cfg"));
    }

    /// Positive control for `FreeWatch`: the tests that check a buffer was or was not freed rely on it noticing a free.
    #[test]
    fn remove_frees_the_resource_struct() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_free.cfg", ZTFileType::Cfg, "x");
        watch_for_free(ptr);
        LazyResourceMap::remove("lrm_free.cfg".to_string()).unwrap();
        assert!(watched_was_freed());
    }

    /// The smallest animation `Animation::parse` accepts: speed, an empty palette name, zero frames.
    const EMPTY_ANIMATION: [u8; 13] = [1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];

    #[test]
    fn modify_animation_success_replaces_data() {
        let _fixture = Fixture::new();
        let ptr = add_custom_bytes("lrm_anim_ok", ZTFileType::Animation, &EMPTY_ANIMATION);
        crate::resource_manager::ztfile::modify_ztfile_as_animation("lrm_anim_ok", |_| Ok(())).unwrap();
        assert_eq!(resource_bytes(ptr), EMPTY_ANIMATION);
    }

    #[test]
    fn replace_custom_resource_adjusts_counter() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_replace.cfg", ZTFileType::Cfg, "0123456789");
        add_custom_text("lrm_replace.cfg", ZTFileType::Cfg, "abc");
        assert_eq!(counter(), 3);
        assert_eq!(LazyResourceMap::len(), 1);
    }

    #[test]
    fn lazy_load_unload_reload() {
        let _fixture = Fixture::new();
        let content = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let _archive = lazy_entry("lrm_lazy.lle", &content);
        assert_eq!(counter(), 0);
        assert_eq!(LazyResourceMap::not_loaded_len(), 1);

        let loaded = LazyResourceMap::get("lrm_lazy.lle").unwrap().unwrap();
        assert_eq!(resource_bytes(loaded.data), content);
        assert_eq!(counter(), content.len() as u64);
        assert_eq!(LazyResourceMap::loaded_len(), 1);
        assert_eq!(get_ref_count("lrm_lazy.lle"), Some(1));

        // Referenced: the unload is refused and the data stays.
        assert_eq!(LazyResourceMap::unload_resource("lrm_lazy.lle"), None);
        assert_eq!(LazyResourceMap::loaded_len(), 1);
        assert_eq!(counter(), content.len() as u64);

        assert_eq!(decrement_ref("lrm_lazy.lle"), Some(0));
        assert_eq!(LazyResourceMap::unload_resource("lrm_lazy.lle"), Some(content.len() as u64));
        assert_eq!(LazyResourceMap::not_loaded_len(), 1);
        assert_eq!(counter(), 0);

        let reloaded = LazyResourceMap::get("lrm_lazy.lle").unwrap().unwrap();
        assert_eq!(resource_bytes(reloaded.data), content);
        assert_eq!(counter(), content.len() as u64);
    }

    #[test]
    fn check_file_ignores_case() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_case.cfg", ZTFileType::Cfg, "x");
        assert!(check_file("LRM_Case.CFG"));
        assert!(check_file("lrm_case.cfg"));
    }

    #[test]
    fn modify_ini_error_from_modifier_leaves_resource_unchanged() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_ini_err.ini", ZTFileType::Ini, "[a]\nk=v\n");
        let (data_before, size_before) = (bf(ptr).data_ptr, bf(ptr).content_size);
        let result = crate::resource_manager::ztfile::modify_ztfile_as_ini("lrm_ini_err.ini", |_| Err(anyhow::anyhow!("rejected")));
        assert!(result.is_err());
        assert_eq!((bf(ptr).data_ptr, bf(ptr).content_size), (data_before, size_before));
    }

    #[test]
    fn modify_ini_success_replaces_data_and_size() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_ini_ok.ini", ZTFileType::Ini, "[a]\nk=v\n");
        crate::resource_manager::ztfile::modify_ztfile_as_ini("lrm_ini_ok.ini", |ini: &mut Ini| {
            ini.set("a", "k", Some("changed".to_string()));
            Ok(())
        })
        .unwrap();
        let text = String::from_utf8(resource_bytes(ptr)).unwrap();
        assert!(text.contains("changed"), "{text}");
    }

    // ---- Accounting and entry lifecycle ----

    #[test]
    fn remove_after_content_size_changed_restores_counter() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_patched.cfg", ZTFileType::Cfg, "0123456789");
        patch_content_size(ptr, 25);
        LazyResourceMap::remove("lrm_patched.cfg".to_string()).unwrap();
        assert_eq!(counter(), 0);
    }

    #[test]
    fn replace_custom_after_content_size_changed_restores_counter() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_patched_replace.cfg", ZTFileType::Cfg, "0123456789");
        patch_content_size(ptr, 25);
        add_custom_text("lrm_patched_replace.cfg", ZTFileType::Cfg, "abc");
        assert_eq!(counter(), 3);
    }

    #[test]
    fn replace_loaded_with_lazy_subtracts_size() {
        let _fixture = Fixture::new();
        let _archive = lazy_entry("lrm_replace_lazy.lle", &[1, 2, 3, 4]);
        LazyResourceMap::get("lrm_replace_lazy.lle").unwrap().unwrap();
        assert_eq!(counter(), 4);
        let _archive = lazy_entry("lrm_replace_lazy.lle", &[9, 9]);
        assert_eq!(counter(), 0);
    }

    #[test]
    fn counter_never_wraps() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_wrap.cfg", ZTFileType::Cfg, "0123456789");
        patch_content_size(ptr, 1000);
        LazyResourceMap::remove("lrm_wrap.cfg".to_string()).unwrap();
        assert!(counter() < u64::MAX / 2, "counter wrapped to {}", counter());
    }

    #[test]
    fn unload_all_loaded_leaves_entries_findable() {
        let _fixture = Fixture::new();
        let _archive = lazy_entry("lrm_unload_all.lle", &[1, 2, 3, 4]);
        LazyResourceMap::get("lrm_unload_all.lle").unwrap().unwrap();
        decrement_ref("lrm_unload_all.lle").unwrap();
        let result = LazyResourceMap::unload_all_loaded();
        assert_eq!(result.count, 1);
        assert!(check_file("lrm_unload_all.lle"));
        assert_eq!(LazyResourceMap::not_loaded_len(), 1);
        assert_eq!(counter(), 0);
    }

    #[test]
    fn failed_lazy_load_leaves_ref_count_zero() {
        let _fixture = Fixture::new();
        // The entry says it lives in an archive that does not contain it.
        let archive = make_archive(&[("something_else.lle", &[0])]);
        LazyResourceMap::insert_lazy("lrm_missing.lle".to_string(), archive);
        assert!(LazyResourceMap::get("lrm_missing.lle").is_err());
        assert_eq!(get_ref_count("lrm_missing.lle"), Some(0));
    }

    #[test]
    fn get_file_leaves_ref_count_unchanged() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_get_file.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        assert!(get_file("lrm_get_file.cfg").is_some());
        assert_eq!(get_ref_count("lrm_get_file.cfg"), Some(0));
    }

    #[test]
    fn reregistering_the_same_pointer_keeps_it_alive() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_same_ptr.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        watch_for_free(ptr);
        update_resource("lrm_same_ptr.cfg".to_string(), ZTFileType::Cfg, ptr);
        assert!(!watched_was_freed(), "the pointer the map still holds was freed");
    }

    #[test]
    fn modify_ini_cstring_failure_leaves_data_and_size_unchanged() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_ini_nul.ini", ZTFileType::Ini, "[a]\nk=v\n");
        let (data_before, size_before) = (bf(ptr).data_ptr, bf(ptr).content_size);
        let result = crate::resource_manager::ztfile::modify_ztfile_as_ini("lrm_ini_nul.ini", |ini: &mut Ini| {
            ini.set("a", "k", Some("x\0y".to_string()));
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!((bf(ptr).data_ptr, bf(ptr).content_size), (data_before, size_before));
    }

    #[test]
    fn modify_animation_failure_leaves_data_valid() {
        let _fixture = Fixture::new();
        let ptr = add_custom_bytes("lrm_anim_bad", ZTFileType::Animation, &EMPTY_ANIMATION);
        watch_for_free(bf(ptr).data_ptr);
        let result = crate::resource_manager::ztfile::modify_ztfile_as_animation("lrm_anim_bad", |_| Err(anyhow::anyhow!("rejected")));
        assert!(result.is_err());
        assert!(!watched_was_freed(), "the old buffer was freed although the edit failed");
        assert_eq!(resource_bytes(ptr), EMPTY_ANIMATION);
    }

    #[test]
    fn contains_key_ignores_case() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_contains.cfg", ZTFileType::Cfg, "x");
        assert!(LazyResourceMap::contains_key("LRM_Contains.CFG"));
    }

    // ---- Unload passes ----

    const NO_STALE: Duration = Duration::from_secs(10 * 24 * 3600);

    /// Loads a 10-byte `.lle` resource last used `age_secs` ago and releases the reference `get` took.
    fn loaded_aged(name: &str, age_secs: u64) -> Arc<Mutex<ZtdArchive>> {
        let archive = lazy_entry(name, &[7; 10]);
        LazyResourceMap::get(name).unwrap().unwrap();
        decrement_ref(name).unwrap();
        let mut map = LAZY_RESOURCE_MAP.lock().unwrap();
        map.get_mut(name).unwrap().last_accessed = Instant::now() - Duration::from_secs(age_secs);
        archive
    }

    fn pass(max: u64, target: u64, stale: Duration, max_stale: usize, protect: Option<&str>) {
        LazyResourceMap::unload_pass(max, target, stale, max_stale, Duration::from_secs(5), protect);
    }

    #[test]
    fn pass_under_the_maximum_unloads_nothing() {
        let _fixture = Fixture::new();
        let _a = loaded_aged("lrm_pass_a.lle", 300);
        pass(30, 0, Duration::ZERO, 64, None);
        assert_eq!(LazyResourceMap::loaded_len(), 1);
        assert_eq!(counter(), 10);
    }

    #[test]
    fn pass_unloads_oldest_first_until_the_target() {
        let _fixture = Fixture::new();
        let _a = loaded_aged("lrm_pass_old.lle", 300);
        let _b = loaded_aged("lrm_pass_mid.lle", 200);
        let _c = loaded_aged("lrm_pass_new.lle", 100);
        pass(25, 15, NO_STALE, 64, None);
        assert_eq!(counter(), 10);
        assert_eq!(get_ref_count("lrm_pass_new.lle"), Some(0));
        let map = LAZY_RESOURCE_MAP.lock().unwrap();
        assert!(matches!(map["lrm_pass_old.lle"].backing, ResourceBacking::LazyZipFile { .. }));
        assert!(matches!(map["lrm_pass_mid.lle"].backing, ResourceBacking::LazyZipFile { .. }));
        assert!(matches!(map["lrm_pass_new.lle"].backing, ResourceBacking::LoadedZipFile { .. }));
    }

    #[test]
    fn pass_keeps_unloading_stale_entries_past_the_target() {
        let _fixture = Fixture::new();
        let _a = loaded_aged("lrm_stale_a.lle", 300);
        let _b = loaded_aged("lrm_stale_b.lle", 200);
        let _c = loaded_aged("lrm_stale_c.lle", 100);
        // The oldest alone reaches the target; the second is stale too, the third is not.
        pass(25, 20, Duration::from_secs(150), 64, None);
        assert_eq!(counter(), 10);
        assert_eq!(LazyResourceMap::loaded_len(), 1);
    }

    #[test]
    fn pass_caps_the_stale_entries_beyond_the_target() {
        let _fixture = Fixture::new();
        let _a = loaded_aged("lrm_cap_a.lle", 300);
        let _b = loaded_aged("lrm_cap_b.lle", 250);
        let _c = loaded_aged("lrm_cap_c.lle", 200);
        let _d = loaded_aged("lrm_cap_d.lle", 100);
        // One for the target, then at most one of the two stale ones.
        pass(35, 30, Duration::from_secs(150), 1, None);
        assert_eq!(counter(), 20);
        assert_eq!(LazyResourceMap::loaded_len(), 2);
    }

    #[test]
    fn pass_never_cuts_the_target_short() {
        let _fixture = Fixture::new();
        let _a = loaded_aged("lrm_must_a.lle", 300);
        let _b = loaded_aged("lrm_must_b.lle", 200);
        let _c = loaded_aged("lrm_must_c.lle", 100);
        pass(5, 0, NO_STALE, 0, None);
        assert_eq!(counter(), 0);
    }

    #[test]
    fn pass_leaves_referenced_custom_and_protected_resources() {
        let _fixture = Fixture::new();
        add_custom_text("lrm_keep_custom.cfg", ZTFileType::Cfg, "0123456789");
        let _held = loaded_aged("lrm_keep_held.lle", 300);
        assert_eq!(increment_ref("lrm_keep_held.lle"), true);
        let _kept = loaded_aged("lrm_keep_protected.lle", 300);
        pass(0, 0, Duration::ZERO, 64, Some("lrm_keep_protected.lle"));
        assert_eq!(counter(), 30);
        assert_eq!(LazyResourceMap::loaded_len(), 3);
    }

    // ---- Data ownership ----

    fn terminator(ptr: u32) -> u8 {
        let resource = bf(ptr);
        unsafe { *(resource.data_ptr as *const u8).add(resource.content_size as usize) }
    }

    #[test]
    fn text_data_is_sized_from_the_data_and_terminated() {
        let _fixture = Fixture::new();
        let from_cstring = add_custom_text("lrm_term_a.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        // A size hint of 0 and unterminated bytes, as several callers pass.
        let (name, type_, from_bytes) =
            ztfile_to_raw_resource("test.ztd", "lrm_term_b.ai".to_string(), ZTFile::RawBytes(b"[b]\nk=v".to_vec().into_boxed_slice(), ZTFileType::Ai, 0)).unwrap();
        LazyResourceMap::insert_custom(name, type_, from_bytes);
        let archive = lazy_entry("lrm_term_c.cfg", b"[c]\nk=v");
        let loaded = LazyResourceMap::get("lrm_term_c.cfg").unwrap().unwrap().data;

        for (ptr, len) in [(from_cstring, 8), (from_bytes, 7), (loaded, 7)] {
            assert_eq!(bf(ptr).content_size, len);
            assert_eq!(terminator(ptr), 0);
        }
        drop(archive);
    }

    #[test]
    fn removing_a_text_resource_frees_its_data() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_free_text.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        watch_for_free(bf(ptr).data_ptr);
        assert!(LazyResourceMap::remove("lrm_free_text.cfg".to_string()).is_some());
        assert!(watched_was_freed(), "the text buffer was leaked");
    }

    #[test]
    fn unloading_a_text_resource_frees_its_data_and_reload_restores_it() {
        let _fixture = Fixture::new();
        let _archive = lazy_entry("lrm_unload_text.cfg", b"[a]\nk=v\n");
        let ptr = LazyResourceMap::get("lrm_unload_text.cfg").unwrap().unwrap().data;
        decrement_ref("lrm_unload_text.cfg").unwrap();
        watch_for_free(bf(ptr).data_ptr);
        assert_eq!(LazyResourceMap::unload_resource("lrm_unload_text.cfg"), Some(8));
        assert!(watched_was_freed(), "the text buffer was leaked");

        let reloaded = LazyResourceMap::get("lrm_unload_text.cfg").unwrap().unwrap().data;
        assert_eq!(resource_bytes(reloaded), b"[a]\nk=v\n");
    }

    #[test]
    fn empty_resources_are_readable_and_removable_for_every_kind() {
        let _fixture = Fixture::new();
        create_empty_resource("lrm_empty.cfg".to_string(), ZTFileType::Cfg).unwrap();
        create_empty_resource("lrm_empty.bmp".to_string(), ZTFileType::Bmp).unwrap();
        for name in ["lrm_empty.cfg", "lrm_empty.bmp"] {
            let ptr = LazyResourceMap::get(name).unwrap().unwrap().data;
            assert_eq!(bf(ptr).content_size, 0);
            assert_eq!(unsafe { *(bf(ptr).data_ptr as *const u8) }, 0, "{name}");
            assert!(decrement_ref(name).is_some());
            assert!(LazyResourceMap::remove(name.to_string()).is_some());
        }
    }

    // ---- Patched resources ----

    fn patch_ini(name: &str, key: &str, value: &str) {
        let (key, value) = (key.to_string(), value.to_string());
        crate::resource_manager::ztfile::modify_ztfile_as_ini(name, move |ini: &mut Ini| {
            ini.set("a", &key, Some(value.clone()));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn patched_resource_is_never_unloaded() {
        let _fixture = Fixture::new();
        let _archive = lazy_entry("lrm_patched_keep.cfg", b"[a]\nk=v\n");
        LazyResourceMap::get("lrm_patched_keep.cfg").unwrap().unwrap();
        decrement_ref("lrm_patched_keep.cfg").unwrap();

        patch_ini("lrm_patched_keep.cfg", "added", "yes");
        let ptr = LazyResourceMap::get("lrm_patched_keep.cfg").unwrap().unwrap().data;
        decrement_ref("lrm_patched_keep.cfg").unwrap();
        let patched = resource_bytes(ptr);
        assert!(String::from_utf8_lossy(&patched).contains("added"), "{}", String::from_utf8_lossy(&patched));
        assert_eq!(counter(), patched.len() as u64, "the counter follows the new size");

        assert_eq!(LazyResourceMap::unload_resource("lrm_patched_keep.cfg"), None);
        assert_eq!(LazyResourceMap::unload_all_loaded().count, 0);
        pass(0, 0, Duration::ZERO, 64, None);
        assert_eq!(resource_bytes(LazyResourceMap::get("lrm_patched_keep.cfg").unwrap().unwrap().data), patched);
        assert_eq!(counter(), patched.len() as u64);
    }

    #[test]
    fn patching_frees_the_old_buffer_when_nothing_holds_the_resource() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_patch_free.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        let old_data = bf(ptr).data_ptr;
        watch_for_free(old_data);
        patch_ini("lrm_patch_free.cfg", "k", "w");
        assert_ne!(bf(ptr).data_ptr, old_data);
        assert!(watched_was_freed(), "the replaced buffer was leaked");
        assert_eq!(get_ref_count("lrm_patch_free.cfg"), Some(0), "the patch helper released its hold");
    }

    #[test]
    fn patching_keeps_the_old_buffer_until_the_last_holder_releases() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_patch_held.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        assert!(increment_ref("lrm_patch_held.cfg"));
        let old_data = bf(ptr).data_ptr;
        watch_for_free(old_data);

        patch_ini("lrm_patch_held.cfg", "k", "w");
        assert!(!watched_was_freed(), "freed while the game holds the resource");
        assert_eq!(unsafe { *(old_data as *const u8) }, b'[', "the old buffer must still be readable");

        assert!(deref_resource_ptr(ptr));
        assert!(watched_was_freed(), "not freed after the last release");
    }

    #[test]
    fn removing_a_patched_held_resource_frees_everything_on_the_last_release() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_patch_retire.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        assert!(increment_ref("lrm_patch_retire.cfg"));
        let old_data = bf(ptr).data_ptr;
        patch_ini("lrm_patch_retire.cfg", "k", "w");

        watch_for_free(old_data);
        remove_resource("lrm_patch_retire.cfg");
        assert_eq!(retired_len(), 1);
        assert!(!watched_was_freed());
        assert!(deref_resource_ptr(ptr));
        assert!(watched_was_freed(), "the superseded buffer was leaked with the retired resource");
        assert_eq!(retired_len(), 0);
    }

    #[test]
    fn failed_patch_leaves_the_resource_unmodified_and_loadable() {
        let _fixture = Fixture::new();
        let _archive = lazy_entry("lrm_patch_fail.cfg", b"[a]\nk=v\n");
        LazyResourceMap::get("lrm_patch_fail.cfg").unwrap().unwrap();
        decrement_ref("lrm_patch_fail.cfg").unwrap();
        let result = crate::resource_manager::ztfile::modify_ztfile_as_ini("lrm_patch_fail.cfg", |_| Err(anyhow::anyhow!("rejected")));
        assert!(result.is_err());
        assert_eq!(get_ref_count("lrm_patch_fail.cfg"), Some(0));
        assert!(LazyResourceMap::unload_resource("lrm_patch_fail.cfg").is_some(), "an unmodified resource still unloads");
    }

    #[test]
    fn patching_an_unknown_resource_fails() {
        let _fixture = Fixture::new();
        assert!(crate::resource_manager::ztfile::modify_ztfile_as_ini("lrm_not_there.cfg", |_| Ok(())).is_err());
        assert!(replace_resource_data("lrm_not_there.cfg", 0, 0).is_err());
    }

    // ---- Retiring ----

    #[test]
    fn removing_a_held_resource_retires_it_until_the_last_release() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_retire.cfg", ZTFileType::Cfg, "[a]\nk=v\n");
        assert!(increment_ref("lrm_retire.cfg"));
        assert!(increment_ref("lrm_retire.cfg"));
        watch_for_free(ptr);

        remove_resource("lrm_retire.cfg");
        assert!(!check_file("lrm_retire.cfg"));
        assert_eq!(counter(), 0);
        assert_eq!(retired_len(), 1);
        assert!(!watched_was_freed(), "freed while held");
        assert_eq!(bf(ptr).content_size, 8);

        assert!(deref_resource_ptr(ptr));
        assert!(!watched_was_freed(), "freed with a holder left");
        assert_eq!(retired_len(), 1);

        assert!(deref_resource_ptr(ptr));
        assert!(watched_was_freed(), "not freed after the last release");
        assert_eq!(retired_len(), 0);
        assert!(!deref_resource_ptr(ptr), "a freed pointer is ignored");
    }

    #[test]
    fn replacing_a_held_resource_keeps_the_old_one_and_leaves_the_new_count_alone() {
        let _fixture = Fixture::new();
        let old = add_custom_text("lrm_swap.cfg", ZTFileType::Cfg, "old");
        assert!(increment_ref("lrm_swap.cfg"));
        watch_for_free(old);
        let new = add_custom_text("lrm_swap.cfg", ZTFileType::Cfg, "newer");
        assert_ne!(old, new);
        assert!(!watched_was_freed());
        assert_eq!(get_ref_count("lrm_swap.cfg"), Some(0));
        assert_eq!(retired_len(), 1);

        // The old pointer's release must not touch the replacement's count.
        assert!(increment_ref("lrm_swap.cfg"));
        assert!(deref_resource_ptr(old));
        assert!(watched_was_freed());
        assert_eq!(get_ref_count("lrm_swap.cfg"), Some(1));
        assert_eq!(retired_len(), 0);
    }

    #[test]
    fn removing_an_unheld_resource_frees_it_at_once() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_unheld.cfg", ZTFileType::Cfg, "x");
        watch_for_free(ptr);
        remove_resource("lrm_unheld.cfg");
        assert!(watched_was_freed());
        assert_eq!(retired_len(), 0);
    }

    #[test]
    fn release_by_pointer_counts_down_the_map_entry_and_ignores_strangers() {
        let _fixture = Fixture::new();
        let ptr = add_custom_text("lrm_ptr_ref.cfg", ZTFileType::Cfg, "x");
        assert!(increment_ref_ptr(ptr));
        assert_eq!(get_ref_count("lrm_ptr_ref.cfg"), Some(1));
        assert!(deref_resource_ptr(ptr));
        assert_eq!(get_ref_count("lrm_ptr_ref.cfg"), Some(0));
        assert!(deref_resource_ptr(ptr));
        assert_eq!(get_ref_count("lrm_ptr_ref.cfg"), Some(0));

        // Same name, different allocation: not ours.
        let stranger = Box::into_raw(Box::new(bf(ptr).clone())) as u32;
        assert!(!increment_ref_ptr(stranger));
        assert!(!deref_resource_ptr(stranger));
        assert_eq!(get_ref_count("lrm_ptr_ref.cfg"), Some(0));
        drop(unsafe { Box::from_raw(stranger as *mut BFResourcePtr) });
    }
}
