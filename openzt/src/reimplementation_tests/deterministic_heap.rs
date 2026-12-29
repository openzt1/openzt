//! A heap for the determinism runner that gives the game thread's objects the same relative addresses in every run.
//!
//! Vanilla walks several `std::set`s keyed by object address, so the order blocks have in memory changes what it does.
//! Its CRT takes small blocks from `VirtualAlloc`ed regions and the rest from a Windows heap, and neither places them
//! the same way twice, so two vanilla runs of one script can differ. Here every block comes from one reserved range,
//! with a separate run of pages and a last-in-first-out free list for each size class: the order among objects of a size
//! depends only on the allocations and frees of that size.
//!
//! The hooks are on the CRT functions that take or return heap pointers. Other threads, and blocks too big for a class,
//! keep the real heap. Plain `GenericDetour`s, outside the hook registry, so ports reach them through `.original()` too.

use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
};

use retour::GenericDetour;
use windows::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE};

#[link(name = "kernel32")]
unsafe extern "system" {
    safe fn GetCurrentThreadId() -> u32;
}

/// `msvc_crt::_heap_alloc`, under `malloc` and `operator new`.
const HEAP_ALLOC: u32 = 0x0040_2a1a;
const CALLOC: u32 = 0x0057_c75f;
const REALLOC: u32 = 0x0040_d2ab;
const MSIZE: u32 = 0x0040_d212;
const FREE: u32 = 0x0040_25d7;

const ARENA_BYTES: u32 = 0x1800_0000;
const CHUNK_BYTES: u32 = 0x1_0000;
const HEADER_BYTES: u32 = 16;
/// Classes step by 16 bytes up to here, then double up to `LARGEST`.
const SMALL_LIMIT: u32 = 1024;
const SMALL_CLASSES: u32 = SMALL_LIMIT / 16;
const LARGEST: u32 = 1 << 19;
const CLASSES: usize = (SMALL_CLASSES + LARGEST.trailing_zeros() - SMALL_LIMIT.trailing_zeros()) as usize;

type Alloc = unsafe extern "cdecl" fn(u32) -> u32;
type Calloc = unsafe extern "cdecl" fn(u32, u32) -> u32;
type Realloc = unsafe extern "cdecl" fn(u32, u32) -> u32;
type Msize = unsafe extern "cdecl" fn(u32) -> u32;
type Free = unsafe extern "cdecl" fn(u32);

struct Hooks {
    alloc: GenericDetour<Alloc>,
    calloc: GenericDetour<Calloc>,
    realloc: GenericDetour<Realloc>,
    msize: GenericDetour<Msize>,
    free: GenericDetour<Free>,
}

#[derive(Default)]
struct Class {
    free: Vec<u32>,
    cursor: u32,
    end: u32,
}

struct Arena {
    next_chunk: u32,
    classes: Vec<Class>,
}

struct Heap {
    base: u32,
    game_thread: u32,
    arena: Mutex<Arena>,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();
static HEAP: OnceLock<Heap> = OnceLock::new();
static FILLED: AtomicBool = AtomicBool::new(false);

/// The header in front of every block: its class, the size asked for, and whether it is allocated.
#[repr(C)]
struct Header {
    class: u32,
    size: u32,
    live: u32,
}

fn header(block: u32) -> *mut Header {
    (block - HEADER_BYTES) as *mut Header
}

/// `(class index, block capacity)` for a request, or `None` when it is too big for a class.
fn class_of(size: u32) -> Option<(u32, u32)> {
    if size <= SMALL_LIMIT {
        let index = size.max(1).div_ceil(16) - 1;
        Some((index, (index + 1) * 16))
    } else if size <= LARGEST {
        let capacity = size.next_power_of_two();
        Some((SMALL_CLASSES + capacity.trailing_zeros() - SMALL_LIMIT.trailing_zeros() - 1, capacity))
    } else {
        None
    }
}

fn capacity_of(class: u32) -> u32 {
    if class < SMALL_CLASSES {
        (class + 1) * 16
    } else {
        SMALL_LIMIT << (class - SMALL_CLASSES + 1)
    }
}

impl Heap {
    fn owns(&self, block: u32) -> bool {
        block.wrapping_sub(self.base) < ARENA_BYTES
    }

    fn lock(&self) -> MutexGuard<'_, Arena> {
        self.arena.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A block for the game thread, or `None` to use the real heap.
    fn allocate(&self, size: u32) -> Option<u32> {
        if GetCurrentThreadId() != self.game_thread {
            return None;
        }
        let (class, capacity) = class_of(size)?;
        let mut arena = self.lock();
        let block = match arena.classes[class as usize].free.pop() {
            Some(block) => block,
            None => {
                let stride = capacity + HEADER_BYTES;
                if arena.classes[class as usize].end - arena.classes[class as usize].cursor < stride {
                    let bytes = stride.max(CHUNK_BYTES).next_multiple_of(CHUNK_BYTES);
                    let chunk = arena.next_chunk;
                    if chunk - self.base + bytes > ARENA_BYTES
                        || unsafe { VirtualAlloc(Some(chunk as *const c_void), bytes as usize, MEM_COMMIT, PAGE_READWRITE) }.is_null()
                    {
                        FILLED.store(true, Ordering::Relaxed);
                        return None;
                    }
                    arena.next_chunk += bytes;
                    let slot = &mut arena.classes[class as usize];
                    (slot.cursor, slot.end) = (chunk, chunk + bytes);
                }
                let slot = &mut arena.classes[class as usize];
                let block = slot.cursor + HEADER_BYTES;
                slot.cursor += stride;
                block
            }
        };
        unsafe { header(block).write(Header { class, size, live: 1 }) };
        Some(block)
    }

