//! Reimplementation of Zoo Tycoon's resource indexing, lookup, reading, and handle management:
//! `BFResourceMgr::addPath`, `splitPath`, `BFResourceDir`, `BFResourceZip`, `BFResourceHashKey`,
//! `BFResourcePtr`/`BFResource` handle helpers, `ZLibBuffer`, and `ZLibControl`.
//!
//! Lives outside `resource_manager` because `OPENZT_DETOURS_OFF=*,!resource_manager` keeps
//! `resource_manager` enabled on the vanilla side of determinism/comparison runs; keeping
//! these detours in their own module lets them be toggled off on the vanilla side and
//! compared against vanilla directly.
//!
//! Notes:
//! - `BFResourceDir::valid` (`0x00404fc8`) is only 4 bytes (`MOV AL, [ECX+4]; RET`), under
//!   `retour`'s 5-byte minimum, so it is provided as [`bf_resource_dir_valid`] without a detour.
//! - `BFResourceDir::find_tail_0x4bfde8` (`0x004bfde8`), `BFResourcePtr::copy_ctor_tail_0x406b93`
//!   (`0x00406b93`), and `BFResourcePtr::release_tail_0x4aba23` (`0x004aba23`) are non-callable
//!   compiler hot/cold split continuations subsumed by their parent detours.

use std::{cmp::Ordering, ffi::c_void};

use openzt_detour::FunctionDef;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    resource_manager::lazyresourcemap::{deref_resource_ptr, increment_ref_ptr},
    std_vectors,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_pool,
    vanilla_rbtree::{
        compare_c_strings, rb_find, rb_increment, rb_multimap_insert_words, rb_set_insert_by, rb_tree_new, walk_nodes, MAP_NODE_SIZE,
        SET_NODE_SIZE,
    },
    vanilla_string::{c_string_bytes, construct_range},
    vanilla_vector,
};

const CRC_TABLE_RVA: u32 = 0x0023_4864;
const RESOURCE_BYTES_CURRENT_RVA: u32 = 0x0023_80b0;
const RESOURCE_BYTES_PEAK_RVA: u32 = 0x0023_80b4;
const RESOURCE_BYTES_TOTAL_RVA: u32 = 0x0023_80b8;
const STARTUP_CALLBACK_RVA: u32 = 0x0023_8140;
const ZLIB_CONTROL_RVA: u32 = 0x0023_8ca8;
const ZLIB_VERSION_STR_RVA: u32 = 0x0024_4394; // "1.1.3"
const BFRESOURCEDIR_VTABLE_RVA: u32 = 0x0023_0aec;
const BFRESOURCEZIP_VTABLE_RVA: u32 = 0x0023_0b0c;

const ZIP_LOCAL_HEADER_MAGIC: u32 = 0x0403_4b50;
const ZIP_CENTRAL_DIR_MAGIC: u32 = 0x0201_4b50;
const ZIP_EOCD_MAGIC: u32 = 0x0605_4b50;
const ZIP_NODE_SIZE: u32 = 0x1c;
const ZIP_INDEXED_EXTS: [&[u8]; 5] = [b".cfg", b".uca", b".ucb", b".ucs", b".scn"];
const SEEK_SET: i32 = 0;
const SEEK_CUR: i32 = 1;
const SEEK_END: i32 = 2;

mod dir_slot {
    pub const VALID: u32 = 0x4;
    pub const INDEX: u32 = 0x8;
    pub const FIND_SUFFIX: u32 = 0x10;
    pub const LOAD: u32 = 0x14;
    pub const SCALAR_DTOR: u32 = 0x1c;
}

/// Local `FunctionDef`s for entries whose `generated.rs` return type is currently `()`
/// (retyped in Ghidra; replace with `generated.rs` once regenerated).
pub(crate) const BFRESOURCE_HASH_KEY_LOCAL: FunctionDef<unsafe extern "cdecl" fn(*const u8, u32) -> u32> = FunctionDef::new(0x00403802);
pub(crate) const ZLIB_GET_BUFFER_LOCAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> u32> = FunctionDef::new(0x0040782e);
pub(crate) const ZLIB_Z_BUFFER_ALLOC_LOCAL: FunctionDef<unsafe extern "thiscall" fn(*const c_void, u32) -> u32> = FunctionDef::new(0x00407898);

