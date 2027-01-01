use crate::ztshow::layout::info_offsets;
use crate::ztshow::layout::show_offsets;
use crate::ztshow::layout::species_offsets;
use crate::{
    globals::globals,
    util::{ftol_low32, get_from_memory, save_to_memory},
};

use super::species_records::{collect_species_nodes, find_or_insert_species_node};

const FILETIME_TICKS_PER_DAY: u64 = 864_000_000_000;

/// `ZTShowInfo::setAdmission` (`0x0046ec56`): sets the per-species admission price at `node+0x24`.
pub fn set_admission(this: u32, price: f32, unit_type_id: u32) {
    let (node, _was_inserted) = find_or_insert_species_node(this, unit_type_id);
    save_to_memory(node + species_offsets::TICKET_PRICE, price);
}

/// `ZTShowInfo::getAdmission` (`0x00474f67`): returns the per-species admission price at `node+0x24`.
pub fn get_admission(this: u32, unit_type_id: u32) -> f32 {
    let (node, _was_inserted) = find_or_insert_species_node(this, unit_type_id);
    get_from_memory::<f32>(node + species_offsets::TICKET_PRICE)
}

/// `ZTShowInfo::getMonthsOperating` (`0x00474d1f`): months elapsed since the current species' `ZTShowUnitTypeInfo`
/// start date (`node+0x40..0x48`), computed as `((int)((float)(int)((now - start) / 864_000_000_000) + 29.9f32)) / 30`
/// clamped to at least `1`.
pub fn get_months_operating(this: u32) -> i32 {
    let now_ticks = globals().ztgamemgr().get_date();
    let unit_type_id = get_from_memory::<u32>(this + info_offsets::SHOW + show_offsets::SPECIES_TYPE_ID);
    let (node, _was_inserted) = find_or_insert_species_node(this, unit_type_id);
    let start_lo = get_from_memory::<u32>(node + species_offsets::FIRST_SCRIPT_DATE);
    let start_hi = get_from_memory::<u32>(node + 0x44);
    let start_ticks = ((start_hi as u64) << 32) | (start_lo as u64);
    let days = (now_ticks.wrapping_sub(start_ticks) / FILETIME_TICKS_PER_DAY) as u32 as i32;
    let total_days = ftol_low32((days as f32) + 29.9f32);
    (total_days / 30).max(1)
}

/// `ZTShowInfo::getAverageReceipts` (`0x00474e4a`): total receipts (`this+0x9c`) divided by months operating.
pub fn get_average_receipts(this: u32) -> f32 {
    let months = get_months_operating(this);
    get_from_memory::<f32>(this + info_offsets::TOTAL_RECEIPTS) / (months as f32)
}

/// `ZTShowInfo::getAverageAttendance` (`0x00474e76`): total attendance (`this+0x84`) divided by months operating.
pub fn get_average_attendance(this: u32) -> i32 {
    let months = get_months_operating(this);
    get_from_memory::<i32>(this + info_offsets::TOTAL_ATTENDANCE) / months
}

/// `ZTShowInfo::getAverageUpkeep` (`0x00474ea0`): total upkeep (`this+0x90`) divided by months operating.
pub fn get_average_upkeep(this: u32) -> f32 {
    let months = get_months_operating(this);
    get_from_memory::<f32>(this + info_offsets::TOTAL_UPKEEP) / (months as f32)
}

pub fn increment_attendance(this: u32, amount: i32) {
    let (node, _was_inserted) = find_or_insert_species_node(this, get_from_memory::<u32>(this + info_offsets::SHOW + show_offsets::SPECIES_TYPE_ID));
    save_to_memory(node + species_offsets::ATTENDANCE_THIS_MONTH, get_from_memory::<i32>(node + species_offsets::ATTENDANCE_THIS_MONTH).wrapping_add(amount));
    save_to_memory(node + species_offsets::TOTAL_ATTENDANCE, get_from_memory::<i32>(node + species_offsets::TOTAL_ATTENDANCE).wrapping_add(amount));
    save_to_memory(this + info_offsets::ATTENDANCE_THIS_MONTH, get_from_memory::<i32>(this + info_offsets::ATTENDANCE_THIS_MONTH).wrapping_add(amount));
    save_to_memory(this + info_offsets::TOTAL_ATTENDANCE, get_from_memory::<i32>(this + info_offsets::TOTAL_ATTENDANCE).wrapping_add(amount));
}

