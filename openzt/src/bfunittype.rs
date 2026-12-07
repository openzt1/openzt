//! `BFUnitType`: the type/factory class for `BFUnit`, between `BFEntityType` and `ZTUnitType`
//! (vtable `0x0062e4d8`, `0x144` bytes).
//!
//! Vanilla-layout-compatible (style 1): `ZTUnitType`, `ZTAnimalType`, `ZTGuestType` and the `bfentitytype` console
//! printers read these objects by raw offset, so the type objects stay vanilla memory. [`BFUnitTypeHandle`] is a
//! handle on one, [`crate::bfentitytype::BFUnitType`] the field mirror and [`bfunittype_offsets`] the offsets of the
//! fields this class owns. Nothing here owns an allocation.
//!
//! No `BFUnitType` method is detoured yet.

use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::bfentitytype::BFUnitType;
use crate::util::{get_from_memory, save_to_memory};

/// A unit type in vanilla memory, addressed by its raw pointer. All reads and writes are volatile through the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BFUnitTypeHandle(pub u32);

impl BFUnitTypeHandle {
    pub(crate) fn read<T>(self, offset: u32) -> T {
        get_from_memory(self.0 + offset)
    }

    pub(crate) fn write<T>(self, offset: u32, value: T) {
        save_to_memory(self.0 + offset, value);
    }
}

/// Offsets of the [`BFUnitType`] fields from the start of the type.
pub mod bfunittype_offsets {
    use super::*;

    pub const SLOW_RATE: u32 = offset_of!(BFUnitType, slow_rate) as u32;
    pub const MEDIUM_RATE: u32 = offset_of!(BFUnitType, medium_rate) as u32;
    pub const FAST_RATE: u32 = offset_of!(BFUnitType, fast_rate) as u32;
    pub const SLOW_ANIM_SPEED: u32 = offset_of!(BFUnitType, slow_anim_speed) as u32;
    pub const MEDIUM_ANIM_SPEED: u32 = offset_of!(BFUnitType, medium_anim_speed) as u32;
    pub const FAST_ANIM_SPEED: u32 = offset_of!(BFUnitType, fast_anim_speed) as u32;
    pub const MIN_HEIGHT: u32 = offset_of!(BFUnitType, min_height) as u32;
    pub const MAX_HEIGHT: u32 = offset_of!(BFUnitType, max_height) as u32;
    pub const UNKNOWN_11C: u32 = offset_of!(BFUnitType, unknown_11c) as u32;
    pub const UNKNOWN_120: u32 = offset_of!(BFUnitType, unknown_120) as u32;
    pub const UNKNOWN_124: u32 = offset_of!(BFUnitType, unknown_124) as u32;
    pub const PURCHASE_COST: u32 = offset_of!(BFUnitType, purchase_cost) as u32;
    pub const NAME_ID: u32 = offset_of!(BFUnitType, name_id) as u32;
    pub const HELP_ID: u32 = offset_of!(BFUnitType, help_id) as u32;
}

/// The addresses vanilla reads and writes, as the decompiles show them: a change to [`BFUnitType`] that moves a field
/// fails the build here.
const _: () = {
    use bfunittype_offsets::*;
    assert!(SLOW_RATE == 0x100 && MEDIUM_RATE == 0x104 && FAST_RATE == 0x108);
    assert!(SLOW_ANIM_SPEED == 0x10c && MEDIUM_ANIM_SPEED == 0x10e && FAST_ANIM_SPEED == 0x110);
    assert!(MIN_HEIGHT == 0x114 && MAX_HEIGHT == 0x118);
    assert!(UNKNOWN_11C == 0x11c && UNKNOWN_120 == 0x120 && UNKNOWN_124 == 0x124);
    assert!(PURCHASE_COST == 0x12c && NAME_ID == 0x130 && HELP_ID == 0x134);
};

static INITIALISED: AtomicBool = AtomicBool::new(false);

/// Installs this module's detours. Called from both `lib.rs`'s boot cascade and
/// `reimplementation_tests::init()`.
pub fn init() {
    INITIALISED.store(true, Ordering::SeqCst);
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use super::*;

    /// Whether [`init`] has run. With no detours of its own yet, this is what lets the battery see a missing
    /// `reimplementation_tests::init()` wiring.
    pub(crate) fn initialised() -> bool {
        INITIALISED.load(Ordering::SeqCst)
    }

    /// `(name, is_enabled)` per detour.
    pub(crate) fn detour_status() -> Vec<(&'static str, bool)> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_reads_and_writes_the_mirror_fields() {
        let mut ty: BFUnitType = unsafe { std::mem::zeroed() };
        ty.slow_rate = 0x12;
        ty.fast_anim_speed = 100;
        ty.purchase_cost = 12.5;
        ty.unknown_124 = 0.9;
        let handle = BFUnitTypeHandle(&ty as *const BFUnitType as u32);

        assert_eq!(handle.read::<u32>(bfunittype_offsets::SLOW_RATE), 0x12);
        assert_eq!(handle.read::<u16>(bfunittype_offsets::FAST_ANIM_SPEED), 100);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::PURCHASE_COST), 12.5);
        assert_eq!(handle.read::<f32>(bfunittype_offsets::UNKNOWN_124), 0.9);

        handle.write::<u32>(bfunittype_offsets::MAX_HEIGHT, 7);
        handle.write::<f32>(bfunittype_offsets::UNKNOWN_11C, 0.1);
        assert_eq!(ty.max_height, 7);
        assert_eq!(ty.unknown_11c, 0.1);
    }
}