fn zoo_addr(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

/// `BFResourceHashKey` (`0x00403802`): CRC-32 of `len` bytes at `data`, or `0` when `data == 0`.
pub(crate) fn bf_resource_hash_key(data: u32, len: u32) -> u32 {
    if data == 0 {
        return 0;
    }
    let table = zoo_addr(CRC_TABLE_RVA);
    let mut crc = !0u32;
    for offset in 0..len {
        let byte = u32::from(get_from_memory::<u8>(data + offset));
        crc = get_from_memory::<u32>(table + ((crc ^ byte) & 0xff) * 4) ^ (crc >> 8);
    }
    !crc
}

/// `BFResourcePtr::allocate` (`0x004043f4`): allocates `size + 1` bytes via vanilla `operator_new`,
/// NUL-terminates at `+size`, and updates the global resource byte counters.
pub(crate) fn bf_resource_ptr_allocate(ptr: u32, size: i32) {
    if size == 0 {
        return;
    }
    let size_u32 = size as u32;
    save_to_memory(ptr + 0x10, size_u32);
    let buf = unsafe { openzt_detour::generated::standalone::OPERATOR_NEW.original()(size_u32.wrapping_add(1)) as u32 };
    save_to_memory(ptr + 0x0c, buf);
    save_to_memory(buf.wrapping_add(size_u32), 0u8);

    let total_addr = zoo_addr(RESOURCE_BYTES_TOTAL_RVA);
    let cur_addr = zoo_addr(RESOURCE_BYTES_CURRENT_RVA);
    let peak_addr = zoo_addr(RESOURCE_BYTES_PEAK_RVA);

    let total = get_from_memory::<u32>(total_addr).wrapping_add(size_u32);
    save_to_memory(total_addr, total);
    let cur = get_from_memory::<u32>(cur_addr).wrapping_add(size_u32);
    save_to_memory(cur_addr, cur);
    if get_from_memory::<u32>(peak_addr) < cur {
        save_to_memory(peak_addr, cur);
    }
}

/// `BFResourcePtr::deallocate` (`0x00402ec7`): frees `data_ptr` via vanilla `operator_delete`,
/// decrements the current byte counter, and zeroes `data_ptr` and `content_size`.
pub(crate) fn bf_resource_ptr_deallocate(ptr: u32) {
    let data_ptr = get_from_memory::<u32>(ptr + 0x0c);
    if data_ptr != 0 {
        let size = get_from_memory::<u32>(ptr + 0x10);
        let cur_addr = zoo_addr(RESOURCE_BYTES_CURRENT_RVA);
        save_to_memory(cur_addr, get_from_memory::<u32>(cur_addr).wrapping_sub(size));
        unsafe { openzt_detour::generated::standalone::OPERATOR_DELETE.original()(data_ptr) };
        save_to_memory(ptr + 0x0c, 0u32);
        save_to_memory(ptr + 0x10, 0u32);
    }
}

/// `BFResource::setHandle` / `BFResourcePtr::assign_*`: releases the old handle in `slot`,
/// stores `handle`, and increments its ref count (and `LazyResourceMap`'s if owned there).
pub(crate) fn set_handle(slot: u32, handle: u32) {
    let old = get_from_memory::<u32>(slot);
    if handle == old {
        return;
    }
    if old != 0 {
        deref_resource_ptr(old);
    }
    save_to_memory(slot, handle);
    if handle != 0 {
        save_to_memory(handle, get_from_memory::<u32>(handle).wrapping_add(1));
        increment_ref_ptr(handle);
    }
}

/// `BFResourcePtr::copy_ctor_0x406b44` (`0x00406b44`).
pub(crate) fn copy_ctor(slot: u32, other: u32) -> u32 {
    save_to_memory(slot, 0u32);
    set_handle(slot, get_from_memory::<u32>(other));
    slot
}

/// `BFResourcePtr::release_0x4ab9d9` (`0x004ab9d9`): releases `[slot]` and zeroes `[slot+4]` and `[slot+8]`.
pub(crate) fn release_with_bounds(slot: u32) {
    set_handle(slot, 0);
    save_to_memory(slot + 4, 0u32);
    save_to_memory(slot + 8, 0u32);
}

/// Writes a `Vec<Vec<u8>>` into an unconstructed vanilla `std::vector<std::string>` at `out_vec`.
fn write_string_vec(out_vec: u32, items: &[Vec<u8>]) {
    if items.is_empty() {
        save_to_memory(out_vec, [0u32; 3]);
        return;
    }
    let byte_len = (items.len() as u32).wrapping_mul(12);
    let buf = std_vectors::allocate(byte_len);
    for (idx, item) in items.iter().enumerate() {
        let elem = buf.wrapping_add((idx as u32).wrapping_mul(12));
        let start = item.as_ptr() as u32;
        let end = start.wrapping_add(item.len() as u32);
        save_to_memory(elem, [0u32; 3]);
        construct_range(elem, start, end);
    }
    save_to_memory(out_vec, [buf, buf.wrapping_add(byte_len), buf.wrapping_add(byte_len)]);
}

/// Allocates a NUL-terminated copy of `prefix` + `body` via vanilla `operator_new`.
fn alloc_c_string_parts(prefix: &[u8], body: &[u8]) -> u32 {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    let total = prefix.len() + body.len();
    let ptr = unsafe { OPERATOR_NEW.original()(total as u32 + 1) as u32 };
    if ptr != 0 {
        unsafe {
            if !prefix.is_empty() {
                std::ptr::copy_nonoverlapping(prefix.as_ptr(), ptr as *mut u8, prefix.len());
            }
            if !body.is_empty() {
                std::ptr::copy_nonoverlapping(body.as_ptr(), (ptr + prefix.len() as u32) as *mut u8, body.len());
            }
            save_to_memory(ptr + total as u32, 0u8);
        }
    }
    ptr
}

/// Lowercases `bytes` in place using `encoding_utils`'s 256-entry lowercase lookup table
/// (with an unsigned byte index, matching `bugfix.rs`'s patch of vanilla `dirSearch`).
fn lowercase_in_place(bytes: &mut [u8]) {
    let lower_table = crate::encoding_utils::get_lowercase_table_ptr();
    for b in bytes.iter_mut() {
        *b = get_from_memory::<u8>(lower_table + u32::from(*b));
    }
}

/// `splitPath` (`0x0052b6d0`): splits a `;`-delimited vanilla `std::string` into a vanilla
/// `std::vector<std::string>`, skipping empty segments.
pub(crate) fn split_path(out_vec: u32, in_str: u32) -> u32 {
    let begin = get_from_memory::<u32>(in_str);
    let end = get_from_memory::<u32>(in_str + 4);
    let len = end.wrapping_sub(begin) as usize;
    let slice = if begin != 0 && len > 0 {
        unsafe { std::slice::from_raw_parts(begin as *const u8, len) }
    } else {
        &[]
    };
    let parts: Vec<Vec<u8>> = slice.split(|&b| b == b';').filter(|s| !s.is_empty()).map(|s| s.to_vec()).collect();
    write_string_vec(out_vec, &parts);
    out_vec
}

/// Core BFS directory walk shared by `BFResourceDir::treeSearch`, `BFResourceDir::BFResourceDir`,
/// and `BFResourceMgr::addPath`.
///
/// Keeps all paths as raw ANSI bytes end-to-end via `FindFirstFileA`/`FindNextFileA` and tests
/// directories solely via `FILE_ATTRIBUTE_DIRECTORY` (matching vanilla `dirSearch`, so junctions
/// and directory symlinks are walked and hidden/system files are not filtered).
pub(crate) fn tree_search_collect(base_dir: &[u8], recursive: bool, suffix: Option<&[u8]>) -> Vec<Vec<u8>> {
    use windows::core::PCSTR;
    use windows::Win32::Storage::FileSystem::{
        FindClose, FindFirstFileA, FindNextFileA, FILE_ATTRIBUTE_DIRECTORY, WIN32_FIND_DATAA,
    };

    let mut results: Vec<Vec<u8>> = Vec::new();
    let mut dirs: Vec<Vec<u8>> = vec![Vec::new()];
    let mut idx = 0;

    while idx < dirs.len() {
        let rel_dir = dirs[idx].clone();
        idx += 1;

        // Matches vanilla: treeSearch builds `base_dir + "/" + rel_dir`, dirSearch appends `/*`.
        let mut pattern = Vec::with_capacity(base_dir.len() + 1 + rel_dir.len() + 3);
        pattern.extend_from_slice(base_dir);
        pattern.push(b'/');
        pattern.extend_from_slice(&rel_dir);
        pattern.extend_from_slice(b"/*\0");

        let mut prefix = Vec::with_capacity(if rel_dir.is_empty() { 0 } else { rel_dir.len() + 1 });
        if !rel_dir.is_empty() {
            prefix.extend_from_slice(&rel_dir);
            prefix.push(b'/');
        }

        let mut find_data = WIN32_FIND_DATAA::default();
        let Ok(handle) = (unsafe { FindFirstFileA(PCSTR(pattern.as_ptr()), &mut find_data) }) else {
            continue;
        };

        loop {
            let raw_name = &find_data.cFileName;
            let name_len = raw_name.iter().position(|&c| c == 0).unwrap_or(raw_name.len());
            let mut name: Vec<u8> = raw_name[..name_len].iter().map(|&c| c as u8).collect();
            if name != b"." && name != b".." {
                lowercase_in_place(&mut name);
                let is_dir = (find_data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
                if is_dir {
                    if recursive {
                        let mut next = Vec::with_capacity(prefix.len() + name.len());
                        next.extend_from_slice(&prefix);
                        next.extend_from_slice(&name);
                        dirs.push(next);
                    }
                } else {
                    let matches = match suffix {
                        None => true,
                        Some(sfx) => name.ends_with(sfx),
                    };
                    if matches {
                        let mut full = Vec::with_capacity(prefix.len() + name.len());
                        full.extend_from_slice(&prefix);
                        full.extend_from_slice(&name);
                        results.push(full);
                    }
                }
            }
            if unsafe { FindNextFileA(handle, &mut find_data) }.is_err() {
                break;
            }
        }

        let _ = unsafe { FindClose(handle) };
    }

    results
}

/// `BFResourceDir::treeSearch` (`0x00529796`): walks `base_dir_str` (optionally recursively) and
/// writes matching lowercase relative paths into `out_vec`.
pub(crate) fn bf_resource_dir_tree_search(out_vec: u32, base_dir_str: u32, recursive: bool, suffix: u32) -> u32 {
    let begin = get_from_memory::<u32>(base_dir_str);
    let end = get_from_memory::<u32>(base_dir_str + 4);
    let len = end.wrapping_sub(begin) as usize;
    let base_bytes = if begin != 0 && len > 0 {
        unsafe { std::slice::from_raw_parts(begin as *const u8, len) }
    } else {
        &[]
    };
    let suffix_vec = if suffix != 0 { Some(c_string_bytes(suffix)) } else { None };
    let results = tree_search_collect(base_bytes, recursive, suffix_vec.as_deref());
    write_string_vec(out_vec, &results);
    out_vec
}

/// `BFResourceDir::BFResourceDir` (`0x00529464`): constructs a `BFResourceDir` over `path` and
/// indexes all files under it into its `multimap<u32, const char*>` at `+0x10`.
pub(crate) fn bf_resource_dir_constructor(dir: u32, path: u32) -> u32 {
    save_to_memory(dir, zoo_addr(BFRESOURCEDIR_VTABLE_RVA));
    save_to_memory(dir + 4, 0u8);
    save_to_memory(dir + 8, 0u32);
    save_to_memory(dir + 0xc, 0u32);
    rb_tree_new(dir + 0x10, MAP_NODE_SIZE);
    save_to_memory(dir + 0x18, 0u8);

    if path == 0 {
        return dir;
    }
    let path_bytes = c_string_bytes(path);
    if path_bytes.is_empty() {
        return dir;
    }

    let dir_cstr = alloc_c_string_parts(b"", &path_bytes);
    save_to_memory(dir + 8, alloc_c_string_parts(b"file::", &path_bytes));
    save_to_memory(dir + 0xc, dir_cstr);

    let attrs = unsafe {
        windows::Win32::Storage::FileSystem::GetFileAttributesA(windows::core::PCSTR(dir_cstr as *const u8))
    };
    let is_dir = attrs != windows::Win32::Storage::FileSystem::INVALID_FILE_ATTRIBUTES
        && (attrs & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY.0) != 0;
    save_to_memory(dir + 4, u8::from(is_dir));
    if !is_dir {
        return dir;
    }

    let files = tree_search_collect(&path_bytes, true, None);
    for rel in &files {
        let hash = bf_resource_hash_key(rel.as_ptr() as u32, rel.len() as u32);
        let name_ptr = alloc_c_string_parts(b"", rel);
        rb_multimap_insert_words(dir + 0x10, hash, &[name_ptr]);
    }
    dir
}

/// `BFResourceDir::index` (`0x006030a4`): returns a `std::set<const char*>` of all indexed filenames.
pub(crate) fn bf_resource_dir_index(dir: u32, out_set: u32) -> u32 {
    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);
    let head = get_from_memory::<u32>(dir + 0x10);
    for node in walk_nodes(head) {
        let name_ptr = get_from_memory::<u32>(node + 0x14);
        rb_set_insert_by(out_set, name_ptr, &|a, b| compare_c_strings(a, b) == Ordering::Less);
    }
    out_set
}

/// `BFResourceZip::BFResourceZip` (`0x00528ac1`): opens a `.zip`/`.ztd` archive via vanilla `fopen`
/// and indexes its Central Directory entries into its `multimap<u32, (offset, name_ptr)>` at `+0x4`.
pub(crate) fn bf_resource_zip_constructor(zip: u32, path: u32) -> u32 {
    use openzt_detour::generated::msvc_crt::FREAD;
    use openzt_detour::generated::standalone::{FCLOSE, FOPEN, FSEEK};

    save_to_memory(zip, zoo_addr(BFRESOURCEZIP_VTABLE_RVA));
    rb_tree_new(zip + 4, ZIP_NODE_SIZE);
    save_to_memory(zip + 0xc, 0u8);
    save_to_memory(zip + 0x10, 0u32);
    save_to_memory(zip + 0x14, 0u32);

    let path_bytes = c_string_bytes(path);
    save_to_memory(zip + 0x10, alloc_c_string_parts(b"zip::", &path_bytes));

    let file = unsafe { FOPEN.original()(path, b"rb\0".as_ptr() as *const i8) };
    if file.is_null() {
        return zip;
    }

    let mut eocd = [0u8; 0x16];
    let eocd_ok = unsafe { FSEEK.original()(file as *const c_void, -0x16, SEEK_END) == 0 }
        && unsafe { FREAD.original()(eocd.as_mut_ptr() as *const u32, 0x16, 1, file as *const u8) == 1 }
        && u32::from_le_bytes([eocd[0], eocd[1], eocd[2], eocd[3]]) == ZIP_EOCD_MAGIC
        && u16::from_le_bytes([eocd[4], eocd[5]]) == 0
        && u16::from_le_bytes([eocd[6], eocd[7]]) == 0;

    if !eocd_ok {
        unsafe { FCLOSE.original()(file) };
        return zip;
    }

    let disk_entries = u16::from_le_bytes([eocd[8], eocd[9]]);
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]);
    let cd_offset = i32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]);

    if disk_entries != total_entries || disk_entries == 0 || unsafe { FSEEK.original()(file as *const c_void, cd_offset, SEEK_SET) != 0 } {
        unsafe { FCLOSE.original()(file) };
        return zip;
    }

    let mut tail_buf = Vec::new();
    for _ in 0..disk_entries {
        let mut cdh = [0u8; 0x2e];
        if unsafe { FREAD.original()(cdh.as_mut_ptr() as *const u32, 0x2e, 1, file as *const u8) != 1 } {
            break;
        }
        if u32::from_le_bytes([cdh[0], cdh[1], cdh[2], cdh[3]]) != ZIP_CENTRAL_DIR_MAGIC {
            break;
        }
        let uncomp_size = u32::from_le_bytes([cdh[0x18], cdh[0x19], cdh[0x1a], cdh[0x1b]]);
        let name_len = u16::from_le_bytes([cdh[0x1c], cdh[0x1d]]) as usize;
        let extra_len = u16::from_le_bytes([cdh[0x1e], cdh[0x1f]]) as usize;
        let comment_len = u16::from_le_bytes([cdh[0x20], cdh[0x21]]) as usize;
        let local_offset = u32::from_le_bytes([cdh[0x2a], cdh[0x2b], cdh[0x2c], cdh[0x2d]]);

        let tail_len = name_len + extra_len + comment_len;
        if tail_len > 0 {
            tail_buf.resize(tail_len, 0);
            let _ = unsafe { FREAD.original()(tail_buf.as_mut_ptr() as *const u32, tail_len as u32, 1, file as *const u8) };
        }

        if name_len != 0 && uncomp_size != 0 {
            let name_slice = &mut tail_buf[..name_len];
            lowercase_in_place(name_slice);
            let hash = bf_resource_hash_key(name_slice.as_ptr() as u32, name_len as u32);
            let keep_name = name_len >= 4 && ZIP_INDEXED_EXTS.iter().any(|&ext| name_slice.ends_with(ext));
            let name_ptr = if keep_name { alloc_c_string_parts(b"", name_slice) } else { 0 };
            rb_multimap_insert_words(zip + 4, hash, &[local_offset, name_ptr]);
        }
    }

    save_to_memory(zip + 0x14, file as u32);
    zip
}

