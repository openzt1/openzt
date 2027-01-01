//! Vanilla layouts of the saved show classes. A `ZTShow` is embedded in its `ZTShowInfo`, and holds its
//! `ZTShowState`. The layouts are never instantiated: ports read the live memory through addresses, and these give the
//! offsets. The show scripts live in a Rust store (see [`super::script`]); `ZTShowScriptState` is in
//! [`super::script_state`].

/// The vanilla layout of a `ZTShowState`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTShowStateLayout {
    vtable: u32,
    /// `init` zeroes it; nothing reads it.
    pub unused_04: u16,
    pub ready: u8,
    pub started: u8,
    pub stopped: u8,
    _gap_9: [u8; 0x3],
    /// AI clock when the show started.
    pub start_time: u32,
    pub tricks_scored: i32,
    pub satisfaction_possible: i32,
    pub satisfaction_earned: i32,
    /// Head of the map of script states, keyed by unit id.
    pub script_states: u32,
    pub script_state_count: u32,
    pub unknown_24: u8,
    _gap_25: [u8; 0x3],
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTShowStateLayout>() == 0x28);
    assert!(std::mem::offset_of!(ZTShowStateLayout, unused_04) == 0x4);
    assert!(std::mem::offset_of!(ZTShowStateLayout, ready) == 0x6);
    assert!(std::mem::offset_of!(ZTShowStateLayout, started) == 0x7);
    assert!(std::mem::offset_of!(ZTShowStateLayout, stopped) == 0x8);
    assert!(std::mem::offset_of!(ZTShowStateLayout, start_time) == 0xc);
    assert!(std::mem::offset_of!(ZTShowStateLayout, tricks_scored) == 0x10);
    assert!(std::mem::offset_of!(ZTShowStateLayout, satisfaction_possible) == 0x14);
    assert!(std::mem::offset_of!(ZTShowStateLayout, satisfaction_earned) == 0x18);
    assert!(std::mem::offset_of!(ZTShowStateLayout, script_states) == 0x1c);
    assert!(std::mem::offset_of!(ZTShowStateLayout, script_state_count) == 0x20);
    assert!(std::mem::offset_of!(ZTShowStateLayout, unknown_24) == 0x24);
};

/// The vanilla layout of a `ZTShow`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTShowLayout {
    vtable: u32,
    pub script_id: u16,
    pub show_info_id: u16,
    pub species_type_id: u32,
    pub keeper_type_id: u32,
    /// Looked up from `show_info_id`; not saved.
    pub show_info: u32,
    pub unused_14: u32,
    pub state: ZTShowStateLayout,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTShowLayout>() == 0x40);
    assert!(std::mem::offset_of!(ZTShowLayout, script_id) == 0x4);
    assert!(std::mem::offset_of!(ZTShowLayout, show_info_id) == 0x6);
    assert!(std::mem::offset_of!(ZTShowLayout, species_type_id) == 0x8);
    assert!(std::mem::offset_of!(ZTShowLayout, keeper_type_id) == 0xc);
    assert!(std::mem::offset_of!(ZTShowLayout, show_info) == 0x10);
    assert!(std::mem::offset_of!(ZTShowLayout, unused_14) == 0x14);
    assert!(std::mem::offset_of!(ZTShowLayout, state) == 0x18);
};

/// The vanilla layout of a `ZTShowInfo`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct ZTShowInfoLayout {
    vtable: u32,
    pub show: ZTShowLayout,
    /// Head of the map of per-species records ([`SpeciesRecordLayout`] nodes).
    pub species_map: u32,
    pub species_count: u32,
    _gap_4c: [u8; 0x4],
    /// Vector of the species type ids with a show.
    pub species_ids: [u32; 3],
    /// Vector of pending `BFEvent`s.
    pub events: [u32; 3],
    /// `-1` for never.
    pub frequency: i32,
    pub next_show_time: u32,
    pub id: u16,
    _gap_72: [u8; 0x2],
    pub unknown_74: u32,
    _gap_78: [u8; 0x4],
    pub attendance_this_month: i32,
    pub attendance_last_month: i32,
    pub total_attendance: i32,
    pub upkeep_this_month: f32,
    pub upkeep_last_month: f32,
    pub total_upkeep: f32,
    pub receipts_this_month: f32,
    pub receipts_last_month: f32,
    pub total_receipts: f32,
    pub habitat: u32,
    /// Index of the next species to perform.
    pub schedule_index: i32,
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<ZTShowInfoLayout>() == 0xa8);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, show) == 0x4);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, species_map) == 0x44);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, species_count) == 0x48);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, species_ids) == 0x50);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, events) == 0x5c);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, frequency) == 0x68);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, next_show_time) == 0x6c);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, id) == 0x70);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, unknown_74) == 0x74);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, attendance_this_month) == 0x7c);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, attendance_last_month) == 0x80);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, total_attendance) == 0x84);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, upkeep_this_month) == 0x88);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, upkeep_last_month) == 0x8c);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, total_upkeep) == 0x90);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, receipts_this_month) == 0x94);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, receipts_last_month) == 0x98);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, total_receipts) == 0x9c);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, habitat) == 0xa0);
    assert!(std::mem::offset_of!(ZTShowInfoLayout, schedule_index) == 0xa4);
};

