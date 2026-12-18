use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::mods::{AddSectionPatch, DeletePatch, ErrorHandling, OnExists, Patch, PatchMeta, SetKeyPatch};
use crate::resource_manager::{
    lazyresourcemap::{add_lazy, add_ztfile, check_file, get_file, remove_resource, unload_resource_by_name},
    openzt_mods::patches::apply_patches,
    ztd::ZtdArchive,
    ztfile::{modify_ztfile_as_ini, ZTFile, ZTFileType},
};

use super::TestResult;

/// Helper function to create a test INI file in the resource system
fn create_test_ini_file(path: &str, content: &str) -> anyhow::Result<()> {
    let content_len = content.len() as u32;
    let c_string = std::ffi::CString::new(content)?;
    let file_type = ZTFileType::try_from(Path::new(path)).map_err(|e| anyhow::anyhow!("Invalid file type: {}", e))?;
    let ztfile = ZTFile::Text(c_string, file_type, content_len);
    add_ztfile(Path::new(""), path.to_string(), ztfile)?;
    Ok(())
}

/// Helper function to read a file from the resource system as string
fn read_test_file(path: &str) -> anyhow::Result<String> {
    let (_filename, data) = get_file(path).ok_or_else(|| anyhow::anyhow!("File '{}' not found", path))?;
    // Convert bytes to string
    Ok(String::from_utf8_lossy(&data).to_string())
}

/// Helper function to clean up a test file
fn cleanup_test_file(path: &str) {
    remove_resource(path);
}

/// Run all patch rollback tests
crate::integration_tests![
    test_continue_mode_applies_directly,
    test_continue_mode_skips_failed_patches,
    test_abort_mode_rolls_back_on_failure,
    test_abort_mode_commits_on_success,
    test_shadow_multiple_patches_same_file,
    test_shadow_file_deletion,
    test_shadow_create_and_delete_in_same_batch,
    test_shadow_resources_get_file_fallback,
    test_shadow_resources_delete_file,
    test_patched_resource_survives_unload,
];

/// A patched resource is never unloaded, so unloading cannot turn it back into the archive's original, while an
/// unpatched one reverts to its archive and reads back the same.
fn test_patched_resource_survives_unload() -> TestResult {
    let test_name = "test_patched_resource_survives_unload";
    let (patched_file, plain_file) = ("openzt_unload_patched.cfg", "openzt_unload_plain.cfg");
    let original = "[Section]\nKey = Original\n";
    let archive_path = std::env::temp_dir().join(format!("openzt_unload_test_{}.ztd", std::process::id()));

    let build_archive = || -> anyhow::Result<Arc<Mutex<ZtdArchive>>> {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive_path)?);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for name in [patched_file, plain_file] {
            writer.start_file(name, options)?;
            writer.write_all(original.as_bytes())?;
        }
        writer.finish()?;
        Ok(Arc::new(Mutex::new(ZtdArchive::new(&archive_path)?)))
    };
    let archive = match build_archive() {
        Ok(archive) => archive,
        Err(e) => return TestResult::fail(test_name, format!("Setup failed: {}", e)),
    };
    add_lazy(patched_file.to_string(), archive.clone());
    add_lazy(plain_file.to_string(), archive);

    let result = (|| -> Result<(), String> {
        for file in [patched_file, plain_file] {
            read_test_file(file).map_err(|e| format!("could not load {}: {}", file, e))?;
        }
        modify_ztfile_as_ini(patched_file, |ini| {
            ini.set("Section", "Key", Some("Patched".to_string()));
            Ok(())
        })
        .map_err(|e| format!("patch failed: {}", e))?;

        if unload_resource_by_name(patched_file).is_some() {
            return Err("a patched resource was unloaded".to_string());
        }
        if unload_resource_by_name(plain_file).is_none() {
            return Err("an unpatched resource was not unloaded".to_string());
        }
        let patched = read_test_file(patched_file).map_err(|e| e.to_string())?;
        if !patched.contains("Patched") {
            return Err(format!("the patch was lost: {:?}", patched));
        }
        let plain = read_test_file(plain_file).map_err(|e| format!("an unloaded resource could not be read back: {}", e))?;
        if plain != original {
            return Err(format!("an unloaded resource reads back differently: {:?}", plain));
        }
        Ok(())
    })();

    cleanup_test_file(patched_file);
    cleanup_test_file(plain_file);
    let _ = std::fs::remove_file(&archive_path);
    match result {
        Ok(()) => TestResult::pass(test_name),
        Err(message) => TestResult::fail(test_name, message),
    }
}