/// `BFResourceZip::index` (`0x00602f65`): returns a `std::set<const char*>` of all eagerly named entries.
pub(crate) fn bf_resource_zip_index(zip: u32, out_set: u32) -> u32 {
    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);
    let head = get_from_memory::<u32>(zip + 4);
    for node in walk_nodes(head) {
        let name_ptr = get_from_memory::<u32>(node + 0x18);
        if name_ptr != 0 {
            rb_set_insert_by(out_set, name_ptr, &|a, b| compare_c_strings(a, b) == Ordering::Less);
        }
    }
    out_set
}

fn invoke_startup_callback() {
    let cb = get_from_memory::<u32>(zoo_addr(STARTUP_CALLBACK_RVA));
    if cb != 0 {
        let f: extern "cdecl" fn() = unsafe { std::mem::transmute(cb) };
        f();
    }
}

/// `BFResourceMgr::addPath` (`0x0052870b`): indexes a directory and all `.zip`/`.ztd` archives
/// directly inside it (sorted in reverse lexicographical order) onto `mgr`'s loader vector.
pub(crate) fn bf_resource_mgr_add_path(mgr: u32, path: u32) -> bool {
    use openzt_detour::generated::standalone::OPERATOR_NEW;

    invoke_startup_callback();

    let dir = unsafe { OPERATOR_NEW.original()(0x1c) as u32 };
    let dir = if dir != 0 { bf_resource_dir_constructor(dir, path) } else { 0 };
    let dir_valid = dir != 0
        && low_byte_bool(unsafe { virtual_method::<extern "thiscall" fn(u32) -> u32>(dir, dir_slot::VALID)(dir) });
    if !dir_valid {
        if dir != 0 {
            unsafe { virtual_method::<extern "thiscall" fn(u32, u32) -> u32>(dir, dir_slot::SCALAR_DTOR)(dir, 1) };
        }
        return true;
    }

    vanilla_vector::push_word(mgr, dir, |buf, bytes| vanilla_pool::free(buf, bytes));

    let path_bytes = c_string_bytes(path);
    let mut archives = tree_search_collect(&path_bytes, false, Some(b".zip"));
    archives.extend(tree_search_collect(&path_bytes, false, Some(b".ztd")));
    archives.sort();
    archives.reverse();

    for archive in &archives {
        invoke_startup_callback();
        let mut full_path = Vec::with_capacity(path_bytes.len() + 1 + archive.len() + 1);
        full_path.extend_from_slice(&path_bytes);
        full_path.push(b'/');
        full_path.extend_from_slice(archive);
        full_path.push(0);

        let zip = unsafe { OPERATOR_NEW.original()(0x18) as u32 };
        let zip = if zip != 0 { bf_resource_zip_constructor(zip, full_path.as_ptr() as u32) } else { 0 };
        let zip_valid = zip != 0
            && low_byte_bool(unsafe { virtual_method::<extern "thiscall" fn(u32) -> u32>(zip, dir_slot::VALID)(zip) });
        if zip_valid {
            vanilla_vector::push_word(mgr, zip, |buf, bytes| vanilla_pool::free(buf, bytes));
        } else if zip != 0 {
            unsafe { virtual_method::<extern "thiscall" fn(u32, u32) -> u32>(zip, dir_slot::SCALAR_DTOR)(zip, 1) };
        }
    }

    true
}

