//! The game's `rand` (`0x0040f103`): `seed = seed * 0x343fd + 0x269ec3` over the dword at `0x638060`, answering bits
//! 16..30 of the new seed. Vanilla also inlines the same step into many of its functions: [`next`] is that step, for
//! ports of those inlined draws, and [`rand`] is the function itself.

use openzt_detour::generated::msvc_std::RAND;
use openzt_detour_macro::detour_mod;
use tracing::error;

use crate::{
    globals::get_module_base,
    util::{get_from_memory, save_to_memory},
};

/// The seed (`DAT_00638060`) as an RVA from the `zoo.exe` base.
const SEED_RVA: u32 = 0x0023_8060;

/// The seed after one step.
pub const fn advance(seed: u32) -> u32 {
    seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3)
}

/// Advances vanilla's seed one step and returns the draw (`0..=0x7fff`).
pub(crate) fn next() -> u32 {
    let address = get_module_base("zoo.exe") as u32 + SEED_RVA;
    let seed = advance(get_from_memory(address));
    save_to_memory(address, seed);
    (seed >> 16) & 0x7fff
}

/// `rand` (`0x0040f103`). Live tests can script its answers through `live_support`.
pub(crate) fn rand() -> u32 {
    #[cfg(feature = "reimplementation-tests")]
    if let Some(value) = live_support::scripted() {
        return value;
    }
    next()
}

#[detour_mod]
mod detours {
    use super::*;

    #[detour(RAND)]
    unsafe extern "stdcall" fn rand_detour() -> u32 {
        rand()
    }
}

pub fn init() {
    if let Err(e) = unsafe { detours::init_detours() } {
        error!("Failed to initialise rand detour: {e:?}");
    }
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    };

    static INTERCEPT: AtomicBool = AtomicBool::new(false);
    static VALUES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static POSITION: AtomicUsize = AtomicUsize::new(0);

    pub(super) fn scripted() -> Option<u32> {
        if !INTERCEPT.load(Ordering::SeqCst) {
            return None;
        }
        let values = VALUES.lock().unwrap();
        let position = POSITION.fetch_add(1, Ordering::SeqCst);
        Some(values[position % values.len()])
    }

    /// Sets the answers `rand` gives, in a cycle, while the script is on. The seed is left alone by scripted calls.
    pub(crate) fn script_rand(values: &[u32]) {
        *VALUES.lock().unwrap() = values.to_vec();
        POSITION.store(0, Ordering::SeqCst);
    }

    /// Turns the script on or off.
    pub(crate) fn set_rand_intercept(on: bool) {
        INTERCEPT.store(on, Ordering::SeqCst);
    }

    /// How many scripted answers have been served since the last [`script_rand`].
    pub(crate) fn rand_calls() -> usize {
        POSITION.load(Ordering::SeqCst)
    }

    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        super::detours::status()
    }
}

#[cfg(test)]
mod tests {
    use super::advance;

    #[test]
    fn advance_known_sequence() {
        assert_eq!(advance(0), 0x269ec3);
        assert_eq!(advance(1), 0x343fd + 0x269ec3);
    }

    #[test]
    fn advance_wraps_at_u32_max() {
        // u32::MAX * 0x343fd == -0x343fd (mod 2^32).
        assert_eq!(advance(u32::MAX), 0x269ec3u32.wrapping_sub(0x343fd));
    }
}
