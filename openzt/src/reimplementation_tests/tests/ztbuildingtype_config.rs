//! Compares `ZTBuildingType`'s two large config loaders (production file `openzt/src/ztbuildingtype_config.rs`) against
//! vanilla. The "real" pole runs the pre-detour body (`live_support::real`, a trampoline call that is valid in every
//! profile), the "port" pole runs the address through `.hooked()`.
//!
//! - `ZTBUILDINGTYPE_CONFIG_DETOURS_ENABLED`: wiring check.
//! - `ZTBUILDINGTYPE_NOARGS_LIVE`: `loadCharacteristics_noargs` over scratch clones of every live building type, from an
//!   empty and from a loaded starting state, with both seed sets, run twice on the same clone (the rebuild paths), without
//!   a config, with a config that has no building keys, and with a vtable that answers `isUserType` true (the user-type
//!   slot branch).
//! - `ZTBUILDINGTYPE_LOAD_COLOR_REP_INFO_LIVE`: `loadColorRepInfo` over the same clones, with the type's own config and
//!   with a scratch `ZTBuilding.ai` as the entry config.
//! - `ZTBUILDINGTYPE_NOARGS_SECTIONS`: the loader's section toggles. For every live building each section runs alone
//!   (after the defaults) and every word it writes must equal what vanilla's whole loader leaves there.
//!
//! A clone is [`clone_family_type`] over the whole `0x254` bytes (the class's own vtable behind the fixture overrides, the
//! scenery members fresh), then the building's own members made fresh: the three strings, the `Sells`/`Removes`/title
//! vectors, the colour vectors, the default-palette bytes and the slot vector, each either empty ("fresh", as the
//! constructor leaves them) or a pool copy of the live type's contents ("loaded", so the rebuild and resize paths run over
//! real data). The plain words are seeded with distinct values. The config tree at `+0x80` stays the live type's, which
//! loaders only read. Clones are never destroyed.

use std::io::Write;

use openzt_detour::generated::poolalloc::ALLOCATE as POOL_ALLOCATE;
use tracing::error;

use super::bfentity::warm_pool;
use super::bfentitytype_config::{class_fixture_vtable, compare_states, set_string, take_get_class_calls, Seeds};
use super::ztscenerytype_config::{clone_family_type, compare, decode_family, decode_u32_vector, expect, fail, FamilyState, LiveType};
use crate::bfunittype::ScratchConfig;
use crate::detour_toggles::{with_sections, SectionSelection};
use crate::globals::{get_module_base, globals};
use crate::reimplementation_tests::harness::{finish_test, write_battery_marker, write_success_line};
use crate::util::{get_from_memory, save_to_memory};
use crate::vanilla_string::{c_string_bytes, object_bytes};
use crate::ztbuildingtype_config::{live_support as config_live_support, live_support::real};
use crate::ztscenerytype::building_class_tag;
use crate::ztscenerytype_config::global_file_path;

const BUILDING_VTABLE_RVA: u32 = 0x0023_07e4;
const BUILDING_SIZE: u32 = 0x254;
const ANIMAL_VTABLE_RVA: u32 = 0x0023_0268;
const GRAPHICS_MGR_RVA: u32 = 0x0023_8050;
const SEED_BASE: u32 = 0x3c3c_0000;

const SLOTS: u32 = 0x1ac;
const STRINGS: [u32; 3] = [0x1d0, 0x1dc, 0x1f0];
const WORD_VECTORS: [u32; 3] = [0x200, 0x20c, 0x224];
const COLOR_UI_INFO: u32 = 0x218;
const DEFAULT_PALETTE: u32 = 0x230;
const SLOT_SIZE: u32 = 0x88;
/// Offset and element size of each vector in a slot: entrances, user type ids, draw positions and the four orders.
const SLOT_VECTORS: [(u32, u32); 7] = [(0x0c, 12), (0x18, 4), (0x4c, 12), (0x58, 4), (0x64, 4), (0x70, 4), (0x7c, 4)];
/// Plain building words the loaders write (the rest of the type is owned vectors, strings, and what the base wrote).
const SEEDED_RANGES: [(u32, u32); 6] = [(0x16c, 0x1ac), (0x1b8, 0x1d0), (0x1e8, 0x1f0), (0x1fc, 0x200), (0x23c, 0x254), (0x190, 0x194)];
/// Words of the building tail that hold owned heap pointers and are decoded separately.
const OWNED_RANGES: [(u32, u32); 4] = [(0x1ac, 0x1b8), (0x1d0, 0x1e8), (0x1f0, 0x1fc), (0x200, 0x23c)];

fn module_address(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn read_u32(address: u32) -> u32 {
    get_from_memory::<u32>(address)
}

/// `ZTBUILDINGTYPE_CONFIG_DETOURS_ENABLED` - wiring check. Also checks that `init()` ran from `reimplementation_tests::init()`.
pub(crate) fn run_ztbuildingtype_config_detours_enabled_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTBUILDINGTYPE_CONFIG_DETOURS_ENABLED";
    let disabled: Vec<&'static str> = config_live_support::detour_status().into_iter().filter(|(_, enabled)| !enabled).map(|(name, _)| name).collect();
    let mut failures: Vec<String> = Vec::new();
    if !config_live_support::initialised() {
        failures.push("ztbuildingtype_config::init() was not called".to_string());
    }
    if !disabled.is_empty() {
        failures.push(format!("detours not enabled: {disabled:?}"));
    }
    if failures.is_empty() {
        write_success_line(failure_log, test_name);
        false
    } else {
        let msg = failures.join("; ");
        error!("{}: {}", test_name, msg);
        if let Some(log_file) = failure_log {
            let _ = log_file.write_all(format!("Test Failed {}: {}\n", test_name, msg).as_bytes());
        }
        true
    }
}

pub(crate) fn live_buildings() -> Vec<LiveType> {
    let world = globals().ztworldmgr();
    let mut types = Vec::new();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && read_u32(entity_type) == module_address(BUILDING_VTABLE_RVA) && read_u32(entity_type + 0x84) != 0 {
            types.push(LiveType { address: entity_type, label: "building", size: BUILDING_SIZE, class_kind: None });
        }
    }
    types
}

fn first_live_animal_type() -> Option<u32> {
    let world = globals().ztworldmgr();
    let mut slot = world.entity_type_array_start;
    while slot != world.entity_type_array_end {
        let entity_type: u32 = get_from_memory(slot);
        slot += 4;
        if entity_type != 0 && read_u32(entity_type) == module_address(ANIMAL_VTABLE_RVA) {
            return Some(entity_type);
        }
    }
    None
}