fn test_continue_mode_applies_directly() -> TestResult {
    let test_name = "test_continue_mode_applies_directly";
    let test_file = "test_continue.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    // Create patches with Continue error handling
    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Continue,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "modify".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "Modified".to_string(),
            condition: None,
        }),
    );

    // Apply patches
    let file_map = HashMap::new();
    if let Err(e) = apply_patches(&patch_meta, &patches, &file_map, "test_mod") {
        cleanup_test_file(test_file);
        return TestResult::fail(test_name, format!("Patches failed to apply: {}", e));
    }

    // Verify
    match read_test_file(test_file) {
        Ok(content) => {
            cleanup_test_file(test_file);
            // INI library writes without spaces: Key=Modified
            if content.contains("Key=Modified") || content.contains("Key = Modified") {
                TestResult::pass(test_name)
            } else {
                TestResult::fail(test_name, format!("File not modified. Content: {}", content))
            }
        }
        Err(e) => {
            cleanup_test_file(test_file);
            TestResult::fail(test_name, format!("Failed to read file: {}", e))
        }
    }
}

fn test_continue_mode_skips_failed_patches() -> TestResult {
    let test_name = "test_continue_mode_skips_failed_patches";
    let test_file = "test_continue_skip.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Continue,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "modify_existing".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "Modified".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "modify_nonexistent".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: "nonexistent.ini".to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "ShouldFail".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "modify_after_failure".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "NewKey".to_string(),
            value: "AfterFailure".to_string(),
            condition: None,
        }),
    );

    // Apply patches (should continue on error)
    let file_map = HashMap::new();
    let _ = apply_patches(&patch_meta, &patches, &file_map, "test_mod");

    // Verify
    match read_test_file(test_file) {
        Ok(content) => {
            cleanup_test_file(test_file);
            // INI library writes without spaces: Key=Modified
            if !content.contains("Key=Modified") && !content.contains("Key = Modified") {
                return TestResult::fail(test_name, "First patch should have applied".to_string());
            }
            if !content.contains("NewKey=AfterFailure") && !content.contains("NewKey = AfterFailure") {
                return TestResult::fail(test_name, "Patch after failure should have applied".to_string());
            }
            TestResult::pass(test_name)
        }
        Err(e) => {
            cleanup_test_file(test_file);
            TestResult::fail(test_name, format!("Failed to read file: {}", e))
        }
    }
}

fn test_abort_mode_rolls_back_on_failure() -> TestResult {
    let test_name = "test_abort_mode_rolls_back_on_failure";
    let test_file = "test_abort.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Abort,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "modify".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "Modified".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "fail".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: "nonexistent.ini".to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "ShouldNotApply".to_string(),
            condition: None,
        }),
    );

    // Apply patches (should fail and rollback)
    let file_map = HashMap::new();
    match apply_patches(&patch_meta, &patches, &file_map, "test_mod") {
        Ok(_) => {
            cleanup_test_file(test_file);
            return TestResult::fail(test_name, "Patches should have failed".to_string());
        }
        Err(_) => {} // Expected
    }

    // Verify rollback
    match read_test_file(test_file) {
        Ok(content) => {
            cleanup_test_file(test_file);
            // INI library writes without spaces: Key=Original
            if !content.contains("Key=Original") && !content.contains("Key = Original") {
                return TestResult::fail(test_name, "File should be unchanged after rollback".to_string());
            }
            if content.contains("Key=Modified") || content.contains("Key = Modified") {
                return TestResult::fail(test_name, "Modification should have been rolled back".to_string());
            }
            TestResult::pass(test_name)
        }
        Err(e) => {
            cleanup_test_file(test_file);
            TestResult::fail(test_name, format!("Failed to read file: {}", e))
        }
    }
}

