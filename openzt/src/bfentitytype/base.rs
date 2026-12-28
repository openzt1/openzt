use field_accessor_as_string::FieldAccessorAsString;
use field_accessor_as_string_trait::FieldAccessorAsStringTrait;
use getset::{Getters, Setters};

use super::values;
use crate::bfconfigfile::BFConfigFile;
use crate::util::{get_from_memory, get_string_from_memory, ZTBufferString};

pub trait EntityType: FieldAccessorAsStringTrait {
    // allows setting the configuration of the entity type
    fn set_config(&self, config: &str, value: &str) -> mlua::Result<String> {
        if !self.is_field(config) {
            return Err(mlua::Error::runtime(format!("Invalid field name: {}", config)));
        }
        match self.set_field(config, value) {
            Ok(_) => Ok(format!("Set {} to {}", config, value)),
            Err(err) => Err(mlua::Error::runtime(format!("Failed to set {}: {}", config, err))),
        }
    }
    fn print_config_integers(&self) -> String;
    fn print_config_floats(&self) -> String;
    fn print_config_strings(&self) -> String;
    fn print_config_details(&self) -> String;
    fn print_config(&self) -> String {
        format!(
            "[Details]\n{}\n[Configurations/Integers]\n{}\n[Configurations/Floats]\n{}\n[Configurations/Strings]\n{}",
            self.print_config_details(),
            self.print_config_integers(),
            self.print_config_floats(),
            self.print_config_strings(),
        )
    }
}

/// MSVC `vector<T>` header: `begin`, `end`, `cap_end` pointers (as address words).
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub(crate) struct MsvcVec3 {
    pub begin: u32,
    pub end: u32,
    pub cap_end: u32,
}

/// Vanilla `vector<bool>` header (20 bytes): the first bit as a word pointer and a bit offset, the one past the last bit
/// as a word pointer and a bit offset, then the end of the word buffer. The size in bits is
/// `((finish_word - start_word) / 4) * 32 - start_bit + finish_bit`.
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub(crate) struct MsvcVecBool {
    pub start_word: u32,
    pub start_bit: u32,
    pub finish_word: u32,
    pub finish_bit: u32,
    pub end_of_storage: u32,
}

/// MSVC `map` header: head node, element count, and the comparator word (one byte plus padding).
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub(crate) struct MsvcTree {
    pub head: u32,
    pub size: u32,
    pub compare: u8,
    pub _pad: [u8; 3],
}