/// `BFResourceDir::valid` (`0x00404fc8`, 4 bytes - not detoured per Rule 7).
pub(crate) fn bf_resource_dir_valid(dir: u32) -> bool {
    get_from_memory::<u8>(dir + 4) != 0
}

/// `BFResourceDir::findFile` (`0x00403a59`): looks up `res_ptr->name` (`+8`) under `hash`
/// in `dir`'s `multimap<u32, const char*>` at `dir + 0x10`.
pub(crate) fn bf_resource_dir_find_file(dir: u32, res_ptr: u32, hash: u32) -> u32 {
    let map = dir + 0x10;
    let head = get_from_memory::<u32>(map);
    let target_name = get_from_memory::<u32>(res_ptr + 8);
    if let Some(mut node) = rb_find(map, hash) {
        while node != head && get_from_memory::<u32>(node + 0x10) == hash {
            let candidate = get_from_memory::<u32>(node + 0x14);
            if compare_c_strings(candidate, target_name) == Ordering::Equal {
                return candidate;
            }
            node = rb_increment(node);
        }
    }
    0
}

/// `BFResourceDir::load` (`0x00403b82`): finds the file in `dir`, reads its bytes from disk
/// via `CreateFileA` using raw ANSI bytes end-to-end, and populates `res_ptr`.
pub(crate) fn bf_resource_dir_load(dir: u32, res_ptr: u32, hash: u32) -> bool {
    use windows::core::PCSTR;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ};
    use windows::Win32::Storage::FileSystem::{
        CreateFileA, GetFileSize, ReadFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        INVALID_FILE_SIZE, OPEN_EXISTING,
    };

    let found_name = bf_resource_dir_find_file(dir, res_ptr, hash);
    if found_name == 0 {
        return false;
    }
    let dir_path = c_string_bytes(get_from_memory::<u32>(dir + 0xc));
    let rel_name = c_string_bytes(get_from_memory::<u32>(res_ptr + 8));
    let mut full_path = Vec::with_capacity(dir_path.len() + 1 + rel_name.len() + 1);
    full_path.extend_from_slice(&dir_path);
    full_path.push(b'/');
    full_path.extend_from_slice(&rel_name);
    full_path.push(0);

    let Ok(handle) = (unsafe {
        CreateFileA(
            PCSTR(full_path.as_ptr()),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }) else {
        return false;
    };

    let mut high_size = 0u32;
    let size = unsafe { GetFileSize(handle, Some(&mut high_size)) };
    if size == INVALID_FILE_SIZE || high_size != 0 || size > i32::MAX as u32 {
        let _ = unsafe { CloseHandle(handle) };
        return false;
    }

    save_to_memory(res_ptr + 4, get_from_memory::<u32>(dir + 8));
    save_to_memory(res_ptr + 8, found_name);
    if size > 0 {
        bf_resource_ptr_allocate(res_ptr, size as i32);
        let data_ptr = get_from_memory::<u32>(res_ptr + 0xc);
        if data_ptr == 0 {
            bf_resource_ptr_deallocate(res_ptr);
            let _ = unsafe { CloseHandle(handle) };
            return false;
        }
        let dst = unsafe { std::slice::from_raw_parts_mut(data_ptr as *mut u8, size as usize) };
        let mut total_read = 0usize;
        while total_read < dst.len() {
            let mut chunk_read = 0u32;
            let ok = unsafe { ReadFile(handle, Some(&mut dst[total_read..]), Some(&mut chunk_read), None) }.is_ok();
            if !ok || chunk_read == 0 {
                bf_resource_ptr_deallocate(res_ptr);
                let _ = unsafe { CloseHandle(handle) };
                return false;
            }
            total_read += chunk_read as usize;
        }
    }
    let _ = unsafe { CloseHandle(handle) };
    true
}

