use super::memory;
use crate::error::{Error, Result};
use crate::{alloc, arch, util};
use std::cell::UnsafeCell;
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Code ranges (`start`, `end`) the caller has already made writable, so toggling a detour inside one skips the
/// per-toggle protection change (a `VirtualQuery` and two `VirtualProtect` calls, which dominate a toggle).
const MAX_WRITABLE_RANGES: usize = 8;
static WRITABLE_RANGES: [[AtomicUsize; 2]; MAX_WRITABLE_RANGES] = [const { [AtomicUsize::new(0), AtomicUsize::new(0)] }; MAX_WRITABLE_RANGES];

/// Makes `[start, start + len)` readable, writable and executable for the rest of the process, and records it so
/// that [`Detour::enable`]/[`Detour::disable`] inside it no longer change page protection. Meant for test builds
/// that toggle thousands of detours; code pages stay writable afterwards. Returns whether the range was recorded.
pub unsafe fn make_range_writable(start: *const (), len: usize) -> Result<bool> {
  region::protect(start as *const u8, len, region::Protection::READ_WRITE_EXECUTE)?;
  for range in WRITABLE_RANGES.iter() {
    if range[1].load(Ordering::Acquire) == 0 {
      range[0].store(start as usize, Ordering::Relaxed);
      range[1].store(start as usize + len, Ordering::Release);
      return Ok(true);
    }
  }
  Ok(false)
}

fn is_prewritable(area: &[u8]) -> bool {
  let (begin, end) = (area.as_ptr() as usize, area.as_ptr() as usize + area.len());
  WRITABLE_RANGES.iter().any(|range| {
    let range_end = range[1].load(Ordering::Acquire);
    range_end != 0 && range[0].load(Ordering::Relaxed) <= begin && end <= range_end
  })
}

/// An architecture-independent implementation of a base detour.
///
/// This class is never instantiated by itself, it merely exposes an API
/// available through it's descendants.
pub struct Detour {
  #[allow(dead_code)]
  relay: Option<alloc::ExecutableMemory>,
  trampoline: alloc::ExecutableMemory,
  patcher: UnsafeCell<arch::Patcher>,
  enabled: AtomicBool,
}

impl Detour {
  pub unsafe fn new(target: *const (), detour: *const ()) -> Result<Self> {
    if target == detour {
      Err(Error::SameAddress)?;
    }

    // Lock this so OS operations are not performed in parallell
    let mut pool = memory::POOL.lock().unwrap();

    if !util::is_executable_address(target)? || !util::is_executable_address(detour)? {
      Err(Error::NotExecutable)?;
    }

    // Create a trampoline generator for the target function
    let margin = arch::meta::prolog_margin(target);
    let trampoline = arch::Trampoline::new(target, margin)?;

    // A relay is used in case a normal branch cannot reach the destination
    let relay = if let Some(emitter) = arch::meta::relay_builder(target, detour)? {
      Some(memory::allocate_pic(&mut pool, &emitter, target)?)
    } else {
      None
    };

    // If a relay is supplied, use it instead of the detour address
    let detour = relay
      .as_ref()
      .map(|code| code.as_ptr() as *const ())
      .unwrap_or(detour);

    Ok(Detour {
      patcher: UnsafeCell::new(arch::Patcher::new(
        target,
        detour,
        trampoline.prolog_size(),
      )?),
      trampoline: memory::allocate_pic(&mut pool, trampoline.emitter(), target)?,
      enabled: AtomicBool::default(),
      relay,
    })
  }

  /// Enables the detour.
  pub unsafe fn enable(&self) -> Result<()> {
    self.toggle(true)
  }

  /// Disables the detour.
  pub unsafe fn disable(&self) -> Result<()> {
    self.toggle(false)
  }

  /// Returns whether the detour is enabled or not.
  pub fn is_enabled(&self) -> bool {
    self.enabled.load(Ordering::SeqCst)
  }

  /// Returns a reference to the generated trampoline.
  pub fn trampoline(&self) -> &() {
    unsafe {
      (self.trampoline.as_ptr() as *const ())
        .as_ref()
        .expect("trampoline should not be null")
    }
  }

  /// Enables or disables the detour.
  unsafe fn toggle(&self, enabled: bool) -> Result<()> {
    let _guard = memory::POOL.lock().unwrap();

    if self.enabled.load(Ordering::SeqCst) == enabled {
      return Ok(());
    }

    // Runtime code is by default only read-execute
    let _handle = {
      let area = (*self.patcher.get()).area();
      if is_prewritable(area) {
        None
      } else {
        Some(region::protect_with_handle(
          area.as_ptr(),
          area.len(),
          region::Protection::READ_WRITE_EXECUTE,
        )?)
      }
    };

    // Copy either the detour or the original bytes of the function
    (*self.patcher.get()).toggle(enabled);
    self.enabled.store(enabled, Ordering::SeqCst);
    Ok(())
  }
}

impl Drop for Detour {
  /// Disables the detour, if enabled.
  fn drop(&mut self) {
    // `debug_assert!` does not evaluate its argument in release, so the call stays outside it.
    let result = unsafe { self.disable() };
    debug_assert!(result.is_ok());
  }
}

impl fmt::Debug for Detour {
  /// Output whether the detour is enabled or not.
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    write!(
      f,
      "Detour {{ enabled: {}, trampoline: {:?} }}",
      self.is_enabled(),
      self.trampoline()
    )
  }
}

unsafe impl Send for Detour {}
unsafe impl Sync for Detour {}
