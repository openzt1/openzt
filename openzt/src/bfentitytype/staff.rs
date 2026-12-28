use std::ops::Deref;

use field_accessor_as_string::FieldAccessorAsString;
use getset::{Getters, Setters};

use super::base::{EntityType, MsvcVec3, MsvcVecBool};
use super::units::ZTUnitType;
use super::values;
use crate::globals::get_module_base;
use crate::util::{get_from_memory, ZTBufferString};

// ------------ ZTStaffType, Implementation, and Related Functions ------------ //

/// Vanilla `ZTStaffType` (`0x1f4` bytes, vtable `0x62e630`), the base of the keeper, maintenance, guide and helicopter
/// types. No type of this exact class is allocated; each subclass is built by `ZTStaffType::loadTypeMembers`.
///
/// - `plaque_image_name` (`cPlaqueImageName`) and `general_info_text_name` (`cGeneralInfoTextName`) are `std::string`s
///   built empty by the constructor and assigned by `loadCharacteristics`.
/// - `training_icon_list` is the pointer `BFConfigFile::getStringListPtr` returns for `cTrainingIconName`: it points into
///   the config file's own storage and is never freed by the type. `0` when the key is absent.
/// - `training_tooltip_ids` (`cTrainingTooltip`) is a pool-owned `vector<u32>`.
/// - `dirty_flags` is a word the constructor zeroes (its low half only; the upper half is padding). `changeCharacteristic`
///   ORs bit 0, 1 or 2 into it to say which staff-info panel row to redraw.
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTStaffType {
    #[deref_field]
    pub ztunit_type: ZTUnitType, // bytes: 0x1B4 - 0x100 = 0xB4 = 180 bytes
    pub work_check: i32,                          // 0x1B4
    pub chase_check: i32,                         // 0x1B8
    pub monthly_cost: f32,                        // 0x1BC
    pub plaque_image_name: ZTBufferString,        // 0x1C0
    pub general_info_text_name: ZTBufferString,   // 0x1CC
    #[skip_field]
    #[field_value(values::string_list_pointer)]
    pub training_icon_list: u32,                  // 0x1D8
    #[field_value(values::ints)]
    pub(crate) training_tooltip_ids: MsvcVec3,    // 0x1DC
    pub duties_text_id: i32,                      // 0x1E8
    pub weapon_range: i32,                        // 0x1EC
    pub dirty_flags: u16,                         // 0x1F0
    pad_1f2: [u8; 0x1F4 - 0x1F2],                 // ----------------------- padding: 2 bytes
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

// `ZTStaffType`'s constructor's last store is the `u16` at `+0x1f0`; every subclass adds its own fields from `+0x1f4`.
const _: () = assert!(std::mem::size_of::<ZTStaffType>() == 0x1f4);

macro_rules! assert_staff_type_offsets {
    ($($field:ident = $offset:expr),* $(,)?) => {
        $(const _: () = assert!(std::mem::offset_of!(ZTStaffType, $field) == $offset);)*
    };
}

assert_staff_type_offsets! {
    work_check = 0x1b4,
    chase_check = 0x1b8,
    monthly_cost = 0x1bc,
    plaque_image_name = 0x1c0,
    general_info_text_name = 0x1cc,
    training_icon_list = 0x1d8,
    training_tooltip_ids = 0x1dc,
    duties_text_id = 0x1e8,
    weapon_range = 0x1ec,
    dirty_flags = 0x1f0,
}

impl EntityType for ZTStaffType {
    fn print_config_integers(&self) -> String {
        format!(
            "{}\ncWorkCheck: {}\ncChaseCheck: {}\ncDutiesTextID: {}\ncWeaponRange: {}\n",
            self.ztunit_type.print_config_integers(),
            self.work_check,
            self.chase_check,
            self.duties_text_id,
            self.weapon_range,
        )
    }

    fn print_config_floats(&self) -> String {
        format!("{}\ncMonthlyCost: {}\n", self.ztunit_type.print_config_floats(), self.monthly_cost)
    }

    fn print_config_strings(&self) -> String {
        self.ztunit_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztunit_type.print_config_details()
    }
}

impl Deref for ZTStaffType {
    type Target = ZTUnitType;

    fn deref(&self) -> &Self::Target {
        &self.ztunit_type
    }
}

// ------------ ZTMaintType, Implementation, and Related Functions ------------ //

/// Vanilla `ZTMaintType` (`0x214` bytes, vtable `0x62e704`). `task_availability` is a `vector<bool>` of four bits the
/// constructor fills through `initTaskAvailability`; its word buffer is pool-owned.
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTMaintType {
    #[deref_field]
    pub ztstaff_type: ZTStaffType, // bytes: 0x1F4 - 0x1B4 = 0x40 = 64 bytes
    pub clean_trash_radius: i32,                // 0x1F4
    pub fix_fence_modifier: i32,                // 0x1F8
    pub clear_invalid_list_interval: i32,       // 0x1FC
    #[skip_field]
    #[field_value(values::bools)]
    #[field_set(values::set_bools)]
    pub(crate) task_availability: MsvcVecBool,  // 0x200
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

// `ZTStaffType::loadTypeMembers` allocates `operator_new(0x214)` for a maintenance type.
const _: () = assert!(std::mem::size_of::<ZTMaintType>() == 0x214);
const _: () = assert!(std::mem::offset_of!(ZTMaintType, clean_trash_radius) == 0x1f4);
const _: () = assert!(std::mem::offset_of!(ZTMaintType, clear_invalid_list_interval) == 0x1fc);
const _: () = assert!(std::mem::offset_of!(ZTMaintType, task_availability) == 0x200);

impl EntityType for ZTMaintType {
    fn print_config_integers(&self) -> String {
        format!(
            "{}\ncCleanTrashRadius: {}\ncFixFenceModifier: {}\ncClearInvalidListInterval: {}\n",
            self.ztstaff_type.print_config_integers(),
            self.clean_trash_radius,
            self.fix_fence_modifier,
            self.clear_invalid_list_interval,
        )
    }

    fn print_config_floats(&self) -> String {
        self.ztstaff_type.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztstaff_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztstaff_type.print_config_details()
    }
}

impl Deref for ZTMaintType {
    type Target = ZTStaffType;

    fn deref(&self) -> &Self::Target {
        &self.ztstaff_type
    }
}

// ------------ ZTHelicopterType, Implementation, and Related Functions ------------ //

// TODO: DRT staff are not selectable in-game, so this struct needs a bit more testing to ensure it works as expected.
// For now, assumptions are that the offets are correct and the struct is implemented correctly.

/// Vanilla `ZTHelicopterType` (`0x1fc` bytes, vtable `0x62e980`). `loop_sound_name` is the `char *` `getString` returns
/// for `cLoopSoundName`: it points into the config file's storage and is never freed by the type.
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTHelicopterType {
    #[deref_field]
    pub ztstaff_type: ZTStaffType, // bytes: 0x1F4 - 0x1B4 = 0x40 = 64 bytes
    #[skip_field]
    #[field_value(values::c_string)]
    pub loop_sound_name: u32,   // 0x1F4
    pub loop_sound_atten: i32,  // 0x1F8
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

// `ZTStaffType::loadTypeMembers` allocates `operator_new(0x1fc)` for a helicopter type.
const _: () = assert!(std::mem::size_of::<ZTHelicopterType>() == 0x1fc);
const _: () = assert!(std::mem::offset_of!(ZTHelicopterType, loop_sound_name) == 0x1f4);
const _: () = assert!(std::mem::offset_of!(ZTHelicopterType, loop_sound_atten) == 0x1f8);

impl EntityType for ZTHelicopterType {
    fn print_config_integers(&self) -> String {
        format!("{}\ncLoopSoundAtten: {}\n", self.ztstaff_type.print_config_integers(), self.loop_sound_atten,)
    }

    fn print_config_floats(&self) -> String {
        self.ztstaff_type.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztstaff_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztstaff_type.print_config_details()
    }
}

impl Deref for ZTHelicopterType {
    type Target = ZTStaffType;

    fn deref(&self) -> &Self::Target {
        &self.ztstaff_type
    }
}

// ------------ ZTGuideType, Implementation, and Related Functions ------------ //

/// Vanilla `ZTGuideType` (`0x20c` bytes, vtable `0x62e8ac`).
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTGuideType {
    #[deref_field]
    pub ztstaff_type: ZTStaffType, // bytes: 0x1F4 - 0x1B4 = 0x40 = 64 bytes
    pub inform_guest_time: i32, // 0x1F4
    pub tour_guide_bonus: i32,  // 0x1F8
    pub crowd_check: i32,       // 0x1FC
    pub crowd_radius: i32,      // 0x200
    pub follow_chance: i32,     // 0x204
    pub max_group_size: i32,    // 0x208
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

// `ZTStaffType::loadTypeMembers` allocates `operator_new(0x20c)` for a guide type.
const _: () = assert!(std::mem::size_of::<ZTGuideType>() == 0x20c);
const _: () = assert!(std::mem::offset_of!(ZTGuideType, inform_guest_time) == 0x1f4);
const _: () = assert!(std::mem::offset_of!(ZTGuideType, max_group_size) == 0x208);

impl EntityType for ZTGuideType {
    fn print_config_integers(&self) -> String {
        format!(
            "{}\ncInformGuestTime: {}\ncTourGuideBonus: {}\ncCrowdCheck: {}\ncCrowdRadius: {}\ncFollowChance: {}\ncMaxGroupSize: {}\n",
            self.ztstaff_type.print_config_integers(),
            self.inform_guest_time,
            self.tour_guide_bonus,
            self.crowd_check,
            self.crowd_radius,
            self.follow_chance,
            self.max_group_size,
        )
    }

    fn print_config_floats(&self) -> String {
        self.ztstaff_type.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztstaff_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztstaff_type.print_config_details()
    }
}

impl Deref for ZTGuideType {
    type Target = ZTStaffType;

    fn deref(&self) -> &Self::Target {
        &self.ztstaff_type
    }
}

// ------------ ZTKeeperType, Implementation, and Related Functions ------------ //

/// Vanilla `ZTKeeperType` (`0x218` bytes, vtable `0x62e7d8`). `dirt` is the pool-owned `vector<i32>` of `cDirt` entity-type
/// ids this keeper type cleans up after. `cSicklyAnimalPct` is not a field: it is the process global
/// `GLOBAL_KEEPER_SICKLY_ANIMAL_PCT`, shared by every keeper type (see [`ZTKeeperType::get_sickly_animal_pct`]).
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTKeeperType {
    #[deref_field]
    pub ztstaff_type: ZTStaffType, // bytes: 0x1F4 - 0x1B4 = 0x40 = 64 bytes
    pub food_units_second: i32,    // 0x1F4
    pub clean_time: i32,           // 0x1F8
    pub heal_units_second: i32,    // 0x1FC
    pub food_per_tile: i32,        // 0x200
    pub clean_tank_pct: i32,       // 0x204
    pub clean_tank_threshold: i32, // 0x208
    #[field_value(values::ints)]
    #[field_set(values::set_ints)]
    pub(crate) dirt: MsvcVec3,     // 0x20C
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

// `ZTStaffType::loadTypeMembers` allocates `operator_new(0x218)` for each of the three names that build a keeper type.
const _: () = assert!(std::mem::size_of::<ZTKeeperType>() == 0x218);
const _: () = assert!(std::mem::offset_of!(ZTKeeperType, food_units_second) == 0x1f4);
const _: () = assert!(std::mem::offset_of!(ZTKeeperType, clean_tank_threshold) == 0x208);
const _: () = assert!(std::mem::offset_of!(ZTKeeperType, dirt) == 0x20c);

impl ZTKeeperType {
    /// `GLOBAL_KEEPER_SICKLY_ANIMAL_PCT`: the process-wide percentage of max health below which an animal counts as sickly.
    pub fn get_sickly_animal_pct(&self) -> i32 {
        get_from_memory::<i32>(get_module_base("zoo.exe") as u32 + crate::ztunittypes::SICKLY_ANIMAL_PCT_RVA)
    }
}

impl EntityType for ZTKeeperType {
    fn print_config_integers(&self) -> String {
        format!(
            "{}\ncFoodUnitsSecond: {}\ncCleanTime: {}\ncHealUnitsSecond: {}\ncFoodPerTile: {}\ncSicklyAnimalPct: {}\ncCleanTankPct: {}\ncCleanTankThreshold: {}\n",
            self.ztstaff_type.print_config_integers(),
            self.food_units_second,
            self.clean_time,
            self.heal_units_second,
            self.food_per_tile,
            self.get_sickly_animal_pct(),
            self.clean_tank_pct,
            self.clean_tank_threshold,
        )
    }

    fn print_config_floats(&self) -> String {
        self.ztstaff_type.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztstaff_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztstaff_type.print_config_details()
    }
}

impl Deref for ZTKeeperType {
    type Target = ZTStaffType;

    fn deref(&self) -> &Self::Target {
        &self.ztstaff_type
    }
}