/// A node of the map at `ZTShowInfo+0x44`.
#[repr(C)]
#[allow(dead_code)]
pub(crate) struct SpeciesRecordLayout {
    node: [u32; 4],
    /// The map key.
    pub unit_type_id: u32,
    _gap_14: [u8; 0x4],
    /// Head of the list of the species' performing units.
    pub unit_list: u32,
    pub current_script_id: u16,
    pub pending_script_id: u16,
    /// Set while the species still needs a default script.
    pub needs_default_script: u8,
    _gap_21: [u8; 0x3],
    pub ticket_price: f32,
    pub receipts_this_month: f32,
    pub receipts_last_month: f32,
    pub total_receipts: f32,
    pub attendance_this_month: i32,
    pub attendance_last_month: i32,
    pub total_attendance: i32,
    pub first_script_date: [u32; 2],
    pub _live: crate::util::LiveMemory,
}

const _: () = {
    assert!(std::mem::size_of::<SpeciesRecordLayout>() == 0x48);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, unit_type_id) == 0x10);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, unit_list) == 0x18);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, current_script_id) == 0x1c);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, pending_script_id) == 0x1e);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, needs_default_script) == 0x20);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, ticket_price) == 0x24);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, receipts_this_month) == 0x28);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, receipts_last_month) == 0x2c);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, total_receipts) == 0x30);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, attendance_this_month) == 0x34);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, attendance_last_month) == 0x38);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, total_attendance) == 0x3c);
    assert!(std::mem::offset_of!(SpeciesRecordLayout, first_script_date) == 0x40);
};

pub(crate) mod info_offsets {
    use super::ZTShowInfoLayout;
    use std::mem::offset_of;

    pub const SHOW: u32 = offset_of!(ZTShowInfoLayout, show) as u32;
    pub const SPECIES_MAP: u32 = offset_of!(ZTShowInfoLayout, species_map) as u32;
    pub const SPECIES_COUNT: u32 = offset_of!(ZTShowInfoLayout, species_count) as u32;
    pub const SPECIES_IDS: u32 = offset_of!(ZTShowInfoLayout, species_ids) as u32;
    pub const EVENTS: u32 = offset_of!(ZTShowInfoLayout, events) as u32;
    pub const FREQUENCY: u32 = offset_of!(ZTShowInfoLayout, frequency) as u32;
    pub const NEXT_SHOW_TIME: u32 = offset_of!(ZTShowInfoLayout, next_show_time) as u32;
    pub const ID: u32 = offset_of!(ZTShowInfoLayout, id) as u32;
    pub const UNKNOWN_74: u32 = offset_of!(ZTShowInfoLayout, unknown_74) as u32;
    pub const ATTENDANCE_THIS_MONTH: u32 = offset_of!(ZTShowInfoLayout, attendance_this_month) as u32;
    pub const ATTENDANCE_LAST_MONTH: u32 = offset_of!(ZTShowInfoLayout, attendance_last_month) as u32;
    pub const TOTAL_ATTENDANCE: u32 = offset_of!(ZTShowInfoLayout, total_attendance) as u32;
    pub const UPKEEP_THIS_MONTH: u32 = offset_of!(ZTShowInfoLayout, upkeep_this_month) as u32;
    pub const UPKEEP_LAST_MONTH: u32 = offset_of!(ZTShowInfoLayout, upkeep_last_month) as u32;
    pub const TOTAL_UPKEEP: u32 = offset_of!(ZTShowInfoLayout, total_upkeep) as u32;
    pub const RECEIPTS_THIS_MONTH: u32 = offset_of!(ZTShowInfoLayout, receipts_this_month) as u32;
    pub const RECEIPTS_LAST_MONTH: u32 = offset_of!(ZTShowInfoLayout, receipts_last_month) as u32;
    pub const TOTAL_RECEIPTS: u32 = offset_of!(ZTShowInfoLayout, total_receipts) as u32;
    pub const HABITAT: u32 = offset_of!(ZTShowInfoLayout, habitat) as u32;
    pub const SCHEDULE_INDEX: u32 = offset_of!(ZTShowInfoLayout, schedule_index) as u32;
}

