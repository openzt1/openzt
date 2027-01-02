//! Redirects `standalone::WRITE_BYTES_TO_FILE`, `standalone::DEALLOCATE`, `standalone::FSEEK`, and
//! `standalone::FTELL` (the `fwrite`/`fread`/`fseek`/`ftell`-shaped primitives vanilla `*::save`/
//! `*::load` go through) to in-memory buffers instead of a real file, so the live save/load
//! comparison tests in `mod.rs` can call `SAVE.vanilla()`/`SAVE.hooked()`/`LOAD.vanilla()`/
//! `LOAD.hooked()` without a real save file: `save`'s writes (including seek-back record-size
//! patches in `BFWorldMgr::save`) are captured into a `Vec<u8>`, and `load`'s reads/seeks are
//! served from a pre-filled `Vec<u8>`.
//!
//! The redirect is only active for the duration of one `begin_capture`/`end_capture` or
//! `begin_replay`/`end_replay` window (tracked per-thread, since detours run on the calling thread
//! synchronously). Outside that window all four functions pass straight through to the real
//! implementation.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;

use openzt_detour::generated::{msvc_crt::FREAD, standalone::{FSEEK, FTELL, WRITE_BYTES_TO_FILE}};
use openzt_detour_macro::detour_mod;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RedirectMode {
    Inactive,
    Capture,
    Replay,
}

thread_local! {
    static REDIRECT_MODE: Cell<RedirectMode> = const { Cell::new(RedirectMode::Inactive) };
    static TARGET_FILE: Cell<Option<usize>> = const { Cell::new(None) };
    static CAPTURE_CURSOR: RefCell<(Vec<u8>, usize)> = const { RefCell::new((Vec::new(), 0)) };
    static REPLAY_CURSOR: RefCell<(Vec<u8>, usize)> = const { RefCell::new((Vec::new(), 0)) };
}

/// One captured write: where it landed in the stream, its length, the memory it came from and the return addresses above it.
pub struct WriteRecord {
    pub offset: usize,
    pub length: usize,
    pub source: usize,
    pub callers: [usize; 3],
}

thread_local! {
    static WRITE_LOG: RefCell<Option<Vec<WriteRecord>>> = const { RefCell::new(None) };
    static NEXT_WRITE_ALIAS: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Tags the next captured `WRITE_BYTES_TO_FILE` call with the vanilla call-site address it is a
/// port of, so `noise_sites.txt` allowlist entries (which name vanilla addresses) mask both sides
/// identically even when a zoo has no such records at tick 0.
pub fn alias_next_write(vanilla_site: usize) {
    if REDIRECT_MODE.with(|mode| mode.get() == RedirectMode::Capture) {
        NEXT_WRITE_ALIAS.with(|slot| slot.set(Some(vanilla_site)));
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, frames: *mut *const c_void, hash: *mut u32) -> u16;
}

/// Records every write of the following captures until [`take_write_log`].
pub fn begin_write_log() {
    WRITE_LOG.with(|log| *log.borrow_mut() = Some(Vec::new()));
}

/// Stops recording and returns the records.
pub fn take_write_log() -> Vec<WriteRecord> {
    WRITE_LOG.with(|log| log.borrow_mut().take()).unwrap_or_default()
}

/// Marks a caller inside our own DLL, stored relative to its base: the DLL moves from run to run.
const OWN_MODULE: usize = 0x8000_0000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExA(flags: u32, address: *const c_void, module: *mut usize) -> i32;
}

const FROM_ADDRESS_UNCHANGED_REFCOUNT: u32 = 0x4 | 0x2;

/// Where our DLL is loaded, or zero.
pub(super) fn own_module_base() -> usize {
    static OWN_BASE: OnceLock<usize> = OnceLock::new();
    *OWN_BASE.get_or_init(|| {
        let mut module = 0;
        unsafe { GetModuleHandleExA(FROM_ADDRESS_UNCHANGED_REFCOUNT, own_module_base as *const c_void, &mut module) };
        module
    })
}

