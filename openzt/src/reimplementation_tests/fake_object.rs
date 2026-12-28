//! Fake game objects for live tests, sized by their class.
//!
//! Vanilla and ported code assume they own a whole object, so a fake that is too small turns a normal field write into a
//! write into someone else's heap block, and the test still passes. A fake takes its size from its class, so the test
//! cannot pick it:
//!
//! - A class with a full `#[repr(C)]` struct uses that struct as the type parameter. Its size is `size_of`, and a
//!   `const` assertion below ties it to the size vanilla passes to `operator new` (`vanilla_sizes`).
//! - A class with no full struct uses a marker from [`class`], whose size is the named constant in `vanilla_sizes`.
//!
//! Fake an object with `FakeObject`, never with a hand-sized array. Install one into a game global with `GlobalOverride`.

use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

use crate::{
    globals::get_module_base,
    reimplementation_tests::vanilla_sizes as vanilla,
    util::{get_from_memory, save_to_memory},
};

/// A class a test can fake. `SIZE` is a whole number of dwords.
pub(crate) trait FakeClass {
    const SIZE: usize;
}

macro_rules! full_struct_classes {
    ($($ty:ty => $size:path),* $(,)?) => {$(
        impl FakeClass for $ty {
            const SIZE: usize = {
                assert!(std::mem::size_of::<$ty>() == $size, "struct size disagrees with the operator new size in vanilla_sizes");
                std::mem::size_of::<$ty>()
            };
        }
    )*};
}

full_struct_classes! {
    crate::ztgame::mgr::ztgamemgr::ZTGameMgr => vanilla::ZT_GAME_MGR,
    crate::zthabitat::mgr::zthabitatmgr::ZTHabitatMgr => vanilla::ZT_HABITAT_MGR,
    crate::ztshow::mgr::ztshowmgr::ZTShowMgr => vanilla::ZT_SHOW_MGR,
    crate::zthabitat::habitat::ZTHabitat => vanilla::ZT_HABITAT,
    crate::zthabitat::tank_exhibit::ZTTankExhibit => vanilla::ZT_TANK_EXHIBIT,
    crate::ztworld::entity::ZTAnimal => vanilla::ZT_ANIMAL,
    crate::ztworld::mgr::ztworldmgr::ZTWorldMgr => vanilla::ZT_WORLD_MGR,
}

// The assertions above only run for a class some test fakes; force every one.
const _: () = {
    use class::*;
    let _ = [<ZtGameMgr as FakeClass>::SIZE, <ZtHabitatMgr as FakeClass>::SIZE, <ZtShowMgr as FakeClass>::SIZE, <ZtHabitat as FakeClass>::SIZE, <ZtTankExhibit as FakeClass>::SIZE, <ZtAnimal as FakeClass>::SIZE, <ZtWorldMgr as FakeClass>::SIZE];
};

/// Classes that have no full struct, only a size in `vanilla_sizes`.
pub(crate) mod class {
    use super::{vanilla, FakeClass};

    // Classes with a full struct.
    pub(crate) use crate::{
        zthabitat::{habitat::ZTHabitat as ZtHabitat, mgr::zthabitatmgr::ZTHabitatMgr as ZtHabitatMgr, tank_exhibit::ZTTankExhibit as ZtTankExhibit},
        ztgame::mgr::ztgamemgr::ZTGameMgr as ZtGameMgr,
        ztshow::mgr::ztshowmgr::ZTShowMgr as ZtShowMgr,
        ztworld::{entity::ZTAnimal as ZtAnimal, mgr::ztworldmgr::ZTWorldMgr as ZtWorldMgr},
    };

    macro_rules! sized_classes {
        ($($name:ident => $size:path),* $(,)?) => {$(
            pub(crate) struct $name;
            impl FakeClass for $name {
                const SIZE: usize = {
                    assert!($size % 4 == 0);
                    $size
                };
            }
        )*};
    }