/// Vanilla `BFEntityType` base (0x100 bytes, vtable `0x62e28c`).
///
/// - `elements` is a `vector` of 0x14-byte `{u32, u32, string@+8}` records that the constructor zeroes and
///   `loadData` clears. Live animal types hold 7 records `{0x51, 0x64, "bHappy"}`, and guest, keeper and maintenance
///   types 1 record `{-100, 0x64, "bZooRoutine"}` (a behaviour name with two numbers), so a derived loader fills it;
///   which one, and what the two numbers mean, is not identified.
/// - `replace_color_count` is the number of `replace` entries; `replace_color_starts` and `replace_color_aux`
///   are `vector<int>`s sized by `loadColorRepInfo`.
/// - `is_tall` selects which of `walkable`/`walkable_by_tall` `ZTSceneryType::isWalkableBy` returns.
/// - `user_data` points at a 0x14-byte block `{usedThoughts vector*, name, longHelp, theString,
///   generalInfoFileName}` (all `char*`), allocated by `loadUserData` and freed by `unloadData`.
/// - `user_type_id` caches the id `ZTSceneryType::loadCharacteristics` takes from the user-type counter.
/// - `type_config_file` is the type's own `.cfg`; `second_config_file` is only constructed and released by
///   the constructor/destructor.
/// - `anim_table`/`sound_table` are `map`s keyed by `const char*` (compared byte-wise, key pointers are not
///   owned). Nodes are 0x18 bytes `{color, parent, left, right, key@0x10, value@0x14}`. Anim values are
///   interned path `char*`s from `BFAnimCache`; sound values are owned `SNDSound*`s (vtable `0x630bc0`).
///   `anim_section`/`sound_section` name the config sections those tables are read from.
/// - `idle_anim` is an interned animation pointer written by `BFUnitType::setIdleAnimation`.
#[derive(Debug, Getters, Setters, FieldAccessorAsString)]
#[repr(C)]
pub struct BFEntityType {
    #[skip_field]
    pub(crate) vtable: u32,                   // 0x000
    #[field_value(values::records)]
    pub(crate) elements: MsvcVec3,            // 0x004
    pub default_subtype: ZTBufferString,      // 0x010
    #[field_value(values::strings)]
    pub(crate) icon_names: MsvcVec3,          // 0x01C
    #[field_value(values::int_lists)]
    pub(crate) replace_color_palettes: MsvcVec3, // 0x028
    #[skip_field]
    #[field_value(field_accessor_as_string_trait::ToFieldValue::to_field_value)]
    pub replace_color_count: u32,             // 0x034
    #[field_value(values::ints)]
    pub(crate) replace_color_starts: MsvcVec3, // 0x038
    #[field_value(values::ints)]
    pub(crate) replace_color_aux: MsvcVec3,   // 0x044
    pub icon_zoom: u32,                       // 0x050
    pub expansion_id: u8,                     // 0x054
    pub movable: bool,                        // 0x055
    pub walkable: bool,                       // 0x056
    pub walkable_by_tall: bool,               // 0x057
    pub is_tall: u8,                          // 0x058
    pub rubbleable: bool,                     // 0x059
    pub is_color_replaced: bool,              // 0x05A, written by the guest, staff and building loaders
    pub use_numbers_in_name: bool,            // 0x05B
    pub uses_real_shadows: bool,              // 0x05C
    pub has_shadow_images: bool,              // 0x05D
    pub force_shadow_black: bool,             // 0x05E
    pad_5f: [u8; 1],                          // 0x05F
    pub draws_late: bool,                     // 0x060
    pad_61: [u8; 3],                          // 0x061
    pub height: u32,                          // 0x064
    pub depth: u32,                           // 0x068
    pub has_underwater_section: bool,         // 0x06C
    #[read_only]
    pub is_transient: bool,                   // 0x06D
    pub uses_placement_cube: bool,            // 0x06E
    pub show: bool,                           // 0x06F
    pub hit_threshold: u32,                   // 0x070
    pub avoid_edges: u32,                     // 0x074 (How close to the edge of a tank can an entity be placed)
    #[skip_field]
    #[field_value(values::user_data)]
    pub user_data: u32,                       // 0x078
    #[skip_field]
    pub user_type_id: u32,                    // 0x07C
    #[skip_field]
    pub type_config_file: BFConfigFile,       // 0x080
    #[skip_field]
    pub second_config_file: BFConfigFile,     // 0x08C
    pub zt_type: ZTBufferString,              // 0x098
    pub zt_sub_type: ZTBufferString,          // 0x0A4
    #[skip_field]
    pub idle_anim: u32,                       // 0x0B0
    #[read_only]
    pub footprintx: i32,                      // 0x0B4
    #[read_only]
    pub footprinty: i32,                      // 0x0B8
    #[read_only]
    pub footprintz: i32,                      // 0x0BC
    #[read_only]
    pub placement_footprintx: i32,            // 0x0C0
    #[read_only]
    pub placement_footprinty: i32,            // 0x0C4
    #[read_only]
    pub placement_footprintz: i32,            // 0x0C8
    pub available_at_startup: bool,           // 0x0CC
    pad_cd: [u8; 3],                          // 0x0CD
    #[field_value(values::string_map)]
    pub(crate) anim_table: MsvcTree,          // 0x0D0
    pub anim_section: ZTBufferString,         // 0x0DC
    #[field_value(values::string_keys)]
    pub(crate) sound_table: MsvcTree,         // 0x0E8
    pub sound_section: ZTBufferString,        // 0x0F4
    #[getset(skip)]
    #[skip_field]
    pub _live: crate::util::LiveMemory,
}

const _: () = assert!(std::mem::size_of::<BFEntityType>() == 0x100);
const _: () = assert!(std::mem::size_of::<MsvcVec3>() == 12);
const _: () = assert!(std::mem::size_of::<MsvcTree>() == 12);
const _: () = assert!(std::mem::size_of::<MsvcVecBool>() == 20);
const _: () = assert!(std::mem::size_of::<ZTBufferString>() == 12);
const _: () = assert!(std::mem::size_of::<BFConfigFile>() == 12);

macro_rules! assert_offsets {
    ($($field:ident = $offset:expr),* $(,)?) => {
        $(const _: () = assert!(std::mem::offset_of!(BFEntityType, $field) == $offset);)*
    };
}

