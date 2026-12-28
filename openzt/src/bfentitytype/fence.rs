use std::ops::Deref;

use field_accessor_as_string::FieldAccessorAsString;
use getset::{Getters, Setters};

use super::base::{EntityType, MsvcVec3};
use super::scenery::ZTSceneryType;
use super::values;
use crate::util::{get_from_memory, get_string_from_memory, ZTBufferString};

// ------------ ZTFenceType, Implementation, and Related Functions ------------ //

#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTFenceType {
    #[deref_field]
    pub ztscenerytype: ZTSceneryType, // bytes: 0x168 - 0x000 = 0x168 = 360 bytes
    pub strength: i32,          // 0x168
    pub life: i32,              // 0x16C
    pub decayed_life: i32,      // 0x170
    pub decayed_delta: i32,     // 0x174
    pub break_sound_atten: i32, // 0x178
    pub open_sound_atten: i32,  // 0x17C
    pub close_sound_atten: i32, // 0x180
    #[skip_field]
    #[field_value(values::c_string)]
    break_sound_name: u32, // 0x184, `char*` written by `getString` (null when the key is absent)
    #[skip_field]
    #[field_value(values::c_string)]
    open_sound_name: u32, // 0x188
    #[skip_field]
    #[field_value(values::c_string)]
    close_sound_name: u32, // 0x18C
    pub is_zoo_wall: bool,      // 0x190, the animation set lists a `zoowall` member
    pub is_plain: bool,         // 0x191, neither a habitat fence nor a zoo wall
    pub is_habitat_fence: bool, // 0x192, lists `HabitatFence` or `TankFence`
    pub is_tank_fence: bool,    // 0x193, lists `TankFence`
    pub see_through: bool,      // 0x194
    pub is_jumpable: bool,      // 0x195
    pub is_climbable: bool,     // 0x196
    pub indestructible: bool,   // 0x197
    pub is_electrified: bool,   // 0x198
    pub no_draw_water: bool,    // 0x199
    pad_19a: [u8; 0x19C - 0x19A],
    #[skip_field]
    open_sound_object: u32, // 0x19C, `SNDSound*` built on first use by `getOpenSound`; deleted by the destructor
    #[skip_field]
    close_sound_object: u32, // 0x1A0, `SNDSound*` built on first use by `getCloseSound`
}

const _: () = {
    assert!(std::mem::offset_of!(ZTFenceType, strength) == 0x168);
    assert!(std::mem::offset_of!(ZTFenceType, close_sound_atten) == 0x180);
    assert!(std::mem::offset_of!(ZTFenceType, break_sound_name) == 0x184);
    assert!(std::mem::offset_of!(ZTFenceType, is_zoo_wall) == 0x190);
    assert!(std::mem::offset_of!(ZTFenceType, no_draw_water) == 0x199);
    assert!(std::mem::offset_of!(ZTFenceType, open_sound_object) == 0x19C);
    assert!(std::mem::size_of::<ZTFenceType>() == 0x1A4);
};

impl ZTFenceType {
    pub fn get_break_sound(&self) -> String {
        sound_name(self.break_sound_name)
    }

    pub fn get_open_sound(&self) -> String {
        sound_name(self.open_sound_name)
    }

    pub fn get_close_sound(&self) -> String {
        sound_name(self.close_sound_name)
    }
}

/// A sound name pointer that `getString` leaves null when the config has no such key.
fn sound_name(pointer: u32) -> String {
    if pointer == 0 {
        String::new()
    } else {
        get_string_from_memory(pointer)
    }
}

impl EntityType for ZTFenceType {
    fn print_config_integers(&self) -> String {
        format!("{}\ncStrength: {}\ncLife: {}\ncDecayedLife: {}\ncDecayedDelta: {}\ncBreakSoundAtten: {}\ncOpenSoundAtten: {}\ncSeeThrough: {}\ncIsJumpable: {}\ncIsClimbable: {}\ncIndestructible: {}\ncIsElectrified: {}\ncNoDrawWater: {}\n", // cBreakSound: {}\ncOpenSound: {}\n",
                self.ztscenerytype.print_config_integers(),
                self.strength,
                self.life,
                self.decayed_life,
                self.decayed_delta,
                self.break_sound_atten,
                self.open_sound_atten,
                self.see_through as u32,
                self.is_jumpable as u32,
                self.is_climbable as u32,
                self.indestructible as u32,
                self.is_electrified as u32,
                self.no_draw_water as u32,
                // self.get_break_sound(),
                // self.get_open_sound(), // TODO: fix this
        )
    }

