//! Records which vanilla functions a determinism run enters (`sim_trace.py --record`). Every function in the call graph
//! that no port detours gets a one-shot `INT3` on its entry; a vectored exception handler notes the hit, puts the byte
//! back and resumes. Behind a detour that belongs to the test harness alone, the `INT3` goes on the trampoline, since
//! vanilla's body still runs there.
//!
//! The boot, the load and the ticks are recorded separately: a function entered in one is armed again for the next.
//! Nothing is armed between [`end_boot`] and [`during`], so the saves the runner takes between ticks are not recorded.

use std::{
    collections::HashSet,
    ffi::c_void,
    fmt::Write as _,
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        OnceLock,
    },
};

use windows::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS};

use super::draw_trace::{AddVectoredExceptionHandler, ExceptionPointers, CODE, CONTINUE_EXECUTION, CONTINUE_SEARCH};
use crate::util::get_from_memory;

/// The phase of the zoo load; ticks count from 1.
pub(super) const LOAD: u32 = 0;
/// The phase from [`start_boot`] to [`end_boot`].
const BOOT: u32 = u32::MAX;

const BREAKPOINT: u32 = 0x8000_0003;
const INT3: u8 = 0xcc;

struct Site {
    /// Where the `INT3` goes: the entry, or the trampoline of a harness detour.
    patch: u32,
    byte: u8,
    entry: u32,
    name: String,
    in_boot: AtomicBool,
    in_load: AtomicBool,
    /// 0 until a tick enters it.
    first_tick: AtomicU32,
}

/// Sorted by `patch`.
static SITES: OnceLock<Vec<Site>> = OnceLock::new();
static PHASE: AtomicU32 = AtomicU32::new(LOAD);

/// Whether `retour` has patched a jump into the function at `address`: a near jump out of `zoo.exe`'s code, or the short
/// jump back into the padding before it.
fn is_hooked(address: u32) -> bool {
    match get_from_memory::<u8>(address) {
        0xe9 => {
            let offset = unsafe { std::ptr::read_unaligned((address + 1) as *const u32) };
            !CODE.contains(&address.wrapping_add(5).wrapping_add(offset))
        }
        0xeb => get_from_memory::<u8>(address + 1) == 0xf9,
        _ => false,
    }
}

/// Reads the call graph (`private/resources/call_graph.tsv`) and picks the functions to watch. Every detour must be
/// installed by now.
pub(super) fn init(call_graph: &Path) -> Result<(), String> {
    let text = fs::read_to_string(call_graph).map_err(|error| format!("{}: {error}", call_graph.display()))?;
    let mut functions = Vec::new();
    for line in text.lines().skip(1) {
        let mut columns = line.split('\t');
        let entry = columns.next().and_then(|entry| u32::from_str_radix(entry.trim_start_matches("0x"), 16).ok());
        let (Some(entry), Some(name)) = (entry, columns.next_back()) else {
            return Err(format!("unreadable call graph line: {line}"));
        };
        functions.push((entry, name.to_string()));
    }
    functions.sort_by_key(|(entry, _)| *entry);

    // With the ports off, what is still hooked is hooked in both runs (the resource manager): watch the jump itself.
    let ports_off = std::env::var_os("OPENZT_DETOURS_OFF").is_some();
    let harness: HashSet<u32> = crate::detour_toggles::harness_only_addresses().into_iter().collect();
    let mut sites = Vec::new();
    let mut hooked_before = 0;
    for (entry, name) in functions {
        if !CODE.contains(&entry) {
            continue;
        }
        let mut patch = entry;
        if is_hooked(entry) {
            hooked_before = entry;
            // With the ports off the jump itself is watched, also under a harness detour: the registered trampoline can be
            // that of a switched-off port on the same address, which never runs.
            if !ports_off {
                if !harness.contains(&entry) {
                    continue;
                }
                patch = openzt_detour::trampoline_for(entry).ok_or_else(|| format!("no trampoline for {entry:#x}"))? as u32;
            }
        } else if entry < hooked_before + 5 {
            // Inside the jump patched over the function before it.
            continue;
        }
        let mut protection = PAGE_PROTECTION_FLAGS(0);
        unsafe { VirtualProtect(patch as *const c_void, 1, PAGE_EXECUTE_READWRITE, &mut protection) }
            .map_err(|error| format!("cannot write to {patch:#x}: {error}"))?;
        let byte: u8 = get_from_memory(patch);
        if byte == INT3 {
            continue;
        }
        let (in_boot, in_load) = (AtomicBool::new(false), AtomicBool::new(false));
        sites.push(Site { patch, byte, entry, name, in_boot, in_load, first_tick: AtomicU32::new(0) });
    }
    sites.sort_by_key(|site| site.patch);
    SITES.set(sites).map_err(|_| "the recorder is already running".to_string())?;
    unsafe { AddVectoredExceptionHandler(1, handle) };
    Ok(())
}