fn palette_map_count() -> u32 {
    let graphics = read_u32(module_address(GRAPHICS_MGR_RVA));
    (read_u32(graphics + 0x154 + 4) - read_u32(graphics + 0x154)) / 4
}

// ------------------------------------------------------------------------------------------------------------------
// Fixture
// ------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// The building's own members empty, as the constructor leaves them.
    Fresh,
    /// The members hold pool copies of the live type's contents.
    Loaded,
}

/// A pool copy of the `{begin, end, capacity}` vector at `source` written to `destination`: the same capacity and
/// contents in a fresh buffer, so vanilla's own frees can return it. An unallocated source gives an unallocated copy.
fn copy_vector(source: u32, destination: u32, element_bytes: u32) {
    let (begin, end, capacity_end) = (read_u32(source), read_u32(source + 4), read_u32(source + 8));
    let capacity = capacity_end.wrapping_sub(begin) / element_bytes;
    if begin == 0 || end < begin || capacity == 0 || end - begin > capacity * element_bytes {
        for word in 0..3 {
            save_to_memory::<u32>(destination + word * 4, 0);
        }
        return;
    }
    let buffer = unsafe { POOL_ALLOCATE.original()(capacity * element_bytes) } as u32;
    for byte in 0..end - begin {
        save_to_memory::<u8>(buffer + byte, get_from_memory::<u8>(begin + byte));
    }
    save_to_memory::<u32>(destination, buffer);
    save_to_memory::<u32>(destination + 4, buffer + (end - begin));
    save_to_memory::<u32>(destination + 8, buffer + capacity * element_bytes);
}

/// The slot vector, the colour-rep vectors and the plain vectors as pool copies.
fn copy_owned_members(live: u32, this: u32) {
    copy_vector(live + SLOTS, this + SLOTS, SLOT_SIZE);
    let (begin, end) = (read_u32(this + SLOTS), read_u32(this + SLOTS + 4));
    if begin != 0 {
        for slot in (begin..end).step_by(SLOT_SIZE as usize) {
            for (offset, element) in SLOT_VECTORS {
                copy_vector(slot + offset, slot + offset, element);
            }
        }
    }
    copy_vector(live + COLOR_UI_INFO, this + COLOR_UI_INFO, 12);
    let (begin, end) = (read_u32(this + COLOR_UI_INFO), read_u32(this + COLOR_UI_INFO + 4));
    if begin != 0 {
        for element in (begin..end).step_by(12) {
            copy_vector(element, element, 3);
        }
    }
    copy_vector(live + DEFAULT_PALETTE, this + DEFAULT_PALETTE, 1);
    for vector in WORD_VECTORS {
        copy_vector(live + vector, this + vector, 4);
    }
    // `Sells` and `Removes` hold config-owned key pointers, so the copies point at the same strings.
    for string in STRINGS {
        set_string(this + string, &object_bytes(live + string));
    }
}

fn clear_owned_members(this: u32) {
    for offset in (SLOTS..SLOTS + 12).step_by(4).chain((COLOR_UI_INFO..COLOR_UI_INFO + 12).step_by(4)).chain((DEFAULT_PALETTE..DEFAULT_PALETTE + 12).step_by(4)) {
        save_to_memory::<u32>(this + offset, 0);
    }
    for vector in WORD_VECTORS {
        for word in 0..3 {
            save_to_memory::<u32>(this + vector + word * 4, 0);
        }
    }
    for string in STRINGS {
        set_string(this + string, b"");
    }
}

pub(crate) fn clone_building(live: &LiveType, seeds: Seeds, start: Start) -> u32 {
    let this = clone_family_type(live, seeds);
    for (from, to) in SEEDED_RANGES {
        for offset in (from..to).step_by(4) {
            save_to_memory::<u32>(this + offset, SEED_BASE + offset);
        }
    }
    match start {
        Start::Fresh => clear_owned_members(this),
        Start::Loaded => copy_owned_members(live.address, this),
    }
    this
}

fn clear_config(this: u32) {
    save_to_memory::<u32>(this + 0x84, 0);
}

fn use_config_of(this: u32, donor: u32) {
    for word in 0..3 {
        save_to_memory::<u32>(this + 0x80 + word * 4, read_u32(donor + 0x80 + word * 4));
    }
}

/// What `+0x20` answers: a type id inside `isUserTypeID`'s `19000..=21999` range, which `isUserType` then accepts.
extern "thiscall" fn fake_is_user_type(_this: u32) -> u32 {
    20000
}

/// The class fixture vtable with `+0x20` answering a user type id.
pub(crate) fn user_type_vtable(live_vtable: u32) -> u32 {
    use std::sync::OnceLock;
    static VTABLE: OnceLock<u32> = OnceLock::new();
    *VTABLE.get_or_init(|| {
        let base = class_fixture_vtable(live_vtable);
        let mut slots: Vec<u32> = (0..0x80u32).map(|index| read_u32(base + index * 4)).collect();
        slots[0x20 / 4] = fake_is_user_type as extern "thiscall" fn(u32) -> u32 as usize as u32;
        Box::leak(slots.into_boxed_slice()).as_ptr() as u32
    })
}

// ------------------------------------------------------------------------------------------------------------------
// State decoding
// ------------------------------------------------------------------------------------------------------------------

/// `(contents, capacity in elements)` of a vector of bytes.
fn decode_bytes(address: u32) -> (Vec<u8>, u32) {
    let (begin, end, capacity_end) = (read_u32(address), read_u32(address + 4), read_u32(address + 8));
    if begin == 0 || end < begin || end - begin > 0x10_0000 {
        return (Vec::new(), if begin == 0 { 0 } else { u32::MAX });
    }
    ((begin..end).map(get_from_memory::<u8>).collect(), capacity_end.wrapping_sub(begin))
}

/// `(contents, capacity in bytes)` of the string object at `address`.
fn decode_string(address: u32) -> (Vec<u8>, u32) {
    let (begin, capacity_end) = (read_u32(address), read_u32(address + 8));
    (object_bytes(address), capacity_end.wrapping_sub(begin))
}