assert_offsets! {
    vtable = 0x00,
    elements = 0x04,
    default_subtype = 0x10,
    icon_names = 0x1c,
    replace_color_palettes = 0x28,
    replace_color_count = 0x34,
    replace_color_starts = 0x38,
    replace_color_aux = 0x44,
    icon_zoom = 0x50,
    expansion_id = 0x54,
    movable = 0x55,
    walkable = 0x56,
    walkable_by_tall = 0x57,
    is_tall = 0x58,
    rubbleable = 0x59,
    is_color_replaced = 0x5a,
    use_numbers_in_name = 0x5b,
    uses_real_shadows = 0x5c,
    has_shadow_images = 0x5d,
    force_shadow_black = 0x5e,
    draws_late = 0x60,
    height = 0x64,
    depth = 0x68,
    has_underwater_section = 0x6c,
    is_transient = 0x6d,
    uses_placement_cube = 0x6e,
    show = 0x6f,
    hit_threshold = 0x70,
    avoid_edges = 0x74,
    user_data = 0x78,
    user_type_id = 0x7c,
    type_config_file = 0x80,
    second_config_file = 0x8c,
    zt_type = 0x98,
    zt_sub_type = 0xa4,
    idle_anim = 0xb0,
    footprintx = 0xb4,
    footprinty = 0xb8,
    footprintz = 0xbc,
    placement_footprintx = 0xc0,
    placement_footprinty = 0xc4,
    placement_footprintz = 0xc8,
    available_at_startup = 0xcc,
    anim_table = 0xd0,
    anim_section = 0xdc,
    sound_table = 0xe8,
    sound_section = 0xf4,
}

impl BFEntityType {
    // returns the subtype name of the entity type
    pub fn get_subtype_name(&self) -> String {
        let obj_ptr = self as *const BFEntityType as u32;
        get_string_from_memory(get_from_memory::<u32>(obj_ptr + 0x0A4))
    }

    // returns the type name of the entity type
    pub fn get_type_name(&self) -> String {
        let obj_ptr = self as *const BFEntityType as u32;
        get_string_from_memory(get_from_memory::<u32>(obj_ptr + 0x098))
    }

    // prints [colorrep] section of the configuration
    pub fn print_colorrep(&self) -> String {
        let starts = self.replace_color_starts;
        let values: Vec<String> = if starts.begin == 0 || starts.end < starts.begin {
            Vec::new()
        } else {
            let count = ((starts.end - starts.begin) / 4) as usize;
            (0..count).map(|i| get_from_memory::<i32>(starts.begin + 4 * i as u32).to_string()).collect()
        };

        format!("\n\n[colorrep]\nncolors: {}\nvalues: [{}]\n", self.replace_color_count, values.join(", "))
    }
}

impl EntityType for BFEntityType {
    fn print_config_integers(&self) -> String {
        format!("cIconZoom: {}\ncExpansionID: {}\ncMovable: {}\ncWalkable: {}\ncWalkableByTall: {}\ncRubbleable: {}\ncUseNumbersInName: {}\ncUsesRealShadows: {}\ncHasShadowImages: {}\ncForceShadowBlack: {}\ncDrawsLate: {}\ncHeight: {}\ncDepth: {}\ncHasUnderwaterSection: {}\ncIsTransient: {}\ncUsesPlacementCube: {}\ncShow: {}\ncHitThreshold: {}\ncAvoidEdges: {}\ncFootprintX: {}\ncFootprintY: {}\ncFootprintZ: {}\ncPlacementFootprintX: {}\ncPlacementFootprintY: {}\ncPlacementFootprintZ: {}\ncAvailableAtStartup: {}\n",
                self.icon_zoom,
                self.expansion_id,
                self.movable as u32,
                self.walkable as u32,
                self.walkable_by_tall as u32,
                self.rubbleable as u32,
                self.use_numbers_in_name as u32,
                self.uses_real_shadows as u32,
                self.has_shadow_images as u32,
                self.force_shadow_black as u32,
                self.draws_late as u32,
                self.height,
                self.depth,
                self.has_underwater_section as u32,
                self.is_transient as u32,
                self.uses_placement_cube as u32,
                self.show as u32,
                self.hit_threshold,
                { self.avoid_edges },
                self.footprintx,
                self.footprinty,
                self.footprintz,
                self.placement_footprintx,
                self.placement_footprinty,
                self.placement_footprintz,
                self.available_at_startup as u32,
        )
    }

    fn print_config_floats(&self) -> String {
        String::new()
    }

    fn print_config_strings(&self) -> String {
        String::new()
    }

    // prints misc details of the entity type
    fn print_config_details(&self) -> String {
        format!(
            "\n[Details]\n\nEntity Type Address: {:#x}\nType Name: {}\nSubtype: {}\n",
            self as *const BFEntityType as u32,
            self.get_type_name(),
            self.get_subtype_name(),
        )
    }
}