pub fn increment_receipts(this: u32, amount: f32) {
    let (node, _was_inserted) = find_or_insert_species_node(this, get_from_memory::<u32>(this + info_offsets::SHOW + show_offsets::SPECIES_TYPE_ID));
    save_to_memory(node + species_offsets::RECEIPTS_THIS_MONTH, get_from_memory::<f32>(node + species_offsets::RECEIPTS_THIS_MONTH) + amount);
    save_to_memory(node + species_offsets::TOTAL_RECEIPTS, get_from_memory::<f32>(node + species_offsets::TOTAL_RECEIPTS) + amount);
    save_to_memory(this + info_offsets::RECEIPTS_THIS_MONTH, get_from_memory::<f32>(this + info_offsets::RECEIPTS_THIS_MONTH) + amount);
    save_to_memory(this + info_offsets::TOTAL_RECEIPTS, get_from_memory::<f32>(this + info_offsets::TOTAL_RECEIPTS) + amount);
}

/// `ZTShowInfo::calculateAllFromTypes` (`0x0048a1d7`): rebuilds the instance totals as the sums of the per-unit-type
/// records, added in ascending key order.
pub fn calculate_all_from_types(this: u32) {
    let header = get_from_memory::<u32>(this + info_offsets::SPECIES_MAP);
    let mut nodes = Vec::new();
    collect_species_nodes(get_from_memory::<u32>(header + 4), &mut nodes);

    for field in [0x94, 0x98, 0x9c] {
        save_to_memory(this + field, 0f32);
    }
    for field in [0x7c, 0x80, 0x84] {
        save_to_memory(this + field, 0i32);
    }
    // Each sum is one `f32 + f32`, which rounds the same under vanilla's 24-bit x87 precision.
    for node in nodes {
        for (total, value) in [(0x94, 0x28), (0x98, 0x2c), (0x9c, 0x30)] {
            save_to_memory(this + total, get_from_memory::<f32>(node + value) + get_from_memory::<f32>(this + total));
        }
        for (total, value) in [(0x7c, 0x34), (0x80, 0x38), (0x84, 0x3c)] {
            save_to_memory(this + total, get_from_memory::<i32>(this + total).wrapping_add(get_from_memory::<i32>(node + value)));
        }
    }
}

pub(crate) fn apply_engagement_sample(this: u32, sample: f32) {
    save_to_memory(this + info_offsets::UPKEEP_THIS_MONTH, sample);
    save_to_memory(this + info_offsets::TOTAL_UPKEEP, sample + get_from_memory::<f32>(this + info_offsets::TOTAL_UPKEEP));
}

