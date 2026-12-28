use std::ops::Deref;

use field_accessor_as_string::FieldAccessorAsString;
use getset::{Getters, Setters};

use super::base::EntityType;
use super::items::BFOverlayType;
use crate::util::ZTBufferString;

// ------------ ZTAmbientType, Implementation, and Related Functions ------------ //

#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct ZTAmbientType {
    #[deref_field]
    pub bfoverlay_type: BFOverlayType, // bytes: 0x100 - 0x0 = 0x100 = 256 bytes
    #[read_only]
    pub name_id: i32,   // 0x100
    pub help_id: i32,   // 0x104
    pub speed: i32,     // 0x108
    pub frequency: i32, // 0x10C
    pub sound_loop: bool, // 0x110
    pad_111: [u8; 3],     // 0x111
    /// `0x114`, the config path `ZTAmbient::initStatusVars` hands to `Ambients::Ambients`. The constructor builds it
    /// as `""` and nothing in the class, or in the macOS build, ever stores a value: `loadCharacteristics_noargs`
    /// reads `cSoundName` into a stack buffer and drops it.
    pub sound_name: ZTBufferString,
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::offset_of!(ZTAmbientType, name_id) == 0x100);
    assert!(std::mem::offset_of!(ZTAmbientType, speed) == 0x108);
    assert!(std::mem::offset_of!(ZTAmbientType, sound_loop) == 0x110);
    assert!(std::mem::offset_of!(ZTAmbientType, sound_name) == 0x114);
    assert!(std::mem::size_of::<ZTAmbientType>() == 0x120);
};

impl EntityType for ZTAmbientType {
    fn print_config_integers(&self) -> String {
        format!(
            "{}\ncNameID: {}\ncHelpID: {}\ncSpeed: {}\ncFrequency: {}\ncSoundLoop: {}\n",
            self.bfoverlay_type.print_config_integers(),
            self.name_id,
            self.help_id,
            self.speed,
            self.frequency,
            self.sound_loop as i32,
        )
    }

    fn print_config_floats(&self) -> String {
        self.bfoverlay_type.print_config_floats()
    }

    fn print_config_strings(&self) -> String {
        self.bfoverlay_type.print_config_strings()
    }

    fn print_config_details(&self) -> String {
        self.bfoverlay_type.print_config_details()
    }
}

impl Deref for ZTAmbientType {
    type Target = BFOverlayType;

    fn deref(&self) -> &Self::Target {
        &self.bfoverlay_type
    }
}
