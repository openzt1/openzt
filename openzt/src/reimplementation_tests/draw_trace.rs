//! Records every write to one dword from the game thread, using a hardware write breakpoint (`Dr0`) and a vectored
//! exception handler. [`sim_trace`](super::sim_trace) watches the RNG state with it: each draw is logged with the
//! instruction that made it, however it was inlined, without hooking anything.

use std::{
    ffi::c_void,
    fmt::Write as _,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex,
    },
};

use crate::util::get_from_memory;

/// `zoo.exe`'s code, and its read-only data (where its vtables live).
pub(super) const CODE: std::ops::Range<u32> = 0x0040_1000..0x0062_d000;
const RDATA: std::ops::Range<u32> = 0x0062_d000..0x0063_8000;

const ARM_EXCEPTION: u32 = 0xE05A_5401;
const SINGLE_STEP: u32 = 0x8000_0004;
pub(super) const CONTINUE_EXECUTION: i32 = -1;
pub(super) const CONTINUE_SEARCH: i32 = 0;
const CONTEXT_DEBUG_REGISTERS: u32 = 0x0001_0010;
/// Enable `Dr0` locally, break on writes, four bytes wide.
const DR7_WRITE_DWORD: u32 = 0x000d_0001;
const CAPACITY: usize = 2_000_000;

#[repr(C)]
pub(super) struct ExceptionRecord {
    pub(super) code: u32,
    flags: u32,
    nested: *const ExceptionRecord,
    pub(super) address: u32,
}

/// The x86 `CONTEXT` up to `Esp`.
#[repr(C)]
pub(super) struct Context {
    flags: u32,
    dr0: u32,
    dr1: u32,
    dr2: u32,
    dr3: u32,
    dr6: u32,
    dr7: u32,
    float_save: [u8; 112],
    segments: [u32; 4],
    edi: u32,
    esi: u32,
    ebx: u32,
    edx: u32,
    ecx: u32,
    eax: u32,
    ebp: u32,
    pub(super) eip: u32,
    seg_cs: u32,
    eflags: u32,
    esp: u32,
}

const _: () = assert!(std::mem::offset_of!(Context, edi) == 0x9c && std::mem::offset_of!(Context, esp) == 0xc4);

#[repr(C)]
pub(super) struct ExceptionPointers {
    pub(super) record: *const ExceptionRecord,
    pub(super) context: *mut Context,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub(super) fn AddVectoredExceptionHandler(first: u32, handler: unsafe extern "system" fn(*const ExceptionPointers) -> i32) -> *const c_void;
    fn RaiseException(code: u32, flags: u32, count: u32, arguments: *const usize);
}

struct Draw {
    tick: u32,
    state: u32,
    eip: u32,
    /// The vtables of whatever `ecx`/`esi`/`edi`/`ebx` point at, zero where that is not an object.
    objects: [u32; 4],
    /// Return addresses found on the stack, nearest first, in `zoo.exe` or our own DLL. A scan, so stale ones can
    /// appear.
    chain: [u32; 12],
}

static WATCHED: AtomicU32 = AtomicU32::new(0);
/// Our DLL's image, for return addresses in the ports.
static OWN_IMAGE: (AtomicU32, AtomicU32) = (AtomicU32::new(0), AtomicU32::new(0));
static RECORDING: AtomicBool = AtomicBool::new(false);
static TICK: AtomicU32 = AtomicU32::new(0);
static DRAWS: Mutex<Vec<Draw>> = Mutex::new(Vec::new());

fn stack_base() -> u32 {
    let base: u32;
    unsafe { std::arch::asm!("mov {}, fs:[4]", out(reg) base, options(nostack, readonly, preserves_flags)) };
    base
}

fn follows_call(address: u32) -> bool {
    let own = OWN_IMAGE.0.load(Ordering::Relaxed)..OWN_IMAGE.1.load(Ordering::Relaxed);
    (CODE.contains(&address) && CODE.contains(&(address - 7)) || own.contains(&address) && own.contains(&(address - 7)))
        && (get_from_memory::<u8>(address - 5) == 0xe8
            || [2u32, 3, 6].iter().any(|&length| get_from_memory::<u8>(address - length) == 0xff))
}