pub(crate) fn roll_monthly_totals(this: u32) {
    save_to_memory(this + info_offsets::RECEIPTS_LAST_MONTH, get_from_memory::<f32>(this + info_offsets::RECEIPTS_THIS_MONTH));
    save_to_memory(this + info_offsets::ATTENDANCE_LAST_MONTH, get_from_memory::<i32>(this + info_offsets::ATTENDANCE_THIS_MONTH));
    save_to_memory(this + info_offsets::ATTENDANCE_THIS_MONTH, 0i32);
    save_to_memory(this + info_offsets::RECEIPTS_THIS_MONTH, 0f32);

    let header = get_from_memory::<u32>(this + info_offsets::SPECIES_MAP);
    let root = get_from_memory::<u32>(header + 4);
    let mut nodes = Vec::new();
    collect_species_nodes(root, &mut nodes);
    for node in nodes {
        let attendance = get_from_memory::<i32>(node + species_offsets::ATTENDANCE_THIS_MONTH);
        save_to_memory(node + species_offsets::ATTENDANCE_THIS_MONTH, 0i32);
        save_to_memory(node + species_offsets::ATTENDANCE_LAST_MONTH, attendance);
        let receipts = get_from_memory::<f32>(node + species_offsets::RECEIPTS_THIS_MONTH);
        save_to_memory(node + species_offsets::RECEIPTS_LAST_MONTH, receipts);
        save_to_memory(node + species_offsets::RECEIPTS_THIS_MONTH, 0f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_show_info() -> [u8; 0xa8] {
        [0u8; 0xa8]
    }

    #[test]
    fn increment_attendance_accumulates_into_node_counters_and_instance_totals() {
        let mut header_buf = [0u8; 0xc];
        let header = header_buf.as_mut_ptr() as u32;
        let mut node_buf = [0u8; 0x48];
        let node = node_buf.as_mut_ptr() as u32;
        save_to_memory(header + 0x4, node);
        save_to_memory(node + 0x10, 42u32);

        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        save_to_memory(this + 0x44, header);
        save_to_memory(this + 0xc, 42u32);
        save_to_memory(node + 0x34, 100i32);
        save_to_memory(node + 0x3c, 200i32);
        save_to_memory(this + 0x7c, 300i32);
        save_to_memory(this + 0x84, 400i32);

        increment_attendance(this, 5);
        increment_attendance(this, 3);
        increment_attendance(this, -2);

        assert_eq!(get_from_memory::<i32>(node + 0x34), 106);
        assert_eq!(get_from_memory::<i32>(node + 0x3c), 206);
        assert_eq!(get_from_memory::<i32>(this + 0x7c), 306);
        assert_eq!(get_from_memory::<i32>(this + 0x84), 406);
        assert_eq!(get_from_memory::<u32>(this + 0x44), header);
        assert_eq!(get_from_memory::<u32>(this + 0x48), 0);
    }

    #[test]
    fn increment_attendance_wraps_like_vanillas_raw_dword_add() {
        let mut header_buf = [0u8; 0xc];
        let header = header_buf.as_mut_ptr() as u32;
        let mut node_buf = [0u8; 0x48];
        let node = node_buf.as_mut_ptr() as u32;
        save_to_memory(header + 0x4, node);
        save_to_memory(node + 0x10, 7u32);

        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        save_to_memory(this + 0x44, header);
        save_to_memory(this + 0xc, 7u32);
        save_to_memory(this + 0x7c, i32::MAX);

        increment_attendance(this, 1);

        assert_eq!(get_from_memory::<i32>(this + 0x7c), i32::MIN);
    }

    #[test]
    fn increment_receipts_accumulates_float_fields() {
        let mut header_buf = [0u8; 0xc];
        let header = header_buf.as_mut_ptr() as u32;
        let mut node_buf = [0u8; 0x48];
        let node = node_buf.as_mut_ptr() as u32;
        save_to_memory(header + 0x4, node);
        save_to_memory(node + 0x10, 42u32);

        let mut buf = fake_show_info();
        let this = buf.as_mut_ptr() as u32;
        save_to_memory(this + 0x44, header);
        save_to_memory(this + 0xc, 42u32);
        save_to_memory(node + 0x28, 10.5f32);
        save_to_memory(node + 0x30, 20.25f32);
        save_to_memory(this + 0x94, 30.5f32);
        save_to_memory(this + 0x9c, 40.75f32);

        increment_receipts(this, 2.5);
        increment_receipts(this, 0.75);

        assert_eq!(get_from_memory::<f32>(node + 0x28), 13.75);
        assert_eq!(get_from_memory::<f32>(node + 0x30), 23.5);
        assert_eq!(get_from_memory::<f32>(this + 0x94), 33.75);
        assert_eq!(get_from_memory::<f32>(this + 0x9c), 44.0);
        assert_eq!(get_from_memory::<u32>(this + 0x44), header);
    }
}