    sized_classes! {
        ZtAiMgr => vanilla::ZT_AI_MGR,
        ZtScenarioMgr => vanilla::ZT_SCENARIO_MGR,
        DxSndMgr => vanilla::DX_SND_MGR,
        BfEntity => vanilla::BF_ENTITY,
        ZtScenery => vanilla::ZT_SCENERY,
        ZtFood => vanilla::ZT_FOOD,
        ZtBuilding => vanilla::ZT_BUILDING,
        ZtMaint => vanilla::ZT_MAINT,
        ZtGuide => vanilla::ZT_GUIDE,
        ZtKeeper => vanilla::ZT_KEEPER,
        ZtFence => vanilla::ZT_FENCE,
        // A habitat that may be a tank: the larger of the two.
        AnyHabitat => vanilla::ZT_TANK_EXHIBIT,
        // An entity whose class is not fixed: the largest entity class.
        AnyEntity => vanilla::ZT_TANK_WALL,
        ZtScenarioSimpleGoal => vanilla::ZT_SCENARIO_SIMPLE_GOAL,
        // A goal whose class is not fixed: the largest goal.
        AnyGoal => vanilla::ZT_SCENARIO_SIMPLE_GOAL,
        ZtRubble => vanilla::ZT_RUBBLE,
        BfTile => vanilla::BF_TILE,
        BfUnit => vanilla::BF_UNIT,
        ZtObservableArea => vanilla::ZT_OBSERVABLE_AREA,
        BfCogGoal => vanilla::BF_COG_GOAL,
        // A unit whose class is not fixed: the largest unit class.
        AnyUnit => vanilla::ZT_ANIMAL,
        ZtTankWall => vanilla::ZT_TANK_WALL,
        ZtGuest => vanilla::ZT_GUEST,
        ZtViewingArea => vanilla::ZT_VIEWING_AREA,
        ZtShowInfo => vanilla::ZT_SHOW_INFO,
        ZtShow => vanilla::ZT_SHOW,
        ZtShowScript => vanilla::ZT_SHOW_SCRIPT,
        ZtShowScriptItem => vanilla::ZT_SHOW_SCRIPT_ITEM,
        BfPathTypeInfo => vanilla::BF_PATH_TYPE_INFO,
        Dx8Sound => vanilla::DX8_SOUND,
        SndSound => vanilla::SND_SOUND,
        SoundGroup => vanilla::SOUND_GROUP,
        // An entity type whose class is not fixed: the largest entity type.
        AnyEntityType => vanilla::ZT_ANIMAL_TYPE,
    }
}

/// A zeroed heap object of a class's full size, at an address that stays put. Freed on drop; use [`FakeObject::leak`] for a
/// fake that vanilla may keep a pointer to.
///
/// It derefs to the object's dwords, so `fake[0x10 / 4] = x` writes the field at `+0x10`.
pub(crate) struct FakeObject<C: FakeClass> {
    ptr: *mut u8,
    _class: PhantomData<C>,
}

impl<C: FakeClass> FakeObject<C> {
    const LAYOUT: Layout = match Layout::from_size_align(C::SIZE, 16) {
        Ok(layout) => layout,
        Err(_) => panic!("bad fake object layout"),
    };

    /// Zeroed. The all-zero pattern is acceptable because the object is only ever read and written through offsets, never
    /// as a `C`.
    pub(crate) fn new() -> Self {
        let ptr = unsafe { alloc_zeroed(Self::LAYOUT) };
        assert!(!ptr.is_null(), "fake object allocation failed");
        Self { ptr, _class: PhantomData }
    }

    /// Zeroes the whole object again.
    pub(crate) fn reset(&mut self) {
        unsafe { std::ptr::write_bytes(self.ptr, 0, C::SIZE) };
    }

    pub(crate) const fn size() -> usize {
        C::SIZE
    }

    pub(crate) fn addr(&self) -> u32 {
        self.ptr as u32
    }