fn write_code(address: u32, byte: u8) {
    unsafe { std::ptr::write_volatile(address as *mut u8, byte) };
}

/// Arms every function until [`end_boot`]. Without [`init`] both do nothing.
pub(super) fn start_boot() {
    let Some(sites) = SITES.get() else { return };
    PHASE.store(BOOT, Ordering::SeqCst);
    sites.iter().for_each(|site| write_code(site.patch, INT3));
}

pub(super) fn end_boot() {
    let Some(sites) = SITES.get() else { return };
    sites.iter().for_each(|site| write_code(site.patch, site.byte));
}

/// Runs `work` with every function not yet entered in this phase armed. Without [`init`] it just runs `work`.
pub(super) fn during<T>(tick: u32, work: impl FnOnce() -> T) -> T {
    let Some(sites) = SITES.get() else { return work() };
    PHASE.store(tick, Ordering::SeqCst);
    for site in sites {
        let entered = if tick == LOAD { site.in_load.load(Ordering::Relaxed) } else { site.first_tick.load(Ordering::Relaxed) != 0 };
        if !entered {
            write_code(site.patch, INT3);
        }
    }
    let result = work();
    sites.iter().for_each(|site| write_code(site.patch, site.byte));
    result
}

/// Runs inside vanilla code, so it must not call into `zoo.exe`, allocate or lock.
unsafe extern "system" fn handle(pointers: *const ExceptionPointers) -> i32 {
    let record = unsafe { &*(*pointers).record };
    if record.code != BREAKPOINT {
        return CONTINUE_SEARCH;
    }
    let Some(sites) = SITES.get() else { return CONTINUE_SEARCH };
    let Ok(index) = sites.binary_search_by_key(&record.address, |site| site.patch) else { return CONTINUE_SEARCH };
    let site = &sites[index];
    write_code(site.patch, site.byte);
    match PHASE.load(Ordering::Relaxed) {
        BOOT => site.in_boot.store(true, Ordering::Relaxed),
        LOAD => site.in_load.store(true, Ordering::Relaxed),
        tick => {
            let _ = site.first_tick.compare_exchange(0, tick, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
    unsafe { (*(*pointers).context).eip = site.patch };
    CONTINUE_EXECUTION
}

/// `executed.tsv`: every function entered, whether the load entered it, the first tick that did, and whether the boot did.
pub(super) fn report() -> Option<String> {
    let entered_at_all =
        |site: &&Site| site.in_boot.load(Ordering::Relaxed) || site.in_load.load(Ordering::Relaxed) || site.first_tick.load(Ordering::Relaxed) != 0;
    let mut entered: Vec<&Site> = SITES.get()?.iter().filter(entered_at_all).collect();
    entered.sort_by_key(|site| site.entry);
    let mut out = String::from("address\tname\tload\tfirst_tick\tboot\n");
    for site in entered {
        let load = u8::from(site.in_load.load(Ordering::Relaxed));
        let tick = site.first_tick.load(Ordering::Relaxed);
        let tick = if tick == 0 { "-".to_string() } else { tick.to_string() };
        let boot = u8::from(site.in_boot.load(Ordering::Relaxed));
        let _ = writeln!(out, "{:#010x}\t{}\t{load}\t{tick}\t{boot}", site.entry, site.name);
    }
    Some(out)
}

/// `watched.txt`: the entry of every function that was armed, entered or not.
pub(super) fn watched() -> Option<String> {
    let mut entries: Vec<u32> = SITES.get()?.iter().map(|site| site.entry).collect();
    entries.sort_unstable();
    Some(entries.iter().map(|entry| format!("{entry:#010x}\n")).collect())
}