    fn print_config_floats(&self) -> String {
        self.ztscenerytype.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztscenerytype.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztscenerytype.print_config_details()
    }
}

impl Deref for ZTFenceType {
    type Target = ZTSceneryType;
    fn deref(&self) -> &Self::Target {
        &self.ztscenerytype
    }
}

// ------------ ZTTankWallType, Implementation, and Related Functions ------------ //

#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTTankWallType {
    #[deref_field]
    pub ztfencetype: ZTFenceType, // bytes: 0x1A4
    // The two sound names are `{begin, end, capacity}` buffers; `begin` is a NUL-terminated C string.
    #[skip_field]
    #[field_value(values::char_vector)]
    pub(crate) portal_open_sound: MsvcVec3, // 0x1A4, `cPortalOpenSound`
    #[skip_field]
    #[field_value(values::char_vector)]
    pub(crate) portal_close_sound: MsvcVec3, // 0x1B0, `cPortalCloseSound`
    pub portal_open_sound_atten: i32,  // 0x1BC, `cPortalOpenSoundAtten`
    pub portal_close_sound_atten: i32, // 0x1C0, `cPortalCloseSoundAtten`
}

const _: () = {
    assert!(std::mem::offset_of!(ZTTankWallType, portal_open_sound) == 0x1A4);
    assert!(std::mem::offset_of!(ZTTankWallType, portal_close_sound) == 0x1B0);
    assert!(std::mem::offset_of!(ZTTankWallType, portal_open_sound_atten) == 0x1BC);
    assert!(std::mem::size_of::<ZTTankWallType>() == 0x1C4);
};

impl ZTTankWallType {
    pub fn get_portal_open_sound(&self) -> String {
        get_string_from_memory(self.portal_open_sound.begin)
    }

    pub fn get_portal_close_sound(&self) -> String {
        get_string_from_memory(self.portal_close_sound.begin)
    }

    pub fn print_portal_sounds(&self) -> String {
        format!(
            "\n\n[PortalSounds]\ncPortalOpenSound: {}\ncPortalCloseSound: {}\ncPortalOpenSoundAtten: {}\ncPortalCloseSoundAtten: {}\n\n",
            self.get_portal_open_sound(),
            self.get_portal_close_sound(),
            self.portal_open_sound_atten,
            self.portal_close_sound_atten,
        )
    }
}

impl EntityType for ZTTankWallType {
    fn print_config_integers(&self) -> String {
        self.ztfencetype.print_config_integers()
    }

    fn print_config_floats(&self) -> String {
        self.ztfencetype.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztfencetype.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        format!("{}\n{}\n", self.ztfencetype.print_config_details(), self.print_portal_sounds())
    }
}

impl Deref for ZTTankWallType {
    type Target = ZTFenceType;
    fn deref(&self) -> &Self::Target {
        &self.ztfencetype
    }
}

// ------------ ZTTankFilterType, Implementation, and Related Functions ------------ //

#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTTankFilterType {
    #[deref_field]
    pub ztscenerytype: ZTSceneryType, // bytes: 0x168 - 0x000 = 0x168 = 360 bytes
    pub starting_health: i32,             // 0x168
    pub decayed_health: i32,              // 0x16C
    pub decay_time: i32,                  // 0x170
    pub filter_delay: i32,                // 0x174
    pub filter_upkeep: i32,               // 0x178
    pub filter_clean_amount: i32,         // 0x17C
    pub filter_decayed_clean_amount: i32, // 0x180
    pub healthy_sound: ZTBufferString, // 0x184, `cHealthySound`
    pub decayed_sound: ZTBufferString, // 0x190, `cDecayedSound`
    pub healthy_atten: i32,    // 0x19C
    pub decayed_atten: i32,    // 0x1A0
}

