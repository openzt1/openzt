use openzt_detour_macro::detour_mod;
use tracing::error;

/// `(name, is_enabled)` per detour in this module, for the live battery's `LAZYRESOURCEMAP_DETOURS_ENABLED`.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    zoo_resource_mgr::status()
}

pub fn init_hooks() {
    if unsafe { zoo_resource_mgr::init_detours() }.is_err() {
        error!("Error initialising custom expansion detours");
    };
}

pub(crate) use zoo_resource_mgr::resource_attempt;

#[detour_mod]
mod zoo_resource_mgr {
    use std::collections::HashMap;
    use std::ffi::{c_void, CString};
    use std::time::Instant;

    use tracing::{debug, error, info, warn};

    use openzt_detour::generated::bfresource::{ATTEMPT, FIND_0, FIND_1, PREPARE, SET_HANDLE_0};
    use openzt_detour::generated::bfresourcemgr::{ADD_PATH, CONSTRUCTOR};
    use openzt_detour::generated::bfresourceptr::{
        DELREF_0, DELREF_1, DELREF_10, DELREF_11, DELREF_12, DELREF_13, DELREF_14, DELREF_15, DELREF_16, DELREF_17, DELREF_18, DELREF_19, DELREF_2, DELREF_20,
        DELREF_21, DELREF_22, DELREF_23, DELREF_24, DELREF_25, DELREF_26, DELREF_27, DELREF_28, DELREF_29, DELREF_3, DELREF_4, DELREF_5, DELREF_6, DELREF_7, DELREF_8,
        DELREF_9,
    };
    use openzt_detour::generated::ztui_general::GET_INFO_IMAGE_NAME;

    use crate::{
        mods,
        resource_manager::{
            bfresourcemgr::BFResourcePtr,
            dependency_resolver::DependencyResolver,
            lazyresourcemap::{check_file, deref_resource_ptr, get_file_ptr, increment_ref_ptr, is_disabled_ztd_file},
            legacy_loading::{load_resources, OPENZT_DIR0},
            mod_config::{get_openzt_config, save_openzt_config},
            openzt_mods::{discover_mods, get_location_or_habitat_by_id},
            vanilla_lookup,
            validation::{log_validation_result, validate_load_order},
        },
        util::{get_string_from_memory, load_zoo_ini, ref_from_memory, save_to_memory},
        write_live,
    };

    ///When Zoo Tycoon tries to load a resource we check if it's a resource we've already loaded and return that instead
    #[detour(ATTEMPT)]
    unsafe extern "thiscall" fn zoo_bf_resource_attempt(this_ptr: *const u32, file_name: *const i8) -> bool {
        resource_attempt(this_ptr as u32, file_name as u32)
    }

    /// `BFResource::attempt` as the game sees it: a resource the lazy map holds, else vanilla's lookup.
    pub(crate) fn resource_attempt(slot: u32, name: u32) -> bool {
        bf_resource_inner(slot, name) || vanilla_lookup::attempt(slot, name)
    }

    ///When Zoo Tycoon tries to load a resource we check if it's a resource we've already loaded and return that instead
    #[detour(PREPARE)]
    unsafe extern "thiscall" fn zoo_bf_resource_prepare(this_ptr: *const u32, file_name: *const u8) -> bool {
        if bf_resource_inner(this_ptr as u32, file_name as u32) {
            return true;
        }

        vanilla_lookup::prepare(this_ptr as u32, file_name as u32)
    }

    #[detour(FIND_0)]
    unsafe extern "cdecl" fn zoo_bf_resource_find_prefix_suffix(out_set: *const c_void, prefix: u32, suffix: u32) -> *const c_void {
        vanilla_lookup::find(out_set as u32, Some(prefix), suffix);
        out_set
    }

    #[detour(FIND_1)]
    unsafe extern "cdecl" fn zoo_bf_resource_find_suffix(out_set: *const c_void, suffix: u32) -> *const c_void {
        vanilla_lookup::find(out_set as u32, None, suffix);
        out_set
    }