/// A vector of vectors: the outer capacity and, per element, the inner `(words, capacity)` with `element_bytes`-byte items.
fn decode_vector_list(address: u32) -> (Vec<(Vec<u8>, u32)>, u32) {
    let (begin, end, capacity_end) = (read_u32(address), read_u32(address + 4), read_u32(address + 8));
    if begin == 0 || end < begin || end - begin > 0x10_0000 {
        return (Vec::new(), 0);
    }
    ((begin..end).step_by(12).map(decode_bytes).collect(), capacity_end.wrapping_sub(begin) / 12)
}

#[derive(Debug, PartialEq)]
struct SlotState {
    words: Vec<u32>,
    vectors: Vec<(Vec<u32>, u32)>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct BuildingState {
    family: FamilyState,
    words: Vec<u32>,
    strings: Vec<(Vec<u8>, u32)>,
    word_vectors: Vec<(Vec<u32>, u32)>,
    ui_info: (Vec<(Vec<u8>, u32)>, u32),
    default_palette: (Vec<u8>, u32),
    palette_lists: (Vec<(Vec<u32>, u32)>, u32),
    starts: (Vec<u32>, u32),
    aux: (Vec<u32>, u32),
    slots: Vec<SlotState>,
    slots_capacity: u32,
}

fn is_owned(offset: u32) -> bool {
    OWNED_RANGES.iter().any(|&(from, to)| (from..to).contains(&offset))
}

fn decode_slot(slot: u32) -> SlotState {
    let vector_offsets: Vec<u32> = SLOT_VECTORS.iter().map(|&(offset, _)| offset).collect();
    let words = (0..SLOT_SIZE / 4)
        .map(|index| index * 4)
        .map(|offset| {
            if vector_offsets.iter().any(|&start| (start..start + 12).contains(&offset)) {
                0
            } else if offset == 0x48 {
                // Bytes `0x4a` and `0x4b` are padding that neither the constructor nor the copy initialises.
                read_u32(slot + offset) & 0xffff
            } else {
                read_u32(slot + offset)
            }
        })
        .collect();
    SlotState { words, vectors: vector_offsets.iter().map(|&offset| decode_u32_vector(slot + offset)).collect() }
}

pub(crate) fn decode_building(this: u32) -> BuildingState {
    let (slots_begin, slots_end) = (read_u32(this + SLOTS), read_u32(this + SLOTS + 4));
    let slots = if slots_begin == 0 || slots_end < slots_begin { Vec::new() } else { (slots_begin..slots_end).step_by(SLOT_SIZE as usize).map(decode_slot).collect() };
    let palette_lists = {
        let (begin, end, capacity_end) = (read_u32(this + 0x28), read_u32(this + 0x2c), read_u32(this + 0x30));
        if begin == 0 || end < begin { (Vec::new(), 0) } else { ((begin..end).step_by(12).map(decode_u32_vector).collect(), capacity_end.wrapping_sub(begin) / 12) }
    };
    BuildingState {
        family: decode_family(this, BUILDING_SIZE, None),
        words: (0x168..BUILDING_SIZE).step_by(4).map(|offset| if is_owned(offset) { 0 } else { read_u32(this + offset) }).collect(),
        strings: STRINGS.iter().map(|&offset| decode_string(this + offset)).collect(),
        word_vectors: [0x200, 0x20c, 0x224].iter().map(|&offset| decode_u32_vector(this + offset)).collect(),
        ui_info: decode_vector_list(this + COLOR_UI_INFO),
        default_palette: decode_bytes(this + DEFAULT_PALETTE),
        palette_lists,
        starts: decode_u32_vector(this + 0x38),
        aux: decode_u32_vector(this + 0x44),
        slots,
        slots_capacity: read_u32(this + SLOTS + 8).wrapping_sub(read_u32(this + SLOTS)) / SLOT_SIZE,
    }
}

pub(crate) fn compare_buildings(failures: &mut Vec<String>, label: &str, real: &BuildingState, port: &BuildingState) {
    compare_states(failures, label, &real.family.base, &port.family.base);
    compare(failures, &format!("{label} scenery fields"), &real.family.fields, &port.family.fields);
    compare(failures, &format!("{label} thoughts"), &real.family.thoughts, &port.family.thoughts);
    compare(failures, &format!("{label} info image name"), &real.family.info_image_name, &port.family.info_image_name);
    compare(failures, &format!("{label} category"), &real.family.category, &port.family.category);
    if let Some(index) = (0..real.words.len()).find(|&index| real.words[index] != port.words[index]) {
        fail(failures, format!("{label}: +{:#x} real={:#x} port={:#x}", 0x168 + index * 4, real.words[index], port.words[index]));
    }
    compare(failures, &format!("{label} strings (contents, capacity)"), &real.strings, &port.strings);
    compare(failures, &format!("{label} Sells/Removes/titles"), &real.word_vectors, &port.word_vectors);
    compare(failures, &format!("{label} ui_info"), &real.ui_info, &port.ui_info);
    compare(failures, &format!("{label} default palette"), &real.default_palette, &port.default_palette);
    compare(failures, &format!("{label} palette lists"), &real.palette_lists, &port.palette_lists);
    compare(failures, &format!("{label} starts"), &real.starts, &port.starts);
    compare(failures, &format!("{label} aux"), &real.aux, &port.aux);
    compare(failures, &format!("{label} slot count"), real.slots.len(), port.slots.len());
    compare(failures, &format!("{label} slot capacity"), real.slots_capacity, port.slots_capacity);
    for (index, (real_slot, port_slot)) in real.slots.iter().zip(&port.slots).enumerate() {
        if real_slot != port_slot {
            fail(failures, format!("{label}: slot {index} differs: real={real_slot:?} port={port_slot:?}"));
            break;
        }
    }
}

/// Like [`compare_buildings`], but compares config-owned C-string pointers (`icon_names`, `Sells`, `Removes`) by
/// string content rather than raw pointer address so two independent `BFConfigFile` trees with identical text match.
pub(crate) fn compare_buildings_across_configs(failures: &mut Vec<String>, label: &str, live: &BuildingState, synth: &BuildingState) {
    // Mask words +0x80 (index 32, `BFConfigFile` RB-tree head pointer) and +0x88 (index 34, flag + padding)
    // which naturally differ across two distinct `BFConfigFile` instances; +0x84 (index 33, entry count) still compares.
    let mut live_base_words = live.family.base.words.clone();
    let mut synth_base_words = synth.family.base.words.clone();
    for idx in [0x80 / 4, 0x88 / 4] {
        if idx < live_base_words.len() {
            live_base_words[idx] = 0;
        }
        if idx < synth_base_words.len() {
            synth_base_words[idx] = 0;
        }
    }
    compare(failures, &format!("{label} base words"), &live_base_words, &synth_base_words);
    compare(failures, &format!("{label} default_subtype"), &live.family.base.default_subtype, &synth.family.base.default_subtype);
    let live_icons: Vec<Vec<u8>> = live.family.base.icon_names.0.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
    let synth_icons: Vec<Vec<u8>> = synth.family.base.icon_names.0.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
    compare(failures, &format!("{label} icon_names"), &live_icons, &synth_icons);
    compare(failures, &format!("{label} icon_names cap"), live.family.base.icon_names.1, synth.family.base.icon_names.1);
    compare(failures, &format!("{label} scenery fields"), &live.family.fields, &synth.family.fields);
    compare(failures, &format!("{label} thoughts"), &live.family.thoughts, &synth.family.thoughts);
    compare(failures, &format!("{label} info image name"), &live.family.info_image_name, &synth.family.info_image_name);
    compare(failures, &format!("{label} category"), &live.family.category, &synth.family.category);
    if let Some(index) = (0..live.words.len()).find(|&index| live.words[index] != synth.words[index]) {
        fail(failures, format!("{label}: +{:#x} live={:#x} synth={:#x}", 0x168 + index * 4, live.words[index], synth.words[index]));
    }
    compare(failures, &format!("{label} strings (contents, capacity)"), &live.strings, &synth.strings);
    // `word_vectors[0]` (`Sells`) and `word_vectors[1]` (`Removes`) hold config-owned C-string pointers;
    // `word_vectors[2]` (`titles`) holds integer string IDs.
    for (idx, name) in [(0, "Sells"), (1, "Removes")] {
        let l: Vec<Vec<u8>> = live.word_vectors[idx].0.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
        let s: Vec<Vec<u8>> = synth.word_vectors[idx].0.iter().map(|&p| crate::vanilla_string::c_string_bytes(p)).collect();
        compare(failures, &format!("{label} {name}"), &l, &s);
        compare(failures, &format!("{label} {name} cap"), live.word_vectors[idx].1, synth.word_vectors[idx].1);
    }
    compare(failures, &format!("{label} titles"), &live.word_vectors[2], &synth.word_vectors[2]);
    compare(failures, &format!("{label} ui_info"), &live.ui_info, &synth.ui_info);
    compare(failures, &format!("{label} default palette"), &live.default_palette, &synth.default_palette);
    compare(failures, &format!("{label} palette lists"), &live.palette_lists, &synth.palette_lists);
    compare(failures, &format!("{label} starts"), &live.starts, &synth.starts);
    compare(failures, &format!("{label} aux"), &live.aux, &synth.aux);
    compare(failures, &format!("{label} slot count"), live.slots.len(), synth.slots.len());
    compare(failures, &format!("{label} slot capacity"), live.slots_capacity, synth.slots_capacity);
    for (index, (live_slot, synth_slot)) in live.slots.iter().zip(&synth.slots).enumerate() {
        if live_slot != synth_slot {
            fail(failures, format!("{label}: slot {index} differs: live={live_slot:?} synth={synth_slot:?}"));
            break;
        }
    }
}

#[derive(Default)]
struct Tally {
    runs: u32,
    returned_true: u32,
    returned_false: u32,
    with_slots: u32,
    slots: u32,
    entrances: u32,
    draw_slot_records: u32,
    draw_orders: u32,
    id_vectors: u32,
    sells: u32,
    removes: u32,
    sound_names: u32,
    ui_info: u32,
    titles: u32,
    default_palette_hits: u32,
    random_use: u32,
    commerce: u32,
    user_type_slots: u32,
}

impl Tally {
    fn record(&mut self, result: bool, state: &BuildingState) {
        self.runs += 1;
        self.returned_true += result as u32;
        self.returned_false += !result as u32;
        self.with_slots += !state.slots.is_empty() as u32;
        self.slots += state.slots.len() as u32;
        for slot in &state.slots {
            self.entrances += !slot.vectors[0].0.is_empty() as u32;
            self.id_vectors += !slot.vectors[1].0.is_empty() as u32;
            self.draw_slot_records += !slot.vectors[2].0.is_empty() as u32;
            self.draw_orders += slot.vectors[3..].iter().filter(|(order, _)| !order.is_empty()).count() as u32;
            self.user_type_slots += (slot.words[0x40 / 4] != 0) as u32;
        }
        self.sells += !state.word_vectors[0].0.is_empty() as u32;
        self.removes += !state.word_vectors[1].0.is_empty() as u32;
        self.titles += !state.word_vectors[2].0.is_empty() as u32;
        self.sound_names += state.strings.iter().filter(|(text, _)| !text.is_empty()).count() as u32;
        self.ui_info += !state.ui_info.0.is_empty() as u32;
        self.default_palette_hits += state.default_palette.0.iter().any(|&byte| byte != 0) as u32;
        self.random_use += ((state.words[(0x240 - 0x168) / 4] >> 8) & 0xff == 1) as u32;
        self.commerce += ((state.words[(0x23c - 0x168) / 4] >> 8) & 0xff == 1) as u32;
    }
}

/// Runs both poles over two clones that start identical and compares returns, `getClass` call counts, the graphics
/// manager's palette-map count and state.
fn compare_pair(failures: &mut Vec<String>, tally: &mut Tally, label: &str, real_this: u32, port_this: u32) -> BuildingState {
    take_get_class_calls();
    let maps_before = palette_map_count();
    let real_result = real::with_vanilla_load_color_rep_info(|| real::load_noargs(real_this));
    let real_calls = take_get_class_calls();
    let maps_between = palette_map_count();
    let port_result = unsafe { openzt_detour::generated::ztbuildingtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
    let port_calls = take_get_class_calls();
    let maps_after = palette_map_count();
    compare(failures, &format!("{label} return"), real_result, port_result);
    compare(failures, &format!("{label} getClass calls"), real_calls, port_calls);
    compare(failures, &format!("{label} palette maps added"), maps_between - maps_before, maps_after - maps_between);
    let (real_state, port_state) = (decode_building(real_this), decode_building(port_this));
    compare_buildings(failures, label, &real_state, &port_state);
    tally.record(real_result, &real_state);
    real_state
}

/// `ZTBUILDINGTYPE_NOARGS_LIVE`
pub(crate) fn run_ztbuildingtype_config_noargs_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTBUILDINGTYPE_NOARGS_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_buildings();
    let donor = first_live_animal_type();
    let mut tally = Tally::default();

    for live in &types {
        // The first run loads each palette map by name; this one makes both measured poles find them cached.
        real::with_vanilla_load_color_rep_info(|| real::load_noargs(clone_building(live, Seeds::Live, Start::Fresh)));
        for start in [Start::Fresh, Start::Loaded] {
            for seeds in [Seeds::Live, Seeds::Flipped] {
                let label = format!("building {:#x} {start:?} {seeds:?}", live.address);
                let (real_this, port_this) = (clone_building(live, seeds, start), clone_building(live, seeds, start));
                compare_pair(&mut failures, &mut tally, &label, real_this, port_this);
                // A second load over what the first left: every rebuild, resize and assign path now starts from data.
                compare_pair(&mut failures, &mut tally, &format!("{label} again"), real_this, port_this);
            }
        }

        let label = format!("building {:#x} Loaded no config", live.address);
        let (real_this, port_this) = (clone_building(live, Seeds::Live, Start::Loaded), clone_building(live, Seeds::Live, Start::Loaded));
        clear_config(real_this);
        clear_config(port_this);
        let state = compare_pair(&mut failures, &mut tally, &label, real_this, port_this);
        expect(&mut failures, &format!("{label}: colour vectors emptied"), (state.ui_info.0.len(), state.word_vectors[2].0.len(), state.default_palette.0.len()), (0, 0, 0));

        if let Some(donor) = donor {
            let label = format!("building {:#x} Loaded foreign config", live.address);
            let (real_this, port_this) = (clone_building(live, Seeds::Live, Start::Loaded), clone_building(live, Seeds::Live, Start::Loaded));
            use_config_of(real_this, donor);
            use_config_of(port_this, donor);
            compare_pair(&mut failures, &mut tally, &label, real_this, port_this);
        }

        let label = format!("building {:#x} Fresh user type", live.address);
        let vtable = user_type_vtable(read_u32(live.address));
        let (real_this, port_this) = (clone_building(live, Seeds::Live, Start::Fresh), clone_building(live, Seeds::Live, Start::Fresh));
        save_to_memory::<u32>(real_this, vtable);
        save_to_memory::<u32>(port_this, vtable);
        let state = compare_pair(&mut failures, &mut tally, &label, real_this, port_this);
        for (index, slot) in state.slots.iter().enumerate() {
            expect(&mut failures, &format!("{label}: slot {index} id vector empty (names pointer instead)"), slot.vectors[1].0.len(), 0);
        }
    }

    if types.is_empty()
        || tally.returned_true == 0
        || tally.returned_false == 0
        || tally.slots == 0
        || tally.entrances == 0
        || tally.sells == 0
        || tally.sound_names == 0
        || tally.user_type_slots == 0
    {
        fail(&mut failures, format!("vacuous run: types={} runs={} true={} false={} slots={} entrances={} sells={} sounds={} user_type_slots={}", types.len(), tally.runs, tally.returned_true, tally.returned_false, tally.slots, tally.entrances, tally.sells, tally.sound_names, tally.user_type_slots));
    }
    write_battery_marker(
        failure_log,
        &format!(
            "{test_name} coverage: types={} runs={} true={} false={} types_with_slots={} slots={} entrances={} draw_slot_records={} draw_orders={} id_vectors={} user_type_slots={} sells={} removes={} titles={} sound_names={} ui_info={} default_palette_hits={} random_use={} commerce={}",
            types.len(),
            tally.runs,
            tally.returned_true,
            tally.returned_false,
            tally.with_slots,
            tally.slots,
            tally.entrances,
            tally.draw_slot_records,
            tally.draw_orders,
            tally.id_vectors,
            tally.user_type_slots,
            tally.sells,
            tally.removes,
            tally.titles,
            tally.sound_names,
            tally.ui_info,
            tally.default_palette_hits,
            tally.random_use,
            tally.commerce
        ),
    );
    finish_test(test_name, failures, failure_log)
}

// ------------------------------------------------------------------------------------------------------------------
// loadColorRepInfo
// ------------------------------------------------------------------------------------------------------------------

/// `ZTBUILDINGTYPE_LOAD_COLOR_REP_INFO_LIVE`
pub(crate) fn run_ztbuildingtype_load_color_rep_info_live_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTBUILDINGTYPE_LOAD_COLOR_REP_INFO_LIVE";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_buildings();
    let path = global_file_path(&object_bytes(building_class_tag()));
    let section = c_string_bytes(module_address(0x0024_1468));
    let section_pointer = section.as_ptr() as u32;
    let (mut runs, mut returned_true, mut with_ui_info, mut with_titles, mut with_defaults) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let missing_section = b"NoSuchColorRep\0".to_vec();
    let (mut scratch_loaded_count, mut color_replaced_live, mut true_by_config) = (0u32, 0u32, std::collections::BTreeMap::<&str, u32>::new());

