use crate::ztshow::layout::info_offsets;
use crate::ztshow::layout::show_offsets;
use crate::ztshow::layout::species_offsets;
use crate::ztshow::layout::state_offsets;
use crate::util::function_at;
use openzt_detour::generated::{poolalloc::ALLOCATE as ALLOCATE_UNIT_ARRAY, msvc_crt::FREAD, standalone::WRITE_BYTES_TO_FILE, ztworldmgr::GET_GRANDSTANDS_UPKEEP};
use windows::Win32::Foundation::FILETIME;

use crate::{
    globals::globals,
    save_trailer,
    util::{get_from_memory, ref_from_memory, save_to_memory},
    ztshow::{assign_show, load_show, save_show},
};

use super::{
    attendance::{apply_engagement_sample, calculate_all_from_types, roll_monthly_totals},
    species_records::{clear_species_tree, collect_species_nodes, find_or_insert_species_node},
    schedule::{get_scheduled_show_keeper_type, get_scheduled_show_script},
    units::{add_show, free_unit_array_buffer, get_num_units, merge_registered_unit_types},
};

pub fn is_ready(this: u32) -> bool {
    get_scheduled_show_script(this);
    get_from_memory::<u8>(this + info_offsets::SHOW + show_offsets::STATE + state_offsets::READY) != 0
}

pub fn is_started(this: u32) -> bool {
    let scheduled = get_scheduled_show_script(this);
    if get_from_memory::<u8>(this + info_offsets::SHOW + show_offsets::STATE + state_offsets::STARTED) == 0 {
        return false;
    }
    get_from_memory::<u16>(this + info_offsets::SHOW + show_offsets::SCRIPT_ID) == scheduled
}

pub fn is_stopped(this: u32) -> bool {
    !is_ready(this) && !is_started(this)
}

pub fn has_keeper(this: u32) -> bool {
    let keeper_type = get_scheduled_show_keeper_type(this);
    get_num_units(this, keeper_type) > 0
}

pub fn needs_keeper(this: u32, unit_type_id: u32) -> bool {
    let keeper_type = get_scheduled_show_keeper_type(this);
    if unit_type_id != keeper_type {
        return false;
    }
    if get_num_units(this, unit_type_id) >= 1 {
        return false;
    }
    is_ready(this)
}

pub fn get_events(this: u32, arg: u32) {
    let field_0x70 = get_from_memory::<u16>(this + info_offsets::ID) as u32;
    let vtable = get_from_memory::<u32>(this);
    let slot = get_from_memory::<u32>(vtable + 0xc);
    let f: unsafe extern "thiscall" fn(u32, u32, u32, u32) = unsafe { function_at(slot) };
    unsafe { f(this, arg, field_0x70, 0x53) };
}

pub fn send_event(this: u32, event_id: u16, unused: u32, category: u8, value: u32, value2: u16, flag: u16) {
    let ai_mgr = globals().ztaimgr_ptr() as u32;
    if ai_mgr == 0 {
        return;
    }
    let target = ai_mgr + crate::ztaimgr::manager::aimgr_offsets::LISTENER;
    let field_0x70 = get_from_memory::<u16>(this + info_offsets::ID);
    let vtable = get_from_memory::<u32>(target);
    let slot = get_from_memory::<u32>(vtable + 0x4);
    let f: unsafe extern "thiscall" fn(u32, u16, u32, u8, u16, u32, u32, u16, u16) = unsafe { function_at(slot) };
    unsafe { f(target, event_id, unused, category, field_0x70, 0x53, value, value2, flag) };
}

pub fn listen(this: u32) {
    get_events(this, this + info_offsets::EVENTS);

    let target_id = get_from_memory::<u16>(this + info_offsets::ID) as u32;
    let mut cursor = get_from_memory::<u32>(this + info_offsets::EVENTS);
    if cursor == get_from_memory::<u32>(this + info_offsets::EVENTS + 4) {
        return;
    }
    loop {
        if get_from_memory::<u32>(cursor + 0xc) == target_id {
            match get_from_memory::<u16>(cursor + 0x16) {
                0x2714 => {
                    let ztshow = this + info_offsets::SHOW;
                    let vtable = get_from_memory::<u32>(ztshow);
                    let slot = get_from_memory::<u32>(vtable + 0x14);
                    let f: unsafe extern "thiscall" fn(u32) -> u32 = unsafe { function_at(slot) };
                    unsafe { f(ztshow) };
                }
                0x2716 => {
                    crate::ztshow::abort_show(this + info_offsets::SHOW);
                }
                _ => {}
            }
        }
        cursor += 0x1c;
        if cursor == get_from_memory::<u32>(this + info_offsets::EVENTS + 4) {
            break;
        }
    }
}