const _: () = {
    assert!(std::mem::offset_of!(ZTTankFilterType, starting_health) == 0x168);
    assert!(std::mem::offset_of!(ZTTankFilterType, filter_decayed_clean_amount) == 0x180);
    assert!(std::mem::offset_of!(ZTTankFilterType, healthy_sound) == 0x184);
    assert!(std::mem::offset_of!(ZTTankFilterType, healthy_atten) == 0x19C);
    assert!(std::mem::size_of::<ZTTankFilterType>() == 0x1A4);
};

impl ZTTankFilterType {
    pub fn get_healthy_sound(&self) -> String {
        let obj_ptr = self as *const ZTTankFilterType as u32;
        get_string_from_memory(get_from_memory::<u32>(obj_ptr + 0x184))
    }

    pub fn get_decayed_sound(&self) -> String {
        let obj_ptr = self as *const ZTTankFilterType as u32;
        get_string_from_memory(get_from_memory::<u32>(obj_ptr + 0x190))
    }
}

impl EntityType for ZTTankFilterType {
    fn print_config_integers(&self) -> String {
        format!("{}\ncStartingHealth: {}\ncDecayedHealth: {}\ncDecayTime: {}\ncFilterDelay: {}\ncFilterUpkeep: {}\ncFilterCleanAmount: {}\ncFilterDecayedCleanAmount: {}\ncHealthyAtten: {}\ncDecayedAtten: {}\ncHealthySound: {}\ncDecayedSound: {}\n",
                self.ztscenerytype.print_config_integers(),
                self.starting_health,
                self.decayed_health,
                self.decay_time,
                self.filter_delay,
                self.filter_upkeep,
                self.filter_clean_amount,
                self.filter_decayed_clean_amount,
                self.healthy_atten,
                self.decayed_atten,
                self.get_healthy_sound(),
                self.get_decayed_sound(), // TODO: fix this
        )
    }

    fn print_config_details(&self) -> String {
        format!(
            "{}\n\n[FilterSounds]\n\ncHealthySound: {}\ncHealthyAtten: {}\ncDecayedSound: {}\ncDecayedAtten: {}\n\n",
            self.ztscenerytype.print_config_details(),
            self.get_healthy_sound(),
            self.healthy_atten,
            self.get_decayed_sound(),
            self.decayed_atten
        )
    }

    fn print_config_floats(&self) -> String {
        self.ztscenerytype.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztscenerytype.print_config_strings()
    }
}

impl Deref for ZTTankFilterType {
    type Target = ZTSceneryType;
    fn deref(&self) -> &Self::Target {
        &self.ztscenerytype
    }
}

// ------------ ZTPathType, Implementation, and Related Functions ------------ //

#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTPathType {
    #[deref_field]
    pub ztscenerytype: ZTSceneryType,
    // bytes: 0x168 - 0x000 = 0x168 = 360 bytes
    pub material: u32, // 0x168, `cMaterial`
    // The `Shapes` map (shape -> animation set) is a `std::map<int, int>`: `ztpath.rs`'s `shape_to_set` walks it.
    #[skip_field]
    #[field_value(values::int_map_head)]
    pub(crate) shape_map_head: u32, // 0x16C, the sentinel node (`PoolAlloc(0x18)`)
    #[skip_field]
    pub(crate) shape_map_len: u32, // 0x170
    #[skip_field]
    pub(crate) constructor_flag: u8, // 0x174, the constructor's third argument
    pad_175: [u8; 3],
}

const _: () = {
    assert!(std::mem::offset_of!(ZTPathType, material) == 0x168);
    assert!(std::mem::offset_of!(ZTPathType, shape_map_head) == 0x16C);
    assert!(std::mem::offset_of!(ZTPathType, constructor_flag) == 0x174);
    assert!(std::mem::size_of::<ZTPathType>() == 0x178);
};

impl EntityType for ZTPathType {
    fn print_config_integers(&self) -> String {
        format!("{}\ncMaterial: {}\n", self.ztscenerytype.print_config_integers(), self.material,)
    }

    fn print_config_floats(&self) -> String {
        self.ztscenerytype.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.ztscenerytype.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.ztscenerytype.print_config_details()
    }
}

impl Deref for ZTPathType {
    type Target = ZTSceneryType;
    fn deref(&self) -> &Self::Target {
        &self.ztscenerytype
    }
}