    /// Returns a block of this arena to its class. A block already free is left alone.
    fn release(&self, block: u32) {
        let mut arena = self.lock();
        let header = unsafe { &mut *header(block) };
        if header.live == 1 {
            header.live = 0;
            arena.classes[header.class as usize].free.push(block);
        }
    }
}

fn hooks() -> &'static Hooks {
    HOOKS.get().expect("set before they are enabled")
}

fn heap() -> &'static Heap {
    HEAP.get().expect("set before the hooks are enabled")
}

unsafe extern "cdecl" fn alloc(size: u32) -> u32 {
    heap().allocate(size).unwrap_or_else(|| unsafe { hooks().alloc.call(size) })
}

unsafe extern "cdecl" fn calloc(count: u32, size: u32) -> u32 {
    let block = count.checked_mul(size).and_then(|total| heap().allocate(total).map(|block| (block, total)));
    match block {
        Some((block, total)) => {
            unsafe { std::ptr::write_bytes(block as *mut u8, 0, total as usize) };
            block
        }
        None => unsafe { hooks().calloc.call(count, size) },
    }
}

unsafe extern "cdecl" fn realloc(block: u32, size: u32) -> u32 {
    let heap = heap();
    // A null block goes to vanilla, which calls `malloc` and so comes back through `alloc`.
    if block == 0 || !heap.owns(block) {
        return unsafe { hooks().realloc.call(block, size) };
    }
    if size == 0 {
        heap.release(block);
        return 0;
    }
    let (class, old_size) = unsafe { ((*header(block)).class, (*header(block)).size) };
    if size <= capacity_of(class) {
        unsafe { (*header(block)).size = size };
        return block;
    }
    let moved = unsafe { alloc(size) };
    if moved != 0 {
        unsafe { std::ptr::copy_nonoverlapping(block as *const u8, moved as *mut u8, old_size.min(size) as usize) };
        heap.release(block);
    }
    moved
}

unsafe extern "cdecl" fn msize(block: u32) -> u32 {
    if heap().owns(block) {
        unsafe { (*header(block)).size }
    } else {
        unsafe { hooks().msize.call(block) }
    }
}

unsafe extern "cdecl" fn free(block: u32) {
    if heap().owns(block) {
        heap().release(block);
    } else {
        unsafe { hooks().free.call(block) };
    }
}

macro_rules! hook {
    ($address:expr, $replacement:ident as $signature:ty) => {
        unsafe { GenericDetour::new(std::mem::transmute::<usize, $signature>($address as usize), $replacement as $signature) }
            .map_err(|error| format!("cannot hook {:#x}: {error}", $address))?
    };
}

/// Moves the calling thread's CRT allocations, from now on, to the deterministic arena.
pub(crate) fn install() -> Result<(), String> {
    let base = unsafe { VirtualAlloc(None, ARENA_BYTES as usize, MEM_RESERVE, PAGE_NOACCESS) } as u32;
    if base == 0 {
        return Err("cannot reserve the deterministic heap".to_string());
    }
    let arena = Arena { next_chunk: base, classes: (0..CLASSES).map(|_| Class::default()).collect() };
    let _ = HEAP.set(Heap { base, game_thread: GetCurrentThreadId(), arena: Mutex::new(arena) });
    let hooks = HOOKS.get_or_init(|| {
        (|| -> Result<Hooks, String> {
            Ok(Hooks {
                alloc: hook!(HEAP_ALLOC, alloc as Alloc),
                calloc: hook!(CALLOC, calloc as Calloc),
                realloc: hook!(REALLOC, realloc as Realloc),
                msize: hook!(MSIZE, msize as Msize),
                free: hook!(FREE, free as Free),
            })
        })()
        .expect("the CRT heap functions can be hooked")
    });
    // `free` and friends first, so no arena block can reach the real heap.
    unsafe {
        hooks.free.enable().and_then(|()| hooks.msize.enable()).and_then(|()| hooks.realloc.enable())
    }
    .and_then(|()| unsafe { hooks.calloc.enable() })
    .and_then(|()| unsafe { hooks.alloc.enable() })
    .map_err(|error| format!("cannot enable the deterministic heap: {error}"))
}

/// Whether a request has gone to the real heap because the arena was full, so addresses no longer repeat.
pub(crate) fn filled() -> bool {
    FILLED.load(Ordering::Relaxed)
}

/// The thread whose allocations come from the arena, once [`install`] has run.
pub(crate) fn game_thread() -> Option<u32> {
    HEAP.get().map(|heap| heap.game_thread)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_cover_every_size_up_to_the_largest() {
        for size in [0, 1, 16, 17, 1023, 1024, 1025, 2048, 2049, 4096, LARGEST - 1, LARGEST] {
            let (class, capacity) = class_of(size).expect("has a class");
            assert!(capacity >= size && (class as usize) < CLASSES, "size {size}: class {class} capacity {capacity}");
            assert_eq!(capacity_of(class), capacity, "size {size}");
        }
        assert_eq!(class_of(LARGEST + 1), None);
    }
}