pub(crate) mod show_offsets {
    use super::ZTShowLayout;
    use std::mem::offset_of;

    pub const STATE: u32 = offset_of!(ZTShowLayout, state) as u32;
    pub const SCRIPT_ID: u32 = offset_of!(ZTShowLayout, script_id) as u32;
    pub const SHOW_INFO_ID: u32 = offset_of!(ZTShowLayout, show_info_id) as u32;
    pub const SPECIES_TYPE_ID: u32 = offset_of!(ZTShowLayout, species_type_id) as u32;
    pub const KEEPER_TYPE_ID: u32 = offset_of!(ZTShowLayout, keeper_type_id) as u32;
    pub const SHOW_INFO: u32 = offset_of!(ZTShowLayout, show_info) as u32;
    pub const UNUSED_14: u32 = offset_of!(ZTShowLayout, unused_14) as u32;
}

pub(crate) mod state_offsets {
    use super::ZTShowStateLayout;
    use std::mem::offset_of;

    pub const UNUSED_04: u32 = offset_of!(ZTShowStateLayout, unused_04) as u32;
    pub const READY: u32 = offset_of!(ZTShowStateLayout, ready) as u32;
    pub const STARTED: u32 = offset_of!(ZTShowStateLayout, started) as u32;
    pub const STOPPED: u32 = offset_of!(ZTShowStateLayout, stopped) as u32;
    pub const START_TIME: u32 = offset_of!(ZTShowStateLayout, start_time) as u32;
    pub const TRICKS_SCORED: u32 = offset_of!(ZTShowStateLayout, tricks_scored) as u32;
    pub const SATISFACTION_POSSIBLE: u32 = offset_of!(ZTShowStateLayout, satisfaction_possible) as u32;
    pub const SATISFACTION_EARNED: u32 = offset_of!(ZTShowStateLayout, satisfaction_earned) as u32;
    pub const SCRIPT_STATES: u32 = offset_of!(ZTShowStateLayout, script_states) as u32;
    pub const SCRIPT_STATE_COUNT: u32 = offset_of!(ZTShowStateLayout, script_state_count) as u32;
    pub const UNKNOWN_24: u32 = offset_of!(ZTShowStateLayout, unknown_24) as u32;
}

pub(crate) mod species_offsets {
    use super::SpeciesRecordLayout;
    use std::mem::offset_of;

    pub const UNIT_TYPE_ID: u32 = offset_of!(SpeciesRecordLayout, unit_type_id) as u32;
    pub const UNIT_LIST: u32 = offset_of!(SpeciesRecordLayout, unit_list) as u32;
    pub const CURRENT_SCRIPT_ID: u32 = offset_of!(SpeciesRecordLayout, current_script_id) as u32;
    pub const PENDING_SCRIPT_ID: u32 = offset_of!(SpeciesRecordLayout, pending_script_id) as u32;
    pub const NEEDS_DEFAULT_SCRIPT: u32 = offset_of!(SpeciesRecordLayout, needs_default_script) as u32;
    pub const TICKET_PRICE: u32 = offset_of!(SpeciesRecordLayout, ticket_price) as u32;
    pub const RECEIPTS_THIS_MONTH: u32 = offset_of!(SpeciesRecordLayout, receipts_this_month) as u32;
    pub const RECEIPTS_LAST_MONTH: u32 = offset_of!(SpeciesRecordLayout, receipts_last_month) as u32;
    pub const TOTAL_RECEIPTS: u32 = offset_of!(SpeciesRecordLayout, total_receipts) as u32;
    pub const ATTENDANCE_THIS_MONTH: u32 = offset_of!(SpeciesRecordLayout, attendance_this_month) as u32;
    pub const ATTENDANCE_LAST_MONTH: u32 = offset_of!(SpeciesRecordLayout, attendance_last_month) as u32;
    pub const TOTAL_ATTENDANCE: u32 = offset_of!(SpeciesRecordLayout, total_attendance) as u32;
    pub const FIRST_SCRIPT_DATE: u32 = offset_of!(SpeciesRecordLayout, first_script_date) as u32;
}