/// The vtable of the object at `pointer`, or zero. Only pointers into committed memory can be read, so anything that
/// does not look like a heap address is skipped.
fn vtable_of(pointer: u32) -> u32 {
    if pointer < 0x0001_0000 || pointer % 4 != 0 || unsafe { IsBadReadPtr(pointer as *const c_void, 4) } != 0 {
        return 0;
    }
    let vtable: u32 = get_from_memory(pointer);
    if RDATA.contains(&vtable) { vtable } else { 0 }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn IsBadReadPtr(pointer: *const c_void, size: usize) -> i32;
}

unsafe extern "system" fn handle(pointers: *const ExceptionPointers) -> i32 {
    let code = unsafe { (*(*pointers).record).code };
    let context = unsafe { &mut *(*pointers).context };
    match code {
        ARM_EXCEPTION => {
            context.flags |= CONTEXT_DEBUG_REGISTERS;
            context.dr0 = WATCHED.load(Ordering::Relaxed);
            context.dr6 = 0;
            context.dr7 = DR7_WRITE_DWORD;
            CONTINUE_EXECUTION
        }
        SINGLE_STEP if context.dr6 & 1 != 0 => {
            context.dr6 = 0;
            if RECORDING.load(Ordering::Relaxed) {
                record(context);
            }
            CONTINUE_EXECUTION
        }
        _ => CONTINUE_SEARCH,
    }
}

fn record(context: &Context) {
    let Ok(mut draws) = DRAWS.try_lock() else { return };
    if draws.len() == draws.capacity() {
        return;
    }
    let mut chain = [0; 12];
    let mut found = 0;
    let end = stack_base().min(context.esp + 0x2000);
    let mut slot = context.esp;
    while slot + 4 <= end && found < chain.len() {
        let value: u32 = get_from_memory(slot);
        if follows_call(value) {
            chain[found] = value;
            found += 1;
        }
        slot += 4;
    }
    let objects = [context.ecx, context.esi, context.edi, context.ebx].map(vtable_of);
    draws.push(Draw { tick: TICK.load(Ordering::Relaxed), state: get_from_memory(WATCHED.load(Ordering::Relaxed)), eip: context.eip, objects, chain });
}

/// Arms the breakpoint on `address` for the calling thread. Nothing is recorded until [`set_tick`].
pub(super) fn arm(address: u32) {
    WATCHED.store(address, Ordering::Relaxed);
    let base = super::io_redirect::own_module_base() as u32;
    if base != 0 {
        // `IMAGE_OPTIONAL_HEADER32::SizeOfImage`, behind the PE header `IMAGE_DOS_HEADER::e_lfanew` points at.
        let size: u32 = get_from_memory(base + get_from_memory::<u32>(base + 0x3c) + 0x50);
        // The first page holds headers, so the seven bytes `follows_call` looks back stay inside the image.
        OWN_IMAGE.0.store(base + 0x1000, Ordering::Relaxed);
        OWN_IMAGE.1.store(base + size, Ordering::Relaxed);
    }
    DRAWS.lock().unwrap().reserve_exact(CAPACITY);
    unsafe {
        AddVectoredExceptionHandler(1, handle);
        RaiseException(ARM_EXCEPTION, 0, 0, std::ptr::null());
    }
}

/// Records the writes that follow as belonging to `tick`; `None` stops recording.
pub(super) fn set_tick(tick: Option<u32>) {
    TICK.store(tick.unwrap_or(0), Ordering::Relaxed);
    RECORDING.store(tick.is_some(), Ordering::Relaxed);
}

/// One line per write: tick, new value, the address after the writing instruction, four object vtables, call chain.
pub(super) fn report() -> String {
    let mut out = String::new();
    for draw in DRAWS.lock().unwrap().iter() {
        let eip = super::io_redirect::stable_address(draw.eip as usize);
        let _ = write!(out, "{}\t{:08x}\t{eip:x}", draw.tick, draw.state);
        for value in &draw.objects {
            let _ = write!(out, "\t{value:x}");
        }
        for &value in &draw.chain {
            let _ = write!(out, "\t{:x}", super::io_redirect::stable_address(value as usize));
        }
        out.push('\n');
    }
    out
}