pub(super) fn stable_address(address: usize) -> usize {
    let base = own_module_base();
    let mut owner = 0;
    unsafe { GetModuleHandleExA(FROM_ADDRESS_UNCHANGED_REFCOUNT, address as *const c_void, &mut owner) };
    if owner == base && base != 0 { OWN_MODULE | (address - base) } else { address }
}

fn log_write(offset: usize, source: usize, length: usize) {
    let alias = NEXT_WRITE_ALIAS.with(|slot| slot.take());
    WRITE_LOG.with(|log| {
        if let Some(records) = log.borrow_mut().as_mut() {
            let mut frames = [std::ptr::null::<c_void>(); 3];
            // Skips this function and the detour itself, so the first frame is the writer.
            unsafe { RtlCaptureStackBackTrace(3, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
            let mut callers = frames.map(|frame| stable_address(frame as usize));
            if let Some(vanilla_site) = alias {
                callers[0] = vanilla_site;
            }
            records.push(WriteRecord { offset, length, source, callers });
        }
    });
}

fn matches_target(file_ptr: usize) -> bool {
    match TARGET_FILE.with(|t| t.get()) {
        Some(target) => file_ptr == target,
        None => true,
    }
}

/// Starts redirecting `WRITE_BYTES_TO_FILE`/`FSEEK`/`FTELL` calls into an in-memory buffer instead of a real file.
pub fn begin_capture() {
    NEXT_WRITE_ALIAS.with(|slot| slot.set(None));
    TARGET_FILE.with(|t| t.set(None));
    CAPTURE_CURSOR.with(|cursor| {
        let mut cursor = cursor.borrow_mut();
        cursor.0.clear();
        cursor.1 = 0;
    });
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Capture));
}

/// Like [`begin_capture`], but only redirects calls whose `FILE*` matches `target_file`, letting
/// unrelated real file opens (e.g. `.cfg`/`.ini` reads inside `load`) pass straight through.
pub fn begin_capture_for(target_file: usize) {
    NEXT_WRITE_ALIAS.with(|slot| slot.set(None));
    TARGET_FILE.with(|t| t.set(Some(target_file)));
    CAPTURE_CURSOR.with(|cursor| {
        let mut cursor = cursor.borrow_mut();
        cursor.0.clear();
        cursor.1 = 0;
    });
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Capture));
}

/// Stops redirecting and returns everything captured since `begin_capture`.
pub fn end_capture() -> Vec<u8> {
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Inactive));
    TARGET_FILE.with(|t| t.set(None));
    CAPTURE_CURSOR.with(|cursor| {
        let mut cursor = cursor.borrow_mut();
        cursor.1 = 0;
        std::mem::take(&mut cursor.0)
    })
}

/// Starts redirecting `FREAD`/`FSEEK`/`FTELL` calls to read from `bytes` instead of a real file.
pub fn begin_replay(bytes: Vec<u8>) {
    TARGET_FILE.with(|t| t.set(None));
    REPLAY_CURSOR.with(|cursor| *cursor.borrow_mut() = (bytes, 0));
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Replay));
}

/// Like [`begin_replay`], but only redirects calls whose `FILE*` matches `target_file`.
pub fn begin_replay_for(bytes: Vec<u8>, target_file: usize) {
    TARGET_FILE.with(|t| t.set(Some(target_file)));
    REPLAY_CURSOR.with(|cursor| *cursor.borrow_mut() = (bytes, 0));
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Replay));
}

/// Stops redirecting.
pub fn end_replay() {
    REDIRECT_MODE.with(|mode| mode.set(RedirectMode::Inactive));
    TARGET_FILE.with(|t| t.set(None));
}

/// Current read position within the active replay buffer - lets a test check exactly how many bytes a
/// real `*::load` call consumed against how many a paired `*::save` call actually produced (via
/// `end_capture`'s returned length), pinpointing a save/load byte-count mismatch precisely instead of
/// just observing garbage further downstream.
pub fn replay_position() -> usize {
    REPLAY_CURSOR.with(|cursor| cursor.borrow().1)
}