fn test_abort_mode_commits_on_success() -> TestResult {
    let test_name = "test_abort_mode_commits_on_success";
    let test_file = "test_abort_success.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Abort,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "modify1".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "Modified".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "modify2".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "NewKey".to_string(),
            value: "NewValue".to_string(),
            condition: None,
        }),
    );

    // Apply patches
    let file_map = HashMap::new();
    if let Err(e) = apply_patches(&patch_meta, &patches, &file_map, "test_mod") {
        cleanup_test_file(test_file);
        return TestResult::fail(test_name, format!("Patches failed to apply: {}", e));
    }

    // Verify
    match read_test_file(test_file) {
        Ok(content) => {
            cleanup_test_file(test_file);
            // INI library writes without spaces: Key=Modified
            if !content.contains("Key=Modified") && !content.contains("Key = Modified") {
                return TestResult::fail(test_name, "First modification should be committed".to_string());
            }
            if !content.contains("NewKey=NewValue") && !content.contains("NewKey = NewValue") {
                return TestResult::fail(test_name, "Second modification should be committed".to_string());
            }
            TestResult::pass(test_name)
        }
        Err(e) => {
            cleanup_test_file(test_file);
            TestResult::fail(test_name, format!("Failed to read file: {}", e))
        }
    }
}

fn test_shadow_multiple_patches_same_file() -> TestResult {
    let test_name = "test_shadow_multiple_patches_same_file";
    let test_file = "test_shadow_multiple.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section1]\nKey1 = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Abort,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "modify1".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section1".to_string(),
            key: "Key1".to_string(),
            value: "Modified1".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "add_section".to_string(),
        Patch::AddSection(AddSectionPatch {
            target: test_file.to_string(),
            section: "Section2".to_string(),
            keys: HashMap::new(),
            on_exists: OnExists::Skip,
            condition: None,
        }),
    );
    patches.insert(
        "modify2".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section2".to_string(),
            key: "Key2".to_string(),
            value: "Value2".to_string(),
            condition: None,
        }),
    );

    // Apply patches
    let file_map = HashMap::new();
    if let Err(e) = apply_patches(&patch_meta, &patches, &file_map, "test_mod") {
        cleanup_test_file(test_file);
        return TestResult::fail(test_name, format!("Patches failed to apply: {}", e));
    }

    // Verify
    match read_test_file(test_file) {
        Ok(content) => {
            cleanup_test_file(test_file);
            // INI library writes without spaces: Key1=Modified1
            if !content.contains("Key1=Modified1") && !content.contains("Key1 = Modified1") {
                return TestResult::fail(test_name, "First modification should be applied".to_string());
            }
            if !content.contains("[Section2]") {
                return TestResult::fail(test_name, "Section should be added".to_string());
            }
            if !content.contains("Key2=Value2") && !content.contains("Key2 = Value2") {
                return TestResult::fail(test_name, "Second modification should be applied".to_string());
            }
            TestResult::pass(test_name)
        }
        Err(e) => {
            cleanup_test_file(test_file);
            TestResult::fail(test_name, format!("Failed to read file: {}", e))
        }
    }
}