pub fn cleanup_events(this: u32) {
    let begin = get_from_memory::<u32>(this + info_offsets::EVENTS);
    save_to_memory(this + info_offsets::EVENTS + 4, begin);
}

pub fn enter_new_month(this: u32) {
    roll_monthly_totals(this);
    save_to_memory(this + info_offsets::UPKEEP_LAST_MONTH, get_from_memory::<f32>(this + info_offsets::UPKEEP_THIS_MONTH));

    let world = globals().ztworldmgr_ptr() as *const u32;
    let target_id = get_from_memory::<u16>(this + info_offsets::ID);
    let sample = unsafe { GET_GRANDSTANDS_UPKEEP.hooked()(world, target_id as i16) };
    apply_engagement_sample(this, sample);
}

pub fn update(this: u32) {
    listen(this);

    let ztshow = this + info_offsets::SHOW;
    let vtable = get_from_memory::<u32>(ztshow);
    let slot = get_from_memory::<u32>(vtable + 0xc);
    let f: unsafe extern "thiscall" fn(u32) = unsafe { function_at(slot) };
    unsafe { f(ztshow) };

    cleanup_events(this);

    save_to_memory(this + info_offsets::TOTAL_UPKEEP, get_from_memory::<f32>(this + info_offsets::TOTAL_UPKEEP) - get_from_memory::<f32>(this + info_offsets::UPKEEP_THIS_MONTH));
    let world = globals().ztworldmgr_ptr() as *const u32;
    let target_id = get_from_memory::<u16>(this + info_offsets::ID);
    let sample = unsafe { GET_GRANDSTANDS_UPKEEP.hooked()(world, target_id as i16) };
    apply_engagement_sample(this, sample);
}

pub fn set_show_info_id(this: u32, id: u16) -> bool {
    save_to_memory(this + info_offsets::ID, id);
    let ztshow = this + info_offsets::SHOW;
    let back_pointer: u32 = get_from_memory(ztshow + show_offsets::SHOW_INFO);
    if back_pointer == 0 || get_from_memory::<u16>(back_pointer + info_offsets::ID) != id {
        save_to_memory(ztshow + show_offsets::SHOW_INFO, this);
    }
    save_to_memory(ztshow + show_offsets::SHOW_INFO_ID, id);
    true
}

fn copy_species_value_fields(dest_node: u32, source_node: u32) {
    save_to_memory(dest_node + species_offsets::CURRENT_SCRIPT_ID, get_from_memory::<u16>(source_node + species_offsets::CURRENT_SCRIPT_ID));
    save_to_memory(dest_node + species_offsets::PENDING_SCRIPT_ID, get_from_memory::<u16>(source_node + species_offsets::PENDING_SCRIPT_ID));
    save_to_memory(dest_node + species_offsets::TICKET_PRICE, get_from_memory::<u32>(source_node + species_offsets::TICKET_PRICE));
    save_to_memory(dest_node + species_offsets::RECEIPTS_THIS_MONTH, get_from_memory::<u32>(source_node + species_offsets::RECEIPTS_THIS_MONTH));
    save_to_memory(dest_node + species_offsets::RECEIPTS_LAST_MONTH, get_from_memory::<u32>(source_node + species_offsets::RECEIPTS_LAST_MONTH));
    save_to_memory(dest_node + species_offsets::TOTAL_RECEIPTS, get_from_memory::<u32>(source_node + species_offsets::TOTAL_RECEIPTS));
    save_to_memory(dest_node + species_offsets::ATTENDANCE_THIS_MONTH, get_from_memory::<u32>(source_node + species_offsets::ATTENDANCE_THIS_MONTH));
    save_to_memory(dest_node + species_offsets::ATTENDANCE_LAST_MONTH, get_from_memory::<u32>(source_node + species_offsets::ATTENDANCE_LAST_MONTH));
    save_to_memory(dest_node + species_offsets::TOTAL_ATTENDANCE, get_from_memory::<u32>(source_node + species_offsets::TOTAL_ATTENDANCE));
    save_to_memory(dest_node + species_offsets::FIRST_SCRIPT_DATE, get_from_memory::<u32>(source_node + species_offsets::FIRST_SCRIPT_DATE));
    save_to_memory(dest_node + 0x44, get_from_memory::<u32>(source_node + 0x44));
}