fn apply_seek(pos: &mut usize, len: usize, offset: i32, origin: i32) -> i32 {
    let base: i64 = match origin {
        0 => 0,            // SEEK_SET
        1 => *pos as i64,  // SEEK_CUR
        2 => len as i64,   // SEEK_END
        _ => return -1,
    };
    let target = base + offset as i64;
    if target < 0 {
        return -1;
    }
    *pos = target as usize;
    0
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(WRITE_BYTES_TO_FILE)]
    unsafe extern "cdecl" fn write_bytes_to_file(source_ptr: *const u32, size_in_bytes: u32, count: u32, file_ptr: *const i8) -> i32 {
        if REDIRECT_MODE.with(|mode| mode.get()) == RedirectMode::Capture && matches_target(file_ptr as usize) {
            let total = (size_in_bytes as usize) * (count as usize);
            let bytes = unsafe { std::slice::from_raw_parts(source_ptr as *const u8, total) };
            CAPTURE_CURSOR.with(|cursor| {
                let mut cursor = cursor.borrow_mut();
                let (buf, pos) = &mut *cursor;
                let end = *pos + total;
                log_write(*pos, source_ptr as usize, total);
                if end > buf.len() {
                    buf.resize(end, 0);
                }
                buf[*pos..end].copy_from_slice(bytes);
                *pos = end;
            });
            return count as i32;
        }
        unsafe { WRITE_BYTES_TO_FILE_DETOUR.call(source_ptr, size_in_bytes, count, file_ptr) }
    }

    #[detour(FREAD)]
    unsafe extern "cdecl" fn deallocate(dest_ptr: *const u32, size_in_bytes: u32, count: u32, file_ptr: *const u8) -> u32 {
        if matches_target(file_ptr as usize) {
            match REDIRECT_MODE.with(|mode| mode.get()) {
                RedirectMode::Replay => {
                    let total = (size_in_bytes as usize) * (count as usize);
                    let read_ok = REPLAY_CURSOR.with(|cursor| {
                        let mut cursor = cursor.borrow_mut();
                        let (bytes, pos) = &mut *cursor;
                        if *pos + total > bytes.len() {
                            return false;
                        }
                        let dest = unsafe { std::slice::from_raw_parts_mut(dest_ptr as *mut u8, total) };
                        dest.copy_from_slice(&bytes[*pos..*pos + total]);
                        *pos += total;
                        true
                    });
                    return if read_ok { count } else { 0 };
                }
                RedirectMode::Capture => return 0,
                RedirectMode::Inactive => {}
            }
        }
        unsafe { FREAD_DETOUR.call(dest_ptr, size_in_bytes, count, file_ptr) }
    }

    #[detour(FSEEK)]
    unsafe extern "cdecl" fn fseek(file_ptr: *const c_void, offset: i32, origin: i32) -> i32 {
        if !matches_target(file_ptr as usize) {
            return unsafe { FSEEK_DETOUR.call(file_ptr, offset, origin) };
        }
        match REDIRECT_MODE.with(|mode| mode.get()) {
            RedirectMode::Capture => CAPTURE_CURSOR.with(|cursor| {
                let mut cursor = cursor.borrow_mut();
                let len = cursor.0.len();
                apply_seek(&mut cursor.1, len, offset, origin)
            }),
            RedirectMode::Replay => REPLAY_CURSOR.with(|cursor| {
                let mut cursor = cursor.borrow_mut();
                let len = cursor.0.len();
                apply_seek(&mut cursor.1, len, offset, origin)
            }),
            RedirectMode::Inactive => unsafe { FSEEK_DETOUR.call(file_ptr, offset, origin) },
        }
    }

    #[detour(FTELL)]
    unsafe extern "cdecl" fn ftell(file_ptr: *const c_void) -> i32 {
        if !matches_target(file_ptr as usize) {
            return unsafe { FTELL_DETOUR.call(file_ptr) };
        }
        match REDIRECT_MODE.with(|mode| mode.get()) {
            RedirectMode::Capture => CAPTURE_CURSOR.with(|cursor| cursor.borrow().1 as i32),
            RedirectMode::Replay => REPLAY_CURSOR.with(|cursor| cursor.borrow().1 as i32),
            RedirectMode::Inactive => unsafe { FTELL_DETOUR.call(file_ptr) },
        }
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        tracing::error!("Failed to initialise io_redirect detours: {e:?}");
    }
}
