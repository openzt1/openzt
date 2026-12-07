//! `ZTUnitType`: the entity-type class between `BFUnitType` and `ZTAnimalType`/`ZTGuestType`/`ZTStaffType` (vtable
//! `0x62e404`, `0x1b4` bytes). The type objects stay vanilla memory (every `ZTUnit` reads its type through
//! `entity_type`); [`crate::bfentitytype::ZTUnitType`] is the field mirror. Nothing is detoured yet.
//!
//! The constructor, destructor and `loadData` own pool-allocated vectors, strings and a trick-list sentinel, so a
//! standalone fixture (see [`live_support`]) runs vanilla's constructor and vanilla's destructor over Rust-owned
//! memory and never links Rust-allocated nodes into the type.

#[cfg(feature = "reimplementation-tests")]
pub(crate) mod live_support {
    use openzt_detour::generated::{
        ztanimaltype::{CONSTRUCTOR as ANIMAL_CONSTRUCTOR, DESTRUCTOR_0 as ANIMAL_DESTRUCTOR},
        ztguesttype::{CONSTRUCTOR as GUEST_CONSTRUCTOR, DESTRUCTOR_0 as GUEST_DESTRUCTOR},
        ztstafftype::{CONSTRUCTOR as STAFF_CONSTRUCTOR, DESTRUCTOR_0 as STAFF_DESTRUCTOR},
        ztunittype::{CONSTRUCTOR as UNIT_CONSTRUCTOR, DESTRUCTOR_0 as UNIT_DESTRUCTOR},
    };

    use crate::globals::get_module_base;
    use crate::vanilla_string::VanillaString;

    /// Words filled with this value follow the type's extent; a constructor or destructor that writes past it clobbers them.
    pub(crate) const GUARD_WORD: u32 = 0xc0de_c0de;
    const GUARD_WORDS: usize = 16;

    /// Which constructor a standalone type is built by.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum UnitTypeKind {
        Unit,
        Animal,
        Guest,
        Staff,
    }

    impl UnitTypeKind {
        pub(crate) const ALL: [UnitTypeKind; 4] = [UnitTypeKind::Unit, UnitTypeKind::Animal, UnitTypeKind::Guest, UnitTypeKind::Staff];

        /// Vtable RVA the kind's constructor installs.
        pub(crate) fn vtable_rva(self) -> u32 {
            match self {
                UnitTypeKind::Unit => 0x0022_e404,
                UnitTypeKind::Animal => 0x0023_0268,
                UnitTypeKind::Guest => 0x0022_e330,
                UnitTypeKind::Staff => 0x0022_e630,
            }
        }

        /// Bytes the constructor can write: the end of its last store, rounded up to a word. `ZTAnimalType` is allocated
        /// with `operator_new(0x49c)`; `ZTGuestType`'s last store is `+0x2e4`, `ZTStaffType`'s a `u16` at `+0x1f0`.
        pub(crate) fn extent(self) -> u32 {
            match self {
                UnitTypeKind::Unit => 0x1b4,
                UnitTypeKind::Animal => 0x49c,
                UnitTypeKind::Guest => 0x2e8,
                UnitTypeKind::Staff => 0x1f4,
            }
        }

        pub(crate) fn vtable(self) -> u32 {
            get_module_base("zoo.exe") as u32 + self.vtable_rva()
        }
    }

    /// A type built by its real constructor over Rust-owned memory of [`UnitTypeKind::extent`] bytes followed by guard words.
    pub(crate) struct StandaloneUnitType {
        kind: UnitTypeKind,
        words: Box<[u32]>,
    }

    impl StandaloneUnitType {
        pub(crate) fn kind(&self) -> UnitTypeKind {
            self.kind
        }

        pub(crate) fn address(&self) -> u32 {
            self.words.as_ptr() as u32
        }

        /// Whether every guard word past the extent still holds [`GUARD_WORD`].
        pub(crate) fn guard_intact(&self) -> bool {
            self.words[self.kind.extent() as usize / 4..].iter().all(|&word| word == GUARD_WORD)
        }
    }

    /// Builds a type of `kind` with vanilla's constructor, every word of its extent first set to `fill`.
    pub(crate) fn build_standalone_unit_type(kind: UnitTypeKind, fill: u32, type_name: &str, subtype: &str) -> StandaloneUnitType {
        let extent_words = kind.extent() as usize / 4;
        let mut words = vec![fill; extent_words + GUARD_WORDS];
        words[extent_words..].fill(GUARD_WORD);
        let fixture = StandaloneUnitType { kind, words: words.into_boxed_slice() };

        let this = fixture.address() as *const u32;
        let (type_string, subtype_string) = (VanillaString::new(type_name), VanillaString::new(subtype));
        let path = [0u8];
        let (type_ptr, subtype_ptr) = (type_string.as_ptr(), subtype_string.as_ptr() as *const i32);
        let returned = unsafe {
            match kind {
                UnitTypeKind::Unit => UNIT_CONSTRUCTOR.original()(this, type_ptr, subtype_ptr, path.as_ptr()),
                UnitTypeKind::Animal => ANIMAL_CONSTRUCTOR.original()(this, type_ptr, subtype_ptr, path.as_ptr()),
                UnitTypeKind::Guest => GUEST_CONSTRUCTOR.original()(this, type_ptr, subtype_ptr, path.as_ptr()),
                UnitTypeKind::Staff => STAFF_CONSTRUCTOR.original()(this, type_ptr, subtype_ptr, path.as_ptr()),
            }
        };
        debug_assert_eq!(returned, this);
        fixture
    }

    /// Runs the kind's own vanilla destructor, which returns every pool buffer the constructor and any vanilla loader
    /// took, then frees the Rust-owned memory. Only types whose pool-owned parts were all allocated by vanilla qualify.
    /// Returns whether the guard words survived the destructor.
    pub(crate) fn destroy_standalone_unit_type(fixture: StandaloneUnitType) -> bool {
        let this = fixture.address() as *const u32;
        unsafe {
            match fixture.kind {
                UnitTypeKind::Unit => UNIT_DESTRUCTOR.original()(this),
                UnitTypeKind::Animal => ANIMAL_DESTRUCTOR.original()(this),
                UnitTypeKind::Guest => GUEST_DESTRUCTOR.original()(this),
                UnitTypeKind::Staff => STAFF_DESTRUCTOR.original()(this),
            };
        }
        fixture.guard_intact()
    }
}