    for live in &types {
        let scratch = unsafe { ScratchConfig::new_empty() };
        unsafe { scratch.release() };
        let scratch_loaded = unsafe { scratch.attempt(&path) };
        let mut configs = vec![("own", 0u32), ("explicit own", live.address + 0x80)];
        color_replaced_live += (get_from_memory::<u8>(live.address + 0x5a) == 1) as u32;
        if scratch_loaded {
            scratch_loaded_count += 1;
            configs.push(("ZTBuilding.ai", scratch.address()));
        }
        for (config_label, config) in configs {
            real::load_color_rep_info(clone_building(live, Seeds::Live, Start::Fresh), section_pointer, config);
            for start in [Start::Fresh, Start::Loaded] {
                let label = format!("building {:#x} config={config_label} {start:?}", live.address);
                let (real_this, port_this) = (clone_building(live, Seeds::Live, start), clone_building(live, Seeds::Live, start));
                take_get_class_calls();
                let maps_before = palette_map_count();
                let real_result = real::load_color_rep_info(real_this, section_pointer, config);
                let maps_between = palette_map_count();
                let port_result = unsafe { openzt_detour::generated::ztbuildingtype::LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, missing_section.as_ptr() as *const i8, config as *const u32) };
                let maps_after = palette_map_count();
                take_get_class_calls();
                compare(&mut failures, &format!("{label} return"), real_result, port_result);
                compare(&mut failures, &format!("{label} palette maps added"), maps_between - maps_before, maps_after - maps_between);
                let (real_state, port_state) = (decode_building(real_this), decode_building(port_this));
                compare_buildings(&mut failures, &label, &real_state, &port_state);
                runs += 1;
                returned_true += real_result as u32;
                *true_by_config.entry(config_label).or_default() += real_result as u32;
                with_ui_info += !real_state.ui_info.0.is_empty() as u32;
                with_titles += !real_state.word_vectors[2].0.is_empty() as u32;
                with_defaults += real_state.default_palette.0.iter().any(|&byte| byte != 0) as u32;
            }
        }
        unsafe { scratch.release() };
        unsafe { scratch.tear_down() };
    }

    if types.is_empty() || runs == 0 || returned_true == 0 || with_ui_info == 0 || with_titles == 0 || with_defaults == 0 {
        fail(&mut failures, format!("vacuous run: types={} runs={runs} returned_true={returned_true} ui_info={with_ui_info} titles={with_titles} default_palette_positions={with_defaults}", types.len()));
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: types={} color_replaced_live={color_replaced_live} scratch_loaded={scratch_loaded_count} runs={runs} returned_true={returned_true} {true_by_config:?} with_ui_info={with_ui_info} with_titles={with_titles} with_default_palette_positions={with_defaults}", types.len()));
    finish_test(test_name, failures, failure_log)
}