/// `BFResourceDir::find(out_set, prefix, suffix)` (`0x004b9e9f`).
pub(crate) fn bf_resource_dir_find_prefix_suffix(dir: u32, out_set: u32, prefix: u32, suffix: u32) -> u32 {
    let suffix_bytes = if suffix != 0 { c_string_bytes(suffix) } else { Vec::new() };
    if suffix_bytes.is_empty() {
        let index = unsafe { virtual_method::<extern "thiscall" fn(u32, u32) -> u32>(dir, dir_slot::INDEX) };
        index(dir, out_set);
        return out_set;
    }
    let prefix_bytes = if prefix != 0 { c_string_bytes(prefix) } else { Vec::new() };

    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);

    let head = get_from_memory::<u32>(dir + 0x10);
    for node in walk_nodes(head) {
        let name_ptr = get_from_memory::<u32>(node + 0x14);
        let name_bytes = if name_ptr != 0 { c_string_bytes(name_ptr) } else { Vec::new() };
        if name_bytes.ends_with(&suffix_bytes) && (prefix_bytes.is_empty() || name_bytes.starts_with(&prefix_bytes)) {
            rb_set_insert_by(out_set, name_ptr, &|a, b| compare_c_strings(a, b) == Ordering::Less);
        }
    }
    out_set
}

/// `BFResourceDir::find(out_set, suffix)` (`0x004bfc2f`).
pub(crate) fn bf_resource_dir_find_suffix(dir: u32, out_set: u32, suffix: u32) -> u32 {
    bf_resource_dir_find_prefix_suffix(dir, out_set, 0, suffix)
}

/// `BFResourceZip::valid` (`0x00528f94`).
pub(crate) fn bf_resource_zip_valid(zip: u32) -> bool {
    get_from_memory::<u32>(zip + 0x14) != 0
}

/// `BFResourceZip::findOffset` (`0x00403a1c`): looks up `res_ptr->name` (`+8`) under `hash`
/// in `zip`'s `multimap<u32, ZipEntry>` at `zip + 0x4`. Returns a pointer to the node's
/// `{ offset: u32, name: u32 }` pair at `node + 0x14`, or `0`.
pub(crate) fn bf_resource_zip_find_offset(zip: u32, res_ptr: u32, hash: u32) -> u32 {
    let map = zip + 4;
    let head = get_from_memory::<u32>(map);
    let target_name = get_from_memory::<u32>(res_ptr + 8);
    let mut unnamed = 0u32;
    if let Some(mut node) = rb_find(map, hash) {
        while node != head && get_from_memory::<u32>(node + 0x10) == hash {
            let candidate = get_from_memory::<u32>(node + 0x18);
            if candidate == 0 {
                unnamed = node + 0x14;
            } else if compare_c_strings(candidate, target_name) == Ordering::Equal {
                return node + 0x14;
            }
            node = rb_increment(node);
        }
    }
    unnamed
}