pub fn update_from_load(this: u32, source: u32) {
    let mgr_ptr = globals().ztshowmgr_ptr();
    if mgr_ptr.is_null() {
        return;
    }

    save_to_memory(this + info_offsets::FREQUENCY, get_from_memory::<u32>(source + info_offsets::FREQUENCY));
    save_to_memory(this + info_offsets::SCHEDULE_INDEX, get_from_memory::<u32>(source + info_offsets::SCHEDULE_INDEX));

    merge_registered_unit_types(this, source);

    let source_header = get_from_memory::<u32>(source + info_offsets::SPECIES_MAP);
    let source_root = get_from_memory::<u32>(source_header + 4);
    let mut source_nodes = Vec::new();
    collect_species_nodes(source_root, &mut source_nodes);
    for source_node in source_nodes {
        let key = get_from_memory::<u32>(source_node + species_offsets::UNIT_TYPE_ID);
        let (dest_node, _was_inserted) = find_or_insert_species_node(this, key);
        copy_species_value_fields(dest_node, source_node);
    }

    let old_id = get_from_memory::<u16>(this + info_offsets::ID);
    save_to_memory(this + info_offsets::NEXT_SHOW_TIME, get_from_memory::<u32>(source + info_offsets::NEXT_SHOW_TIME));
    let new_id = get_from_memory::<u16>(source + info_offsets::ID);
    save_to_memory(this + info_offsets::ID, new_id);
    save_to_memory(this + info_offsets::UPKEEP_THIS_MONTH, get_from_memory::<u32>(source + info_offsets::UPKEEP_THIS_MONTH));
    save_to_memory(this + info_offsets::UPKEEP_LAST_MONTH, get_from_memory::<u32>(source + info_offsets::UPKEEP_LAST_MONTH));
    save_to_memory(this + info_offsets::TOTAL_UPKEEP, get_from_memory::<u32>(source + info_offsets::TOTAL_UPKEEP));
    save_to_memory(this + info_offsets::RECEIPTS_THIS_MONTH, get_from_memory::<u32>(source + info_offsets::RECEIPTS_THIS_MONTH));
    save_to_memory(this + info_offsets::RECEIPTS_LAST_MONTH, get_from_memory::<u32>(source + info_offsets::RECEIPTS_LAST_MONTH));
    save_to_memory(this + info_offsets::TOTAL_RECEIPTS, get_from_memory::<u32>(source + info_offsets::TOTAL_RECEIPTS));
    save_to_memory(this + info_offsets::ATTENDANCE_THIS_MONTH, get_from_memory::<u32>(source + info_offsets::ATTENDANCE_THIS_MONTH));
    save_to_memory(this + info_offsets::ATTENDANCE_LAST_MONTH, get_from_memory::<u32>(source + info_offsets::ATTENDANCE_LAST_MONTH));
    save_to_memory(this + info_offsets::TOTAL_ATTENDANCE, get_from_memory::<u32>(source + info_offsets::TOTAL_ATTENDANCE));

    assign_show(this + info_offsets::SHOW, source + info_offsets::SHOW);

    set_show_info_id(this, new_id);
    let mgr = unsafe { ref_from_memory::<super::super::mgr::ZTShowMgr>(mgr_ptr as u32) };
    mgr.register_show(this as *const u32, false);
    if old_id != new_id {
        let old_show = super::super::mgr::ZTShowMgr::get_show_info(old_id);
        if old_show != 0 {
            mgr.unregister_show(old_id, old_show as *const u32, false);
        }
    }
}

fn write_field(addr: u32, size: u32, file: *const i8) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(addr as *const u32, size, 1, file) == 1 }
}