// ------------------------------------------------------------------------------------------------------------------
// Section toggles
// ------------------------------------------------------------------------------------------------------------------

/// One 32-bit digest per vector or string, so every section's words keep a fixed place whatever it allocates.
fn digest(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5u32, |hash, &byte| (hash ^ byte as u32).wrapping_mul(0x0100_0193))
}

fn digest_words(words: &[u32]) -> u32 {
    digest(&words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>())
}

/// The loader's whole observable result as a fixed-layout word list: plain words, then one `(length, capacity, digest)`
/// triple per container, then the slots last so a section that changes their number shifts nothing before them.
fn flatten(state: &BuildingState) -> Vec<u32> {
    let mut flat: Vec<u32> = Vec::new();
    // Bytes, not words: several sections write different bytes of one word (`0x23c..0x240`).
    for word in state.family.base.words.iter().chain(&state.family.fields).chain(&state.words) {
        flat.extend(word.to_le_bytes().map(u32::from));
    }
    let triple = |flat: &mut Vec<u32>, length: usize, capacity: u32, hash: u32| flat.extend([length as u32, capacity, hash]);
    for (text, capacity) in &state.strings {
        triple(&mut flat, text.len(), *capacity, digest(text));
    }
    for (words, capacity) in &state.word_vectors {
        triple(&mut flat, words.len(), *capacity, digest_words(words));
    }
    let (ui_info, ui_capacity) = &state.ui_info;
    triple(&mut flat, ui_info.len(), *ui_capacity, digest(&ui_info.iter().flat_map(|(bytes, capacity)| bytes.iter().copied().chain(capacity.to_le_bytes())).collect::<Vec<u8>>()));
    triple(&mut flat, state.default_palette.0.len(), state.default_palette.1, digest(&state.default_palette.0));
    let (lists, lists_capacity) = &state.palette_lists;
    triple(&mut flat, lists.len(), *lists_capacity, digest_words(&lists.iter().flat_map(|(words, capacity)| words.iter().copied().chain([*capacity])).collect::<Vec<u32>>()));
    triple(&mut flat, state.starts.0.len(), state.starts.1, digest_words(&state.starts.0));
    triple(&mut flat, state.aux.0.len(), state.aux.1, digest_words(&state.aux.0));
    triple(&mut flat, state.family.thoughts.0.len(), state.family.thoughts.1, digest_words(&state.family.thoughts.0));
    flat.push(digest(&state.family.info_image_name));
    flat.push(digest_words(&state.family.category.iter().flat_map(|&(key, value)| [key as u32, value]).collect::<Vec<u32>>()));
    flat.push(state.slots.len() as u32);
    flat.push(state.slots_capacity);
    for slot in &state.slots {
        flat.extend(&slot.words);
        for (words, capacity) in &slot.vectors {
            triple(&mut flat, words.len(), *capacity, digest_words(words));
        }
    }
    flat
}