    pub(crate) fn ptr(&self) -> *mut u8 {
        self.ptr
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, C::SIZE) }
    }

    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, C::SIZE) }
    }

    /// Reads a `T` at `offset`; the field must lie inside the object.
    pub(crate) fn read<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + std::mem::size_of::<T>() <= C::SIZE, "read past the end of the fake object");
        unsafe { std::ptr::read_unaligned(self.ptr.add(offset) as *const T) }
    }

    /// Writes a `T` at `offset`; the field must lie inside the object.
    pub(crate) fn write<T: Copy>(&mut self, offset: usize, value: T) {
        assert!(offset + std::mem::size_of::<T>() <= C::SIZE, "write past the end of the fake object");
        unsafe { std::ptr::write_unaligned(self.ptr.add(offset) as *mut T, value) };
    }

    /// Gives up ownership and returns the object's dwords, for a test that edits a fake it has already handed to vanilla.
    pub(crate) fn leak_words(self) -> &'static mut [u32] {
        let words = unsafe { std::slice::from_raw_parts_mut(self.ptr as *mut u32, C::SIZE / 4) };
        std::mem::forget(self);
        words
    }

    /// Gives up ownership and returns the object's bytes.
    pub(crate) fn leak_bytes(self) -> &'static mut [u8] {
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.ptr, C::SIZE) };
        std::mem::forget(self);
        bytes
    }

    /// Gives up ownership and returns the address. The object is never freed.
    pub(crate) fn leak(self) -> u32 {
        let addr = self.addr();
        std::mem::forget(self);
        addr
    }
}

impl<C: FakeClass> Deref for FakeObject<C> {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.ptr as *const u32, C::SIZE / 4) }
    }
}

impl<C: FakeClass> DerefMut for FakeObject<C> {
    fn deref_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr as *mut u32, C::SIZE / 4) }
    }
}

/// Two fakes are equal when every byte is, which is how the tests compare a real run's object with a port run's.
impl<C: FakeClass> PartialEq for FakeObject<C> {
    fn eq(&self, other: &Self) -> bool {
        self.bytes() == other.bytes()
    }
}

impl<C: FakeClass> std::fmt::Debug for FakeObject<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<C: FakeClass> Drop for FakeObject<C> {
    fn drop(&mut self) {
        unsafe { dealloc(self.ptr, Self::LAYOUT) };
    }
}

/// Game globals that tests install fakes into, as RVAs of the pointer in `zoo.exe`.
pub(crate) mod global {
    pub(crate) const ZT_WORLD_MGR: u32 = 0x0023_8040;
    pub(crate) const ZT_GAME_MGR: u32 = 0x0023_8048;
    pub(crate) const ZT_HABITAT_MGR: u32 = 0x0023_805c;
    pub(crate) const ZT_AI_MGR: u32 = 0x0023_8098;
    pub(crate) const ZT_SHOW_MGR: u32 = 0x0023_9008;
}

/// Points a game global at a fake and puts the previous pointer back on drop, including when an assertion fails.
///
/// Declare it after the fake it points at, so it is restored before the fake is freed. Drop it in reverse install order
/// when two are installed into the same global.
pub(crate) struct GlobalOverride {
    address: u32,
    previous: u32,
}

impl GlobalOverride {
    /// `rva` is one of [`global`]'s constants.
    pub(crate) fn install<C: FakeClass>(rva: u32, fake: &FakeObject<C>) -> Self {
        Self::install_addr(rva, fake.addr())
    }

    /// For a pointer that is not a `FakeObject`: a real object, or a deliberate non-pointer.
    pub(crate) fn install_addr(rva: u32, value: u32) -> Self {
        let address = get_module_base("zoo.exe") as u32 + rva;
        let previous = get_from_memory::<u32>(address);
        save_to_memory::<u32>(address, value);
        Self { address, previous }
    }

    /// Leaves the global as it is now and restores that value on drop, for a test that sets it later with [`Self::set`].
    pub(crate) fn capture(rva: u32) -> Self {
        let address = get_module_base("zoo.exe") as u32 + rva;
        Self { address, previous: get_from_memory::<u32>(address) }
    }

    pub(crate) fn previous(&self) -> u32 {
        self.previous
    }

    pub(crate) fn set(&self, value: u32) {
        save_to_memory::<u32>(self.address, value);
    }
}

impl Drop for GlobalOverride {
    fn drop(&mut self) {
        save_to_memory::<u32>(self.address, self.previous);
    }
}