fn read_field(addr: u32, size: u32, file: *const u32) -> bool {
    unsafe { FREAD.hooked()(addr as *const u32, size, 1, file as *const u8) == 1 }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn show_info_save(this: u32, file: *const i8) -> bool {
    let mut ok = write_field(this + info_offsets::FREQUENCY, 4, file);
    ok &= write_field(this + info_offsets::SCHEDULE_INDEX, 4, file);

    let begin = get_from_memory::<u32>(this + info_offsets::SPECIES_IDS);
    let end = get_from_memory::<u32>(this + info_offsets::SPECIES_IDS + 4);
    let show_count = (end - begin) >> 2;
    ok &= write_field(&show_count as *const u32 as u32, 4, file);
    let mut cursor = begin;
    while cursor != end {
        save_trailer::note(get_from_memory(cursor));
        ok &= write_field(cursor, 4, file);
        cursor += 4;
    }

    // Count the nodes actually in the tree rather than trusting the raw `+0x48` field (see
    // `show_state_save`): a count that differs from the records written misaligns the rest of the file.
    let header = get_from_memory::<u32>(this + info_offsets::SPECIES_MAP);
    let root = get_from_memory::<u32>(header + 4);
    let mut nodes = Vec::new();
    collect_species_nodes(root, &mut nodes);
    let node_count = nodes.len() as u32;
    ok &= write_field(&node_count as *const u32 as u32, 4, file);
    for node in nodes {
        save_trailer::note(get_from_memory(node + species_offsets::UNIT_TYPE_ID));
        ok &= write_field(node + species_offsets::UNIT_TYPE_ID, 4, file);
        ok &= write_field(node + species_offsets::CURRENT_SCRIPT_ID, 2, file);
        ok &= write_field(node + species_offsets::PENDING_SCRIPT_ID, 2, file);
        ok &= write_field(node + species_offsets::TICKET_PRICE, 4, file);
        ok &= write_field(node + species_offsets::RECEIPTS_THIS_MONTH, 4, file);
        ok &= write_field(node + species_offsets::RECEIPTS_LAST_MONTH, 4, file);
        ok &= write_field(node + species_offsets::TOTAL_RECEIPTS, 4, file);
        ok &= write_field(node + species_offsets::ATTENDANCE_THIS_MONTH, 4, file);
        ok &= write_field(node + species_offsets::ATTENDANCE_LAST_MONTH, 4, file);
        ok &= write_field(node + species_offsets::TOTAL_ATTENDANCE, 4, file);
        ok &= write_field(node + species_offsets::FIRST_SCRIPT_DATE, 8, file);
    }

    let ev_begin = get_from_memory::<u32>(this + info_offsets::EVENTS);
    let ev_end = get_from_memory::<u32>(this + info_offsets::EVENTS + 4);
    let ev_count = (ev_end - ev_begin) / 0x1c;
    ok &= write_field(&ev_count as *const u32 as u32, 4, file);
    let mut ev_cursor = ev_begin;
    while ev_cursor != ev_end {
        let saved = crate::bfevent::save_at(ev_cursor, file);
        ok &= saved;
        if !ok {
            return false;
        }
        ev_cursor += 0x1c;
    }

    ok &= write_field(this + info_offsets::NEXT_SHOW_TIME, 4, file);
    ok &= write_field(this + info_offsets::ID, 2, file);
    ok &= write_field(this + info_offsets::UPKEEP_THIS_MONTH, 4, file);
    ok &= write_field(this + info_offsets::UPKEEP_LAST_MONTH, 4, file);
    ok &= write_field(this + info_offsets::TOTAL_UPKEEP, 4, file);
    ok &= write_field(this + info_offsets::RECEIPTS_THIS_MONTH, 4, file);
    ok &= write_field(this + info_offsets::RECEIPTS_LAST_MONTH, 4, file);
    ok &= write_field(this + info_offsets::TOTAL_RECEIPTS, 4, file);
    ok &= write_field(this + info_offsets::ATTENDANCE_THIS_MONTH, 4, file);
    ok &= write_field(this + info_offsets::ATTENDANCE_LAST_MONTH, 4, file);
    ok &= write_field(this + info_offsets::TOTAL_ATTENDANCE, 4, file);

    let show_ok = save_show(this + info_offsets::SHOW, file);
    ok && show_ok
}

pub struct SpeciesRecord {
    pub current: u16,
    pub pending: u16,
    pub ticket_price: u32,
    pub receipts_current: u32,
    pub receipts_last: u32,
    pub receipts_total: u32,
    pub attendance_current: u32,
    pub attendance_last: u32,
    pub attendance_total: u32,
    pub filetime_low: u32,
    pub filetime_high: u32,
}

impl SpeciesRecord {
    pub fn defaulted(current: u16, filetime_low: u32, filetime_high: u32) -> Self {
        SpeciesRecord {
            current,
            pending: 0xffff,
            ticket_price: 0,
            receipts_current: 0,
            receipts_last: 0,
            receipts_total: 0,
            attendance_current: 0,
            attendance_last: 0,
            attendance_total: 0,
            filetime_low,
            filetime_high,
        }
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn show_info_load(this: u32, file: *const u32, version: u32) -> bool {
    let mut ok = read_field(this + info_offsets::FREQUENCY, 4, file);
    ok &= read_field(this + info_offsets::SCHEDULE_INDEX, 4, file);

    let mut show_count: u32 = 0;
    ok &= read_field(&mut show_count as *mut u32 as u32, 4, file);

    let old_begin = get_from_memory::<u32>(this + info_offsets::SPECIES_IDS);
    if old_begin != 0 {
        let old_cap_end = get_from_memory::<u32>(this + info_offsets::SPECIES_IDS + 8);
        free_unit_array_buffer(old_begin, old_cap_end - old_begin);
    }
    save_to_memory(this + info_offsets::SPECIES_IDS, 0u32);
    save_to_memory(this + info_offsets::SPECIES_IDS + 4, 0u32);
    save_to_memory(this + info_offsets::SPECIES_IDS + 8, 0u32);
    for _ in 0..show_count {
        let mut id: u32 = 0;
        ok &= read_field(&mut id as *mut u32 as u32, 4, file);
        add_show(this, save_trailer::remap(id));
    }

    if version < 99 {
        let mut legacy_count: u32 = 0;
        ok &= read_field(&mut legacy_count as *mut u32 as u32, 4, file);
        for _ in 0..legacy_count {
            let mut discard_a: u32 = 0;
            let mut discard_b: u32 = 0;
            ok &= read_field(&mut discard_a as *mut u32 as u32, 4, file);
            ok &= read_field(&mut discard_b as *mut u32 as u32, 4, file);
        }
    }

    let mut node_count: u32 = 0;
    ok &= read_field(&mut node_count as *mut u32 as u32, 4, file);

    if get_from_memory::<u32>(this + info_offsets::SPECIES_COUNT) != 0 {
        clear_species_tree(this);
    }

    for _ in 0..node_count {
        let mut unit_type_id: u32 = 0;
        ok &= read_field(&mut unit_type_id as *mut u32 as u32, 4, file);

        let mut current: u16 = 0;
        ok &= read_field(&mut current as *mut u16 as u32, 2, file);

        let record = if version < 99 {
            let mut date = FILETIME::default();
            let ticks = globals().ztgamemgr().get_date();
            date.dwLowDateTime = ticks as u32;
            date.dwHighDateTime = (ticks >> 32) as u32;
            SpeciesRecord::defaulted(current, date.dwLowDateTime, date.dwHighDateTime)
        } else {
            let mut pending: u16 = 0;
            ok &= read_field(&mut pending as *mut u16 as u32, 2, file);
            let mut ticket_price: u32 = 0;
            ok &= read_field(&mut ticket_price as *mut u32 as u32, 4, file);
            let mut receipts_current: u32 = 0;
            ok &= read_field(&mut receipts_current as *mut u32 as u32, 4, file);
            let mut receipts_last: u32 = 0;
            ok &= read_field(&mut receipts_last as *mut u32 as u32, 4, file);
            let mut receipts_total: u32 = 0;
            ok &= read_field(&mut receipts_total as *mut u32 as u32, 4, file);
            let mut attendance_current: u32 = 0;
            ok &= read_field(&mut attendance_current as *mut u32 as u32, 4, file);
            let mut attendance_last: u32 = 0;
            ok &= read_field(&mut attendance_last as *mut u32 as u32, 4, file);
            let mut attendance_total: u32 = 0;
            ok &= read_field(&mut attendance_total as *mut u32 as u32, 4, file);
            let mut filetime_low: u32 = 0;
            ok &= read_field(&mut filetime_low as *mut u32 as u32, 4, file);
            let mut filetime_high: u32 = 0;
            ok &= read_field(&mut filetime_high as *mut u32 as u32, 4, file);
            SpeciesRecord {
                current,
                pending,
                ticket_price,
                receipts_current,
                receipts_last,
                receipts_total,
                attendance_current,
                attendance_last,
                attendance_total,
                filetime_low,
                filetime_high,
            }
        };

        let (node, _was_inserted) = find_or_insert_species_node(this, save_trailer::remap(unit_type_id));
        save_to_memory(node + species_offsets::CURRENT_SCRIPT_ID, record.current);
        save_to_memory(node + species_offsets::PENDING_SCRIPT_ID, record.pending);
        save_to_memory(node + species_offsets::TICKET_PRICE, record.ticket_price);
        save_to_memory(node + species_offsets::RECEIPTS_THIS_MONTH, record.receipts_current);
        save_to_memory(node + species_offsets::RECEIPTS_LAST_MONTH, record.receipts_last);
        save_to_memory(node + species_offsets::TOTAL_RECEIPTS, record.receipts_total);
        save_to_memory(node + species_offsets::ATTENDANCE_THIS_MONTH, record.attendance_current);
        save_to_memory(node + species_offsets::ATTENDANCE_LAST_MONTH, record.attendance_last);
        save_to_memory(node + species_offsets::TOTAL_ATTENDANCE, record.attendance_total);
        save_to_memory(node + species_offsets::FIRST_SCRIPT_DATE, record.filetime_low);
        save_to_memory(node + 0x44, record.filetime_high);
    }

    if version > 0x60 {
        let ev_begin = get_from_memory::<u32>(this + info_offsets::EVENTS);
        save_to_memory(this + info_offsets::EVENTS + 4, ev_begin);

        let mut ev_count: u32 = 0;
        ok &= read_field(&mut ev_count as *mut u32 as u32, 4, file);

        if ev_count != 0 {
            let buf = unsafe { ALLOCATE_UNIT_ARRAY.original()(ev_count * 0x1c) as u32 };
            for i in 0..ev_count {
                let slot = buf + i * 0x1c;
                crate::bfevent::construct_at(slot);
                let loaded = crate::bfevent::load_at(slot, file, version);
                ok &= loaded;
                if !ok {
                    return false;
                }
            }
            save_to_memory(this + info_offsets::EVENTS, buf);
            save_to_memory(this + info_offsets::EVENTS + 4, buf + ev_count * 0x1c);
            save_to_memory(this + info_offsets::EVENTS + 8, buf + ev_count * 0x1c);
        }

        ok &= read_field(this + info_offsets::NEXT_SHOW_TIME, 4, file);
        ok &= read_field(this + info_offsets::ID, 2, file);
    }

    if version > 0x68 {
        ok &= read_field(this + info_offsets::UPKEEP_THIS_MONTH, 4, file);
        ok &= read_field(this + info_offsets::UPKEEP_LAST_MONTH, 4, file);
        ok &= read_field(this + info_offsets::TOTAL_UPKEEP, 4, file);
    }

    if version < 0x6a {
        calculate_all_from_types(this);
    } else {
        ok &= read_field(this + info_offsets::RECEIPTS_THIS_MONTH, 4, file);
        ok &= read_field(this + info_offsets::RECEIPTS_LAST_MONTH, 4, file);
        ok &= read_field(this + info_offsets::TOTAL_RECEIPTS, 4, file);
        ok &= read_field(this + info_offsets::ATTENDANCE_THIS_MONTH, 4, file);
        ok &= read_field(this + info_offsets::ATTENDANCE_LAST_MONTH, 4, file);
        ok &= read_field(this + info_offsets::TOTAL_ATTENDANCE, 4, file);
    }

    let show_ok = load_show(this + info_offsets::SHOW, file, version);
    ok && show_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_show_info() -> [u8; 0xa8] {
        [0u8; 0xa8]
    }

    #[test]
    fn is_ready_reads_field_0x22_when_schedule_is_empty() {
        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        assert!(!is_ready(this));
        save_to_memory(this + 0x22, 1u8);
        assert!(is_ready(this));
    }

    #[test]
    fn is_started_requires_flag_and_matching_current_script_id() {
        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        assert!(!is_started(this));

        save_to_memory(this + 0x23, 1u8);
        save_to_memory(this + 0x8, 5u16);
        assert!(!is_started(this));

        save_to_memory(this + 0x8, 0u16);
        assert!(is_started(this));
    }

    #[test]
    fn is_stopped_is_true_only_when_neither_ready_nor_started() {
        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        assert!(is_stopped(this));

        save_to_memory(this + 0x22, 1u8);
        assert!(!is_stopped(this));

        save_to_memory(this + 0x22, 0u8);
        save_to_memory(this + 0x23, 1u8);
        save_to_memory(this + 0x8, 0u16);
        assert!(!is_stopped(this));
    }
}