/// `ZTBUILDINGTYPE_NOARGS_SECTIONS`
pub(crate) fn run_ztbuildingtype_config_noargs_sections_test(failure_log: &mut Option<std::fs::File>) -> bool {
    let test_name = "ZTBUILDINGTYPE_NOARGS_SECTIONS";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_buildings();
    let loader = config_live_support::LOADER;
    let always = ["defaults", "rebuild"];
    let (mut written_total, mut checked) = (0usize, 0u32);
    let mut written_per_section = std::collections::BTreeMap::<&str, usize>::new();

    let run_port = |live: &LiveType, selection: SectionSelection| -> Vec<u32> {
        let this = clone_building(live, Seeds::Live, Start::Fresh);
        with_sections(loader, selection, || unsafe { openzt_detour::generated::ztbuildingtype::LOAD_CHARACTERISTICS_NOARGS.hooked()(this as *const u32) });
        flatten(&decode_building(this))
    };

    for live in &types {
        let real_this = clone_building(live, Seeds::Live, Start::Fresh);
        real::with_vanilla_load_color_rep_info(|| real::load_noargs(real_this));
        let vanilla = flatten(&decode_building(real_this));

        let baseline = run_port(live, SectionSelection::only(&always));
        for &section in config_live_support::SECTIONS.iter().filter(|section| !always.contains(section)) {
            let alone = run_port(live, SectionSelection::only(&[always[0], always[1], section]));
            let written: Vec<usize> = (0..alone.len()).filter(|&index| alone.get(index) != baseline.get(index)).collect();
            let mismatched: Vec<usize> = written.iter().copied().filter(|&index| alone.get(index) != vanilla.get(index)).collect();
            written_total += written.len();
            *written_per_section.entry(section).or_default() += written.len();
            if !mismatched.is_empty() {
                fail(&mut failures, format!("building {:#x}: section {section} writes {} words, {} differ from vanilla (first at flat index {:?})", live.address, written.len(), mismatched.len(), &mismatched[..mismatched.len().min(6)]));
            }
        }
        checked += 1;
    }

    // A section that writes nothing for any building is not being exercised.
    for &section in config_live_support::SECTIONS.iter().filter(|section| !always.contains(section)) {
        if written_per_section.get(section).copied().unwrap_or(0) == 0 {
            fail(&mut failures, format!("section {section} wrote no word for any building"));
        }
    }
    if checked == 0 {
        fail(&mut failures, "no live building".to_string());
    }
    write_battery_marker(failure_log, &format!("{test_name} coverage: buildings={checked} words_written={written_total} per_section={written_per_section:?}"));
    finish_test(test_name, failures, failure_log)
}