/// `BFResourceZip::load` (`0x00403b43`): reads a stored or deflated entry from the zip's `FILE*`.
pub(crate) fn bf_resource_zip_load(zip: u32, res_ptr: u32, hash: u32) -> bool {
    use openzt_detour::generated::msvc_crt::FREAD;
    use openzt_detour::generated::standalone::{FSEEK, OPERATOR_NEW};

    let file = get_from_memory::<u32>(zip + 0x14);
    if file == 0 {
        return false;
    }
    let entry_ptr = bf_resource_zip_find_offset(zip, res_ptr, hash);
    if entry_ptr == 0 {
        return false;
    }
    let local_offset = get_from_memory::<i32>(entry_ptr);
    if unsafe { FSEEK.original()(file as *const c_void, local_offset, SEEK_SET) } != 0 {
        return false;
    }
    let mut header = [0u8; 0x1e];
    if unsafe { FREAD.original()(header.as_mut_ptr() as *const u32, 0x1e, 1, file as *const u8) } != 1 {
        return false;
    }
    let magic = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    if magic != ZIP_LOCAL_HEADER_MAGIC {
        return false;
    }
    let flags = u16::from_le_bytes([header[6], header[7]]);
    let method = u16::from_le_bytes([header[8], header[9]]);
    let crc32 = i32::from_le_bytes([header[14], header[15], header[16], header[17]]);
    let comp_size = u32::from_le_bytes([header[18], header[19], header[20], header[21]]);
    let uncomp_size = u32::from_le_bytes([header[22], header[23], header[24], header[25]]);
    let name_len = u16::from_le_bytes([header[26], header[27]]) as u32;
    let extra_len = u16::from_le_bytes([header[28], header[29]]) as i32;

    if get_from_memory::<u32>(entry_ptr + 4) == 0 {
        let mut raw_name = vec![0u8; name_len as usize];
        if name_len > 0 && unsafe { FREAD.original()(raw_name.as_mut_ptr() as *const u32, name_len, 1, file as *const u8) } != 1 {
            return false;
        }
        let name_buf = unsafe { OPERATOR_NEW.original()(name_len + 1) as u32 };
        let lower_table = crate::encoding_utils::get_lowercase_table_ptr();
        for (i, &b) in raw_name.iter().enumerate() {
            let lowered = get_from_memory::<u8>(lower_table + u32::from(b));
            save_to_memory(name_buf + i as u32, lowered);
        }
        save_to_memory(name_buf + name_len, 0u8);
        save_to_memory(entry_ptr + 4, name_buf);

        if compare_c_strings(name_buf, get_from_memory::<u32>(res_ptr + 8)) != Ordering::Equal {
            let load = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(zip, dir_slot::LOAD) };
            return low_byte_bool(load(zip, res_ptr, hash));
        }
    } else if unsafe { FSEEK.original()(file as *const c_void, name_len as i32, SEEK_CUR) } != 0 {
        return false;
    }

    if unsafe { FSEEK.original()(file as *const c_void, extra_len, SEEK_CUR) } != 0 {
        return false;
    }

    save_to_memory(res_ptr + 4, get_from_memory::<u32>(zip + 0x10));
    save_to_memory(res_ptr + 8, get_from_memory::<u32>(entry_ptr + 4));

    if (flags & 1) != 0 || uncomp_size == 0 || comp_size == 0 {
        return true;
    }

    if method == 0 {
        bf_resource_ptr_allocate(res_ptr, uncomp_size as i32);
        let data_ptr = get_from_memory::<u32>(res_ptr + 0xc);
        let content_size = get_from_memory::<u32>(res_ptr + 0x10);
        if unsafe { FREAD.original()(data_ptr as *const u32, content_size, 1, file as *const u8) } == 1 {
            return true;
        }
    } else if method != 8 {
        return true;
    } else {
        bf_resource_ptr_allocate(res_ptr, uncomp_size as i32);
        let zlib_ctrl = zoo_addr(ZLIB_CONTROL_RVA);
        let in_buf = zlib_control_get_buffer(zlib_ctrl, comp_size + 1);
        if unsafe { FREAD.original()(in_buf as *const u32, comp_size, 1, file as *const u8) } == 1
            && zlib_control_decompress(zlib_ctrl, get_from_memory::<u32>(res_ptr + 0xc), get_from_memory::<u32>(res_ptr + 0x10), crc32)
        {
            return true;
        }
    }

    bf_resource_ptr_deallocate(res_ptr);
    false
}

/// `BFResourceZip::find(out_set, prefix, suffix)` (`0x004b9b73`).
pub(crate) fn bf_resource_zip_find_prefix_suffix(zip: u32, out_set: u32, prefix: u32, suffix: u32) -> u32 {
    let prefix_bytes = if prefix != 0 { c_string_bytes(prefix) } else { Vec::new() };
    if prefix_bytes.is_empty() {
        let find_suffix = unsafe { virtual_method::<extern "thiscall" fn(u32, u32, u32) -> u32>(zip, dir_slot::FIND_SUFFIX) };
        find_suffix(zip, out_set, suffix);
        return out_set;
    }
    let suffix_bytes = if suffix != 0 { c_string_bytes(suffix) } else { Vec::new() };

    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);

    let head = get_from_memory::<u32>(zip + 4);
    for node in walk_nodes(head) {
        let name_ptr = get_from_memory::<u32>(node + 0x18);
        if name_ptr == 0 {
            continue;
        }
        let name_bytes = c_string_bytes(name_ptr);
        if name_bytes.starts_with(&prefix_bytes) && (suffix_bytes.is_empty() || name_bytes.ends_with(&suffix_bytes)) {
            rb_set_insert_by(out_set, name_ptr, &|a, b| compare_c_strings(a, b) == Ordering::Less);
        }
    }
    out_set
}

/// `BFResourceZip::find(out_set, suffix)` (`0x004bf9fb`).
pub(crate) fn bf_resource_zip_find_suffix(zip: u32, out_set: u32, suffix: u32) -> u32 {
    let suffix_bytes = if suffix != 0 { c_string_bytes(suffix) } else { Vec::new() };
    if suffix_bytes.is_empty() {
        let index = unsafe { virtual_method::<extern "thiscall" fn(u32, u32) -> u32>(zip, dir_slot::INDEX) };
        index(zip, out_set);
        return out_set;
    }

    rb_tree_new(out_set, SET_NODE_SIZE);
    save_to_memory(out_set + 8, 0u8);

    let head = get_from_memory::<u32>(zip + 4);
    for node in walk_nodes(head) {
        let name_ptr = get_from_memory::<u32>(node + 0x18);
        if name_ptr == 0 {
            continue;
        }
        let name_bytes = c_string_bytes(name_ptr);
        if name_bytes.ends_with(&suffix_bytes) {
            rb_set_insert_by(out_set, name_ptr, &|a, b| compare_c_strings(a, b) == Ordering::Less);
        }
    }
    out_set
}

/// `ZLibBuffer::allocate` (`0x0040785e`): finds or appends an unused buffer node, growing
/// its allocation to a power of two >= `size`, marks it in use, and returns the buffer pointer.
pub(crate) fn zlib_buffer_allocate(mut node: u32, size: u32) -> u32 {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    while get_from_memory::<u8>(node + 8) != 0 {
        let mut next = get_from_memory::<u32>(node + 0xc);
        if next == 0 {
            next = unsafe { OPERATOR_NEW.original()(0x10) as u32 };
            if next != 0 {
                save_to_memory(next, 0u32);
                save_to_memory(next + 4, 0u32);
                save_to_memory(next + 8, 0u8);
                save_to_memory(next + 0xc, 0u32);
            }
            save_to_memory(node + 0xc, next);
        }
        node = next;
    }

    if size <= get_from_memory::<u32>(node + 4) {
        save_to_memory(node + 8, 1u8);
        return get_from_memory::<u32>(node);
    }

    let old_buf = get_from_memory::<u32>(node);
    if old_buf != 0 {
        unsafe { OPERATOR_DELETE.original()(old_buf) };
        save_to_memory(node, 0u32);
    }

    let mut cap = 1u32;
    while cap < size {
        cap = cap.wrapping_mul(2);
    }
    let new_buf = unsafe { OPERATOR_NEW.original()(cap) as u32 };
    save_to_memory(node + 4, cap);
    save_to_memory(node, new_buf);
    save_to_memory(node + 8, 1u8);
    new_buf
}

/// `ZLibControl::zBufferAlloc` (`0x00407898`).
pub(crate) fn zlib_control_z_buffer_alloc(ctrl: u32, size: u32) -> u32 {
    zlib_buffer_allocate(ctrl + 0x44, size)
}