    fn bf_resource_inner(this_ptr: u32, file_name: u32) -> bool {
        let mut file_name_string = get_string_from_memory(file_name).to_lowercase();
        if file_name_string.starts_with(OPENZT_DIR0) {
            match parse_openzt_resource_string(file_name_string.clone()) {
                Ok(resource_name) => {
                    file_name_string = resource_name;
                }
                Err(e) => {
                    info!("Failed to parse openzt resource string: {} {}", file_name_string, e);
                    return false;
                }
            }
        }
        if !check_file(&file_name_string) {
            // Check if this is a file from a disabled ZTD
            if is_disabled_ztd_file(&file_name_string) {
                error!(
                    "Vanilla game is loading file '{}' from a disabled ZTD! \
                     The file has an unsupported type (not .cfg/.uca/.ucb/.ucs) \
                     and could not be disabled. This indicates a configuration mistake.",
                    file_name_string
                );
            }
            return false;
        }

        if let Some(ptr) = get_file_ptr(&file_name_string) {
            let bfrp = unsafe { ref_from_memory::<BFResourcePtr>(ptr) };

            if bfrp.num_refs < 100 {
                debug!("Resource '{}' refs have been lost {}", file_name_string, 100 - bfrp.num_refs);
                write_live!(bfrp, num_refs, 100);
            }

            save_to_memory(this_ptr, ptr);
            true
        } else {
            false
        }
    }