fn test_shadow_file_deletion() -> TestResult {
    let test_name = "test_shadow_file_deletion";
    let test_file = "test_shadow_delete.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Abort,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "delete".to_string(),
        Patch::Delete(DeletePatch {
            target: test_file.to_string(),
            condition: None,
        }),
    );

    // Apply patches
    let file_map = HashMap::new();
    if let Err(e) = apply_patches(&patch_meta, &patches, &file_map, "test_mod") {
        cleanup_test_file(test_file);
        return TestResult::fail(test_name, format!("Delete patch failed: {}", e));
    }

    // Verify
    let deleted = !check_file(test_file);
    if deleted {
        TestResult::pass(test_name)
    } else {
        cleanup_test_file(test_file);
        TestResult::fail(test_name, "File should be deleted after commit".to_string())
    }
}

fn test_shadow_create_and_delete_in_same_batch() -> TestResult {
    let test_name = "test_shadow_create_and_delete_in_same_batch";
    let test_file = "test_create_delete.ini";

    // Ensure file doesn't exist
    cleanup_test_file(test_file);

    let patch_meta = PatchMeta {
        on_error: ErrorHandling::Abort,
        condition: None,
    };

    let mut patches = indexmap::IndexMap::new();
    patches.insert(
        "create".to_string(),
        Patch::SetKey(SetKeyPatch {
            target: test_file.to_string(),
            section: "Section".to_string(),
            key: "Key".to_string(),
            value: "Value".to_string(),
            condition: None,
        }),
    );
    patches.insert(
        "delete".to_string(),
        Patch::Delete(DeletePatch {
            target: test_file.to_string(),
            condition: None,
        }),
    );

    // Apply patches
    let file_map = HashMap::new();
    let _ = apply_patches(&patch_meta, &patches, &file_map, "test_mod");

    // Verify
    let deleted = !check_file(test_file);
    cleanup_test_file(test_file);
    if deleted {
        TestResult::pass(test_name)
    } else {
        TestResult::fail(test_name, "File should not exist after create+delete".to_string())
    }
}

fn test_shadow_resources_get_file_fallback() -> TestResult {
    let test_name = "test_shadow_resources_get_file_fallback";
    let test_file = "test_fallback.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    use crate::resource_manager::openzt_mods::patches::{ShadowResources, ShadowScope};

    // Create shadow with no files
    let shadow = match ShadowResources::new(&HashSet::new(), ShadowScope::PatchFile) {
        Ok(s) => s,
        Err(e) => {
            cleanup_test_file(test_file);
            return TestResult::fail(test_name, format!("Failed to create shadow: {}", e));
        }
    };

    // Get file should fall back to main resources
    let file = shadow.get_file(test_file);
    cleanup_test_file(test_file);

    if file.is_some() {
        TestResult::pass(test_name)
    } else {
        TestResult::fail(test_name, "Should get file from main resources".to_string())
    }
}

fn test_shadow_resources_delete_file() -> TestResult {
    let test_name = "test_shadow_resources_delete_file";
    let test_file = "test_shadow_delete_method.ini";

    // Setup
    if let Err(e) = create_test_ini_file(test_file, "[Section]\nKey = Original\n") {
        return TestResult::fail(test_name, format!("Setup failed: {}", e));
    }

    use crate::resource_manager::openzt_mods::patches::{ShadowResources, ShadowScope};

    // Create shadow with this file
    let mut affected = HashSet::new();
    affected.insert(test_file.to_string());
    let mut shadow = match ShadowResources::new(&affected, ShadowScope::PatchFile) {
        Ok(s) => s,
        Err(e) => {
            cleanup_test_file(test_file);
            return TestResult::fail(test_name, format!("Failed to create shadow: {}", e));
        }
    };

    // Delete from shadow
    shadow.delete_file(test_file);

    // Verify file is no longer in shadow map
    let file_in_shadow = shadow.files.contains_key(test_file);
    cleanup_test_file(test_file);

    if !file_in_shadow {
        TestResult::pass(test_name)
    } else {
        TestResult::fail(test_name, "File should not be in shadow map".to_string())
    }
}