/// `ZTBUILDINGTYPE_SYNTHETIC`:
/// - Real vs port over synthetic building configs with partial slot records, `Sells`/`Removes` lists, and partial
///   integer/float/sound/random-use keys.
/// - Port-only verification of the four documented "differs from vanilla by design" safety bounds (vanilla reads or
///   writes out of bounds, so the real pole is skipped):
///   1. More than four `order` names in a draw-slot section (only the first 4 fill the 4 slot order vectors).
///   2. Short `slotpos` and `exitpos` lists (fewer than 2 ints -> missing components default to 0).
///   3. Short `forecolor` list in `loadColorRepInfo` (fewer than 3 ints -> missing RGB bytes default to 0).
///   4. `defaultpal` entries past the palette-list count (extra entries are skipped after palette load without OOB write).
pub(crate) fn run_ztbuildingtype_synthetic_test(failure_log: &mut Option<std::fs::File>) -> bool {
    use openzt_detour::generated::ztbuildingtype::{LOAD_CHARACTERISTICS_NOARGS, LOAD_COLOR_REP_INFO};
    use crate::reimplementation_tests::synthetic_config::SyntheticConfig;

    let test_name = "ZTBUILDINGTYPE_SYNTHETIC";
    let mut failures: Vec<String> = Vec::new();
    warm_pool();

    let types = live_buildings();
    let Some(donor) = types.first() else {
        fail(&mut failures, "no live ZTBuildingType loaded".to_string());
        return finish_test(test_name, failures, failure_log);
    };

    let install_cfg = |this: u32, words: [u32; 3]| {
        for (i, w) in words.into_iter().enumerate() {
            save_to_memory::<u32>(this + 0x80 + i as u32 * 4, w);
        }
    };

    let mut runs = 0u32;

    // 1. Real vs port: partial slot records + Sells/Removes lists + partial integers/sounds/random-use.
    let partial_building_text = "\
        [Characteristics/Integers]\r\n\
        cPurchaseCost = 450\r\n\
        cCapacity = 6\r\n\
        cAdultChange = 12\r\n\
        cHungerChange = -20\r\n\
        cCommerce = 1\r\n\
        cShelter = 1\r\n\
        cRandomUse = 1\r\n\
        cMinUsePeriod = 5\r\n\
        cMaxUsePeriod = 15\r\n\
        [Characteristics/Floats]\r\n\
        cUpkeep = 25.5\r\n\
        [UseSound]\r\n\
        name = fake_use_snd\r\n\
        loops = 1\r\n\
        attenuation = -100\r\n\
        [Sells]\r\n\
        burger = 1\r\n\
        soda = 1\r\n\
        [Removes]\r\n\
        hunger = 1\r\n\
        thirst = 1\r\n\
        [slots]\r\n\
        name = slot_partial\r\n\
        name = slot_draw\r\n\
        [slot_partial]\r\n\
        id = 100\r\n\
        id = 101\r\n\
        slotpos = 16\r\n\
        slotpos = 32\r\n\
        exitpos = 8\r\n\
        exitpos = 12\r\n\
        capacity = 2\r\n\
        [slot_draw]\r\n\
        slotpos = 0\r\n\
        slotpos = 0\r\n\
        entrpos = 4\r\n\
        entrpos = 8\r\n\
        entrpos = 12\r\n\
        entrpos = 16\r\n\
        entrposz = 1\r\n\
        entrposz = 2\r\n\
        exitpos = 4\r\n\
        exitpos = 4\r\n\
        cHasDrawSlots = draw_sec\r\n\
        [draw_sec]\r\n\
        p = 1\r\n\
        p = 2\r\n\
        p = 3\r\n\
        p = 4\r\n\
        p = 5\r\n\
        p = 6\r\n\
        order = ord0\r\n\
        order = ord1\r\n\
        [ord0]\r\n\
        o = 0\r\n\
        o = 1\r\n\
        [ord1]\r\n\
        o = 1\r\n\
        o = 0\r\n";

    let partial_synth = SyntheticConfig::new(partial_building_text);
    if let Some(cfg_words) = partial_synth.parse_into_fresh_config() {
        for start in [Start::Fresh, Start::Loaded] {
            let (real_this, port_this) = (clone_building(donor, Seeds::Flipped, start), clone_building(donor, Seeds::Flipped, start));
            install_cfg(real_this, cfg_words);
            install_cfg(port_this, cfg_words);
            take_get_class_calls();
            let real_ret = real::with_vanilla_load_color_rep_info(|| real::load_noargs(real_this));
            let real_calls = take_get_class_calls();
            let port_ret = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
            let port_calls = take_get_class_calls();
            let label = format!("partial building {start:?}");
            compare(&mut failures, &format!("{label} ret"), real_ret, port_ret);
            compare(&mut failures, &format!("{label} getClass"), real_calls, port_calls);
            let (real_state, port_state) = (decode_building(real_this), decode_building(port_this));
            compare_buildings(&mut failures, &label, &real_state, &port_state);
            expect(&mut failures, &format!("{label} slot count"), port_state.slots.len(), 2);
            expect(&mut failures, &format!("{label} Sells count"), port_state.word_vectors[0].0.len(), 2);
            expect(&mut failures, &format!("{label} Removes count"), port_state.word_vectors[1].0.len(), 2);
            runs += 1;
        }
    } else {
        fail(&mut failures, "partial building synthetic config failed to parse".to_string());
    }

    // 2. Port-only bounds safety cases (differs from vanilla by design; real pole skipped to avoid vanilla OOB).
    // 2a. More than four `order` names + short `slotpos` (1 int) and short `exitpos` (0 ints).
    let bounds_slots_text = "\
        [slots]\r\n\
        name = slot_oob\r\n\
        [slot_oob]\r\n\
        slotpos = 42\r\n\
        exitpos =\r\n\
        cHasDrawSlots = draw_oob\r\n\
        [draw_oob]\r\n\
        p = 10\r\n\
        p = 20\r\n\
        p = 30\r\n\
        order = o0\r\n\
        order = o1\r\n\
        order = o2\r\n\
        order = o3\r\n\
        order = o4\r\n\
        order = o5\r\n\
        [o0]\r\n\
        o = 11\r\n\
        [o1]\r\n\
        o = 22\r\n\
        [o2]\r\n\
        o = 33\r\n\
        [o3]\r\n\
        o = 44\r\n\
        [o4]\r\n\
        o = 55\r\n\
        [o5]\r\n\
        o = 66\r\n";

    let bounds_slots_synth = SyntheticConfig::new(bounds_slots_text);
    if let Some(cfg_words) = bounds_slots_synth.parse_into_fresh_config() {
        let port_this = clone_building(donor, Seeds::Flipped, Start::Fresh);
        install_cfg(port_this, cfg_words);
        let _ = unsafe { LOAD_CHARACTERISTICS_NOARGS.hooked()(port_this as *const u32) };
        let state = decode_building(port_this);
        expect(&mut failures, "bounds slots count", state.slots.len(), 1);
        if let Some(slot) = state.slots.first() {
            // slotpos = [42] -> (42, 0, 0) at offsets +0x00, +0x04, +0x08 (words[0..3]).
            expect(&mut failures, "short slotpos x", slot.words[0], 42);
            expect(&mut failures, "short slotpos y defaults to 0", slot.words[1], 0);
            expect(&mut failures, "short slotpos z defaults to 0", slot.words[2], 0);
            // exitpos = [] -> (0, 0, 0) at offsets +0x24, +0x28, +0x2c (words[9..12]).
            expect(&mut failures, "short exitpos x defaults to 0", slot.words[9], 0);
            expect(&mut failures, "short exitpos y defaults to 0", slot.words[10], 0);
            expect(&mut failures, "short exitpos z defaults to 0", slot.words[11], 0);
            // Only the first 4 order vectors (slot.vectors[3..7]) are filled with [11], [22], [33], [44].
            expect(&mut failures, "order 0", slot.vectors[3].0.as_slice(), &[11u32][..]);
            expect(&mut failures, "order 1", slot.vectors[4].0.as_slice(), &[22u32][..]);
            expect(&mut failures, "order 2", slot.vectors[5].0.as_slice(), &[33u32][..]);
            expect(&mut failures, "order 3", slot.vectors[6].0.as_slice(), &[44u32][..]);
        }
        runs += 1;
    } else {
        fail(&mut failures, "bounds slots synthetic config failed to parse".to_string());
    }

    // 2b. Short `forecolor` list (1 int) + `defaultpal` past the palette count in `loadColorRepInfo`.
    // Borrow real `fullpal`/`colorpal` paths from a live color-replaced building so `BFEntityType::loadColorRepInfo`
    // succeeds, then layer a synthetic own+entry config with 1 `replace` entry, a 1-int `forecolor`, and 3 `defaultpal` names.
    let colorrep_donor = types.iter().find(|b| read_u32(b.address + 0x2c) > read_u32(b.address + 0x28)).unwrap_or(donor);
    let (mut full_pal_path, mut color_pal_path) = (String::new(), String::new());
    {
        use openzt_detour::generated::bfconfigfile::GET_STRING as CONFIG_GET_STRING;
        let own = colorrep_donor.address + 0x80;
        let mut color_sec = 0u32;
        let found_col = unsafe {
            CONFIG_GET_STRING.original()(own as *const u32, b"colorrep\0".as_ptr() as *const u32, b"color\0".as_ptr() as *const u32, &mut color_sec as *mut u32 as *const u32)
        };
        if found_col && color_sec != 0 {
            let (mut fp, mut cp) = (0u32, 0u32);
            if unsafe { CONFIG_GET_STRING.original()(own as *const u32, color_sec as *const u32, b"fullpal\0".as_ptr() as *const u32, &mut fp as *mut u32 as *const u32) } && fp != 0 {
                full_pal_path = String::from_utf8_lossy(&c_string_bytes(fp)).into_owned();
            }
            if unsafe { CONFIG_GET_STRING.original()(own as *const u32, color_sec as *const u32, b"colorpal\0".as_ptr() as *const u32, &mut cp as *mut u32 as *const u32) } && cp != 0 {
                color_pal_path = String::from_utf8_lossy(&c_string_bytes(cp)).into_owned();
            }
        }
    }
    let own_color_text = format!(
        "[colorrep]\r\n\
        color = col_main\r\n\
        replace = rep_one\r\n\
        title = 500\r\n\
        defaultpal = {color_pal_path}\r\n\
        defaultpal = {color_pal_path}\r\n\
        defaultpal = {color_pal_path}\r\n\
        [col_main]\r\n\
        ncolors = 1\r\n\
        fullpal = {full_pal_path}\r\n\
        colorpal = {color_pal_path}\r\n\
        [rep_one]\r\n\
        ncolors = 1\r\n\
        pal = {color_pal_path}\r\n\
        ui_info = ui_short\r\n\
        [ui_short]\r\n\
        forecolor = 200\r\n"
    );

    let color_synth = SyntheticConfig::new(&own_color_text);
    if let Some(cfg_words) = color_synth.parse_into_fresh_config() {
        let entry_cfg = Box::leak(Box::new(cfg_words)).as_ptr() as u32;
        let port_this = clone_building(colorrep_donor, Seeds::Flipped, Start::Fresh);
        install_cfg(port_this, cfg_words);
        let section = b"colorrep\0";
        let ret = unsafe { LOAD_COLOR_REP_INFO.hooked()(port_this as *const u32, section.as_ptr() as *const i8, entry_cfg as *const u32) };
        expect(&mut failures, "bounds colorrep ret", ret, true);
        let state = decode_building(port_this);
        // 1 replace entry with 1 ui_info whose short forecolor=[200] yields [200, 0, 0].
        expect(&mut failures, "short forecolor ui_info lists", state.ui_info.0.len(), 1);
        if let Some((bytes, _)) = state.ui_info.0.first() {
            expect(&mut failures, "short forecolor rgb bytes", bytes.as_slice(), &[200u8, 0, 0][..]);
        }
        // default_palette vector is sized to palette_count (1), NOT 3 (the 2 extra defaultpal entries are skipped safely).
        expect(&mut failures, "defaultpal clamped to palette count", state.default_palette.0.len(), state.palette_lists.0.len());
        expect(&mut failures, "defaultpal count is 1", state.default_palette.0.len(), 1);
        expect(&mut failures, "title loaded", state.word_vectors[2].0.as_slice(), &[500u32][..]);
        runs += 1;
    } else {
        fail(&mut failures, "bounds colorrep synthetic config failed to parse".to_string());
    }

    write_battery_marker(failure_log, &format!("{test_name} coverage: runs={runs}"));
    finish_test(test_name, failures, failure_log)
}