/// `ZLibControl::getBuffer` (`0x0040782e`): ensures `ctrl`'s input buffer holds at least `size` bytes.
pub(crate) fn zlib_control_get_buffer(ctrl: u32, size: u32) -> u32 {
    use openzt_detour::generated::standalone::{OPERATOR_DELETE, OPERATOR_NEW};

    if get_from_memory::<u32>(ctrl + 8) < size {
        let old_buf = get_from_memory::<u32>(ctrl + 4);
        if old_buf != 0 {
            unsafe { OPERATOR_DELETE.original()(old_buf) };
        }
        let mut cap = 1u32;
        while cap < size {
            cap = cap.wrapping_mul(2);
        }
        let new_buf = unsafe { OPERATOR_NEW.original()(cap) as u32 };
        save_to_memory(ctrl + 8, cap);
        save_to_memory(ctrl + 4, new_buf);
        return new_buf;
    }
    get_from_memory::<u32>(ctrl + 4)
}

/// `ZLibControl::decompress` (`0x00408c1f`): inflates `ctrl`'s input buffer into `out_buf` (`out_len` bytes).
pub(crate) fn zlib_control_decompress(ctrl: u32, out_buf: u32, out_len: u32, expected_crc: i32) -> bool {
    use openzt_detour::generated::standalone::{INFLATE, INFLATE_INIT2, INFLATE_RESET};

    let z_stream = ctrl + 0xc;
    save_to_memory(z_stream, get_from_memory::<u32>(ctrl + 4));
    save_to_memory(ctrl + 0x10, get_from_memory::<u32>(ctrl + 8));
    save_to_memory(ctrl + 0x18, out_buf);
    save_to_memory(ctrl + 0x1c, out_len);
    save_to_memory(ctrl + 0x3c, expected_crc);

    let need_init = if get_from_memory::<u8>(ctrl) == 0 {
        true
    } else {
        unsafe { INFLATE_RESET.original()(z_stream as i32) != 0 }
    };

    if need_init {
        let ver = zoo_addr(ZLIB_VERSION_STR_RVA) as *const i8;
        if unsafe { INFLATE_INIT2.original()(z_stream as i32, -15, ver, 0x38) } != 0 {
            save_to_memory(ctrl, 0u8);
            return false;
        }
        save_to_memory(ctrl, 1u8);
    }

    let res = unsafe { INFLATE.original()(z_stream as *const u8, 4) };
    res == 1 && get_from_memory::<i32>(ctrl + 0x3c) == expected_crc
}

#[detour_mod]
mod detours {
    use super::*;
    use openzt_detour::generated::bfresource::{RELEASE_1, SET_HANDLE_0X40C495, SET_HANDLE_4, SET_HANDLE_5};
    use openzt_detour::generated::bfresourcedir::{
        CONSTRUCTOR as DIR_CONSTRUCTOR, FIND_0 as DIR_FIND_0, FIND_1 as DIR_FIND_1, FIND_FILE, INDEX as DIR_INDEX, LOAD as DIR_LOAD,
        TREE_SEARCH,
    };
    use openzt_detour::generated::bfresourcemgr::ADD_PATH;
    use openzt_detour::generated::bfresourceptr::{
        ALLOCATE, ASSIGN_0X406B5D, ASSIGN_0X41E604, ASSIGN_0X4AB9EC, ASSIGN_0X4ABAC5, ASSIGN_0X4ABC65, ASSIGN_0X4ABFEC, ASSIGN_0X4AC036,
        ASSIGN_0X4B3199, ASSIGN_0X4C672B, ASSIGN_0X4C679F, COPY_CTOR_0X406B44, DEALLOCATE, RELEASE_0X4AB9D9, RESET_0X41E5FB, RESET_0X4AB9E3,
        RESET_0X4ABABC, RESET_0X4ABC5C, RESET_0X4ABFE3, RESET_0X4AC02D, RESET_0X4B3190, RESET_0X4C6722, RESET_0X4C6796,
    };
    use openzt_detour::generated::bfresourcezip::{
        CONSTRUCTOR as ZIP_CONSTRUCTOR, FIND_0 as ZIP_FIND_0, FIND_1 as ZIP_FIND_1, FIND_OFFSET, INDEX as ZIP_INDEX, LOAD as ZIP_LOAD,
        VALID as ZIP_VALID,
    };
    use openzt_detour::generated::standalone::SPLIT_PATH;
    use openzt_detour::generated::zlibbuffer::ALLOCATE as ZLIB_BUF_ALLOCATE;
    use openzt_detour::generated::zlibcontrol::DECOMPRESS as ZLIB_DECOMPRESS;

    #[detour(SPLIT_PATH)]
    unsafe extern "cdecl" fn split_path_detour(out_vec: *const u32, in_str: *const i32) -> *const u32 {
        split_path(out_vec as u32, in_str as u32) as *const u32
    }

    #[detour(TREE_SEARCH)]
    unsafe extern "cdecl" fn tree_search_detour(out_vec: *const c_void, base_dir: *const i32, recursive: i8, suffix: *const u8) -> *const c_void {
        bf_resource_dir_tree_search(out_vec as u32, base_dir as u32, recursive != 0, suffix as u32) as *const c_void
    }

    #[detour(DIR_CONSTRUCTOR)]
    unsafe extern "thiscall" fn dir_constructor_detour(this: *const u32, path: *const i8) -> *const u32 {
        bf_resource_dir_constructor(this as u32, path as u32) as *const u32
    }

    #[detour(DIR_INDEX)]
    unsafe extern "thiscall" fn dir_index_detour(this: *const u32, out_set: *const c_void) -> *const u32 {
        bf_resource_dir_index(this as u32, out_set as u32) as *const u32
    }

    #[detour(ZIP_CONSTRUCTOR)]
    unsafe extern "thiscall" fn zip_constructor_detour(this: *const u32, path: u32) -> *const u32 {
        bf_resource_zip_constructor(this as u32, path) as *const u32
    }

    #[detour(ZIP_INDEX)]
    unsafe extern "thiscall" fn zip_index_detour(this: *const u32, out_set: *const c_void) -> *const i32 {
        bf_resource_zip_index(this as u32, out_set as u32) as *const i32
    }

    #[detour(ADD_PATH)]
    unsafe extern "thiscall" fn add_path_detour(this: *const u32, path: *const i8) -> bool {
        bf_resource_mgr_add_path(this as u32, path as u32)
    }

    #[detour(BFRESOURCE_HASH_KEY_LOCAL)]
    unsafe extern "cdecl" fn hash_key_detour(data: *const u8, len: u32) -> u32 {
        bf_resource_hash_key(data as u32, len)
    }

    #[detour(ALLOCATE)]
    unsafe extern "thiscall" fn allocate_detour(this: *const u32, size: i32) {
        bf_resource_ptr_allocate(this as u32, size);
    }