    fn parse_openzt_resource_string(file_name: String) -> Result<String, &'static str> {
        if file_name.starts_with(OPENZT_DIR0) {
            let split = file_name.split('/').collect::<Vec<&str>>();
            if split.len() == 2 || split.len() == 3 {
                return Ok(split[1].to_owned());
            }
        }
        Err("Invalid openzt resource string")
    }

    /// Parse disabled entries into mod IDs and ZTD filenames
    ///
    /// # Arguments
    /// * `disabled` - Array of disabled entries from config
    ///
    /// # Returns
    /// * `(mod_ids, ztd_files)` - Tuple of vectors containing mod IDs and ZTD filenames respectively
    fn parse_disabled_entries(disabled: &[String]) -> (Vec<String>, Vec<String>) {
        let mut mod_ids = Vec::new();
        let mut ztd_files = Vec::new();

        for entry in disabled {
            if entry.to_lowercase().ends_with(".ztd") {
                ztd_files.push(entry.clone());
            } else {
                mod_ids.push(entry.clone());
            }
        }

        (mod_ids, ztd_files)
    }

    #[detour(CONSTRUCTOR)]
    unsafe extern "thiscall" fn zoo_bf_resource_mgr_constructor(this_ptr: *const u32) -> *const u32 {
        info!("BFResourceMgr::constructor({:X})", this_ptr as u32);

        let now = Instant::now();

        let return_value = unsafe { CONSTRUCTOR_DETOUR.call(this_ptr) };

        let elapsed = now.elapsed();
        info!("Vanilla loading took {:.2?}", elapsed);

        let zoo_ini = match load_zoo_ini() {
            Ok(ini) => ini,
            Err(e) => {
                error!("Failed to load zoo.ini: {}", e);
                return return_value;
            }
        };

        if let Some(paths) = zoo_ini.get("resource", "path") {
            let mut paths: Vec<String> = paths.split(';').map(|s| s.to_owned()).collect();

            if !paths.iter().any(|s| s.trim() == "./mods") {
                info!("Adding mods directory to BFResourceMgr");

                if let Ok(mods_path) = CString::new("./mods") {
                    unsafe { ADD_PATH.original()(this_ptr, mods_path.as_ptr()); }
                }

                paths.insert(0, "./mods".to_owned());
            }

            info!("Loading resources from: {:?}", paths);

            // Load OpenZT configuration
            let mut config = get_openzt_config();

            // Discover all mods and pure legacy archives
            debug!("Discovering mods...");
            let discovery_result = discover_mods(&paths);
            debug!("Discovered {} OpenZT mod(s)", discovery_result.openzt_mods.len());
            debug!("Discovered {} pure legacy archive(s) in /mods/", discovery_result.pure_legacy_in_mods.len());
            for (mod_id, (_, meta)) in &discovery_result.openzt_mods {
                crate::scripting::saved::add_installed(mod_id, &meta.version().to_string());
            }

            // Parse disabled entries into mod IDs and ZTD filenames
            let (disabled_mods, disabled_ztds) = parse_disabled_entries(&config.mod_loading.disabled);

            if !disabled_ztds.is_empty() {
                info!("Disabled ZTD files: {:?}", disabled_ztds);
            }

            // Resolve dependencies and determine load order
            // Extract just the Meta structs for the resolver (convert from tuple)
            let resolver_mods: HashMap<String, mods::Meta> = discovery_result.openzt_mods.iter().map(|(id, (_, meta))| (id.clone(), meta.clone())).collect();
            let resolver = DependencyResolver::new(resolver_mods.clone(), &discovery_result.openzt_mods);
            let resolution_result = resolver.resolve_order(&config.mod_loading.order, &disabled_mods, &discovery_result.pure_legacy_in_mods);

            // Log any dependency resolution warnings
            for warning in &resolution_result.warnings {
                use crate::resource_manager::dependency_resolver::ResolutionWarning;
                match warning {
                    ResolutionWarning::CircularDependency { cycle } => {
                        warn!("Circular dependency detected (with optional deps): {:?}", cycle);
                    }
                    ResolutionWarning::TrulyCyclicDependency { cycle } => {
                        error!("Truly cyclic dependency detected (required deps only): {:?}", cycle);
                        error!("  These mods will be loaded at the end of the order");
                    }
                    ResolutionWarning::FormerlyCyclicDependency { mod_id, reason } => {
                        info!("Mod '{}' had cycle resolved: {}", mod_id, reason);
                    }
                    ResolutionWarning::MissingOptionalDependency { mod_id, missing } => {
                        debug!("Mod '{}' has optional dependency '{}' which is not present", mod_id, missing);
                    }
                    ResolutionWarning::MissingRequiredDependency { mod_id, missing } => {
                        warn!("Mod '{}' requires '{}' which is not present", mod_id, missing);
                    }
                    ResolutionWarning::ConflictingConstraints { mod_id, details } => {
                        warn!("Mod '{}' has conflicting constraints: {}", mod_id, details);
                    }
                }
            }

            // Validate load order if configured
            if config.mod_loading.warn_on_conflicts {
                let validation_result = validate_load_order(&resolution_result.order, &resolver_mods, &discovery_result.pure_legacy_in_mods);
                log_validation_result(&validation_result);
            }

            // Check if we need to update openzt.toml
            let needs_update = resolution_result.order != config.mod_loading.order;
            if needs_update {
                info!("Load order changed, updating openzt.toml");
                config.mod_loading.order = resolution_result.order.clone();
                if let Err(e) = save_openzt_config(&config, false) {
                    info!("WARNING: Failed to save openzt.toml: {}", e);
                }
            }

            // Filter out disabled mods for actual loading
            // (they remain in openzt.toml order but are not loaded)
            let disabled_set: std::collections::HashSet<_> = disabled_mods.iter().collect();
            let enabled_order: Vec<String> = resolution_result.order.iter().filter(|mod_id| !disabled_set.contains(mod_id)).cloned().collect();

            if !disabled_mods.is_empty() {
                info!("Disabled OpenZT mods (not loading): {:?}", disabled_mods);
            }

            // Load resources in resolved order (excluding disabled mods, with disabled ZTD info)
            load_resources(
                paths,
                &enabled_order,
                &discovery_result.openzt_mods,
                &disabled_mods,
                &disabled_ztds,
                &discovery_result.pure_legacy_in_mods,
            );
            info!("Resources loaded");
        } else {
            error!("zoo.ini missing [resource] path; skipping resource loading");
        }
        return_value
    }

    #[detour(GET_INFO_IMAGE_NAME)]
    unsafe extern "cdecl" fn zoo_ui_general_get_info_image_name(id: i32) -> u32 {
        match get_location_or_habitat_by_id(id as u32) {
            Some(resource_ptr) => resource_ptr,
            None => crate::ui_leaves::info_image_name(id),
        }
    }

    /// Releases one holder of the resource at `resource_ptr`, which is the `this` of every `delref` clone.
    fn handle_delref(resource_ptr: u32) {
        deref_resource_ptr(resource_ptr);
    }

    /// Counts one more holder of the resource at `resource_ptr`. A resource the map does not own is ignored.
    fn handle_addref(resource_ptr: u32) {
        increment_ref_ptr(resource_ptr);
    }

    /// `BFResource::setHandle` clone at `0x402ded`, the one the `vector<GXLLEAnim>` copy, assign, insert and
    /// erase code calls. Vanilla's addref is inline in every clone, so a copied handle adds a holder
    /// without passing through our `ATTEMPT`/`PREPARE` lookup; counting it here keeps the map's
    /// `ref_count` from reaching 0 while a copy is alive. Same semantics as vanilla: nothing for an
    /// unchanged handle, release the old resource, store the new one, add one holder to it.
    #[detour(SET_HANDLE_0)]
    unsafe extern "thiscall" fn zoo_bf_resource_set_handle_0(this_ptr: *const u32, handle: *const i32) {
        use crate::util::{get_from_memory, save_to_memory};

        let slot = this_ptr as u32;
        let old = get_from_memory::<u32>(slot);
        let new = handle as u32;
        if new == old {
            return;
        }
        if old != 0 {
            handle_delref(old);
        }
        save_to_memory(slot, new);
        if new != 0 {
            save_to_memory(new, get_from_memory::<u32>(new).wrapping_add(1));
            handle_addref(new);
        }
    }

    // BFResourcePtr::delref detours (30 different call sites in the game)
    #[detour(DELREF_0)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_0(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_1)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_1(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_2)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_2(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_3)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_3(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_4)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_4(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_5)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_5(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_6)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_6(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_7)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_7(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_8)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_8(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_9)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_9(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_10)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_10(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_11)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_11(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_12)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_12(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_13)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_13(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_14)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_14(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_15)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_15(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_16)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_16(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_17)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_17(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_18)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_18(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_19)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_19(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_20)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_20(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_21)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_21(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_22)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_22(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_23)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_23(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_24)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_24(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_25)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_25(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_26)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_26(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_27)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_27(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_28)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_28(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    #[detour(DELREF_29)]
    unsafe extern "thiscall" fn zoo_bf_resource_ptr_delref_29(this_ptr: *const u32) {
        handle_delref(this_ptr as u32);
    }

    // #[detour(DIR_SEARCH)]
    // unsafe extern "cdecl" fn zoo_standalone_dir_search(dir_name: u32) -> u32 {
    //     let result = unsafe { DIR_SEARCH_DETOUR.call(dir_name) };
    //     info!("Standalone::dir_search({}) -> {:X}", get_string_from_memory(get_from_memory(dir_name)), result);
    //     info!("{:x} {:x} {:x}", get_from_memory::<u32>(result), get_from_memory::<u32>(result + 4), get_from_memory::<u32>(result + 8));
    //     info!("{}", get_string_from_memory(get_from_memory(result)));
    //     let mut start = get_from_memory::<u32>(result);
    //     let end = get_from_memory::<u32>(result + 4);
    //     while start < end {
    //         let dir_string = get_string_from_memory(start);
    //         info!("  Found dir: {}", dir_string);
    //         start += 0x108;
    //     }

    //     result
    // }

    // struct SparseFileInfo {
    //     file_name_ptr: u32,
    //     padding: [u8; 0x104],
    // }
}