    #[detour(DEALLOCATE)]
    unsafe extern "thiscall" fn deallocate_detour(this: *const u32) {
        bf_resource_ptr_deallocate(this as u32);
    }

    #[detour(COPY_CTOR_0X406B44)]
    unsafe extern "thiscall" fn copy_ctor_detour(this: *const u32, other: *const i32) -> *const u32 {
        copy_ctor(this as u32, other as u32) as *const u32
    }

    #[detour(ASSIGN_0X406B5D)]
    unsafe extern "thiscall" fn assign_0x406b5d_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RELEASE_1)]
    unsafe extern "fastcall" fn release_1_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(SET_HANDLE_4)]
    unsafe extern "thiscall" fn set_handle_4_detour(this: *const u32, handle: *const u32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(SET_HANDLE_5)]
    unsafe extern "thiscall" fn set_handle_5_detour(this: *const u32, handle: *const u32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(SET_HANDLE_0X40C495)]
    unsafe extern "thiscall" fn set_handle_0x40c495_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RELEASE_0X4AB9D9)]
    unsafe extern "thiscall" fn release_0x4ab9d9_detour(this: *const u32) {
        release_with_bounds(this as u32);
    }

    #[detour(RESET_0X41E5FB)]
    unsafe extern "fastcall" fn reset_0x41e5fb_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X41E604)]
    unsafe extern "thiscall" fn assign_0x41e604_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4AB9E3)]
    unsafe extern "fastcall" fn reset_0x4ab9e3_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4AB9EC)]
    unsafe extern "thiscall" fn assign_0x4ab9ec_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4ABABC)]
    unsafe extern "fastcall" fn reset_0x4ababc_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4ABAC5)]
    unsafe extern "thiscall" fn assign_0x4abac5_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4ABC5C)]
    unsafe extern "fastcall" fn reset_0x4abc5c_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4ABC65)]
    unsafe extern "thiscall" fn assign_0x4abc65_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4ABFE3)]
    unsafe extern "fastcall" fn reset_0x4abfe3_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4ABFEC)]
    unsafe extern "thiscall" fn assign_0x4abfec_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4AC02D)]
    unsafe extern "fastcall" fn reset_0x4ac02d_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4AC036)]
    unsafe extern "thiscall" fn assign_0x4ac036_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4B3190)]
    unsafe extern "fastcall" fn reset_0x4b3190_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4B3199)]
    unsafe extern "thiscall" fn assign_0x4b3199_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4C6722)]
    unsafe extern "fastcall" fn reset_0x4c6722_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4C672B)]
    unsafe extern "thiscall" fn assign_0x4c672b_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(RESET_0X4C6796)]
    unsafe extern "fastcall" fn reset_0x4c6796_detour(this: *const c_void) {
        set_handle(this as u32, 0);
    }

    #[detour(ASSIGN_0X4C679F)]
    unsafe extern "thiscall" fn assign_0x4c679f_detour(this: *const u32, handle: *const i32) {
        set_handle(this as u32, handle as u32);
    }

    #[detour(FIND_FILE)]
    unsafe extern "thiscall" fn dir_find_file_detour(this: *const u32, res_ptr: i32, hash: u32) -> *const u8 {
        bf_resource_dir_find_file(this as u32, res_ptr as u32, hash) as *const u8
    }

    #[detour(DIR_LOAD)]
    unsafe extern "thiscall" fn dir_load_detour(this: *const u32, res_ptr: *const u32, hash: u32) -> bool {
        bf_resource_dir_load(this as u32, res_ptr as u32, hash)
    }

    #[detour(DIR_FIND_0)]
    unsafe extern "thiscall" fn dir_find_0_detour(this: *const u32, out_set: *const i32, prefix: *const u8, suffix: *const u8) -> *const i32 {
        bf_resource_dir_find_prefix_suffix(this as u32, out_set as u32, prefix as u32, suffix as u32) as *const i32
    }

    #[detour(DIR_FIND_1)]
    unsafe extern "thiscall" fn dir_find_1_detour(this: *const u32, out_set: *const i8, suffix: *const i8) -> *const i32 {
        bf_resource_dir_find_suffix(this as u32, out_set as u32, suffix as u32) as *const i32
    }

    #[detour(ZIP_VALID)]
    unsafe extern "thiscall" fn zip_valid_detour(this: *const u32) -> bool {
        bf_resource_zip_valid(this as u32)
    }

    #[detour(FIND_OFFSET)]
    unsafe extern "thiscall" fn zip_find_offset_detour(this: *const u32, res_ptr: i32, hash: u32) -> i32 {
        bf_resource_zip_find_offset(this as u32, res_ptr as u32, hash) as i32
    }

    #[detour(ZIP_LOAD)]
    unsafe extern "thiscall" fn zip_load_detour(this: *const u32, res_ptr: *const u32, hash: u32) -> bool {
        bf_resource_zip_load(this as u32, res_ptr as u32, hash)
    }

    #[detour(ZIP_FIND_0)]
    unsafe extern "thiscall" fn zip_find_0_detour(this: *const u32, out_set: *const i32, prefix: *const i8, suffix: *const i8) -> *const i32 {
        bf_resource_zip_find_prefix_suffix(this as u32, out_set as u32, prefix as u32, suffix as u32) as *const i32
    }

    #[detour(ZIP_FIND_1)]
    unsafe extern "thiscall" fn zip_find_1_detour(this: *const u32, out_set: *const i8, suffix: *const i8) -> *const i32 {
        bf_resource_zip_find_suffix(this as u32, out_set as u32, suffix as u32) as *const i32
    }

    #[detour(ZLIB_BUF_ALLOCATE)]
    unsafe extern "thiscall" fn zlib_buf_allocate_detour(this: *const c_void, size: *const u32) -> u32 {
        zlib_buffer_allocate(this as u32, size as u32)
    }

    #[detour(ZLIB_Z_BUFFER_ALLOC_LOCAL)]
    unsafe extern "thiscall" fn zlib_z_buffer_alloc_detour(this: *const c_void, size: u32) -> u32 {
        zlib_control_z_buffer_alloc(this as u32, size)
    }

    #[detour(ZLIB_GET_BUFFER_LOCAL)]
    unsafe extern "thiscall" fn zlib_get_buffer_detour(this: *const c_void, size: u32) -> u32 {
        zlib_control_get_buffer(this as u32, size)
    }

    #[detour(ZLIB_DECOMPRESS)]
    unsafe extern "thiscall" fn zlib_decompress_detour(this: *const c_void, out_buf: u32, out_len: u32, expected_crc: i32) -> u32 {
        u32::from(zlib_control_decompress(this as u32, out_buf, out_len, expected_crc))
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise bfresource detours: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
    detours::status()
}
