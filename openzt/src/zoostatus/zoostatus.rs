//! `ZooStatus` reimplementation. `ZooStatus` is the finance/rating tracker
//! `ZTGameMgr` embeds **inline** (not by pointer) at `this+0x10` - it has no vtable, no destructor and
//! no separate constructor (`ZooStatus::init` does 100% of construction plus config-driven `override`
//! at its tail), and it never allocates/frees anything of its own, so none of `CLAUDE.md`'s
//! cross-allocator hazards apply here - the entire risk surface is getting the byte layout right.
//!
//! Every offset below comes from reading `ZooStatus_init.asm`, `_save.c`/`.asm`, `_calculateSums.asm`
//! and every `spend*`/`refund*`/`increase*`/`buyPeopleFood`/`changeEndowmentMembers`/`newguestChecks`/
//! `messageChecks`/`ratingChecks`/`fCreateGuest`/`fGrantDonation`/`setAdultAdmissionPrice`/`showPrices`
//! `.asm` directly (see the plan's "Struct layout" section for the full derivation and per-offset
//! default-value table) - none of it is re-derived here. Fields without a resolved semantic role yet
//! are left as sized-but-unnamed padding; later stages (per the plan's staging) name them as the
//! methods that own them get ported.
//!
//! **Correction to previously-shipped code, applied here**: `ztgamemgr.rs`'s old embedded-view struct
//! asserted `size_of() == 0x1150` and named the field at `+0x44` `num_guests`. The size assertion was
//! wrong - `init.asm`/`calculateSums.asm` confirm real fields through `+0x117c` (struct size at least
//! `0x1180`, see [`ZooStatus`]'s tail fields below). The `+0x44` rename went through two rounds: a
//! Stage-0/Stage-4 pass first renamed it `escaped_animal_tile_count` (reasoning it was an
//! escape-condition counter, not a guest headcount), then Stage 5's full `calculateSums.asm` read
//! overturned *that* - it's incremented once per live tile whose entity passes the `ZTGuestType` check,
//! i.e. it genuinely is guest-related after all. See [`ZooStatus::guest_tile_count`]'s own doc comment
//! for the full evidence trail; `ZTGameMgr`'s own mirrored copy is renamed to match.

use crate::game_rand::rand;
use crate::util::function_at;
use std::{ffi::{c_void, CStr}, mem};

use openzt_detour::generated::{
    bfapp::LOAD_STRING,
    bfinternat::SET_MONEY_TEXT_1,
    bfuimgr::{DISPLAY_MESSAGE_0, DISPLAY_MESSAGE_1},
    standalone::{DEALLOCATE, TIME, WRITE_BYTES_TO_FILE},
};
use openzt_configparser::ini::Ini;
use tracing::error;
use glam::i32::IVec3;

use crate::{
    bfconfigfile,
    globals::{get_module_base, globals},
    pool_vec::PoolVec,
    ui_leaves,
    util::{get_from_memory, ref_from_memory, save_to_memory, virtual_method, write_live_ptr},
    vanilla_string::VanillaString,
    write_live,
    zthabitatmgr::ZTHabitat,
    vanilla_vector::VanillaFloatVector,
};

/// Windows `FILETIME` for `2000-01-01 00:00:00.000 UTC` (145,731 days after 1601-01-01 in 100 ns ticks).
pub(crate) const OLD_DATE_FILETIME: i64 = 0x01bf_53eb_256d_4000;

/// `getOldDate` (`0x004c2bb9`): returns the fixed Windows `FILETIME` for `2000-01-01 00:00:00 UTC`.
pub(crate) fn get_old_date() -> i64 {
    OLD_DATE_FILETIME
}

const STAFF_TAG_RVA: u32 = 0x0063_8710 - 0x40_0000;
const KEEPER_TAG_RVA: u32 = 0x0063_8760 - 0x40_0000;
const GUIDE_TAG_RVA: u32 = 0x0063_8770 - 0x40_0000;
const MAINT_TAG_RVA: u32 = 0x0063_8780 - 0x40_0000;
const HELICOPTER_TAG_RVA: u32 = 0x0063_8790 - 0x40_0000;
const STAFF_WAGE_SLOT: u32 = 0x314;
const RAND_SEED_RVA: u32 = 0x0063_8060 - 0x40_0000;
/// `0.01f64` at `0x00635048`, multiplied on x87 in `ZooStatus::financeChecks`.
const ENDOWMENT_PERCENT_SCALE: f64 = 0.01;

/// Computes `((roll * spread * 0.01) + low) * members` on the x87 stack, matching `0x0048401c..0x00484036`.
fn compute_endowment_gift(roll: i32, spread: f32, low: i32, members: f32) -> f32 {
    #[repr(C)]
    struct Args {
        roll: i32,
        spread: f32,
        scale: f64,
        low: i32,
        members: f32,
        out: f32,
    }
    let mut args = Args {
        roll,
        spread,
        scale: ENDOWMENT_PERCENT_SCALE,
        low,
        members,
        out: 0.0,
    };
    unsafe {
        core::arch::asm!(
            "fild dword ptr [{p}]",
            "fmul dword ptr [{p} + 4]",
            "fmul qword ptr [{p} + 8]",
            "fiadd dword ptr [{p} + 16]",
            "fmul dword ptr [{p} + 20]",
            "fstp dword ptr [{p} + 24]",
            p = in(reg) &mut args,
            options(nostack),
        );
    }
    args.out
}

/// `ZooStatus::financeChecks` (`0x00483f11`): monthly endowment attrition & gift income, rolling month/year
/// finance-history cursors, monthly habitat/show/building rollover, staff wages, and building upkeep.
impl ZooStatus {
    pub fn finance_checks(&self) {
        let base = get_module_base("zoo.exe") as u32;
        let this_addr = self as *const Self as u32;

        write_live!(self, finance_check_pending, false);

        // Reseed the CRT/game LCG from `time(NULL)`, matching `0x00483f23..0x00483f35`.
        let seed = unsafe { TIME.original()(std::ptr::null()) } as u32;
        save_to_memory(base + RAND_SEED_RVA, seed);

        // Endowment member attrition: each member rolls `[0..=100] - membership_join_factor > zoo_rating_current`.
        let mut lost = 0i32;
        let initial_members = get_from_memory::<f32>(this_addr + 0x1128);
        if 0.0f32 < initial_members {
            let mut i = 0i32;
            loop {
                let roll = (crate::game_rand::next() as i32) % 101;
                if roll - self.membership_join_factor > self.zoo_rating_current {
                    lost += 1;
                }
                i += 1;
                if (i as f32) < get_from_memory::<f32>(this_addr + 0x1128) {
                    continue;
                }
                break;
            }
        }
        self.change_endowment_members(-lost);

        // Endowment gift income for remaining members.
        let members = get_from_memory::<f32>(this_addr + 0x1128);
        if members > 0.0f32 {
            let mut spread = (self.endowment_gift_high - self.endowment_gift_low) as f32;
            if spread < 0.0f32 {
                spread = 0.0f32;
            }
            let roll = (crate::game_rand::next() as i32) % 101;
            let gift = compute_endowment_gift(roll, spread, self.endowment_gift_low, members);
            let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
            let game_mgr = unsafe { ref_from_memory::<crate::ztgamemgr::ZTGameMgr>(game_mgr_ptr as *const u32) };
            let live_zoo_status = unsafe { ref_from_memory::<ZooStatus>((game_mgr_ptr + GAME_MGR_ZOO_STATUS) as *const u32) };
            live_zoo_status.increase_endowment(gift);
            game_mgr.add_cash(gift);
        }

        // Advance month cursor (1..=12), wrapping year cursor (0..=19) and clearing the new year/month columns.
        let next_month = self.current_month_index + 1;
        write_live!(self, current_month_index, next_month);
        if next_month > 12 {
            write_live!(self, current_month_index, 1);
            let mut next_year = self.current_year_index + 1;
            if next_year >= 20 {
                next_year = 0;
            }
            write_live!(self, current_year_index, next_year);
            for row in 0..31u32 {
                let col = self.current_year_index as u32;
                save_to_memory(this_addr + 0x724 + (row * 20 + col) * 4, 0u32);
            }
        }
        for row in 0..31u32 {
            let month = self.current_month_index as u32;
            save_to_memory(this_addr + (0x54 + row * 12 + month) * 4, 0u32);
        }
        let month = self.current_month_index as u32;
        let flat_4 = get_from_memory::<u32>(this_addr + 0x10e4);
        save_to_memory(this_addr + 0x5d0 + month * 4, flat_4);

        // Monthly rollovers for habitats, shows, and buildings.
        unsafe { &*globals().zthabitatmgr_ptr() }.enter_new_month();
        crate::ztshow::mgr::ztshowmgr::ZTShowMgr::enter_new_month();

        let buildings = crate::ztunit::building_list::BuildingList::named_text(b"building");
        let mut total_upkeep = 0.0f32;
        for building_ptr in buildings.buildings() {
            let building = crate::ztbuilding::ZTBuilding(building_ptr);
            building.enter_new_month();
            total_upkeep += building.upkeep();
        }

        // Monthly wages for every live staff entity.
        let game_mgr_ptr = globals().ztgamemgr_ptr() as u32;
        let game_mgr = unsafe { ref_from_memory::<crate::ztgamemgr::ZTGameMgr>(game_mgr_ptr as *const u32) };
        let zoo_status = unsafe { ref_from_memory::<ZooStatus>((game_mgr_ptr + GAME_MGR_ZOO_STATUS) as *const u32) };
        let world = globals().ztworldmgr_ptr() as u32;
        let mut cur: u32 = get_from_memory(world + 0x80);
        while cur != get_from_memory::<u32>(world + 0x84) {
            let entity: u32 = get_from_memory(cur);
            if entity != 0 && crate::type_setters::is_cast_class(get_from_memory(entity + 0x128), STAFF_TAG_RVA) {
                let get_wage = unsafe { virtual_method::<unsafe extern "thiscall" fn(u32) -> f32>(entity, STAFF_WAGE_SLOT) };
                let wage = unsafe { get_wage(entity) };
                let etype: u32 = get_from_memory(entity + 0x128);
                let paid = if crate::type_setters::is_cast_class(etype, KEEPER_TAG_RVA)
                    || crate::type_setters::is_cast_class(etype, HELICOPTER_TAG_RVA)
                {
                    zoo_status.spend_keeper_wages_1(wage);
                    true
                } else if crate::type_setters::is_cast_class(etype, GUIDE_TAG_RVA) {
                    zoo_status.spend_guide_wages(wage);
                    true
                } else if crate::type_setters::is_cast_class(etype, MAINT_TAG_RVA) {
                    zoo_status.spend_maint_wages(wage);
                    true
                } else {
                    false
                };
                if paid {
                    game_mgr.subtract_cash(wage);
                }
            }
            cur = cur.wrapping_add(4);
        }

        zoo_status.spend_building_upkeep(total_upkeep);
        game_mgr.subtract_cash(total_upkeep);
    }
}

/// What `fCreateGuest` reads outside `ZooStatus`: the world manager's embedded map and its virtual methods, the map's
/// size, a tile's position and flags, and the new guest's fields.
const WORLD_MAP: u32 = 0x8;
const WORLD_FIND_TYPES_SLOT: u32 = 0x14;
const WORLD_ADD_ENTITY_SLOT: u32 = 0x18;
const MAP_SIZE_X: u32 = 0x2c;
const MAP_SIZE_Y: u32 = 0x30;
const TILE_POSITION: u32 = 0x34;
const TILE_FLAGS: u32 = 0x83;
const TILE_GUESTS_ARRIVE: u8 = 0x8;
const TILE_CENTRE: i32 = 0x20;
const TYPE_CREATE_SLOT: u32 = 0x24;
const ENTITY_SCREEN_POSITION: u32 = 0xb4;
const GUEST_IS_CHILD: u32 = 0x324;
const GAME_MGR_ZOO_STATUS: u32 = 0x10;
/// The float at `0x630d54`.
const CHILD_PRICE_FACTOR: f32 = 0.5;
/// The arrival counts `fCreateGuest` keeps beside the ones `increaseAdmissions` writes.
const MONTHLY_ARRIVALS: u32 = 0x630;
const YEARLY_ARRIVALS: u32 = 0xf44;
const TOTAL_ARRIVALS: u32 = 0x113c;

/// Vanilla-layout-compatible view of `ZooStatus`, embedded inline inside `ZTGameMgr` at `+0x10`. Pure
/// scalars and fixed-size arrays - no STL containers, see the module doc comment.
#[derive(Debug)]
#[repr(C)]
pub struct ZooStatus {
    /// **Resolved (Stage 6)**: `override`'s `[checks]` section reads `rating`/`message`/`newguest` (in
    /// that order) straight into these three offsets via `BFConfigFile::getInt` - confirmed against the
    /// real shipped `economy.cfg` (`config.ztd`), whose `[checks]` block is
    /// `rating=4000`/`message=10000`/`newguest=2000`/`finance=360000`. [`Self::update`]'s own dispatch
    /// (`self.field_0xc > self.config_budget_0x00`, etc.) already treats these as tick-count intervals a
    /// paired elapsed-ticks accumulator is compared against, not budgets - this pass's real config-file
    /// evidence confirms that reading and overturns this field's original "starting
    /// research/marketing/wage budget" guess. Default `10000` (`init.asm`, confirmed integer via a plain
    /// `MOV` with no FPU instruction), overridden by `override` whenever a real config is supplied. Not
    /// part of `save`/`load`'s field list.
    pub(crate) rating_check_interval: i32, // 0x00
    /// See [`Self::rating_check_interval`] - `override`'s `[checks]`/`message` key.
    pub(crate) message_check_interval: i32, // 0x04
    /// See [`Self::rating_check_interval`] - `override`'s `[checks]`/`newguest` key. (The real
    /// `economy.cfg`'s fourth `[checks]` key, `finance`, is read by `financeChecks` itself, which stays a
    /// vanilla call-through in this plan - not this struct's concern yet.)
    pub(crate) newguest_check_interval: i32, // 0x08
    /// Saved/loaded (`save.c`'s `field_0xc`). [`Self::update`] increments this by `delta` every tick and
    /// compares it against [`Self::rating_check_interval`] to decide whether `ratingChecks` is due -
    /// [`Self::rating_checks`] resets it back to `0` once it runs.
    pub(crate) rating_check_elapsed: i32, // 0x0c
    /// See [`Self::rating_check_elapsed`] - paired with [`Self::message_check_interval`];
    /// [`Self::message_checks`] resets it.
    pub(crate) message_check_elapsed: i32, // 0x10
    /// See [`Self::rating_check_elapsed`] - paired with [`Self::newguest_check_interval`];
    /// [`Self::newguest_checks`] resets it.
    pub(crate) newguest_check_elapsed: i32, // 0x14
    /// Saved/loaded, 1 byte. `ZTGameMgr::updateSim`'s finance-check trigger flag.
    pub(crate) finance_check_pending: bool, // 0x18
    _pad_0x19: [u8; 3],
    /// Saved/loaded. Current zoo rating, read directly (no formula) by `ZTGameMgr::updateSim` and
    /// passed straight to `ZTUI::main::setZooRating`.
    pub(crate) zoo_rating_current: i32, // 0x1c
    /// Live animal count, recomputed from scratch every `calculateSums` call by walking
    /// `GLOBAL_ZTWorldMgr`'s tile array. Not part of `save`'s field list (derived, not persisted).
    pub(crate) num_animals: u16, // 0x20
    _pad_0x22: [u8; 2],
    /// A per-animal condition flag count: `calculateSums` increments this once per live animal tile
    /// whose own `+0x3a7` byte flag is set (confirmed `.asm`, Stage 5 - same tile this animal's own
    /// `+0x2a8` "score" field feeds into [`Self::animal_rating_metric`]'s averaging). Genuinely
    /// animal-side, unlike [`Self::guest_condition_counter_1`]/[`Self::guest_condition_counter_2`]
    /// below (see those fields' own doc comments for the correction this pass made).
    pub(crate) animal_condition_counter_1: u16, // 0x24
    _pad_0x26: [u8; 2],
    /// Refreshed each `calculateSums` call via `zthabitatmgr::GET_NUM_SPECIES`.
    pub(crate) num_species: u16, // 0x28
    _pad_0x2a: [u8; 2],
    pub(crate) num_tired_guests: u16, // 0x2c
    _pad_0x2e: [u8; 2],
    pub(crate) num_hungry_guests: u16, // 0x30
    _pad_0x32: [u8; 2],
    pub(crate) num_thirst_guests: u16, // 0x34
    _pad_0x36: [u8; 2],
    pub(crate) num_guests_restroom_need: u16, // 0x38
    _pad_0x3a: [u8; 2],
    /// **Correction (Stage 5), overturning this struct's earlier Stage-0/Stage-4 guess**: this and
    /// [`Self::guest_condition_counter_2`] were originally named `animal_condition_counter_2`/`_3` on
    /// the assumption that `calculateSums`' `DAT_00638700`-gated branch was an "animal is
    /// loose/escaped" check. `calculateSums.asm` (read in full, Stage 5) shows that branch is instead
    /// entered once per live **guest** tile (`DAT_00638700` is independently confirmed
    /// `ztmegatilemgr.rs`'s `RVA_GUEST_TYPE_CHECK_ARG`/"`ZTGuestType` check", used the same way by that
    /// module's own guest-occupant walk) - inside it, `calculateSums` increments
    /// [`Self::num_hungry_guests`]/[`Self::num_thirst_guests`]/[`Self::num_guests_restroom_need`]/
    /// [`Self::num_tired_guests`] (already correctly named) plus this field, gated on the guest's own
    /// `+0x33c` byte flag. Pure rename, same bytes/offset - `messageChecks`/`admissionMessage`'s
    /// already-shipped, live-tested logic is unaffected (it only ever read/compared the raw field, never
    /// depended on the label).
    pub(crate) guest_condition_counter_1: u16, // 0x3c
    _pad_0x3e: [u8; 2],
    /// See [`Self::guest_condition_counter_1`]'s doc comment - same correction, gated on a live guest's
    /// own `+0x26c`-then-`+0x10` nested-pointer nonzero check rather than a flag byte.
    pub(crate) guest_condition_counter_2: u16, // 0x40
    _pad_0x42: [u8; 2],
    /// **Correction (Stage 5)**: renamed from `escaped_animal_tile_count` - see
    /// [`Self::guest_condition_counter_1`]'s doc comment for the full evidence trail.
    /// `calculateSums.asm` increments this once per live tile whose entity passes the `ZTGuestType`
    /// check (`DAT_00638700`), i.e. it *is* a live guest count after all (the Stage-0/Stage-4 "not a
    /// guest headcount" conclusion was wrong) - `ztgamemgr.rs`'s original `num_guests` name was closer
    /// to the truth than this struct's own "correction" of it. Kept as a fresh name rather than reverted
    /// straight back to `num_guests`, since it's specifically a *tile-walk* count from `calculateSums`,
    /// not necessarily identical to a "total guests in the zoo" figure another system might expose.
    /// `messageChecks`/`admissionMessage` both compare it against the literal `10`. Not part of `save`'s
    /// field list (derived, not persisted).
    pub(crate) guest_tile_count: i32, // 0x44
    /// Saved/loaded (`save.c`'s `field_0x48`). `newguestChecks` also writes a `0`-`4` state-machine
    /// value at this same offset; whether that's the persisted field itself or a distinct transient
    /// use of the same bytes is unresolved (the plan's own narrative flags this as a to-be-reconciled
    /// discrepancy) - not a Stage 1 blocker, but don't assume either reading without rechecking the
    /// `.asm` when `newguestChecks` itself is ported.
    pub(crate) field_0x48: i32, // 0x48
    /// Default `10000` (plain integer, same load as [`Self::rating_check_interval`]'s trio), unresolved
    /// role, not part of `save`'s field list.
    pub(crate) field_0x4c: i32, // 0x4c
    /// Saved/loaded (`save.c`'s `field_0x50`).
    pub(crate) field_0x50: i32, // 0x50
    /// Saved/loaded (`save.c`'s `field_0x54`). Distinct from [`Self::guest_tile_count`] -
    /// erratum in an earlier draft of the plan wrongly conflated the two.
    pub(crate) field_0x54: i32, // 0x54
    /// Zeroed by both `init` and `calculateSums` alongside [`Self::non_blank_tile_fraction`], no
    /// further semantic resolved.
    pub(crate) field_0x58: i32, // 0x58
    /// Raw animal-happiness metric `ZTGameMgr::updateSim` feeds through `((metric + 100) * 100) / 200`
    /// before calling `ZTUI::main::setAnimalRating`.
    pub(crate) animal_rating_metric: i32, // 0x5c
    /// Same shape as [`Self::animal_rating_metric`], feeding `ZTUI::main::setGuestRating`.
    pub(crate) guest_rating_metric: i32, // 0x60
    /// A normalized "fraction of non-blank map tiles" ratio, computed by `calculateSums`. Not part of
    /// `save`'s field list.
    pub(crate) non_blank_tile_fraction: f32, // 0x64
    /// Default `1000`, overridden by the `AI`/`maxGuests` config setting.
    pub(crate) max_guests: i32, // 0x68
    /// **Resolved (Stage 6)**: `override`'s `[characteristics]`/`cAngryAnimalsSickChange` key
    /// (`BFConfigFile::getInt`). Default `0` (`init.asm`).
    pub(crate) angry_animals_sick_change: i32, // 0x6c
    /// One of eight per-need-counter message-frequency thresholds `messageChecks` `FMUL`s against a
    /// small tile-condition counter before a `fZooMessage` call. Default `0.5`. Counter pairing resolved -
    /// see [`Self::message_checks`]'s own doc comment for the full per-field mapping.
    /// **Resolved (Stage 6)**: `override`'s `[characteristics]`/`cPctSick` key (`BFConfigFile::getFloat`).
    pub(crate) message_threshold_0x70: f32,
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctProtestors` key.
    pub(crate) message_threshold_0x74: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngryHungryGuestsChange` key. Default `0`.
    pub(crate) angry_hungry_guests_change: i32, // 0x78
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctHungry` key.
    pub(crate) message_threshold_0x7c: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngryThirstyGuestsChange` key. Default `0`.
    pub(crate) angry_thirsty_guests_change: i32, // 0x80
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctThirsty` key.
    pub(crate) message_threshold_0x84: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngryBathroomGuestsChange` key. Default `0`.
    pub(crate) angry_bathroom_guests_change: i32, // 0x88
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctBathroom` key.
    pub(crate) message_threshold_0x8c: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngrySouvenirGuestsChange` key. Default `0`.
    pub(crate) angry_souvenir_guests_change: i32, // 0x90
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctSouvenir` key.
    pub(crate) message_threshold_0x94: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngryRemoveAnimalChange` key. Default `0`.
    pub(crate) angry_remove_animal_change: i32, // 0x98
    /// **Resolved (Stage 6)**: `override`'s `cAngryTiredGuestsChange` key. Default `0`.
    pub(crate) angry_tired_guests_change: i32, // 0x9c
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctTired` key.
    pub(crate) message_threshold_0xa0: f32,
    /// **Resolved (Stage 6)**: `override`'s `cAngryTrashGuestsChange` key. Default `0`.
    pub(crate) angry_trash_guests_change: i32, // 0xa4
    /// See [`Self::message_threshold_0x70`] - `override`'s `cPctTrash` key.
    pub(crate) message_threshold_0xa8: f32,
    /// Five contiguous per-guest-type arrival multipliers, default `1` each, read by `newguestChecks`
    /// in its arrival-probability calc. **Confirmed `i32`, not `f32`**: `init.asm` loads them via plain
    /// `MOV %EBP,0x1` (the literal integer `1`, bit pattern `0x00000001`) with no accompanying FPU
    /// instruction, not the `0x3f800000` bit pattern `1.0f` would need - overturns this plan's original
    /// assumption (which inferred `f32` from `newguestChecks`' `FMUL` usage alone, without checking
    /// `init`'s own write). Whoever ports `newguestChecks` (Stage 4) should expect an int-to-float
    /// conversion (`FILD`) at the read site, not a raw float reinterpretation.
    pub(crate) guest_type_arrival_multiplier: [i32; 5], // 0xac..0xc0
    /// **Resolved (Stage 6)**: `override`'s `[characteristics]` section keys, `BFConfigFile::getInt`/
    /// `getFloat` in vanilla's own call order. This whole `0xc0..0x120` header cluster (24 `i32`/`f32`
    /// slots) is exactly and only these 24 keys - no leftover unclaimed bytes. Default `0` unless noted.
    pub(crate) loan_available: i32, // 0xc0, cLoanAvailable
    pub(crate) high_zoo_value_change: i32, // 0xc4, cHighZooValueChange
    pub(crate) low_zoo_value_change: i32, // 0xc8, cLowZooValueChange
    /// Default `97400.0`. `override`'s `cHighZooValue` key.
    pub(crate) high_zoo_value: f32, // 0xcc
    /// `override`'s `cLowZooValue` key.
    pub(crate) low_zoo_value: f32, // 0xd0
    /// Default `10`. `override`'s `cHighSpeciesThreshold` key.
    pub(crate) high_species_threshold: i32, // 0xd4
    pub(crate) happy_diverse_animals_change: i32, // 0xd8, cHappyDiverseAnimalsChange
    /// Default `2`. `override`'s `cLowSpeciesThreshold` key.
    pub(crate) low_species_threshold: i32, // 0xdc
    pub(crate) angry_diverse_animals_change: i32, // 0xe0, cAngryDiverseAnimalsChange
    /// Default `90`. `override`'s `cHighAvgAnimalHappyThreshold` key.
    pub(crate) high_avg_animal_happy_threshold: i32, // 0xe4
    /// Default `10`. `override`'s `cHappyAnimalsChange` key.
    pub(crate) happy_animals_change: i32, // 0xe8
    pub(crate) low_avg_animal_happy_threshold: i32, // 0xec, cLowAvgAnimalHappyThreshold
    pub(crate) angry_animals_change: i32, // 0xf0, cAngryAnimalsChange
    /// Default `90`. `override`'s `cHighAvgGuestHappyThreshold` key.
    pub(crate) high_avg_guest_happy_threshold: i32, // 0xf4
    /// Default `10`. `override`'s `cHappyGuestChange` key.
    pub(crate) happy_guest_change: i32, // 0xf8
    pub(crate) low_avg_guest_happy_threshold: i32, // 0xfc, cLowAvgGuestHappyThreshold
    pub(crate) angry_guest_change: i32, // 0x100, cAngryGuestChange
    /// Default `0.7999...`. `override`'s `cItemCheap` key.
    pub(crate) item_cheap: f32, // 0x104
    /// Default `1.2`. `override`'s `cItemExpensive` key.
    pub(crate) item_expensive: f32, // 0x108
    /// Default `0.2`. `override`'s `cHighZooEsthetic` key.
    pub(crate) high_zoo_esthetic: f32, // 0x10c
    pub(crate) high_zoo_esthetic_change: i32, // 0x110, cHighZooEstheticChange
    /// `override`'s `cLowZooEsthetic` key.
    pub(crate) low_zoo_esthetic: f32, // 0x114
    pub(crate) low_zoo_esthetic_change: i32, // 0x118, cLowZooEstheticChange
    /// Default `1000.0`. `override`'s `cResearchCost` key.
    pub(crate) research_cost: f32, // 0x11c
    /// Saved/loaded (`save.c`'s `field_0x120`). Running donation counter this period, read/written by
    /// `fGrantDonation`. **Corrected to `f32`, not `i32`** - `init.asm`'s own default (a plain `MOV` of
    /// `EBX`, which is `0` at that point) is bit-ambiguous between the two, but `fGrantDonation`'s own
    /// `.asm` settles it unambiguously: `FLD`/`FADD DAT_00635490`/`FST` against this offset (a real FPU
    /// load-add-store sequence, not `MOV`/`ADD`), and `DAT_00635490` is independently confirmed `1.0` by
    /// `ztsoundscape.rs`. The `.c` decompile's own `local_628`/`local_62c` naming obscured this - ground
    /// truth came from the `.asm` directly (see [`Self::f_grant_donation`]'s doc comment for the full
    /// increment/compare logic this field drives).
    pub(crate) donation_count_this_period: f32, // 0x120
    /// Bound against [`Self::donation_count_this_period`] in `fGrantDonation`. Default `3`, not part of
    /// `save`'s field list.
    pub(crate) donation_count_bound: i32, // 0x124
    /// Donation-amount roll range read by `fGrantDonation` (via the unresolved `FUN_0040f103` helper).
    /// **Confirmed `i32`, not `f32`** (same `init.asm` plain-`MOV`-of-a-clean-integer evidence as
    /// [`Self::guest_type_arrival_multiplier`] - `MOV %EDX,0x2710`/`MOV %ECX,0x4e20`, not the float bit
    /// patterns `10000.0f`/`20000.0f` would need). Default `10000`, not part of `save`'s field list.
    pub(crate) donation_amount_min: i32, // 0x128
    /// See [`Self::donation_amount_min`]. Default `20000`.
    pub(crate) donation_amount_max: i32, // 0x12c
    /// `ZooStatus::update`'s per-tick donation-roll parameter (`fChance(this->field_0x130)`,
    /// `zoostatus_update.asm`, confirmed) - the percent chance (out of 100) of a spontaneous donation each
    /// tick the live budget is below `DAT_00635128`. Default `0` (per `init.asm`) - never fires unless
    /// something else in `override`'s config-driven tail (not yet ported) sets it.
    pub(crate) donation_chance_percent: i32, // 0x130
    /// `ratingChecks`' cap on how many species count toward the species-rating bonus
    /// (`min(num_species, species_rating_cap) * 10 / species_rating_cap`, `ZooStatus_ratingChecks.asm`,
    /// confirmed). Default `44`.
    pub(crate) species_rating_cap: i32, // 0x134
    /// **Resolved (Stage 6)**: `override`'s `[characteristics]`/`cMembershipJoinHappiness` key. Default
    /// `80`. Also read by `financeChecks` (an endowment-lottery loop bound), which stays a vanilla
    /// call-through this stage (see [`Self::update`]'s doc comment).
    pub(crate) membership_join_happiness: i32, // 0x138
    /// Default `10`. `override`'s `cMembershipJoinFactor` key.
    pub(crate) membership_join_factor: i32, // 0x13c
    /// Default `10000`. `override`'s `cEndowmentGiftLow` key. Also read by `financeChecks` (a
    /// random-endowment-income roll range).
    pub(crate) endowment_gift_low: i32, // 0x140
    /// Default `20000`. `override`'s `cEndowmentGiftHigh` key. See [`Self::endowment_gift_low`].
    pub(crate) endowment_gift_high: i32, // 0x144
    /// Default `50`. `override`'s `cMembershipJoinChance` key.
    pub(crate) membership_join_chance: i32, // 0x148
    /// Saved/loaded (`save.c`'s `mbr_0x14c`). Rolling write-cursor into [`Self::monthly_history`]'s
    /// 31-category rows (`ZTAwardMgr::elapsed_metric` also raw-reads this, `ZTGameMgr`-relative
    /// `+0x15c`). Default `1` at init.
    pub(crate) current_month_index: i32, // 0x14c
    /// Saved/loaded (`save.c`'s `mbr_0x150`). Rolling write-cursor into [`Self::yearly_history`]'s
    /// 31-category rows (`ZTAwardMgr::elapsed_metric` also raw-reads this, `ZTGameMgr`-relative
    /// `+0x160`). Default `0` at init.
    pub(crate) current_year_index: i32, // 0x150
    /// Monthly rolling-history region: 31 categories (one per accumulator method/metric, e.g.
    /// `spendConstruction`'s own row), 12 months each, indexed `[category][current_month_index]`. Real,
    /// confirmed-dense geometry from `init.asm`'s zero-loop (base `0x154`, size `0x5d0` = `31*12*4`) -
    /// which category owns which row index is not yet resolved (see the plan's "Open questions" -
    /// per-method row offsets don't align to this region's own zero-loop start under the naive
    /// grid model, a real but non-blocking puzzle), so later stages should keep using each method's own
    /// confirmed absolute offset rather than a computed `row*0x30 + column*4` until that's sorted out.
    pub(crate) monthly_history: [[f32; 12]; 31], // 0x154, size 0x5d0
    /// Yearly rolling-history region: same 31 categories, 20 years each, indexed
    /// `[category][current_year_index]`. Base `0x724`, size `0x9b0` = `31*20*4`. Same row-mapping caveat
    /// as [`Self::monthly_history`].
    pub(crate) yearly_history: [[f32; 20]; 31], // 0x724, size 0x9b0
    /// Flat all-time-total region: 31 individually-addressed slots, one per category, not indexed by
    /// month/year. Base `0x10d4`, size `0x7c` = `31*4`. 21 of 31 slots are mapped to a specific method
    /// already (see the plan's "The remaining 18 methods" section); the other 10 are unmapped, non-
    /// blocking.
    pub(crate) flat_totals: [f32; 31], // 0x10d4, size 0x7c
    /// Saved/loaded. Current adult admission price, clamped into
    /// `[`[`Self::admission_price_min`]`, `[`Self::admission_price_max`]`]` by
    /// `setAdultAdmissionPrice`. Defaults to `49.0` when loading a pre-`0x47`-version save.
    pub(crate) admission_price: f32, // 0x1150
    /// Default `0.0`. Lower bound `setAdultAdmissionPrice`/`showPrices` clamp/compare against.
    pub(crate) admission_price_min: f32, // 0x1154
    /// Default `100.0`. Upper bound `setAdultAdmissionPrice`/`showPrices` clamp/compare against.
    pub(crate) admission_price_max: f32, // 0x1158
    /// **Resolved (Stage 6)**: `override`'s `[characteristics]`/`cPricingFactor` key
    /// (`BFConfigFile::getFloat` into `this[0xd].field_0x18`, i.e. `0xd*0x154+0x18 = 0x115c` under the
    /// confirmed stride - see the plan's `calculateSums` section for the stride derivation). Default
    /// `1.0`.
    pub(crate) pricing_factor: f32, // 0x115c
    /// Default a small negative float (`0x2a9c5fff`). `override`'s `cDonationFactor` key
    /// (`this[0xd].field_0x1c` = `0x1160`).
    pub(crate) donation_factor: f32, // 0x1160
    /// Default `29.0`. `override`'s `cBuildingUseCostDefault` key (`this[0xd].field_0x20` = `0x1164`).
    pub(crate) building_use_cost_default: f32, // 0x1164
    /// Default `100.0`. `override`'s `cBuildingUseCostMax` key (`this[0xd].field_0x24` = `0x1168`).
    pub(crate) building_use_cost_max: f32, // 0x1168
    /// Default `50.0`. `override`'s `cZooDooRecyclingAmount` key (`this[0xd].field_0x28` = `0x116c`).
    pub(crate) zoo_doo_recycling_amount: f32, // 0x116c
    /// Default `1.0`. `fCreateGuest` computes admission income as
    /// `admission_price * admission_income_multiplier`, plausibly a per-guest-type price ratio.
    pub(crate) admission_income_multiplier: f32, // 0x1170
    /// Research-completion percentage (`0..=100`), zeroed by `init`, computed by `calculateSums` from a
    /// live `GLOBAL_ZTResearchMgr` walk. Not part of `save`'s field list.
    ///
    /// **Correction to this struct's original Stage 1 field type**: `calculateSums.asm` stores this via a
    /// plain `MOV dword ptr [ESI+0x1174], EAX` after an `IDIV` (an integer division result), and the
    /// divide-by-zero fallback path stores the literal integer `100` (`MOV EAX,0x64`) the same way - both
    /// are genuine integer stores, not `FSTP`. `ratingChecks.asm` reads it back the same way (`MOV EAX,
    /// dword ptr [ESI+0x1174]`, not `FLD`). The original Stage 1 struct declared this `f32`, inferred from
    /// the plan's own narrative description ("a percentage") rather than checked against the writer's own
    /// instruction - same class of mistake `init`'s own type corrections (Stage 2) already found twice.
    pub(crate) research_completion_percent: i32, // 0x1174
    /// Last-animal-escape timestamp (`getOldDate()`'s 8-byte result, low/high dwords kept separate to
    /// avoid a `u64`'s stricter alignment requirement shifting this `#[repr(C)]` struct's later
    /// layout). Written by `animalEscaped` with the current date each time an animal escapes; seeded at
    /// `init`/re-seeded by `load` for saves old enough to have never stored a real value.
    /// `ratingChecks` reads it back through `ZTGameMgr::hoursAgo` as an escape-recency decay window.
    /// Saved/loaded.
    pub(crate) last_animal_escape_timestamp_low: u32, // 0x1178
    pub(crate) last_animal_escape_timestamp_high: u32, // 0x117c
    pub _live: crate::util::LiveMemory,
}

const _: () = assert!(mem::size_of::<ZooStatus>() == 0x1180);


use super::{config::*, globals::*};

pub(crate) fn scaled_rating_metric(metric: i32, scale: i32) -> i32 {
    (metric + 100) * scale / 200
}

/// The three outcomes [`ZooStatus::f_grant_donation`] picks between, given `count_after_increment`
/// (`donation_count_this_period` immediately after this call's own `+= 1.0`) and `bound`
/// (`donation_count_bound`). Pulled out as its own pure function so this branch selection has direct unit
/// test coverage independent of any live call - see [`ZooStatus::f_grant_donation`]'s own doc comment for
/// why a live comparison test can't safely exercise the two message-firing variants.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DonationOutcome {
    /// This call's increment pushed the counter exactly one past the bound - the one-time "no more
    /// donations this period" message trigger.
    BoundJustCrossed,
    /// Counter is still within bound - roll and grant a donation.
    Grant,
    /// Counter was already past the bound before this call - silent no-op.
    AlreadyPastBound,
}

pub(crate) fn donation_outcome(count_after_increment: f32, bound: i32) -> DonationOutcome {
    if count_after_increment == (bound + 1) as f32 {
        DonationOutcome::BoundJustCrossed
    } else if count_after_increment > bound as f32 {
        DonationOutcome::AlreadyPastBound
    } else {
        DonationOutcome::Grant
    }
}

/// Loads a game string by id through `ZTApp::getApp`/`BFApp::loadString`, matching
/// `ZooStatus_fGrantDonation.asm`'s own call shape exactly (`loadString` takes no length argument - it
/// writes into a fixed-size caller buffer, so this uses the same `512`-byte size vanilla's own stack
/// buffer (`local_600`) does; no more/less safe than vanilla's own call here). The buffer is
/// Rust-owned/stack-allocated, so there's no cross-allocator concern - vanilla only ever writes bytes
/// into memory we supplied, never allocates/frees anything of its own here. `loadString` goes through
/// `.hooked()` so it's string-registry-aware, the same as vanilla's own `fGrantDonation` call.
fn load_localized_string(id: u32) -> String {
    let app_ptr = crate::leaf_queries::app() as *const u32;
    let mut buffer = [0u8; 512];
    unsafe { LOAD_STRING.hooked()(app_ptr, id as *const u32, buffer.as_mut_ptr()) };
    unsafe { CStr::from_ptr(buffer.as_ptr() as *const i8) }.to_string_lossy().into_owned()
}

/// The localized currency text of a whole `amount`, ungrouped, as `fGrantDonation` shows it.
fn format_money_text(amount: u32) -> String {
    crate::bfinternat::money_text(amount as i32, false).as_str().into_owned()
}

/// Real vanilla `BFUIMgr::displayMessage` (the `std::string`-message overload,
/// `bfuimgr::DISPLAY_MESSAGE_1`) on the live `GLOBAL_BFUIMgr` singleton - the sibling of [`f_zoo_message`]
/// for the two call sites in [`ZooStatus::f_grant_donation`] that pass a formatted message string rather
/// than a plain string-id.
fn display_message_string(message: *const u32, priority: i32) {
    let bfuimgr_ptr = get_module_base("zoo.exe") as u32 + raw_globals::GLOBAL_BFUIMGR_RVA;
    unsafe { DISPLAY_MESSAGE_1.hooked()(bfuimgr_ptr as *const u32, message as *const i32, priority, std::ptr::null(), std::ptr::null(), true, false) };
}

pub(crate) fn f_zoo_message(message_id: *const u32, param_2: u32, tile: u32, entity: i32) {
    let bfuimgr_ptr = get_module_base("zoo.exe") as u32 + raw_globals::GLOBAL_BFUIMGR_RVA;
    unsafe {
        DISPLAY_MESSAGE_0.hooked()(
            bfuimgr_ptr as *const u32,
            message_id as u32,
            param_2 as i32,
            tile as *const u32,
            entity as *const u32,
            true,
            false,
        )
    };
}

/// Reads `entity_ptr + 0x128` (a `BFEntity`'s own "type" pointer) and dispatches that type's vtable slot
/// `0x1c` with the class-id sentinel at `type_check_arg_rva` - the "isKindOf"-style RTTI check
/// [`ZooStatus::calculate_sums`] uses to classify each live world entity. Same mechanism as
/// `ztmegatilemgr.rs`'s `entity_type_matches`/`ztshow.rs`'s `type_check` - each module keeps its own
/// copy rather than sharing one, matching this codebase's established per-module-duplication convention
/// for single-purpose raw address helpers (see `zoostatus.rs`'s own `GLOBAL_BFUIMGR_RVA` doc comment for
/// the same precedent). Returns `false` if the type pointer is null - `calculateSums.asm` has no such
/// guard before its *first* dispatch of this check (only before a later, redundant "confirm" dispatch -
/// see [`ZooStatus::calculate_sums`]'s doc comment for why that second call is skipped entirely here),
/// but a null type pointer is not observed in practice for any live world entity.
fn entity_type_matches(entity_ptr: u32, type_check_arg_rva: u32) -> bool {
    let entity_type_ptr: u32 = get_from_memory(entity_ptr + 0x128);
    if entity_type_ptr == 0 {
        return false;
    }
    let vtable: u32 = get_from_memory(entity_type_ptr);
    let check_fn = unsafe { function_at::<extern "thiscall" fn(u32, u32) -> bool>(get_from_memory::<u32>(vtable + 0x1c)) };
    let arg = get_module_base("zoo.exe") as u32 + type_check_arg_rva;
    check_fn(entity_type_ptr, arg)
}

/// Console diagnostic (`check_calc_sums_fixture()`) for whoever next builds a live-populated-world
/// comparison test for [`Self::calculate_sums`]/[`Self::message_checks`]/[`Self::rating_checks`] (the
/// existing `ZOOSTATUS_CALCULATE_SUMS`/`ZOOSTATUS_CHECKS` tests run before `run_load_live_zoo`, so today
/// they only exercise the zero-entity/zero-research degenerate branches - see
/// `zoostatus-implementation-plan.md`'s open live-test items). Read-only: walks
/// `GLOBAL_ZTWorldMgr`'s live entity array and map tiles exactly the way [`Self::calculate_sums`] does,
/// plus the live `GLOBAL_ZTResearchMgr` tree, and reports whether the *currently loaded* zoo actually
/// hits every condition a real comparison test would need to exercise - never writes to any entity or to
/// any `ZooStatus`. Meant to be run against a candidate test-save zoo (`OPENZT_TEST_ZOO`/
/// `reimplementation-test-zoo.zoo`) before wiring it into the battery, to confirm it's worth the effort
/// rather than discovering after the fact that (say) no guest is ever below the hunger threshold.
pub(crate) fn describe_calculate_sums_fixture() -> String {
    let base = get_module_base("zoo.exe") as u32;
    let need_threshold: i32 = get_from_memory(base + raw_globals::GUEST_NEED_THRESHOLD_RVA);

    let world = globals().ztworldmgr();

    let (mut guest_count, mut animal_count, mut building_count) = (0u32, 0u32, 0u32);
    let (mut guests_over_hunger, mut guests_under_hunger) = (0u32, 0u32);
    let (mut guests_over_thirst, mut guests_under_thirst) = (0u32, 0u32);
    let (mut guests_over_restroom, mut guests_under_restroom) = (0u32, 0u32);
    let (mut guests_over_tired, mut guests_under_tired) = (0u32, 0u32);
    let mut guest_flag_0x33c_count = 0u32;
    let mut guest_subflag_0x26c_count = 0u32;
    let mut animal_flag_0x3a7_count = 0u32;

    let mut entity_addr = world.entity_array_start();
    while entity_addr != world.entity_array_end() {
        let entity_ptr: u32 = get_from_memory(entity_addr);
        entity_addr += 4;
        if entity_ptr == 0 {
            continue;
        }

        if entity_type_matches(entity_ptr, raw_globals::GUEST_TYPE_CHECK_RVA) {
            guest_count += 1;

            let hunger: i32 = get_from_memory(entity_ptr + 0x2b0);
            if hunger > need_threshold { guests_over_hunger += 1 } else { guests_under_hunger += 1 }
            let thirst: i32 = get_from_memory(entity_ptr + 0x2b8);
            if thirst > need_threshold { guests_over_thirst += 1 } else { guests_under_thirst += 1 }
            let restroom: i32 = get_from_memory(entity_ptr + 0x2c8);
            if restroom > need_threshold { guests_over_restroom += 1 } else { guests_under_restroom += 1 }
            let tired: i32 = get_from_memory(entity_ptr + 0x2c0);
            if tired > need_threshold { guests_over_tired += 1 } else { guests_under_tired += 1 }

            let flag: u8 = get_from_memory(entity_ptr + 0x33c);
            if flag != 0 {
                guest_flag_0x33c_count += 1;
            }
            let sub_object: u32 = get_from_memory(entity_ptr + 0x26c);
            let sub_flag: i32 = get_from_memory(sub_object + 0x10);
            if sub_flag != 0 {
                guest_subflag_0x26c_count += 1;
            }
        } else if entity_type_matches(entity_ptr, raw_globals::ANIMAL_TYPE_CHECK_RVA) {
            animal_count += 1;
            let flag: u8 = get_from_memory(entity_ptr + 0x3a7);
            if flag != 0 {
                animal_flag_0x3a7_count += 1;
            }
        } else if entity_type_matches(entity_ptr, raw_globals::BUILDING_TYPE_CHECK_RVA) {
            building_count += 1;
        }
    }

    let mut blank_tiles: u32 = 0;
    for y in 0..world.map_y_size {
        for x in 0..world.map_x_size {
            let Some(tile) = world.get_tile_from_pos(IVec3::new(x as i32, y as i32, 0)) else { continue };
            let tile_addr = world.get_ptr_from_bftile(&tile);
            let a: u32 = get_from_memory(tile_addr + 4);
            let b: u32 = get_from_memory(tile_addr + 8);
            let c: u32 = get_from_memory(tile_addr + 0xc);
            let entity_ptr: u32 = get_from_memory(tile_addr + 0x10);
            if a == 0 && b == 0 && c == 0 && entity_ptr == 0 {
                blank_tiles += 1;
            }
        }
    }
    let total_tiles = world.map_x_size * world.map_y_size;
    let non_blank_tiles = total_tiles.saturating_sub(blank_tiles);

    let num_species: i32 = globals().zthabitatmgr().get_num_species();

    let (mut research_total, mut research_complete) = (0i32, 0i32);
    for branch in globals().ztresearchmgr().branches() {
        for category in branch.categories() {
            for program in category.programs() {
                research_total += 1;
                if program.is_complete() {
                    research_complete += 1;
                }
            }
        }
    }

    let line = |ok: bool, label: &str, detail: String| format!("[{}] {label}: {detail}\n", if ok { "OK" } else { "MISSING" });

    let mut out = String::from("=== calculate_sums / message_checks / rating_checks live-test fixture check ===\n");
    out.push_str(&line(guest_count > 0, "guests present", format!("{guest_count} guest(s)")));
    out.push_str(&line(
        guests_over_hunger > 0 && guests_under_hunger > 0,
        "hunger spread",
        format!("{guests_over_hunger} over / {guests_under_hunger} under threshold ({need_threshold})"),
    ));
    out.push_str(&line(
        guests_over_thirst > 0 && guests_under_thirst > 0,
        "thirst spread",
        format!("{guests_over_thirst} over / {guests_under_thirst} under threshold ({need_threshold})"),
    ));
    out.push_str(&line(
        guests_over_restroom > 0 && guests_under_restroom > 0,
        "restroom-need spread",
        format!("{guests_over_restroom} over / {guests_under_restroom} under threshold ({need_threshold})"),
    ));
    out.push_str(&line(
        guests_over_tired > 0 && guests_under_tired > 0,
        "tiredness spread",
        format!("{guests_over_tired} over / {guests_under_tired} under threshold ({need_threshold})"),
    ));
    out.push_str(&line(
        guest_flag_0x33c_count > 0,
        "guest_condition_counter_1 (guest +0x33c flag)",
        format!("{guest_flag_0x33c_count} guest(s) flagged"),
    ));
    out.push_str(&line(
        guest_subflag_0x26c_count > 0,
        "guest_condition_counter_2 (guest +0x26c sub-object flag)",
        format!("{guest_subflag_0x26c_count} guest(s) flagged"),
    ));
    out.push_str(&line(animal_count > 0, "animals present", format!("{animal_count} animal(s)")));
    out.push_str(&line(
        animal_flag_0x3a7_count > 0,
        "animal_condition_counter_1 (animal +0x3a7 flag)",
        format!("{animal_flag_0x3a7_count} animal(s) flagged"),
    ));
    out.push_str(&line(building_count > 0, "buildings present", format!("{building_count} building(s)")));
    out.push_str(&line(
        non_blank_tiles > 0,
        "non-blank map tiles present",
        format!("{non_blank_tiles} non-blank / {total_tiles} total tiles ({}x{})", world.map_x_size, world.map_y_size),
    ));
    out.push_str(&line(num_species > 0, "species present", format!("{num_species} species")));
    out.push_str(&line(research_total > 0, "research programs present", format!("{research_total} program(s)")));
    out.push_str(&line(
        research_complete > 0 && research_complete < research_total,
        "research mix (some complete, some not)",
        format!("{research_complete}/{research_total} complete"),
    ));

    out
}

/// Console diagnostic (`fixup_calc_sums_fixture()`), companion to [`describe_calculate_sums_fixture`]/
/// `check_calc_sums_fixture()`. Mutates the *values* on guest/animal entities already present in the
/// currently loaded zoo so the value-based conditions [`describe_calculate_sums_fixture`] checks for
/// pass - alternates existing guests between "every tracked need urgent" and "every tracked need
/// satisfied" (also setting one guest's `+0x33c` flag and one guest's `+0x26c` sub-object flag along the
/// way) and sets one animal's `+0x3a7` flag. After running this, save the game normally through the
/// game's own UI/`save()` to bake the changes into a `.zoo` file for `OPENZT_TEST_ZOO`.
///
/// **Deliberately does not touch anything else the checklist covers**, and this is a real scope
/// boundary, not laziness:
/// - **Guest/animal/building *presence*, and non-blank map tiles** can't be fabricated by a memory
///   write - creating a new entity needs `ZTWorldMgr`'s entity-creation path, which is the exact
///   cross-allocator/freelist hazard `financeChecks`'s own doc comment
///   already tracks as unsafe to do from Rust today (see `zoostatus-implementation-plan.md`'s "Open
///   risks"). If the checklist reports these missing, place more of that entity type in-game before
///   saving - there's no safe shortcut here.
/// - **The research completion mix** is left alone here too, even though no entity creation is
///   involved: forcing `current_progress >= target_cost` on a live `ZTResearchProgram` changes real,
///   vanilla-owned state that vanilla's own update loop polls and reacts to (`on_completion` dispatch -
///   building unlocks, discounts, etc.) - letting real research funding complete something naturally
///   (or loading a save that already has mixed progress) is the safe way to get this condition, not a
///   poke from here.
pub(crate) fn fixup_calc_sums_fixture() -> String {
    let base = get_module_base("zoo.exe") as u32;
    let need_threshold: i32 = get_from_memory(base + raw_globals::GUEST_NEED_THRESHOLD_RVA);
    let above = need_threshold.saturating_add(1);
    let below = (need_threshold - 1).max(0);

    let world = globals().ztworldmgr();

    let mut guest_index = 0u32;
    let mut animal_touched = false;
    let mut guest_flag_0x33c_set = false;
    let mut guest_flag_0x26c_set = false;

    let mut entity_addr = world.entity_array_start();
    while entity_addr != world.entity_array_end() {
        let entity_ptr: u32 = get_from_memory(entity_addr);
        entity_addr += 4;
        if entity_ptr == 0 {
            continue;
        }

        if entity_type_matches(entity_ptr, raw_globals::GUEST_TYPE_CHECK_RVA) {
            let value = if guest_index.is_multiple_of(2) { above } else { below };
            save_to_memory(entity_ptr + 0x2b0, value);
            save_to_memory(entity_ptr + 0x2b8, value);
            save_to_memory(entity_ptr + 0x2c8, value);
            save_to_memory(entity_ptr + 0x2c0, value);
            guest_index += 1;

            if !guest_flag_0x33c_set {
                save_to_memory(entity_ptr + 0x33c, 1u8);
                guest_flag_0x33c_set = true;
            }
            if !guest_flag_0x26c_set {
                let sub_object: u32 = get_from_memory(entity_ptr + 0x26c);
                if sub_object != 0 {
                    save_to_memory(sub_object + 0x10, 1i32);
                    guest_flag_0x26c_set = true;
                }
            }
        } else if !animal_touched && entity_type_matches(entity_ptr, raw_globals::ANIMAL_TYPE_CHECK_RVA) {
            save_to_memory(entity_ptr + 0x3a7, 1u8);
            animal_touched = true;
        }
    }

    let mut out = String::from("=== calculate_sums fixture fixup ===\n");
    out.push_str(&format!("guests rewritten: {guest_index} (needs threshold {need_threshold}, alternating {above}/{below})\n"));
    if guest_index < 2 {
        out.push_str("  NOTE: fewer than 2 guests present - a needs spread needs at least 2 to show both sides of the threshold\n");
    }
    out.push_str(&format!("guest +0x33c flag set: {guest_flag_0x33c_set}\n"));
    out.push_str(&format!(
        "guest +0x26c sub-object flag set: {guest_flag_0x26c_set}{}\n",
        if guest_flag_0x26c_set { "" } else { " (no guest had a non-null +0x26c sub-object)" }
    ));
    out.push_str(&format!("animal +0x3a7 flag set: {animal_touched}\n"));
    out.push_str("Not touched (arrange in-game before saving, see this function's own doc comment): guest/animal/building presence, non-blank tiles, research completion mix.\n");
    out.push_str("Save the game now (normal in-game save) to bake these changes into a .zoo file.\n");
    out
}

/// Writes `value`'s raw bytes through real vanilla `WriteBytesToFile` (`standalone::WRITE_BYTES_TO_FILE`,
/// the `fwrite`-shaped primitive every `*::save` in this codebase goes through - `true` on success).
/// `.hooked()`, not `.original()`: a `reimplementation-tests` build's `io_redirect` module detours this
/// exact address to redirect the write into an in-memory capture buffer when a capture window is
/// active, and `.hooked()` is this codebase's established way to reach whatever real address currently
/// holds (see `CLAUDE.md`'s Reimplementation Pattern section) - `.original()` would bypass that
/// redirect entirely in a debug build's trampoline-routed table.
fn write_bytes_to_file<T>(value: &T, file: *const i8) -> bool {
    unsafe { WRITE_BYTES_TO_FILE.hooked()(value as *const T as *const u32, mem::size_of::<T>() as u32, 1, file) == 1 }
}

/// Reads `value`'s raw bytes through real vanilla `deallocate` (`standalone::DEALLOCATE`, the
/// `fread`-shaped primitive despite its misleading decompiler-given name - see
/// [`write_bytes_to_file`]'s counterpart doc comment for the full `.hooked()`/`io_redirect` reasoning,
/// which applies identically here).
fn read_bytes<T>(value: &mut T, file: *const u32) -> bool {
    read_bytes_at(value as *mut T, file)
}

/// [`read_bytes`]'s raw-pointer counterpart, for reading straight into a place inside a live `ZooStatus`.
/// `self` is `&self` (see the module's `!Freeze`/`LiveMemory` discipline), so a field there is reached
/// via `addr_of!(self.field).cast_mut()`, never a `&mut` reference.
fn read_bytes_at<T>(ptr: *mut T, file: *const u32) -> bool {
    unsafe { DEALLOCATE.hooked()(ptr as *const u32, mem::size_of::<T>() as u32, 1, file as *const u8) == 1 }
}

impl ZooStatus {
    /// Reimplementation of `ZooStatus::init` (`0x004c2683`), Stage 2 of the implementation plan. Per
    /// `ZooStatus_init.asm`/`.c` (both read in full) - ground truth is the `.asm`, since the `.c`'s
    /// `undefined4` fields don't distinguish int from float (every constant here was classified by
    /// checking whether its `MOV` load is a clean small integer or a real IEEE754 bit pattern, not by
    /// the decompiler's own rendering - see the two type corrections in this struct's field docs that
    /// this pass uncovered).
    ///
    /// One real dependency is deliberately a call-through, not reimplemented, matching every other
    /// not-yet-ported sibling method in this codebase:
    /// - [`GET_OLD_DATE`] seeds the escape timestamp - already a resolved, always-safe-to-call
    ///   dependency (see the plan's Dependencies section).
    ///
    /// [`Self::set_adult_admission_price`] is now native (Stage 5), called directly here rather than
    /// through real vanilla `SET_ADULT_ADMISSION_PRICE`. [`Self::override_config`] is now native too
    /// (Stage 6), called exactly where vanilla's own `init` calls it, with exactly the same arguments -
    /// see that method's own doc comment.
    ///
    /// Rather than reproducing real vanilla `BFIniFile::read`'s C++ ABI (an untouched dependency in this
    /// codebase - see `ztgamemgr.rs`'s `initMenuMusic` doc comment for the same class of gap), `init`
    /// parses `zoo.ini` directly via [`openzt_configparser::ini::Ini`] (the same parser/pattern as
    /// `resource_manager/hooks.rs` and `expansions.rs`) to read `AI`/`maxGuests` (seeds
    /// [`Self::max_guests`]) and `AI`/`cEscapedAnimalChange`/`AI`/`cEscapedAnimalTime` (write into
    /// process globals, not `this` - see [`raw_globals::ESCAPE_DECAY_BASELINE_RVA`]/
    /// [`raw_globals::ESCAPE_DECAY_PER_DAY_RVA`]). Any missing file/section/key falls back to vanilla's
    /// own defaults (`1000`/`50`/`2`), matching `BFIniFile::read`'s own default-value semantics.
    ///
    /// Byte-order-independent: every write here is either an unconditional constant or (for
    /// [`Self::admission_price`]) deliberately **not written at all**, matching vanilla exactly -
    /// `setAdultAdmissionPrice` is called with whatever was already at that offset before `init` ran
    /// (vanilla's own `init` never writes `+0x1150` itself either), so this method must not assign
    /// [`Self::admission_price`] before that call.
    pub fn init(&self, config: *const c_void) {
        write_live!(self, rating_check_interval, 10000);
        write_live!(self, message_check_interval, 10000);
        write_live!(self, newguest_check_interval, 10000);
        write_live!(self, rating_check_elapsed, 0);
        write_live!(self, message_check_elapsed, 0);
        write_live!(self, newguest_check_elapsed, 0);
        write_live!(self, finance_check_pending, false);
        write_live!(self, zoo_rating_current, 0);
        write_live!(self, num_animals, 0);
        // num_species/animal_condition_counter_1 (+0x24/+0x28) are deliberately left untouched -
        // `init.asm` does not zero them either (they're always freshly recomputed by `calculateSums`).
        write_live!(self, num_tired_guests, 0);
        write_live!(self, num_hungry_guests, 0);
        write_live!(self, num_thirst_guests, 0);
        write_live!(self, num_guests_restroom_need, 0);
        write_live!(self, guest_condition_counter_1, 0);
        write_live!(self, guest_condition_counter_2, 0);
        write_live!(self, guest_tile_count, 0);
        write_live!(self, field_0x48, 2);
        write_live!(self, field_0x4c, 10000);
        write_live!(self, field_0x50, 0);
        write_live!(self, field_0x54, 0);
        write_live!(self, field_0x58, 0);
        write_live!(self, animal_rating_metric, 0);
        write_live!(self, guest_rating_metric, 0);
        write_live!(self, non_blank_tile_fraction, 0.0);
        write_live!(self, research_completion_percent, 0);

        self.zero_history_regions();
        write_live!(self, current_month_index, 1);
        write_live!(self, current_year_index, 0);

        let zoo_ini = match crate::util::load_zoo_ini() {
            Ok(ini) => ini,
            Err(e) => {
                error!("ZooStatus::init: failed to load zoo.ini, using AI-section defaults: {e}");
                Ini::new()
            }
        };
        write_live!(self, max_guests, zoo_ini.get_parse::<i32>("AI", "maxGuests").unwrap_or(Some(1000)).unwrap_or(1000));
        let escape_decay_baseline = zoo_ini.get_parse::<i32>("AI", "cEscapedAnimalChange").unwrap_or(Some(50)).unwrap_or(50);
        let escape_decay_per_day = zoo_ini.get_parse::<i32>("AI", "cEscapedAnimalTime").unwrap_or(Some(2)).unwrap_or(2);
        let base = get_module_base("zoo.exe") as u32;
        save_to_memory(base + raw_globals::ESCAPE_DECAY_BASELINE_RVA, escape_decay_baseline);
        save_to_memory(base + raw_globals::ESCAPE_DECAY_PER_DAY_RVA, escape_decay_per_day);

        write_live!(self, message_threshold_0x70, 0.5);
        write_live!(self, message_threshold_0x74, 0.5);
        write_live!(self, message_threshold_0x7c, 0.5);
        write_live!(self, message_threshold_0x84, 0.5);
        write_live!(self, message_threshold_0x8c, 0.5);
        write_live!(self, message_threshold_0x94, 0.5);
        write_live!(self, message_threshold_0xa0, 0.5);
        write_live!(self, message_threshold_0xa8, 0.5);
        write_live!(self, angry_animals_sick_change, 0);
        write_live!(self, angry_hungry_guests_change, 0);
        write_live!(self, angry_thirsty_guests_change, 0);
        write_live!(self, angry_bathroom_guests_change, 0);
        write_live!(self, angry_souvenir_guests_change, 0);
        write_live!(self, angry_remove_animal_change, 0);
        write_live!(self, angry_tired_guests_change, 0);
        write_live!(self, angry_trash_guests_change, 0);

        write_live!(self, guest_type_arrival_multiplier, [1; 5]);

        write_live!(self, loan_available, 0);
        write_live!(self, high_zoo_value_change, 0);
        write_live!(self, low_zoo_value_change, 0);
        write_live!(self, high_zoo_value, f32::from_bits(0x47c35000)); // 97400.0
        write_live!(self, low_zoo_value, 0.0);
        write_live!(self, high_species_threshold, 10);
        write_live!(self, happy_diverse_animals_change, 0);
        write_live!(self, low_species_threshold, 2);
        write_live!(self, angry_diverse_animals_change, 0);
        write_live!(self, high_avg_animal_happy_threshold, 90);
        write_live!(self, happy_animals_change, 10);
        write_live!(self, low_avg_animal_happy_threshold, 0);
        write_live!(self, angry_animals_change, 0);
        write_live!(self, high_avg_guest_happy_threshold, 90);
        write_live!(self, happy_guest_change, 10);
        write_live!(self, low_avg_guest_happy_threshold, 0);
        write_live!(self, angry_guest_change, 0);
        write_live!(self, item_cheap, f32::from_bits(0x3f4ccccd)); // 0.7999...
        write_live!(self, item_expensive, f32::from_bits(0x3f99999a)); // 1.2

        write_live!(self, donation_count_this_period, 0.0);
        write_live!(self, donation_count_bound, 3);
        write_live!(self, donation_amount_min, 10000);
        write_live!(self, donation_amount_max, 20000);

        write_live!(self, donation_chance_percent, 0);
        write_live!(self, species_rating_cap, 44);
        write_live!(self, membership_join_happiness, 80);
        write_live!(self, membership_join_factor, 10);
        write_live!(self, endowment_gift_low, 10000);
        write_live!(self, endowment_gift_high, 20000);
        write_live!(self, membership_join_chance, 50);
        write_live!(self, high_zoo_esthetic, f32::from_bits(0x3e4ccccd)); // 0.2
        write_live!(self, high_zoo_esthetic_change, 0);
        write_live!(self, low_zoo_esthetic, 0.0);
        write_live!(self, low_zoo_esthetic_change, 0);
        write_live!(self, research_cost, f32::from_bits(0x447a0000)); // 1000.0

        write_live!(self, pricing_factor, f32::from_bits(0x3f800000)); // 1.0
        write_live!(self, donation_factor, f32::from_bits(0x2a9c5fff));
        write_live!(self, building_use_cost_default, f32::from_bits(0x41e80000)); // 29.0
        write_live!(self, building_use_cost_max, f32::from_bits(0x42c80000)); // 100.0
        write_live!(self, zoo_doo_recycling_amount, f32::from_bits(0x42480000)); // 50.0
        write_live!(self, admission_income_multiplier, f32::from_bits(0x3f800000)); // 1.0

        let old_date = get_old_date() as u64;
        write_live!(self, last_animal_escape_timestamp_low, old_date as u32);
        write_live!(self, last_animal_escape_timestamp_high, (old_date >> 32) as u32);

        write_live!(self, admission_price_min, 0.0);
        write_live!(self, admission_price_max, f32::from_bits(0x42c80000)); // 100.0

        // admission_price (+0x1150) is deliberately never written above - see this method's doc
        // comment. Whatever the buffer already held gets clamped in place by the call below.
        let seed_price = self.admission_price;
        self.set_adult_admission_price(seed_price);

        self.override_config(config);
    }

    /// Reimplementation of `ZooStatus::override` (`0x004bbef5`), Stage 6 of the implementation plan. Per
    /// `ZooStatus_override.c` (read in full, now fully - see below). The sidecar `.asm` still only covers
    /// the leading three `[checks]` reads plus the `getFloatList` size check up to its `JMP 0x00591c0f`
    /// tail-call (the raw-byte dump tool that produced it stops at that boundary), but the decompiler's
    /// own reconstructed control flow graph - the `.c` - now includes a real, regenerated body for that
    /// tail-called continuation (previously an opaque `FUN_00591c0f` with no decompile at all - see below)
    /// and is what this port follows for the whole method.
    ///
    /// Real vanilla `this` argument is `config: *const BFConfigFile` from the caller (`ZooStatus::init`'s
    /// own tail, or `ZTGameMgr::overrideNewGameDefaults`) - unlike `ztshowmgr.rs`'s `init_show_params`,
    /// this method never constructs or tears down that `BFConfigFile` itself, it only reads one the
    /// caller already owns.
    ///
    /// Null-checks `config` first, exactly like vanilla - passing null (e.g. from a caller that has no
    /// config loaded) is a real, intentional early-return, not a bug.
    ///
    /// Every `getInt`/`getFloat` call below is a direct transcription of `ZooStatus_override.c`'s own
    /// section/key/destination triples, in vanilla's exact call order (see [`override_config_keys`] for
    /// the string-literal addresses, each one copied straight from that file's own Ghidra symbol names).
    /// `[checks]` is real vanilla's own section name for the first three; every other key lives in
    /// `[characteristics]`.
    ///
    /// **The `cAdultAdmission` `getFloatList` call, resolved.** A regenerated decompile of this method
    /// (the `FUN_00591c0f` tail-call site now has a real body instead of an opaque, undecompiled function)
    /// shows the size-checked branch is a plain copy loop, not an early return:
    /// ```c
    /// BFConfigFile::getFloatList(param_1,(char *)&local_c,s_characteristics_0063f5c4);
    /// if ((local_8 - (int)local_c & 0xfffffffcU) == 0x14) {
    ///   puVar4 = (undefined4 *)((int)&UNK_006392a4 + 8);
    ///   do {
    ///     *puVar4 = *(undefined4 *)((int)puVar4 + (int)(local_c + -0x18e4ab));
    ///     puVar4 = puVar4 + 1;
    ///   } while (puVar4 < &DAT_006392c0);
    /// }
    /// ```
    /// `&UNK_006392a4 + 8 = 0x6392ac`, and the loop's own bound (`&DAT_006392c0`) makes the write range
    /// `0x6392ac..0x6392c0` - five contiguous `f32` slots, copied straight from the `cAdultAdmission`
    /// vector (confirmed 5 elements exactly, per the size check). This is a **global**, not a `this`-relative
    /// write, matching what an earlier pass of this method's own doc comment already deduced from
    /// process-of-elimination (every `this`-relative offset `override` touches was already fully
    /// accounted for elsewhere with zero bytes spare) and from the macOS decompile's structurally
    /// equivalent, non-early-returning version of the same branch: `0x6392ac..0x6392c0` is exactly
    /// [`raw_globals::PRICE_TIER_BOUNDARY_0_RVA`]`..=`[`raw_globals::PRICE_TIER_BOUNDARY_4_RVA`] - the
    /// same four boundaries [`Self::price_tier`] (already ported, Stage 4) already reads, plus one more
    /// slot that method doesn't consume. So `cAdultAdmission`'s 5 config values
    /// (real `economy.cfg`: `49`/`29`/`19`/`9`/`0`) are genuinely the live source of `newguestChecks`'
    /// price-tier bucketing - not hardcoded constants, as this plan originally assumed when those globals
    /// were first named. Implemented here via [`bfconfigfile::get_float_list`]/[`VanillaFloatVector`] (see the latter's
    /// own doc comment for the deliberate-leak teardown choice) -
    /// live-verified byte-identical against real vanilla by `ZOOSTATUS_OVERRIDE`
    /// (`reimplementation_tests/mod.rs`), which runs both poles against the same real, loaded
    /// `economy.cfg` and confirms this write lands in the same place real vanilla's does.
    pub fn override_config(&self, config: *const c_void) {
        if config.is_null() {
            return;
        }

        use override_config_keys::*;

        let config = config as u32;
        let base = get_module_base("zoo.exe") as u32;

        let get_i = |section: u32, key: u32, out: *mut i32| {
            bfconfigfile::get_int(config, base + section, base + key, out as u32);
        };
        let get_f = |section: u32, key: u32, out: *mut f32| {
            bfconfigfile::get_float(config, base + section, base + key, out as u32);
        };

        get_i(CHECKS_SECTION_RVA, RATING_KEY_RVA, ::core::ptr::addr_of!(self.rating_check_interval).cast_mut());
        get_i(CHECKS_SECTION_RVA, MESSAGE_KEY_RVA, ::core::ptr::addr_of!(self.message_check_interval).cast_mut());
        get_i(CHECKS_SECTION_RVA, NEWGUEST_KEY_RVA, ::core::ptr::addr_of!(self.newguest_check_interval).cast_mut());

        // cAdultAdmission getFloatList + copy loop (formerly an opaque `FUN_00591c0f` tail-call - see
        // this method's own doc comment for how that got resolved). Writes into a global, not `this` -
        // see raw_globals::PRICE_TIER_BOUNDARY_0_RVA..`_4_RVA`'s own doc comments.
        let mut admission_tiers = VanillaFloatVector::rvo_target();
        bfconfigfile::get_float_list(config, admission_tiers.as_ptr() as u32, base + CHARACTERISTICS_SECTION_RVA, base + C_ADULT_ADMISSION_KEY_RVA);
        if admission_tiers.as_slice().len() == 5 {
            let boundary_rvas = [
                raw_globals::PRICE_TIER_BOUNDARY_0_RVA,
                raw_globals::PRICE_TIER_BOUNDARY_1_RVA,
                raw_globals::PRICE_TIER_BOUNDARY_2_RVA,
                raw_globals::PRICE_TIER_BOUNDARY_3_RVA,
                raw_globals::PRICE_TIER_BOUNDARY_4_RVA,
            ];
            for (&rva, &value) in boundary_rvas.iter().zip(admission_tiers.as_slice()) {
                save_to_memory(base + rva, value);
            }
        }

        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_ANIMALS_SICK_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_animals_sick_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_SICK_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x70).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_PROTESTORS_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x74).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_HUNGRY_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_hungry_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_HUNGRY_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x7c).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_THIRSTY_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_thirsty_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_THIRSTY_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x84).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_BATHROOM_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_bathroom_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_BATHROOM_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x8c).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_SOUVENIR_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_souvenir_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_SOUVENIR_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0x94).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_REMOVE_ANIMAL_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_remove_animal_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_TIRED_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_tired_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_TIRED_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0xa0).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_TRASH_GUESTS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_trash_guests_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_PCT_TRASH_KEY_RVA, ::core::ptr::addr_of!(self.message_threshold_0xa8).cast_mut());

        get_i(CHARACTERISTICS_SECTION_RVA, C_CREATE_GUEST_CHANCE_VERY_LOW_KEY_RVA, ::core::ptr::addr_of!(self.guest_type_arrival_multiplier[0]).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_CREATE_GUEST_CHANCE_LOW_KEY_RVA, ::core::ptr::addr_of!(self.guest_type_arrival_multiplier[1]).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_CREATE_GUEST_CHANCE_MED_KEY_RVA, ::core::ptr::addr_of!(self.guest_type_arrival_multiplier[2]).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_CREATE_GUEST_CHANCE_HIGH_KEY_RVA, ::core::ptr::addr_of!(self.guest_type_arrival_multiplier[3]).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_CREATE_GUEST_CHANCE_VERY_HIGH_KEY_RVA, ::core::ptr::addr_of!(self.guest_type_arrival_multiplier[4]).cast_mut());

        get_i(CHARACTERISTICS_SECTION_RVA, C_LOAN_AVAILABLE_KEY_RVA, ::core::ptr::addr_of!(self.loan_available).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HIGH_ZOO_VALUE_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.high_zoo_value_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_LOW_ZOO_VALUE_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.low_zoo_value_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_HIGH_ZOO_VALUE_KEY_RVA, ::core::ptr::addr_of!(self.high_zoo_value).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_LOW_ZOO_VALUE_KEY_RVA, ::core::ptr::addr_of!(self.low_zoo_value).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HIGH_SPECIES_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.high_species_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HAPPY_DIVERSE_ANIMALS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.happy_diverse_animals_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_LOW_SPECIES_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.low_species_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_DIVERSE_ANIMALS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_diverse_animals_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HIGH_AVG_ANIMAL_HAPPY_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.high_avg_animal_happy_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HAPPY_ANIMALS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.happy_animals_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_LOW_AVG_ANIMAL_HAPPY_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.low_avg_animal_happy_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_ANIMALS_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_animals_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HIGH_AVG_GUEST_HAPPY_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.high_avg_guest_happy_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HAPPY_GUEST_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.happy_guest_change).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_LOW_AVG_GUEST_HAPPY_THRESHOLD_KEY_RVA, ::core::ptr::addr_of!(self.low_avg_guest_happy_threshold).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ANGRY_GUEST_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.angry_guest_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_ITEM_CHEAP_KEY_RVA, ::core::ptr::addr_of!(self.item_cheap).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_ITEM_EXPENSIVE_KEY_RVA, ::core::ptr::addr_of!(self.item_expensive).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_HIGH_ZOO_ESTHETIC_KEY_RVA, ::core::ptr::addr_of!(self.high_zoo_esthetic).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_HIGH_ZOO_ESTHETIC_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.high_zoo_esthetic_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_LOW_ZOO_ESTHETIC_KEY_RVA, ::core::ptr::addr_of!(self.low_zoo_esthetic).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_LOW_ZOO_ESTHETIC_CHANGE_KEY_RVA, ::core::ptr::addr_of!(self.low_zoo_esthetic_change).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_RESEARCH_COST_KEY_RVA, ::core::ptr::addr_of!(self.research_cost).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_ADMISSION_MULTIPLE_KEY_RVA, ::core::ptr::addr_of!(self.admission_income_multiplier).cast_mut());

        get_i(CHARACTERISTICS_SECTION_RVA, C_DONATIONS_AVAIL_KEY_RVA, ::core::ptr::addr_of!(self.donation_count_bound).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_DONATION_LOW_KEY_RVA, ::core::ptr::addr_of!(self.donation_amount_min).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_DONATION_HIGH_KEY_RVA, ::core::ptr::addr_of!(self.donation_amount_max).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_DONATION_CHANCE_KEY_RVA, ::core::ptr::addr_of!(self.donation_chance_percent).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_SPECIES_AVAILABLE_KEY_RVA, ::core::ptr::addr_of!(self.species_rating_cap).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_MEMBERSHIP_JOIN_FACTOR_KEY_RVA, ::core::ptr::addr_of!(self.membership_join_factor).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_MEMBERSHIP_JOIN_HAPPINESS_KEY_RVA, ::core::ptr::addr_of!(self.membership_join_happiness).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ENDOWMENT_GIFT_LOW_KEY_RVA, ::core::ptr::addr_of!(self.endowment_gift_low).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_ENDOWMENT_GIFT_HIGH_KEY_RVA, ::core::ptr::addr_of!(self.endowment_gift_high).cast_mut());
        get_i(CHARACTERISTICS_SECTION_RVA, C_MEMBERSHIP_JOIN_CHANCE_KEY_RVA, ::core::ptr::addr_of!(self.membership_join_chance).cast_mut());

        get_f(CHARACTERISTICS_SECTION_RVA, C_PRICING_FACTOR_KEY_RVA, ::core::ptr::addr_of!(self.pricing_factor).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_DONATION_FACTOR_KEY_RVA, ::core::ptr::addr_of!(self.donation_factor).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_BUILDING_USE_COST_DEFAULT_KEY_RVA, ::core::ptr::addr_of!(self.building_use_cost_default).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_BUILDING_USE_COST_MAX_KEY_RVA, ::core::ptr::addr_of!(self.building_use_cost_max).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_ZOO_DOO_RECYCLING_AMOUNT_KEY_RVA, ::core::ptr::addr_of!(self.zoo_doo_recycling_amount).cast_mut());

        get_f(CHARACTERISTICS_SECTION_RVA, C_MIN_ADULT_ADMISSION_PRICE_KEY_RVA, ::core::ptr::addr_of!(self.admission_price_min).cast_mut());
        get_f(CHARACTERISTICS_SECTION_RVA, C_MAX_ADULT_ADMISSION_PRICE_KEY_RVA, ::core::ptr::addr_of!(self.admission_price_max).cast_mut());
        if self.admission_price_max < self.admission_price_min {
            let (new_min, new_max) = (self.admission_price_max, self.admission_price_min);
            write_live!(self, admission_price_min, new_min);
            write_live!(self, admission_price_max, new_max);
        }

        let seed_price = self.admission_price;
        self.set_adult_admission_price(seed_price);
    }

    /// Reimplementation of `ZooStatus::resetFinanceInfo` (`0x004c9f13`). Per
    /// `ZooStatus_resetFinanceInfo.c`/`.asm` (both read in full): exactly [`Self::init`]'s three
    /// zero-loops plus the same two index resets, then [`Self::calculate_sums`] (native as of Stage 5) -
    /// no config-driven tail, unlike `init`. No dedicated live test: the zero-loop logic is the same as
    /// [`Self::init`]'s (which does have one), and [`Self::calculate_sums`] has its own dedicated live
    /// test.
    pub fn reset_finance_info(&self) {
        self.zero_history_regions();
        write_live!(self, current_month_index, 1);
        write_live!(self, current_year_index, 0);
        self.calculate_sums();
    }

    /// The three history-array zero-loops shared verbatim by [`Self::init`] and
    /// [`Self::reset_finance_info`] (`ZooStatus_init.asm:105-135` / `ZooStatus_resetFinanceInfo.asm`
    /// are byte-identical over this span).
    pub(crate) fn zero_history_regions(&self) {
        write_live!(self, monthly_history, [[0.0; 12]; 31]);
        write_live!(self, yearly_history, [[0.0; 20]; 31]);
        write_live!(self, flat_totals, [0.0; 31]);
    }

    /// Shared write pattern for the 14 "simple accumulator" methods below (Stage 3 of the
    /// implementation plan) - each one adds `amount` to its own monthly/yearly/flat slot and applies
    /// `shared_sign * amount` to a slot shared by every other method in its group (`spend*`: `-1.0`,
    /// draining a shared expense total; `refund*`/`increase*`/`buyPeopleFood`: `+1.0`, feeding a shared
    /// income total - see `ZooStatus_spendConstruction.asm`, read in full, for the six-write shape this
    /// mirrors exactly, confirmed byte-for-byte identical across all 14 `.asm` files bar the six literal
    /// offsets).
    ///
    /// Offsets are the *raw* struct-relative byte addresses `.asm` gives per method (the plan's
    /// per-method offset table), not decomposed into [`Self::monthly_history`]/[`Self::yearly_history`]'s
    /// `[category][column]` indexing - real vanilla addresses each slot as `LEA
    /// [ECX+EAX*4+<literal offset>]` with `EAX` = [`Self::current_month_index`]/
    /// [`Self::current_year_index`], and the per-method literal offsets don't cleanly resolve to a
    /// `category*0x30`/`category*0x50` row base under any grid model checked so far (the plan's own "Open
    /// questions" section) - so this mirrors the real addressing mode directly instead of guessing a row
    /// index. [`Self::flat_totals`]' slots, by contrast, are never index-scaled (`.asm` addresses them as
    /// a bare `[ECX+<offset>]`), so `flat_own`/`flat_shared` are used as-is.
    // The eight args mirror the six raw byte-offset literals `amount`/`shared_sign` are applied to
    // (see above) - a params struct would obscure the 1:1 correspondence with the `.asm` addressing.
    #[allow(clippy::too_many_arguments)]
    fn accumulate(&self, monthly_own: u32, monthly_shared: u32, yearly_own: u32, yearly_shared: u32, flat_own: u32, flat_shared: u32, amount: f32, shared_sign: f32) {
        let base = self as *const Self as u32;
        let month_offset = self.current_month_index as u32 * 4;
        let year_offset = self.current_year_index as u32 * 4;

        for (addr, sign) in [
            (base + monthly_own + month_offset, 1.0),
            (base + monthly_shared + month_offset, shared_sign),
            (base + yearly_own + year_offset, 1.0),
            (base + yearly_shared + year_offset, shared_sign),
            (base + flat_own, 1.0),
            (base + flat_shared, shared_sign),
        ] {
            save_to_memory(addr, get_from_memory::<f32>(addr) + sign * amount);
        }
    }

    /// `ZooStatus::spendConstruction` (`0x004d9250`). Per `ZooStatus_spendConstruction.asm` (read in
    /// full, quoted in the plan): monthly `0x1e0`(own)/`0x3f0`(shared), yearly `0x814`/`0xb84`, flat
    /// `0x10e0`/`0x110c`.
    pub fn spend_construction(&self, amount: f32) {
        self.accumulate(0x1e0, 0x3f0, 0x814, 0xb84, 0x10e0, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::spendBuildingUpkeep` (`0x0049bd80`). Monthly `0x690`/`0x3f0`, yearly `0xfe4`/`0xb84`,
    /// flat `0x1144`/`0x110c`.
    pub fn spend_building_upkeep(&self, amount: f32) {
        self.accumulate(0x690, 0x3f0, 0xfe4, 0xb84, 0x1144, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::spendGuideWages` (`0x0048bd8b`). Monthly `0x390`/`0x3f0`, yearly `0xae4`/`0xb84`, flat
    /// `0x1104`/`0x110c`.
    pub fn spend_guide_wages(&self, amount: f32) {
        self.accumulate(0x390, 0x3f0, 0xae4, 0xb84, 0x1104, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::buyAnimal` (`0x004e1fde`). Monthly `0x1b0`/`0x3f0`, yearly `0x7c4`/`0xb84`, flat
    /// `0x10dc`/`0x110c`.
    ///
    /// **Renamed (Stage 10)**, same bytes/offsets/logic: `generated.rs` originally mislabeled this
    /// address `SPEND_KEEPER_WAGES_0` (an OOAnalyzer artifact) - Stage 3 ported these exact bytes under
    /// that wrong name. A fresh Windows Ghidra pass plus a macOS-caller cross-check (see the plan's "The
    /// macOS-only methods" section) confirmed the real method is `buyAnimal`, byte-identical to the macOS
    /// `_ZooStatus__buyAnimal.c` export, and the regen landed the correction (`generated.rs`'s
    /// `SPEND_KEEPER_WAGES_0` constant is gone, replaced by `BUY_ANIMAL` at the same address). No other
    /// call site needed touching - Stage 3's own accumulator group has no `ZTGameMgr` call-through site
    /// for this method.
    pub fn buy_animal(&self, amount: f32) {
        self.accumulate(0x1b0, 0x3f0, 0x7c4, 0xb84, 0x10dc, 0x110c, amount, -1.0);
    }

    /// Reimplementation of `ZooStatus::healAnimal` (`0x0047039e`), Stage 10 - one of the five real
    /// Windows methods a fresh Ghidra pass recovered from the macOS-only corpus (see the plan's "The
    /// macOS-only methods - resolved" section). Per `ZooStatus_healAnimal.asm` (read in full): the same
    /// `spend*`-shape [`Self::accumulate`] call as Stage 3's group - own slot `+= amount` (monthly `0x180`,
    /// yearly `0x774`, flat `0x10d8`), shared slot `-= amount` (the same `spend*`-family shared triple,
    /// monthly/yearly/flat `0x3f0`/`0xb84`/`0x110c`). Called from `ZTGoalHealAnimal::complete`
    /// (`0x00470261`, still a vanilla call-through - `ZTGoal*` isn't reimplemented).
    pub fn heal_animal(&self, amount: f32) {
        self.accumulate(0x180, 0x3f0, 0x774, 0xb84, 0x10d8, 0x110c, amount, -1.0);
    }

    /// Reimplementation of `ZooStatus::purchaseFood` (`0x0048f7e9`), Stage 10 - see [`Self::heal_animal`]'s
    /// doc comment for the macOS-recovery context. Per `ZooStatus_purchaseFood.asm` (read in full): own
    /// slot `+= amount` (monthly `0x150`, yearly `0x724`, flat `0x10d4`), shared slot `-= amount` (the
    /// same `spend*`-family shared triple). Called from `ZTGoalPuttingFood::complete` (`0x0048f624`, a
    /// vanilla call-through).
    ///
    /// **Monthly own base is `0x150`, not `0x154`** - a real, confirmed-in-`.asm` 4-byte offset from this
    /// struct's own [`Self::monthly_history`] field (whose declared base comes from `init`'s zero-loop
    /// start). Not a bug in this port: [`Self::get_status`]'s own `.asm`-derived addressing computes the
    /// exact same `0x150` row-0 base independently (see its doc comment for the full evidence and why the
    /// aliased slot - which overlaps [`Self::current_year_index`]'s own 4 bytes at `index == 0` - is dead
    /// in real play, since [`Self::current_month_index`] defaults to `1` and this codebase has no evidence
    /// it's ever `0`). This port reproduces vanilla's raw addressing exactly, matching every other
    /// accumulator method in this file (`Self::accumulate`'s own raw byte offsets, not the named array
    /// fields), rather than "fixing" what isn't a divergence from real vanilla.
    pub fn purchase_food(&self, amount: f32) {
        self.accumulate(0x150, 0x3f0, 0x724, 0xb84, 0x10d4, 0x110c, amount, -1.0);
    }

    /// Reimplementation of `ZooStatus::increaseAdmissionsIncome` (`0x004f7da4`), Stage 10 - see
    /// [`Self::heal_animal`]'s doc comment for the macOS-recovery context. Per
    /// `ZooStatus_increaseAdmissionsIncome.asm` (read in full): the "income" sign pattern (own **and**
    /// shared slots both `+= amount`, like [`Self::increase_donations`]/[`Self::increase_endowment`]) -
    /// own monthly `0x240`, yearly `0x8b4`, flat `0x10e8`; shared monthly/yearly/flat
    /// `0x3f0`/`0xb84`/`0x110c`. Called from [`Self::create_guest`].
    pub fn increase_admissions_income(&self, amount: f32) {
        self.accumulate(0x240, 0x3f0, 0x8b4, 0xb84, 0x10e8, 0x110c, amount, 1.0);
    }

    /// Reimplementation of `ZooStatus::increaseAdmissions` (`0x004f7e2f`), Stage 10 - see
    /// [`Self::heal_animal`]'s doc comment for the macOS-recovery context. Per
    /// `ZooStatus_increaseAdmissions.asm` (read in full, `i32` guest count, not a pre-converted `f32`):
    /// writes `count` (int-to-float converted) into **four** slots, not [`Self::accumulate`]'s usual six -
    /// monthly `0x210`, yearly `0x864`, flat `0x10e4`, plus a **second** monthly write at `0x5d0` - no
    /// shared-slot writes at all, the one accumulator method in this file that fits neither the
    /// `spend*`/`refund*`-family sign pattern nor the plain "income" pattern. Same shape as
    /// [`Self::change_endowment_members`]'s own hand-rolled write loop, for the same reason (doesn't fit
    /// [`Self::accumulate`]'s six-slot signature).
    pub fn increase_admissions(&self, count: i32) {
        let amount = count as f32;
        let base = self as *const Self as u32;
        let month_offset = self.current_month_index as u32 * 4;
        let year_offset = self.current_year_index as u32 * 4;

        for addr in [base + 0x210 + month_offset, base + 0x864 + year_offset, base + 0x10e4, base + 0x5d0 + month_offset] {
            save_to_memory(addr, get_from_memory::<f32>(addr) + amount);
        }
    }

    /// Reimplementation of `ZooStatus::getStatus` (`0x0041dd64`), Stage 10 - the last of the six real
    /// Windows methods a fresh Ghidra pass recovered from the macOS-only corpus (see the plan's "The
    /// macOS-only methods - resolved" section). A generic history-region reader the zoo-status UI graph
    /// renderers (`_updateGraphs`/`_updateAttendanceGraph`/etc., all now decompiled) pull every series
    /// through - `when` selects the region (`0` = monthly, row stride `0x30`, row-0 base `0x150`; `1` =
    /// yearly, row stride `0x50`, row-0 base `0x724`; `2` = flat, row base `0x10d4`, `index` ignored;
    /// anything else returns [`raw_globals::ATTENDANCE_VS_RESEARCH_THRESHOLD_RVA`]'s live value
    /// unconditionally - real vanilla's own fallback, not an error path this port invented), `index == -1`
    /// defaults to the region's own rolling write cursor ([`Self::current_month_index`]/
    /// [`Self::current_year_index`]) for the monthly/yearly cases. Derived directly from
    /// `ZooStatus_getStatus.asm` (read in full - the `.c` decompile is unusable, pure pointer-arithmetic
    /// noise on a `float10*` return type - `generated.rs`'s own `GET_STATUS` entry has since been
    /// corrected to `-> f32` to match).
    ///
    /// **A genuine 4-byte discrepancy with this struct's own [`Self::monthly_history`] field is real, not
    /// a bug in this port**: `monthly_history` declares base `0x154` (from `init`'s zero-loop start), but
    /// `getStatus`'s own monthly row-0 base is `0x150` - one slot before. [`Self::current_month_index`]
    /// defaults to `1` and this codebase has no evidence it's ever `0` in real play, so the aliased slot
    /// (`0x150`, which overlaps [`Self::current_year_index`]'s own 4 bytes when `index == 0`) is dead in
    /// practice; this port reproduces the raw `.asm` addressing exactly rather than "fixing" it, the same
    /// way [`Self::purchase_food`]'s own row-0 base does (see its doc comment - both were derived
    /// independently and agree). No such discrepancy exists for the yearly/flat regions (`0x724`/`0x10d4`
    /// match [`Self::yearly_history`]/[`Self::flat_totals`]'s own declared bases exactly).
    pub fn get_status(&self, category: i32, when: i32, index: i32) -> f32 {
        let base = self as *const Self as u32;
        let addr = match when {
            0 => {
                let idx = if index == -1 { self.current_month_index } else { index };
                (base as i32 + 0x150 + category * 0x30 + idx * 4) as u32
            }
            1 => {
                let idx = if index == -1 { self.current_year_index } else { index };
                (base as i32 + 0x724 + category * 0x50 + idx * 4) as u32
            }
            2 => (base as i32 + 0x10d4 + category * 4) as u32,
            _ => return get_from_memory(get_module_base("zoo.exe") as u32 + raw_globals::ATTENDANCE_VS_RESEARCH_THRESHOLD_RVA),
        };
        get_from_memory(addr)
    }

    /// `ZooStatus::spendKeeperWages_1` (`0x005ad038`). Monthly `0x360`/`0x3f0`, yearly `0xa94`/`0xb84`,
    /// flat `0x1100`/`0x110c`.
    pub fn spend_keeper_wages_1(&self, amount: f32) {
        self.accumulate(0x360, 0x3f0, 0xa94, 0xb84, 0x1100, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::spendMaintWages` (`0x00483d34`). Monthly `0x3c0`/`0x3f0`, yearly `0xb34`/`0xb84`, flat
    /// `0x1108`/`0x110c`.
    pub fn spend_maint_wages(&self, amount: f32) {
        self.accumulate(0x3c0, 0x3f0, 0xb34, 0xb84, 0x1108, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::spendMarketing` (`0x0041f368`). Monthly `0x6c0`/`0x3f0`, yearly `0x1034`/`0xb84`, flat
    /// `0x1148`/`0x110c`.
    pub fn spend_marketing(&self, amount: f32) {
        self.accumulate(0x6c0, 0x3f0, 0x1034, 0xb84, 0x1148, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::spendResearch` (`0x0041f3f3`). Monthly `0x4e0`/`0x3f0`, yearly `0xd14`/`0xb84`, flat
    /// `0x1120`/`0x110c`.
    pub fn spend_research(&self, amount: f32) {
        self.accumulate(0x4e0, 0x3f0, 0xd14, 0xb84, 0x1120, 0x110c, amount, -1.0);
    }

    /// `ZooStatus::refundAnimalCost` (`0x0048d2da`). Monthly `0x330`/`0x3f0`, yearly `0xa44`/`0xb84`, flat
    /// `0x10fc`/`0x110c` - unlike the `spend*` group, the shared slot is also *added to* here (a refund
    /// reverses a prior spend, but vanilla adds rather than double-subtracting - see the plan's own note
    /// on this).
    pub fn refund_animal_cost(&self, amount: f32) {
        self.accumulate(0x330, 0x3f0, 0xa44, 0xb84, 0x10fc, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::refundConstruction` (`0x004f9329`). Monthly `0x300`/`0x3f0`, yearly `0x9f4`/`0xb84`,
    /// flat `0x10f8`/`0x110c`.
    pub fn refund_construction(&self, amount: f32) {
        self.accumulate(0x300, 0x3f0, 0x9f4, 0xb84, 0x10f8, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::increaseDonations` (`0x0042ebbe`). Monthly `0x2d0`/`0x3f0`, yearly `0x9a4`/`0xb84`,
    /// flat `0x10f4`/`0x110c`.
    pub fn increase_donations(&self, amount: f32) {
        self.accumulate(0x2d0, 0x3f0, 0x9a4, 0xb84, 0x10f4, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::increaseEndowment` (`0x0048442b`). Monthly `0x510`/`0x3f0`, yearly `0xd64`/`0xb84`,
    /// flat `0x1124`/`0x110c`.
    pub fn increase_endowment(&self, amount: f32) {
        self.accumulate(0x510, 0x3f0, 0xd64, 0xb84, 0x1124, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::increaseShowAdmission` (`0x005a9718`). Monthly `0x6f0`/`0x3f0`, yearly `0x1084`/`0xb84`,
    /// flat `0x114c`/`0x110c`.
    pub fn increase_show_admission(&self, amount: f32) {
        self.accumulate(0x6f0, 0x3f0, 0x1084, 0xb84, 0x114c, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::buyPeopleFood` (`0x0042df22`). Monthly `0x270`/`0x3f0`, yearly `0x904`/`0xb84`, flat
    /// `0x10ec`/`0x110c`.
    pub fn buy_people_food(&self, amount: f32) {
        self.accumulate(0x270, 0x3f0, 0x904, 0xb84, 0x10ec, 0x110c, amount, 1.0);
    }

    /// `ZooStatus::changeEndowmentMembers` (`0x005ad160`), the one accumulator outlier - takes an `i32`
    /// member-count delta (not a pre-converted `f32`), and its three-way `if`/`else if` shape (per
    /// `ZooStatus_changeEndowmentMembers.c`/`.asm`, both read in full) doesn't fit [`Self::accumulate`]:
    ///
    /// - An **unconditional** base write always happens, every call: monthly `0x540`, yearly `0xdb4`,
    ///   flat `0x1128`, each `+= delta as f32`.
    /// - If `delta > 0`, a *second* triple is also added: monthly `0x570`, yearly `0xe04`, flat `0x112c`.
    /// - If `delta < 0`, a *different* triple is *subtracted* by the (negative) `delta as f32` - i.e.
    ///   `field -= delta as f32`, which **adds** `abs(delta)` since `delta as f32` is itself negative:
    ///   monthly `0x5a0`, yearly `0xe54`, flat `0x1130`.
    /// - `delta == 0` touches only the unconditional base triple, matching neither `if`.
    ///
    /// The base/positive/negative offsets for each region are exactly one row apart (`0x540`/`0x570`/
    /// `0x5a0` differ by `0x30`, the monthly row stride; `0xdb4`/`0xe04`/`0xe54` differ by `0x50`, the
    /// yearly row stride; `0x1128`/`0x112c`/`0x1130` differ by `4`, adjacent flat slots) - internally
    /// consistent confirmation that these are three distinct rows/slots, not a typo in either source.
    pub fn change_endowment_members(&self, delta: i32) {
        let amount = delta as f32;
        let base = self as *const Self as u32;
        let month_offset = self.current_month_index as u32 * 4;
        let year_offset = self.current_year_index as u32 * 4;

        for addr in [base + 0x540 + month_offset, base + 0xdb4 + year_offset, base + 0x1128] {
            save_to_memory(addr, get_from_memory::<f32>(addr) + amount);
        }

        if delta > 0 {
            for addr in [base + 0x570 + month_offset, base + 0xe04 + year_offset, base + 0x112c] {
                save_to_memory(addr, get_from_memory::<f32>(addr) + amount);
            }
        } else if delta < 0 {
            for addr in [base + 0x5a0 + month_offset, base + 0xe54 + year_offset, base + 0x1130] {
                save_to_memory(addr, get_from_memory::<f32>(addr) - amount);
            }
        }
    }

    /// Counts the live `std::list<ZTAnimal*>` of currently-escaped animals
    /// ([`raw_globals::ESCAPED_ANIMAL_LIST_SENTINEL_RVA`]) - shared by [`Self::rating_checks`] (and by
    /// vanilla's own `newguestChecks`, which independently performs the identical walk to gate new-guest
    /// arrivals while any animal is loose - `newguestChecks` itself stays a vanilla call-through this
    /// stage, see [`Self::update`]'s doc comment, so this helper is only exercised via `rating_checks`
    /// here). Read-only pointer-chasing over vanilla's own live container - no allocation/freeing of our
    /// own, so none of `CLAUDE.md`'s cross-allocator hazards apply (same shape as `calculateSums`' tile
    /// walk).
    fn count_escaped_animals() -> i32 {
        // `DAT_00638fb0` is a global *pointer variable* whose stored value is the sentinel's real
        // address (confirmed by `ratingChecks.asm`: `MOV ECX, dword ptr DAT_00638fb0` loads the global's
        // *value*, not `LEA ECX, DAT_00638fb0` - a genuine extra level of indirection versus this
        // helper's first draft, which wrongly treated the global's own address as the sentinel and could
        // walk garbage pointers forever).
        let global_addr = get_module_base("zoo.exe") as u32 + raw_globals::ESCAPED_ANIMAL_LIST_SENTINEL_RVA;
        let sentinel: u32 = get_from_memory(global_addr);
        let mut node: u32 = get_from_memory(sentinel);
        let mut count = 0;
        while node != sentinel {
            node = get_from_memory(node);
            count += 1;
        }
        count
    }

    /// Reimplementation of `ZooStatus::animalEscaped` (`0x0050cde4`), Stage 4. Per
    /// `ZooStatus_animalEscaped.c`/`.asm` (both read in full, `fastcall`/single-`this`-register, no other
    /// params): stamps the last-escape timestamp with the live game date, read through the already-ported
    /// [`crate::ztgamemgr::ZTGameMgr::get_date`] on the real `GLOBAL_ZTGameMgr` singleton (matching
    /// vanilla's own real body, which reads `GLOBAL_ZTGameMgr` directly rather than deriving it from
    /// `this` - `ZooStatus` has no back-pointer to its enclosing `ZTGameMgr`, and vanilla doesn't need one
    /// here either).
    pub fn animal_escaped(&self) {
        let date = globals().ztgamemgr().get_date();
        write_live!(self, last_animal_escape_timestamp_low, date as u32);
        write_live!(self, last_animal_escape_timestamp_high, (date >> 32) as u32);
    }

    /// Reimplementation of `ZooStatus::admissionMessage` (`0x00429d68`), Stage 4. Per
    /// `ZooStatus_admissionMessage.c`/`.asm` (both read in full): a one-line guard in front of a call to
    /// native [`f_zoo_message`] (`GLOBAL_BFUIMgr` is now resolved - see
    /// [`raw_globals::GLOBAL_BFUIMGR_RVA`] - so this no longer needs to stay a call-through to real
    /// vanilla `fZooMessage`).
    pub fn admission_message(&self, message_id: *const u32, param: u32) {
        if self.guest_tile_count > 10 {
            f_zoo_message(message_id, param, 0, 0);
        }
    }

    /// Reimplementation of `ZooStatus::newguestChecks` (per `generated.rs`'s `NEWGUEST_CHECKS` entry),
    /// Stage 4. Per `ZooStatus_newguestChecks.c`/`.asm`, re-read after a Ghidra re-pass cleaned up a
    /// genuinely-confusing earlier export (the prior `.c` had an impossible nested condition -
    /// `if (0x3c < iVar6) { ... }` inside a branch already guarded by `iVar6 < 0x3c` - that made the real
    /// low/mid attendance-tier dispatch impossible to confidently re-derive; the current export's own
    /// `WARNING: Removing unreachable block`/`Possible PIC construction... Changing call to branch` notes
    /// confirm Ghidra corrected a real analysis mistake, not just re-formatted the same logic). This
    /// resolves the ambiguity this plan previously flagged and lets `newguestChecks` join the fully-native
    /// tier alongside `message_checks`/`rating_checks`. `fZooMessage` itself (reached via [`Self::admission_message`])
    /// is native too - see [`f_zoo_message`].
    ///
    /// 1. Resets [`Self::newguest_check_elapsed`] (this check's own interval accumulator, matching
    ///    [`Self::message_checks`]/[`Self::rating_checks`]'s analogous resets).
    /// 2. Counts occupied habitats (`ZTHabitat::getNumAnimals(habitat, false) != 0`, real vanilla
    ///    call-through per-habitat over the already-reimplemented `ZTHabitatMgr::exhibit_array` - a
    ///    read-only walk of a container we already own the shape of, not a fresh dependency) and
    ///    currently-escaped animals ([`Self::count_escaped_animals`], shared with `rating_checks`).
    ///    Returns immediately if any animal is loose, or if no habitat has any animals at all - no new
    ///    guests arrive either way.
    /// 3. Buckets [`Self::admission_price`] into one of five tiers ([`Self::field_0x48`], `0..=4`) against
    ///    four boundary constants - unchanged from this plan's earlier analysis, already correctly derived
    ///    from the always-clean part of the old export.
    /// 4. Computes an attendance factor from [`Self::zoo_rating_current`] plus the live
    ///    `ZTMarketingMgr`'s current funding level's `benefit` (doubled if
    ///    [`raw_globals::DOUBLE_MARKETING_BENEFIT_FLAG_RVA`] is set) plus a flat `+30` if
    ///    [`raw_globals::FLAT_ATTENDANCE_BONUS_FLAG_RVA`] is set.
    /// 5. Buckets that attendance factor into four bands (`>=0x51`, `0x3c..=0x50`, `0x1e..=0x3b`,
    ///    `<=0x1d`) and, per `(band, price tier)`, either returns with no guest or selects one of
    ///    [`Self::guest_type_arrival_multiplier`]'s five entries as the [`Self::f_chance`] roll parameter - see
    ///    the `(band, tier) -> (multiplier index, shows admissionMessage)` table below, hand-verified
    ///    against every branch/jump target in `ZooStatus_newguestChecks.asm` (the price-tier/attendance
    ///    arithmetic and the `GLOBAL_ZTMarketingMgr`/`DAT_00638fb0` reads were already confirmed against
    ///    the `.asm` in this plan's Stage-0 pass; this pass re-confirmed every dispatch target/shared
    ///    label the cleaned-up `.c` introduces):
    ///
    ///    | Price tier | attendance `<=0x1d` | `0x1e..=0x3b` | `0x3c..=0x50` | attendance `>=0x51` |
    ///    |---|---|---|---|---|
    ///    | 0 | no guest | no guest | no guest | `mult[0]` |
    ///    | 1 | no guest | `mult[0]` | `mult[1]` | `mult[2]` |
    ///    | 2 | `mult[0]` | `mult[2]` | `mult[2]` | `mult[3]` |
    ///    | 3 | `mult[1]` | `mult[2]` | `mult[3]` | `mult[3]`, **shows message** |
    ///    | 4 | `mult[1]` | `mult[3]`, **shows message** | `mult[4]`, **shows message** | `mult[4]`, **shows message** |
    ///
    /// 6. Rolls [`Self::f_chance`] with the selected multiplier; on success, [`Self::create_guest`], then - only for the
    ///    table's marked cells - [`Self::admission_message`] with string id `0x2721`.
    ///
    /// The tier-bucketing and band/tier dispatch are pulled out into the two pure functions below
    /// ([`Self::price_tier`]/[`Self::newguest_dispatch`]) purely so they're unit-testable without live
    /// game state - `newguest_checks` itself can't get a `#[cfg(test)]` unit test (it reads
    /// `GLOBAL_ZTHabitatMgr`/`GLOBAL_ZTMarketingMgr`/the live escaped-animal list and adds a guest to the world),
    /// but the actual decision logic this stage's own re-derivation
    /// pass exists to get right can be, and is, covered directly.
    pub fn newguest_checks(&self) {
        write_live!(self, newguest_check_elapsed, 0);

        let habitat_mgr = globals().zthabitatmgr();
        let mut occupied_habitats = 0i32;
        for i in 0..habitat_mgr.exhibit_array().len() {
            let habitat_ptr = habitat_mgr.exhibit_array().get_ptr(i);
            if unsafe { ref_from_memory::<ZTHabitat>(habitat_ptr) }.get_num_animals(false) != 0 {
                occupied_habitats += 1;
            }
        }

        if Self::count_escaped_animals() != 0 {
            return;
        }
        if occupied_habitats == 0 {
            return;
        }

        let base = get_module_base("zoo.exe") as u32;
        let price = self.admission_price;
        let boundary_0: f32 = get_from_memory(base + raw_globals::PRICE_TIER_BOUNDARY_0_RVA);
        let boundary_1: f32 = get_from_memory(base + raw_globals::PRICE_TIER_BOUNDARY_1_RVA);
        let boundary_2: f32 = get_from_memory(base + raw_globals::PRICE_TIER_BOUNDARY_2_RVA);
        let boundary_3: f32 = get_from_memory(base + raw_globals::PRICE_TIER_BOUNDARY_3_RVA);

        write_live!(self, field_0x48, Self::price_tier(price, [boundary_0, boundary_1, boundary_2, boundary_3]));

        let mut attendance = self.zoo_rating_current;
        if let Some(marketing) = globals().ztmarketingmgr().marketing()
            && let Some(level) = marketing.funding_levels().get(marketing.current_funding_level() as usize)
        {
            let benefit = level.benefit();
            attendance += benefit;
            let double_benefit: u8 = get_from_memory(base + raw_globals::DOUBLE_MARKETING_BENEFIT_FLAG_RVA);
            if double_benefit != 0 {
                attendance += benefit;
            }
        }
        let flat_bonus: u8 = get_from_memory(base + raw_globals::FLAT_ATTENDANCE_BONUS_FLAG_RVA);
        if flat_bonus != 0 {
            attendance += 30;
        }

        let Some((chance_param, show_message)) = Self::newguest_dispatch(attendance, self.field_0x48, self.guest_type_arrival_multiplier) else {
            return;
        };

        if !Self::f_chance(chance_param) {
            return;
        }
        self.create_guest();
        if show_message {
            self.admission_message(0x2721 as *const u32, 0);
        }
    }

    /// `ZooStatus::fCreateGuest` (`0x004f6e3c`): unless the zoo is at `max_guests`, a guest of a random guest type
    /// arrives on the entrance tile, or without one on a random tile flagged for arrivals, and pays admission (half
    /// price for a child). Then `ZTCheat::guestEnters` runs. Nothing happens without an arrival tile or a guest type.
    pub fn create_guest(&self) {
        if self.guest_tile_count >= self.max_guests {
            return;
        }
        let base = get_module_base("zoo.exe") as u32;
        let world = globals().ztworldmgr_ptr() as u32;
        let map = world + WORLD_MAP;
        let (size_x, size_y): (i32, i32) = (get_from_memory(map + MAP_SIZE_X), get_from_memory(map + MAP_SIZE_Y));

        let mut tiles = Vec::new();
        let entrance = globals().zthabitatmgr().get_zoo_entrance_tile_ptr();
        if entrance != 0 && get_from_memory::<[u32; 2]>(entrance + TILE_POSITION) != [0, 0] {
            tiles.push(entrance);
        }
        if tiles.is_empty() {
            for x in 0..size_x {
                for y in 0..size_y {
                    let tile = crate::bfmap::get_tile_at(map, x, y);
                    if tile != 0 && get_from_memory::<u8>(tile + TILE_FLAGS) & TILE_GUESTS_ARRIVE != 0 {
                        tiles.push(tile);
                    }
                }
            }
        }
        if tiles.is_empty() {
            return;
        }

        type FindTypes = unsafe extern "thiscall" fn(u32, *mut [u32; 3], u32, u32, u32) -> *const [u32; 3];
        let find_types: FindTypes = unsafe { virtual_method(world, WORLD_FIND_TYPES_SLOT) };
        let mut types = PoolVec::four_byte_elements();
        unsafe { find_types(world, types.out_pointer(), base + crate::ztguest::GUEST_TYPE_TAG_RVA, 0, 0) };
        if types.is_empty() {
            return;
        }
        let type_count = (types.end() - types.begin()) / 4;
        let guest_type: u32 = get_from_memory(types.begin() + (crate::game_rand::next() % type_count) * 4);
        let create: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(guest_type, TYPE_CREATE_SLOT) };
        let guest = unsafe { create(guest_type, 0) };
        if guest == 0 {
            return;
        }

        let tile = tiles[crate::game_rand::next() as usize % tiles.len()];
        let position = globals()
            .ztworldmgr()
            .tile_to_world(get_from_memory::<IVec3>(tile + TILE_POSITION), IVec3::new(TILE_CENTRE, TILE_CENTRE, 0));
        let on_screen = crate::bfmap::world_to_virtual(map, position.to_array());
        save_to_memory(guest + ENTITY_SCREEN_POSITION, on_screen);
        unsafe { crate::bfentity::orientation::set_world_pos(guest, &position as *const IVec3 as u32) };
        let add_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 = unsafe { virtual_method(world, WORLD_ADD_ENTITY_SLOT) };
        unsafe { add_entity(world, guest) };

        let game_mgr = globals().ztgamemgr();
        // Single-precision products in vanilla's order, as the game's x87 precision rounds them.
        let price = if get_from_memory::<u32>(guest + GUEST_IS_CHILD) == 1 {
            self.admission_price * CHILD_PRICE_FACTOR
        } else {
            self.admission_price
        };
        let amount = price * self.admission_income_multiplier;
        let zoo_status = globals().ztgamemgr_ptr() as u32 + GAME_MGR_ZOO_STATUS;
        unsafe { ref_from_memory::<ZooStatus>(zoo_status as *const u32) }.increase_admissions_income(amount);
        game_mgr.add_cash(amount);
        self.increase_admissions(1);

        let this = self as *const Self as u32;
        for address in [
            this + MONTHLY_ARRIVALS + self.current_month_index as u32 * 4,
            this + YEARLY_ARRIVALS + self.current_year_index as u32 * 4,
            this + TOTAL_ARRIVALS,
        ] {
            save_to_memory(address, get_from_memory::<f32>(address) + 1.0);
        }
        crate::ztcheat::guest_enters();
    }

    /// `ZooStatus::fChance` (`0x004244ab`): whether a draw from the game's `rand` stream, taken modulo 100, falls below
    /// `percent`. A `percent` of zero answers `false` without drawing.
    pub(crate) fn f_chance(percent: i32) -> bool {
        percent != 0 && percent > (crate::game_rand::next() % 100) as i32
    }

    /// Pure admission-price-tier bucketing for [`Self::newguest_checks`] - the `< , < , <=(<=), else`
    /// chain confirmed against `ZooStatus_newguestChecks.asm`'s `FLD`/`FCOMP`/`FNSTSW`/`TEST AH,0x41`
    /// sequence over `[ESI+0x1150]` (i.e. [`Self::admission_price`]). Pulled out standalone so it's
    /// unit-testable without live game state.
    pub(crate) fn price_tier(price: f32, boundaries: [f32; 4]) -> i32 {
        let [boundary_0, boundary_1, boundary_2, boundary_3] = boundaries;
        if boundary_0 < price {
            0
        } else if boundary_1 < price {
            1
        } else if price <= boundary_2 {
            if price <= boundary_3 {
                4
            } else {
                3
            }
        } else {
            2
        }
    }

    /// Pure `(attendance band, price tier) -> (f_chance multiplier, shows admissionMessage)` dispatch for
    /// [`Self::newguest_checks`] - the table documented on that method's own doc comment, hand-verified
    /// against every branch/jump target in `ZooStatus_newguestChecks.c`/`.asm`. `None` means "no new guest
    /// this tick." Pulled out standalone so it's unit-testable without live game state.
    pub(crate) fn newguest_dispatch(attendance: i32, price_tier: i32, multipliers: [i32; 5]) -> Option<(i32, bool)> {
        let m = multipliers;
        if attendance >= 0x51 {
            match price_tier {
                1 => Some((m[2], false)),
                2 => Some((m[3], false)),
                3 => Some((m[3], true)),
                4 => Some((m[4], true)),
                _ => Some((m[0], false)),
            }
        } else if attendance > 0x3b {
            match price_tier {
                1 => Some((m[1], false)),
                2 => Some((m[2], false)),
                3 => Some((m[3], false)),
                4 => Some((m[4], true)),
                _ => None,
            }
        } else if attendance > 0x1d {
            match price_tier {
                1 => Some((m[0], false)),
                2 => Some((m[2], false)),
                3 => Some((m[2], false)),
                4 => Some((m[3], true)),
                _ => None,
            }
        } else {
            match price_tier {
                2 => Some((m[0], false)),
                3 => Some((m[1], false)),
                4 => Some((m[1], false)),
                _ => None,
            }
        }
    }

    /// Reimplementation of `ZooStatus::messageChecks` (`0x0041ffed`-family, per `generated.rs`'s
    /// `MESSAGE_CHECKS` entry), Stage 4. Per `ZooStatus_messageChecks.c`/`.asm` (both read in full, and
    /// cross-checked instruction-by-instruction - no `this[N]` ambiguity anywhere in this method, every
    /// field is a direct, already-named offset): resets [`Self::message_check_elapsed`] (this check's own "ticks
    /// since last run" accumulator, mirroring [`Self::rating_checks`]/vanilla's `financeChecks`'s
    /// analogous resets), then eight `count * threshold < count` frequency checks (mixed
    /// [`Self::num_animals`]/[`Self::guest_tile_count`]-scaled, matching the real `.asm`'s
    /// `FILD`/`FMUL`/`FCOMPP` int-to-float promotion before each compare) gated behind
    /// `guest_tile_count > 10` for all but the first, plus two direct
    /// [`Self::guest_rating_metric`] threshold checks, then an unconditional three-way budget check
    /// against the live `ZTGameMgr::cash` (`round()` implemented as `as i32`, matching the real body's
    /// `FISTP`-with-truncating-control-word idiom exactly - Rust's `f32 as i32` cast already truncates
    /// toward zero). Every message dispatch goes through native [`f_zoo_message`] (see
    /// [`Self::admission_message`]'s doc comment for why this no longer needs to call through to real
    /// vanilla `fZooMessage`).
    pub fn message_checks(&self) {
        write_live!(self, message_check_elapsed, 0);

        let zoo_message = |id: u32, priority: u32| f_zoo_message(id as *const u32, priority, 0, 0);

        if (self.num_animals as f32) * self.message_threshold_0x74 < self.animal_condition_counter_1 as f32 {
            zoo_message(0x2719, 2);
        }

        if self.guest_tile_count > 10 {
            if (self.num_animals as f32) * self.message_threshold_0x70 < self.animal_condition_counter_1 as f32 {
                zoo_message(0x2718, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0x7c < self.num_hungry_guests as f32 {
                zoo_message(0x271b, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0x84 < self.num_thirst_guests as f32 {
                zoo_message(0x271c, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0x8c < self.num_guests_restroom_need as f32 {
                zoo_message(0x271d, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0x94 < self.guest_condition_counter_1 as f32 {
                zoo_message(0x271e, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0xa0 < self.num_tired_guests as f32 {
                zoo_message(0x271f, 2);
            }
            if (self.guest_tile_count as f32) * self.message_threshold_0xa8 < self.guest_condition_counter_2 as f32 {
                zoo_message(0x2720, 2);
            }
            if self.high_avg_guest_happy_threshold <= self.guest_rating_metric {
                zoo_message(0x2725, 1);
            }
            if self.guest_rating_metric <= self.low_avg_guest_happy_threshold {
                zoo_message(0x2726, 2);
            }
        }

        let cash = globals().ztgamemgr().cash() as i32;
        if cash > 0 {
            if cash < 1000 {
                zoo_message(0x2722, 2);
            }
        } else {
            zoo_message(0x2723, 2);
            if cash < 0 {
                zoo_message(0x2724, 2);
            }
        }
    }

    /// Reimplementation of `ZooStatus::ratingChecks` (per `generated.rs`'s `RATING_CHECKS` entry), Stage
    /// 4. Per `ZooStatus_ratingChecks.c`/`.asm` (both read in full - the `.c`'s `this[N]` indexing was
    /// cross-checked against the `.asm`'s literal displacements throughout, using the confirmed `0x154`
    /// stride; see this method's inline comments for the resolved offset of each `this[N].field_0xM`):
    ///
    /// 1. Resets [`Self::rating_check_elapsed`] (this check's own interval accumulator), then calls
    ///    [`Self::calculate_sums`] (native as of Stage 5) to refresh the live counters this formula
    ///    reads.
    /// 2. Computes [`Self::zoo_rating_current`] from an animal-health fraction, a species-count bonus
    ///    (capped at [`Self::species_rating_cap`]), the animal/guest rating metrics, a clamped
    ///    `field_0x4c`-derived bonus, and a research-completion-vs-map-coverage penalty/bonus term - see
    ///    the inline comments for the exact formula, which was hand-verified against the `.asm`'s
    ///    `IDIV`/`IMUL`-by-magic-constant integer-division sequences (Rust's plain `/` on the same
    ///    integer types produces identical results; the `.asm`'s reciprocal-multiply tricks are just
    ///    compiler codegen for the same division, not extra logic).
    /// 3. Counts currently-escaped animals ([`Self::count_escaped_animals`]); if any, calls
    ///    [`Self::animal_escaped`] to refresh the escape timestamp (this does **not** touch the rating
    ///    computed in step 2 - only the decay term in step 4 depends on the timestamp, and only on
    ///    *subsequent* calls, since `hoursAgo` is computed after this step using whatever timestamp is
    ///    current at that point).
    /// 4. Applies an escape-recency decay penalty (via the real, already-ported
    ///    [`crate::ztgamemgr::ZTGameMgr::hours_ago`]) and clamps the final rating into `0..=100` - per the
    ///    `.asm`, this final clamp is a genuine integer `clamp`, not a float round-trip: the decompile's
    ///    "float" literals here (`4.2039e-41`, `1.4013e-43`) are decompiler type-unification artifacts
    ///    rendering raw reused-stack-slot integer bit patterns (`30000`/`100`) as if they were float
    ///    literals - confirmed by the `.asm` only ever using plain `MOV`/`CMP` (never `FLD`) against these
    ///    slots at the points that matter, matching this method's own `research_completion_percent`
    ///    type-correction reasoning above.
    /// 5. Writes the final clamped rating into its monthly/yearly/flat history slots (`0x450`/`0xc24`/
    ///    `0x1114` - matching the plan's own pre-recorded offsets for this write).
    pub fn rating_checks(&self) {
        write_live!(self, rating_check_elapsed, 0);
        self.calculate_sums();

        let mut rating: i32 = 0;
        if self.num_animals > 0 {
            rating = ((self.num_animals as i32 - self.animal_condition_counter_1 as i32) * 15) / self.num_animals as i32;
        }
        if self.num_species > 0 {
            let capped = (self.num_species as i32).min(self.species_rating_cap);
            rating += (capped * 10) / self.species_rating_cap;
        }

        rating += scaled_rating_metric(self.animal_rating_metric, 25);
        rating += scaled_rating_metric(self.guest_rating_metric, 25);

        let clamped_config = self.config_budget_0x0_4c_clamped();
        rating += (clamped_config * 10) / 30000;

        let base = get_module_base("zoo.exe") as u32;
        let fraction_scale: f32 = get_from_memory(base + raw_globals::ATTENDANCE_FRACTION_SCALE_RVA);
        let fraction_floor: f32 = get_from_memory(base + raw_globals::ATTENDANCE_FRACTION_FLOOR_RVA);
        let vs_research_threshold: f32 = get_from_memory(base + raw_globals::ATTENDANCE_VS_RESEARCH_THRESHOLD_RVA);
        let decay_scale: f32 = get_from_memory(base + raw_globals::RATING_DECAY_SCALE_RVA);

        let fraction_scaled = self.non_blank_tile_fraction * fraction_scale;
        let attendance_cap = if fraction_scaled <= fraction_floor { fraction_scaled } else { 100.0 };
        let research_decay = (self.research_completion_percent * 5) / 100;
        let final_attendance = if attendance_cap < vs_research_threshold { research_decay as f32 } else { attendance_cap };
        let rounded_penalty = (final_attendance * decay_scale) as i32;
        rating = rating + research_decay - rounded_penalty;

        if Self::count_escaped_animals() != 0 {
            self.animal_escaped();
        }

        let escape_timestamp = ((self.last_animal_escape_timestamp_high as u64) << 32) | self.last_animal_escape_timestamp_low as u64;
        let hours_since_escape = globals().ztgamemgr().hours_ago(escape_timestamp);
        let escape_decay_baseline: i32 = get_from_memory(base + raw_globals::ESCAPE_DECAY_BASELINE_RVA);
        let escape_decay_per_day: i32 = get_from_memory(base + raw_globals::ESCAPE_DECAY_PER_DAY_RVA);
        let escape_decay = escape_decay_baseline - escape_decay_per_day * ((hours_since_escape as u32 as u64 / 24) as i32);
        let escape_decay_clamped = if escape_decay < 1 { 0 } else { escape_decay };
        rating -= escape_decay_clamped;

        write_live!(self, zoo_rating_current, rating.clamp(0, 100));

        let month_offset = self.current_month_index as u32 * 4;
        let year_offset = self.current_year_index as u32 * 4;
        let base_ptr = self as *const Self as u32;
        save_to_memory(base_ptr + 0x450 + month_offset, self.zoo_rating_current as f32);
        save_to_memory(base_ptr + 0xc24 + year_offset, self.zoo_rating_current as f32);
        save_to_memory(base_ptr + 0x1114, self.zoo_rating_current as f32);
    }

    /// `field_0x4c` clamped into `0..=30000` - `ratingChecks.asm`'s own pointer-swap clamp idiom (compare
    /// against `30000`, then against `0`), pulled out as its own function purely for readability at the
    /// call site above.
    fn config_budget_0x0_4c_clamped(&self) -> i32 {
        self.field_0x4c.clamp(0, 30000)
    }

    /// Reimplementation of `ZooStatus::fGrantDonation` (`0x00613e4a`), Stage 4. Per
    /// `ZooStatus_fGrantDonation.c`/`.asm` (both read in full - the `.c`'s own header warns "Type
    /// propagation algorithm not settling", and ground truth for the `+0x120`/`+0x124` pair came from the
    /// `.asm` directly, not the `.c`'s mistyped `local_628`/`local_62c` locals - see
    /// [`Self::donation_count_this_period`]'s own doc comment for the field-type correction this pass
    /// applied).
    ///
    /// 1. Increments [`Self::donation_count_this_period`] by `1.0` each call.
    /// 2. If the incremented counter now exactly equals `donation_count_bound + 1` (i.e. this call is the
    ///    one that pushed the counter *past* the period's bound): shows a "no more donations this period"
    ///    message (string id `0x3a9b`) and returns - a one-time edge trigger, not a per-call gate.
    /// 3. Otherwise, if the counter is still `<= donation_count_bound`: rolls a donation amount uniformly
    ///    in `[donation_amount_min, donation_amount_max)` (real vanilla `msvc_std::RAND` - the Ghidra
    ///    regen that resolved `FUN_0040f103` confirms it's exactly the CRT `rand()`
    ///    `ZooStatus::fChance` inlines, see [`Self::f_chance`]), grants it via **the live
    ///    `GLOBAL_ZTGameMgr`'s own embedded `ZooStatus`, not `self`** - matching vanilla's own `LEA
    ///    ECX,[ESI+0x10]` off `GLOBAL_ZTGameMgr` rather than reusing `this`, a real quirk preserved
    ///    verbatim (only observable when this method is ever called against a standalone, non-global test
    ///    instance) - then shows the formatted "donated $X" message (string id `0x3a9a`, real vanilla
    ///    [`format_money_text`] for the localized amount text).
    /// 4. Any other count (already past the bound this period) is a silent no-op, matching vanilla
    ///    exactly.
    ///
    /// Both messages build their `std::string` via [`VanillaString`] (on vanilla's allocator) rather than replicating vanilla's own
    /// `tree::cls_0x4012a6`/`compare` two-call construction sequence for the id-`5` branch - same net
    /// result (a populated, vanilla-allocator-owned string), fewer unresolved intermediate symbols. The
    /// `%s` substitution vanilla does via `BFLog::FormatLogMessage` for the id-`4` branch (whose own real
    /// arg count is ambiguous - the `.c`/its own `.meta` say 2 args, but the `.asm`'s push/cleanup math
    /// implies 3 once combined with the preceding `getMoneyText` call) is done in Rust instead via
    /// [`str::replace`], sidestepping that ambiguity entirely - same displayed text either way, since the
    /// only thing being substituted is [`format_money_text`]'s own already-vanilla-formatted output.
    ///
    /// The three-way branch above is dispatched through [`donation_outcome`], a pure function pulled out
    /// purely so its branch selection has direct unit-test coverage (see its own doc comment) - **no live
    /// comparison test exercises the message-firing branches (`BoundJustCrossed`/`Grant`) at all**: both
    /// call through to real vanilla `BFUIMgr::displayMessage`, and an earlier `message_checks` live test
    /// that accidentally reached that same call live hung the whole reimplementation-test battery (see
    /// `ZOOSTATUS_CHECKS`'s own doc comment) - the same "keep a real UI-dialog condition false" discipline
    /// applies here. `ZOOSTATUS_F_GRANT_DONATION_NO_OP` (`reimplementation_tests/mod.rs`) does cover the
    /// silent `AlreadyPastBound` branch live, since it never reaches a message call.
    pub fn f_grant_donation(&self) {
        write_live!(self, donation_count_this_period, self.donation_count_this_period + 1.0);
        let bound = self.donation_count_bound;

        match donation_outcome(self.donation_count_this_period, bound) {
            DonationOutcome::BoundJustCrossed => {
                let message = load_localized_string(0x3a9b);
                let vanilla_str = VanillaString::new(&message);
                display_message_string(vanilla_str.as_ptr(), 5);
            }
            DonationOutcome::AlreadyPastBound => {}
            DonationOutcome::Grant => {
                let range = self.donation_amount_max - self.donation_amount_min;
                let amount = if range > 0 {
                    self.donation_amount_min + (rand() as i32 % range)
                } else {
                    self.donation_amount_min
                };
                let amount_f = amount as f32;

                let ztgamemgr_ptr = globals().ztgamemgr_ptr();
                let global_zoostatus_ptr = (ztgamemgr_ptr as u32 + 0x10) as *const ZooStatus;
                // `self` is normally the global's own `ZooStatus`, but a plain call through the global
                // pointer is safe either way now that `increase_donations` takes `&self` - no `&mut` to
                // worry about aliasing with `self` itself.
                unsafe { (*global_zoostatus_ptr).increase_donations(amount_f) };
                unsafe { (*ztgamemgr_ptr).add_cash(amount_f) };

                let template = load_localized_string(0x3a9a);
                let money_text = format_money_text(amount as u32);
                let message = template.replace("%s", &money_text);
                let vanilla_str = VanillaString::new(&message);
                display_message_string(vanilla_str.as_ptr(), 4);
            }
        }
    }

    /// Reimplementation of `ZooStatus::setAdultAdmissionPrice` (per `generated.rs`'s
    /// `SET_ADULT_ADMISSION_PRICE` entry), Stage 5. Per `ZooStatus_setAdultAdmissionPrice.c`/`.asm`
    /// (both read in full): clamps `price` into
    /// `[`[`Self::admission_price_min`]`, `[`Self::admission_price_max`]`]` and stores the result into
    /// [`Self::admission_price`]. `.asm`'s own two-`FCOMP` sequence is exactly "clamp `price` between
    /// the two bounds" - written here as the explicit min-then-max form (not Rust's `.clamp()`, which
    /// panics if `min > max`) since this method's own callers can't guarantee that invariant the way
    /// `.clamp()`'s contract requires.
    pub fn set_adult_admission_price(&self, price: f32) {
        let clamped_high = if price < self.admission_price_max { price } else { self.admission_price_max };
        write_live!(self, admission_price, if clamped_high <= self.admission_price_min { self.admission_price_min } else { clamped_high });
    }

    /// Reimplementation of `ZooStatus::showPrices` (per `generated.rs`'s `SHOW_PRICES` entry), Stage 5.
    /// Per `ZooStatus_showPrices.c`/`.asm` (both read in full): a pure UI-refresh method - reads
    /// [`Self::admission_price`]/`_min`/`_max` but writes nothing back into `self`, so (unlike every
    /// other method in this file) there is no struct state for a live comparison test to diff against;
    /// see `ZOOSTATUS_SHOW_PRICES_SMOKE`'s own doc comment for how this is verified instead.
    ///
    /// **Uses `bfinternat::setMoneyText`'s `_1` overload (`0x004ef5eb`), not `_0`
    /// (`0x0040ed88`, [`SET_MONEY_TEXT_0`])** - confirmed by disassembling the live, running
    /// `showPrices` (`u 0x00530329`): its three `CALL` targets all resolve to `0x004ef5eb`. The two
    /// overloads are not interchangeable: `_0`'s own `getMoneyText` formats via `wsprintfA(buf, "%d",
    /// param_2)` - genuinely integer-only (`wsprintfA` has no float-specifier support at all), correct
    /// for [`format_money_text`]'s whole-dollar donation amounts but wrong here. `_1`'s `getMoneyText`
    /// instead calls `BFLog::FormatLogMessage(buf, "%0.2f", param_2)` (format string confirmed live at
    /// `0x0063ba34`) - genuinely float-aware. A prior version of this method called `_0` with the raw
    /// `admission_price` float, which `_0`'s `"%d"` path reinterpreted as if it were an integer bit
    /// pattern - e.g. `$22.00` (`0x41B00000`) printed as `"1101004800"` - the "ridiculously high
    /// prices" bug this doc comment now records the fix for. `_1`'s own declared parameter is `u32`
    /// (a `generated.rs` pointer-as-integer wart, not a real type difference - cdecl passes both by
    /// raw 4-byte value identically), so each call site here passes [`f32::to_bits`] rather than the
    /// float directly.
    ///
    /// 1. If the `0x105e` UI element exists and its own state flag bit `9` (raw `+0x7c` read - `ztui.rs`'s
    ///    own `UIElement` struct doesn't model this particular bit) is clear, sets its money text to the
    ///    current admission price via real vanilla `bfinternat::setMoneyText`.
    /// 2. Unconditionally sets the `0x1061` element's money text to the same price.
    /// 3. Sets the `0x1062` element's money text to
    ///    `admission_price * `[`raw_globals::CHILD_ADMISSION_PRICE_SCALE_RVA`] (the "child admission
    ///    price" display).
    /// 4. Enables the `0x1063` element if `admission_price < `[`Self::admission_price_max`], disables it
    ///    otherwise.
    /// 5. Disables the `0x105f` element if `admission_price <= `[`Self::admission_price_min`], enables
    ///    it otherwise.
    ///
    /// **Vanilla quirk, deliberately not reproduced**: `.asm` shows both the `0x1063`/`0x105f`
    /// enable/disable dispatches are unconditional vtable calls through `[element_vtable+0x68]`/`[+0x6c]`
    /// even on the path where `BFUIMgr::getElement` returned null (a genuine null-pointer vtable
    /// dispatch in real vanilla code) - unreachable in practice (both elements are always registered by
    /// the time `showPrices` can run live), so this port skips the call entirely when the element is
    /// null rather than replicate a crash.
    pub fn show_prices(&self) {
        let base = get_module_base("zoo.exe") as u32;
        let element_105e = crate::bfuimgr::get_element(0x105e) as *const u32;
        if !element_105e.is_null() {
            let flags: u32 = get_from_memory(element_105e as u32 + 0x7c);
            if (flags >> 9) & 1 == 0 {
                unsafe { SET_MONEY_TEXT_1.original()(0x105e, self.admission_price.to_bits(), 0) };
            }
        }

        unsafe { SET_MONEY_TEXT_1.original()(0x1061, self.admission_price.to_bits(), 0) };

        let child_scale: f32 = get_from_memory(base + raw_globals::CHILD_ADMISSION_PRICE_SCALE_RVA);
        unsafe { SET_MONEY_TEXT_1.original()(0x1062, (self.admission_price * child_scale).to_bits(), 0) };

        let element_1063 = crate::bfuimgr::get_element(0x1063) as *const u32;
        if !element_1063.is_null() {
            if self.admission_price < self.admission_price_max {
                ui_leaves::enable_element(element_1063 as u32);
            } else {
                ui_leaves::disable_element(element_1063 as u32);
            }
        }

        let element_105f = crate::bfuimgr::get_element(0x105f) as *const u32;
        if !element_105f.is_null() {
            if self.admission_price <= self.admission_price_min {
                ui_leaves::disable_element(element_105f as u32);
            } else {
                ui_leaves::enable_element(element_105f as u32);
            }
        }
    }

    /// Reimplementation of `ZooStatus::calculateSums` (per `generated.rs`'s `CALCULATE_SUMS` entry),
    /// Stage 5 - the most cross-class-dependent method in this file, per the plan's own staging
    /// rationale. Per `ZooStatus_calculateSums.c`/`.asm` (both read in full, ground truth taken from the
    /// `.asm` throughout since the `.c`'s `this[N].field_0xM` pseudo-array notation needed the confirmed
    /// `0x154` stride to resolve unambiguously - every monthly/yearly/flat offset below is independently
    /// cross-checked against the plan's own pre-recorded offset table).
    ///
    /// **This pass overturned this struct's own `escaped_animal_tile_count`/`animal_condition_counter_2`/
    /// `_3` naming** - see [`Self::guest_tile_count`]/[`Self::guest_condition_counter_1`]/
    /// [`Self::guest_condition_counter_2`]'s doc comments for the full evidence trail; this method's own
    /// walk below is exactly the evidence that surfaced it.
    ///
    /// 1. Zeroes [`Self::num_animals`]/[`Self::animal_condition_counter_1`]/[`Self::num_tired_guests`]/
    ///    [`Self::num_hungry_guests`]/[`Self::num_thirst_guests`]/[`Self::num_guests_restroom_need`]/
    ///    [`Self::guest_condition_counter_1`]/[`Self::guest_condition_counter_2`]/
    ///    [`Self::guest_tile_count`], plus the current month's [`Self::monthly_history`] slot at row
    ///    offset `0x600` (a guest-tile-count history row, its own row - not shared with any of the
    ///    "simple accumulator" methods).
    /// 2. Seeds [`Self::field_0x4c`] from `round(ZTGameMgr::cash())` (real, already-ported
    ///    [`crate::ztgamemgr::ZTGameMgr::cash`] - confirmed `ZTGameMgr+0xc`; `round()` implemented as
    ///    `as i32`, matching every other `FISTP`-with-truncating-control-word site in this file).
    /// 3. Zeroes [`Self::field_0x58`]/[`Self::non_blank_tile_fraction`].
    /// 4. Walks every live entity in `GLOBAL_ZTWorldMgr`'s entity array
    ///    ([`crate::ztworldmgr::ZTWorldMgr::entity_array_start`]/`entity_array_end`, already-modeled -
    ///    exactly `BFWorldMgr`'s own `+0x80`/`+0x84` vector this method's `.asm` walks), skipping null
    ///    slots (the `.asm`'s own null check runs *after* a defensive, and for a real null entry wild,
    ///    `+0x128` read; every real entry in this array is non-null in practice, so this port checks
    ///    first instead of replicating that instruction ordering). For each entity, dispatches its
    ///    type's vtable slot `0x1c` (via [`entity_type_matches`]) against three type-check arguments in
    ///    turn:
    ///    - [`raw_globals::GUEST_TYPE_CHECK_RVA`] ("is this a guest"): increments
    ///      [`Self::guest_tile_count`], adds `1.0` to the current month's `+0x600` history slot, then for
    ///      each of the guest's own hunger/thirst/restroom-need/tiredness fields (raw offsets `+0x2b0`/
    ///      `+0x2b8`/`+0x2c8`/`+0x2c0` - no `ZTGuest` struct modeled in this codebase yet, so read raw)
    ///      exceeding [`raw_globals::GUEST_NEED_THRESHOLD_RVA`], increments the matching
    ///      [`Self::num_hungry_guests`]/[`Self::num_thirst_guests`]/[`Self::num_guests_restroom_need`]/
    ///      [`Self::num_tired_guests`]; also increments [`Self::guest_condition_counter_1`] if the
    ///      guest's own `+0x33c` byte flag is set, and [`Self::guest_condition_counter_2`] if the
    ///      pointer at the guest's own `+0x26c` points to a struct whose own `+0x10` field is non-zero
    ///      (an unguarded double dereference in vanilla, matching real guest entities' always-valid
    ///      sub-object); finally accumulates the guest's own `+0x2a8` "score" field into a local sum
    ///      later divided by [`Self::guest_tile_count`] for [`Self::guest_rating_metric`]'s own average.
    ///    - [`raw_globals::ANIMAL_TYPE_CHECK_RVA`] ("is this an animal"): increments
    ///      [`Self::num_animals`], accumulates the animal's own `+0x2a8` field (same offset as the
    ///      guest score field above - a shared base-class layout) into a local sum for
    ///      [`Self::animal_rating_metric`]'s own average, increments [`Self::animal_condition_counter_1`] if the
    ///      animal's own `+0x3a7` byte flag is set, then calls the animal's own *type* object's vtable
    ///      slot `0xbc` (unresolved semantic role - `private/docs/vtables/ZTAnimalType.md`/
    ///      `ZTUnitType.md` both list this slot `unknown`) and adds `round()` of its float return into
    ///      [`Self::field_0x4c`].
    ///    - [`raw_globals::BUILDING_TYPE_CHECK_RVA`] ("is this a building" - confirmed via
    ///      `ZTBuildingType.md`'s `+0x1c` override/`+0xa4` = `getPurchaseCost`, see that constant's own
    ///      doc comment): calls the building's own type object's vtable slot `0xa4` (`getPurchaseCost`)
    ///      and adds `round()` of its float return into [`Self::field_0x4c`], then calls the building
    ///      entity's **own** (not its type's) vtable slot `0x11c` four times, with category ids
    ///      `0x251f..=0x2522`, accumulating each `i32` result as a float into
    ///      [`Self::non_blank_tile_fraction`] (a running sum at this point - only divided into a true
    ///      fraction after the map walk in step 6 below; the field is reused as both an accumulator and
    ///      the final ratio, matching vanilla's own single-field reuse).
    ///
    ///    **Vanilla quirk, deliberately not reproduced**: `.asm` shows every one of the three branches
    ///    re-dispatches the *same* vtable-`0x1c` check a second time immediately after the first (a
    ///    defensive "confirm and possibly null out" idiom whose failure path would null-deref the very
    ///    next vtable call) - since both calls use identical arguments against the identical,
    ///    already-matched object, the second call is always true in every reachable case, so this port
    ///    skips it.
    /// 5. [`Self::animal_rating_metric`] is `animal_score_sum / num_animals` (or `0` if no animals), written into
    ///    [`Self::monthly_history`]/[`Self::yearly_history`]/[`Self::flat_totals`] at `0x480`/`0xc74`/
    ///    `0x1118`. [`Self::guest_rating_metric`] is `guest_score_sum / guest_tile_count` (or `0` if no guest
    ///    tiles), written at `0x4b0`/`0xcc4`/`0x111c`.
    /// 6. Walks every map tile (`GLOBAL_ZTWorldMgr::map_x_size` × `map_y_size`, via the already-modeled
    ///    [`crate::ztworldmgr::ZTWorldMgr::get_tile_from_pos`]/`get_ptr_from_bftile`) counting "blank"
    ///    tiles - a tile whose four raw dwords at `+0x4`/`+0x8`/`+0xc`/`+0x10` (the last being
    ///    [`crate::ztmapview::BFTile::entity_ptr`] itself) are all zero. If
    ///    `map_x_size * map_y_size - blank_count` is nonzero, divides [`Self::non_blank_tile_fraction`]
    ///    (the building-category sum from step 4) by it; otherwise leaves it as the raw sum, matching
    ///    vanilla's own `if (nonBlank != 0) field_0x64 /= nonBlank;` guard.
    /// 7. Refreshes [`Self::num_species`] via real vanilla [`GET_NUM_SPECIES`] against the live
    ///    `GLOBAL_ZTHabitatMgr` (already resolved elsewhere in this codebase), and writes
    ///    [`Self::field_0x4c`] into [`Self::monthly_history`]/[`Self::yearly_history`]/
    ///    [`Self::flat_totals`] at `0x420`/`0xbd4`/`0x1110`.
    /// 8. Computes [`Self::research_completion_percent`] as `completed * 100 / total` over every program
    ///    in every category in every branch of the live `GLOBAL_ZTResearchMgr` (already-modeled
    ///    [`crate::ztresearch::ZTResearchMgr::branches`]/`ZTResearchBranch::categories`/
    ///    `ZTResearchCategory::programs`, [`crate::ztresearch::ZTResearchProgram::is_complete`] matching
    ///    the `.asm`'s `target_cost <= current_progress` check exactly) - `100` if there are no programs
    ///    at all, matching vanilla's own fallback.
    ///
    /// **Not reproduced**: the `.asm`'s own `ExitApplicationGracefully` bound-check branches on the
    /// research walk (calls `FUN_005fd10e(10)`/exits the process) - genuine defensive array-bounds
    /// assertions that can never be reached by a well-formed `ZTResearchMgr` (the vector-length reads and
    /// the loop bounds they guard are derived from the exact same vector, so they can never actually
    /// disagree); Rust's own iterator-based walk here has no equivalent failure mode to begin with.
    pub fn calculate_sums(&self) {
        write_live!(self, num_animals, 0);
        write_live!(self, animal_condition_counter_1, 0);
        write_live!(self, num_tired_guests, 0);
        write_live!(self, num_hungry_guests, 0);
        write_live!(self, num_thirst_guests, 0);
        write_live!(self, num_guests_restroom_need, 0);
        write_live!(self, guest_condition_counter_1, 0);
        write_live!(self, guest_condition_counter_2, 0);
        write_live!(self, guest_tile_count, 0);

        let base_ptr = self as *const Self as u32;
        let month_offset = self.current_month_index as u32 * 4;
        let year_offset = self.current_year_index as u32 * 4;
        save_to_memory(base_ptr + 0x600 + month_offset, 0.0f32);

        write_live!(self, field_0x4c, crate::util::ftol_low32(globals().ztgamemgr().cash()));
        write_live!(self, field_0x58, 0);
        write_live!(self, non_blank_tile_fraction, 0.0);

        let base = get_module_base("zoo.exe") as u32;
        let need_threshold: i32 = get_from_memory(base + raw_globals::GUEST_NEED_THRESHOLD_RVA);

        let world = globals().ztworldmgr();
        let mut animal_score_sum: i32 = 0;
        let mut guest_score_sum: i32 = 0;

        let mut entity_addr = world.entity_array_start();
        while entity_addr != world.entity_array_end() {
            let entity_ptr: u32 = get_from_memory(entity_addr);
            entity_addr += 4;
            if entity_ptr == 0 {
                continue;
            }

            if entity_type_matches(entity_ptr, raw_globals::GUEST_TYPE_CHECK_RVA) {
                write_live!(self, guest_tile_count, self.guest_tile_count + 1);
                let slot = base_ptr + 0x600 + month_offset;
                save_to_memory(slot, get_from_memory::<f32>(slot) + 1.0);

                let hunger: i32 = get_from_memory(entity_ptr + 0x2b0);
                if hunger > need_threshold {
                    write_live!(self, num_hungry_guests, self.num_hungry_guests + 1);
                }
                let thirst: i32 = get_from_memory(entity_ptr + 0x2b8);
                if thirst > need_threshold {
                    write_live!(self, num_thirst_guests, self.num_thirst_guests + 1);
                }
                let restroom: i32 = get_from_memory(entity_ptr + 0x2c8);
                if restroom > need_threshold {
                    write_live!(self, num_guests_restroom_need, self.num_guests_restroom_need + 1);
                }
                let tired: i32 = get_from_memory(entity_ptr + 0x2c0);
                if tired > need_threshold {
                    write_live!(self, num_tired_guests, self.num_tired_guests + 1);
                }

                let flag: u8 = get_from_memory(entity_ptr + 0x33c);
                if flag != 0 {
                    write_live!(self, guest_condition_counter_1, self.guest_condition_counter_1 + 1);
                }
                let sub_object: u32 = get_from_memory(entity_ptr + 0x26c);
                let sub_flag: i32 = get_from_memory(sub_object + 0x10);
                if sub_flag != 0 {
                    write_live!(self, guest_condition_counter_2, self.guest_condition_counter_2 + 1);
                }

                let score: i32 = get_from_memory(entity_ptr + 0x2a8);
                guest_score_sum += score;
            } else if entity_type_matches(entity_ptr, raw_globals::ANIMAL_TYPE_CHECK_RVA) {
                write_live!(self, num_animals, self.num_animals + 1);
                let score: i32 = get_from_memory(entity_ptr + 0x2a8);
                animal_score_sum += score;
                let flag: u8 = get_from_memory(entity_ptr + 0x3a7);
                if flag != 0 {
                    write_live!(self, animal_condition_counter_1, self.animal_condition_counter_1 + 1);
                }

                let type_ptr: u32 = get_from_memory(entity_ptr + 0x128);
                if type_ptr != 0 {
                    let vtable: u32 = get_from_memory(type_ptr);
                    let get_avg = unsafe { function_at::<extern "thiscall" fn(u32) -> f32>(get_from_memory::<u32>(vtable + 0xbc)) };
                    write_live!(self, field_0x4c, self.field_0x4c + crate::util::ftol_low32(get_avg(type_ptr)));
                }
            } else if entity_type_matches(entity_ptr, raw_globals::BUILDING_TYPE_CHECK_RVA) {
                let type_ptr: u32 = get_from_memory(entity_ptr + 0x128);
                if type_ptr != 0 {
                    let vtable: u32 = get_from_memory(type_ptr);
                    let get_purchase_cost = unsafe { function_at::<extern "thiscall" fn(u32) -> f32>(get_from_memory::<u32>(vtable + 0xa4)) };
                    write_live!(self, field_0x4c, self.field_0x4c + crate::util::ftol_low32(get_purchase_cost(type_ptr)));
                }

                let entity_vtable: u32 = get_from_memory(entity_ptr);
                let get_category_value = unsafe { function_at::<extern "thiscall" fn(u32, i32) -> i32>(get_from_memory::<u32>(entity_vtable + 0x11c)) };
                for category_id in 0x251fi32..=0x2522 {
                    write_live!(self, non_blank_tile_fraction, self.non_blank_tile_fraction + get_category_value(entity_ptr, category_id) as f32);
                }
            }
        }

        write_live!(self, animal_rating_metric, if self.num_animals > 0 { animal_score_sum / self.num_animals as i32 } else { 0 });
        save_to_memory(base_ptr + 0x480 + month_offset, self.animal_rating_metric as f32);
        save_to_memory(base_ptr + 0xc74 + year_offset, self.animal_rating_metric as f32);
        save_to_memory(base_ptr + 0x1118, self.animal_rating_metric as f32);

        write_live!(self, guest_rating_metric, if self.guest_tile_count > 0 { guest_score_sum / self.guest_tile_count } else { 0 });
        save_to_memory(base_ptr + 0x4b0 + month_offset, self.guest_rating_metric as f32);
        save_to_memory(base_ptr + 0xcc4 + year_offset, self.guest_rating_metric as f32);
        save_to_memory(base_ptr + 0x111c, self.guest_rating_metric as f32);

        let mut blank_tiles: u32 = 0;
        for y in 0..world.map_y_size {
            for x in 0..world.map_x_size {
                let Some(tile) = world.get_tile_from_pos(IVec3::new(x as i32, y as i32, 0)) else { continue };
                let tile_addr = world.get_ptr_from_bftile(&tile);
                let a: u32 = get_from_memory(tile_addr + 4);
                let b: u32 = get_from_memory(tile_addr + 8);
                let c: u32 = get_from_memory(tile_addr + 0xc);
                let entity_ptr: u32 = get_from_memory(tile_addr + 0x10);
                if a == 0 && b == 0 && c == 0 && entity_ptr == 0 {
                    blank_tiles += 1;
                }
            }
        }
        let total_tiles = world.map_x_size * world.map_y_size;
        let non_blank = total_tiles.saturating_sub(blank_tiles);
        if non_blank != 0 {
            write_live!(self, non_blank_tile_fraction, self.non_blank_tile_fraction / non_blank as f32);
        }

        write_live!(self, num_species, globals().zthabitatmgr().get_num_species() as u16);
        save_to_memory(base_ptr + 0x420 + month_offset, self.field_0x4c as f32);
        save_to_memory(base_ptr + 0xbd4 + year_offset, self.field_0x4c as f32);
        save_to_memory(base_ptr + 0x1110, self.field_0x4c as f32);

        let mut completed = 0i32;
        let mut total = 0i32;
        for branch in globals().ztresearchmgr().branches() {
            for category in branch.categories() {
                for program in category.programs() {
                    if program.is_complete() {
                        completed += 1;
                    }
                    total += 1;
                }
            }
        }
        write_live!(self, research_completion_percent, if total != 0 { completed * 100 / total } else { 100 });
    }

    /// Reimplementation of `ZooStatus::update` (per `generated.rs`'s `UPDATE` entry), Stage 4. Per
    /// `zoostatus_update.c`/`.asm` (both read in full and cross-checked instruction-by-instruction - no
    /// ambiguity here, every field is a direct, already-named offset):
    ///
    /// 1. Advances three independent "ticks since last check" accumulators
    ///    ([`Self::rating_check_elapsed`]/[`Self::message_check_elapsed`]/[`Self::newguest_check_elapsed`])
    ///    by `delta`, comparing each against its own configured interval
    ///    ([`Self::rating_check_interval`]/[`Self::message_check_interval`]/
    ///    [`Self::newguest_check_interval`]) to decide
    ///    whether [`Self::rating_checks`]/[`Self::message_checks`]/[`Self::newguest_checks`] should run
    ///    this tick - [`Self::rating_checks`]'s own trigger is additionally OR'd with
    ///    [`Self::finance_check_pending`] (read *before* `financeChecks` would clear it later in this same
    ///    call, matching vanilla's own read-before-call ordering).
    /// 2. Calls the already-reimplemented `ZTMegatileMgr::update` on the live `GLOBAL_ZTMegatileMgr`
    ///    singleton (direct Rust call, not an address call-through - same no-address-call-through
    ///    rationale `ztgamemgr.rs`'s own `update`/`update_sim` use for their embedded reimplemented
    ///    sub-objects).
    /// 3. Dispatches the three interval checks (native [`Self::rating_checks`]/[`Self::message_checks`],
    ///    [`Self::newguest_checks`]), then real vanilla `financeChecks` if
    ///    [`Self::finance_check_pending`] is set, then a donation roll ([`Self::f_chance`], then
    ///    [`Self::f_grant_donation`]) gated on the live budget being below
    ///    [`raw_globals::DONATION_CASH_THRESHOLD_RVA`].
    ///
    /// **Deliberate scope reduction from the implementation plan, applied here**: `financeChecks` stays a
    /// real vanilla call-through this stage, not reimplemented, despite the plan originally scoping it
    /// into Stage 4 (`newguestChecks`/`fZooMessage`/`fGrantDonation` were three more deferred methods in
    /// earlier passes - `newguestChecks` unblocked by a Ghidra re-decompile cleaning up its control-flow
    /// ambiguity, see [`Self::newguest_checks`]'s own doc comment; `fZooMessage` and `fGrantDonation`
    /// unblocked once `GLOBAL_BFUIMgr`'s address was resolved and, for `fGrantDonation`, once a further
    /// regen resolved `FUN_0040f103` as `msvc_std::RAND` - see [`Self::f_grant_donation`]'s own doc
    /// comment for both). `financeChecks` walks `ZTWorldMgr::getBuildingList`'s freelist-backed building list via a real
    /// vanilla `std::string` tag construction. Calling `financeChecks` through its real, un-detoured address against this live,
    /// vanilla-layout-compatible struct is always safe (same call-through convention as `override`/`save`/`load`'s
    /// migration paths elsewhere in this module) - this is a documented, deliberate deferral, not an oversight.
    pub fn update(&self, delta: i32) {
        write_live!(self, rating_check_elapsed, self.rating_check_elapsed + delta);
        let rating_pending = self.rating_check_elapsed > self.rating_check_interval || self.finance_check_pending;

        write_live!(self, message_check_elapsed, self.message_check_elapsed + delta);
        let message_pending = self.message_check_elapsed > self.message_check_interval;

        write_live!(self, newguest_check_elapsed, self.newguest_check_elapsed + delta);
        let newguest_pending = self.newguest_check_elapsed > self.newguest_check_interval;

        unsafe { &*globals().ztmegatilemgr_ptr() }.update(delta as u32);

        if rating_pending {
            self.rating_checks();
        }
        if message_pending {
            self.message_checks();
        }
        if newguest_pending {
            self.newguest_checks();
        }
        if self.finance_check_pending {
            self.finance_checks();
        }

        let cash = globals().ztgamemgr().cash();
        let donation_threshold: f32 = get_from_memory(get_module_base("zoo.exe") as u32 + raw_globals::DONATION_CASH_THRESHOLD_RVA);
        if cash < donation_threshold && Self::f_chance(self.donation_chance_percent) {
            self.f_grant_donation();
        }
    }

    /// Stage 7 port of `ZooStatus::save` (`0x0047ad4e`, per `ZooStatus_save.c`/`.asm`, read in full):
    /// a straight linear write, no version branching at all - vanilla's `save` always emits the
    /// current format. Field order matches the decompile exactly: the eleven scalar header fields
    /// `save.c` names explicitly, then two literal `i32` markers (`31`/`20` - this struct's own
    /// [`Self::monthly_history`] category count and [`Self::yearly_history`] year count, matching the
    /// confirmed array geometry, not re-derived from `self`) that [`Self::load`]'s current-version path
    /// reads back to size its own loops, then the three history/total array regions, then the
    /// admission price and the escape timestamp.
    ///
    /// Vanilla writes each of the 744 array elements (`31*12 + 31*20 + 31`) with its own individual
    /// `WriteBytesToFile(ptr, 4, 1, file)` call; this writes each whole region in one bulk call
    /// instead. Both produce byte-identical output (a real `fwrite`-shaped primitive given `size=4,
    /// count=N` writes the same `4*N` contiguous bytes a loop of `N` `size=4, count=1` calls would),
    /// and this struct's `#[repr(C)]` array layout is already confirmed byte-identical to vanilla's own
    /// per-element write order (see the module doc comment's struct-layout derivation) - so nothing is
    /// lost by not replicating the loop itself.
    ///
    /// The escape timestamp is one 8-byte call (`&self.last_animal_escape_timestamp_low`, size `8`),
    /// matching vanilla's own single `WriteBytesToFile(&this[0xd].field_0x34, 8, 1, file)` exactly -
    /// the two `u32` fields are laid out contiguously with no padding between them (see their own doc
    /// comment).
    ///
    /// Returns `0`/`1` in the low byte, like every other `*::save` in this codebase - vanilla's own
    /// `CONCAT31` return construction leaves the upper 3 bytes as unrelated register garbage (the same
    /// wart `standalone::WRITE_BYTES_TO_FILE` itself carries, per the plan's Dependencies section), so
    /// only the low byte is a defined contract.
    pub fn save(&self, file: *const i8) -> u32 {
        let mut ok = write_bytes_to_file(&self.rating_check_elapsed, file);
        ok &= write_bytes_to_file(&self.message_check_elapsed, file);
        ok &= write_bytes_to_file(&self.newguest_check_elapsed, file);
        ok &= write_bytes_to_file(&self.finance_check_pending, file);
        ok &= write_bytes_to_file(&self.zoo_rating_current, file);
        ok &= write_bytes_to_file(&self.field_0x48, file);
        ok &= write_bytes_to_file(&self.field_0x50, file);
        ok &= write_bytes_to_file(&self.field_0x54, file);
        ok &= write_bytes_to_file(&self.donation_count_this_period, file);
        ok &= write_bytes_to_file(&self.current_month_index, file);
        ok &= write_bytes_to_file(&self.current_year_index, file);

        let monthly_category_count: i32 = self.monthly_history.len() as i32;
        let yearly_year_count: i32 = self.yearly_history[0].len() as i32;
        ok &= write_bytes_to_file(&monthly_category_count, file);
        ok &= write_bytes_to_file(&yearly_year_count, file);

        ok &= write_bytes_to_file(&self.monthly_history, file);
        ok &= write_bytes_to_file(&self.yearly_history, file);
        ok &= write_bytes_to_file(&self.flat_totals, file);

        ok &= write_bytes_to_file(&self.admission_price, file);
        ok &= unsafe { WRITE_BYTES_TO_FILE.hooked()(&self.last_animal_escape_timestamp_low as *const u32, 8, 1, file) == 1 };

        ok as u32
    }

    /// Stage 9 port of `ZooStatus::load` (`0x0059497f`, per `ZooStatus_load.c`/`.asm`, both read in
    /// full for this stage) - the full version range, down to the `0xc`-byte minimum, per the plan's
    /// own "flagged as hardest" scoping (`zoostatus-implementation-plan.md`'s `save`/`load` section).
    /// Six thresholds gate vanilla's own control flow (`0xc`/`0x17`/`0x18`/`0x19`/`0x26`/`0x27`,
    /// `0x47` staying the boundary Stage 7 already covered):
    ///
    /// - `version <= 0xc`: nothing at all is read - every field this method could touch keeps whatever
    ///   [`Self::init`] already put there. Real vanilla control flow skips straight past the entire
    ///   scalar/array region to the tail (`ZooStatus_load.asm`'s very first `CMP EAX,0xd; JC .13d5bc`).
    /// - `0xc < version < 0x17`: the header scalars only ([`Self::rating_check_elapsed`] through
    ///   [`Self::donation_count_this_period`]) - the array regions and their own cursor fields
    ///   ([`Self::current_month_index`]/[`Self::current_year_index`]) are never read at all, so this
    ///   port's default/`init`-seeded values pass through unchanged for a save this old. Two of those
    ///   header reads are themselves conditional: [`Self::finance_check_pending`] is read as a raw
    ///   `i32` and derived (`value > 360_000`) rather than read as a `bool` byte for `version < 0x17`,
    ///   and one extra `i32` is read-and-discarded for `version < 0x18` (a field the current format no
    ///   longer stores at that position).
    /// - `0x17 <= version < 0x26`: the real migration path. Every `(category, month)`/`(category,
    ///   year)`/`category` slot is read as a raw `i32` (`FILD`, a genuine int->float *conversion* -
    ///   `ZooStatus_load.asm`'s `.184eba`/`.184f84`/`.18505c` blocks - unlike every other version range,
    ///   which reads the stored bytes as an already-IEEE754 `f32` via a plain reinterpreting copy). For
    ///   `version < 0x19` specifically, every one of those same raw values *also* feeds a second,
    ///   independent adjustment against a single shared accumulator - real, `.asm`-confirmed category
    ///   row **14** of each region (`monthly_history[14]`/`yearly_history[14]`/`flat_totals[14]`,
    ///   resolved directly from literal displacements `this+0x3f4`/`this+0xb84`/`this+0x110c`, *not*
    ///   from the decompile's own `local_14[2].mbr_0x14c`-style pseudo-array indexing - that guessed
    ///   stride is wrong here the same way the plan's "history-array region" section already found it
    ///   wrong elsewhere). Which of add/subtract/skip applies is decided per outer-loop position (the
    ///   region's own flat float-index for monthly/yearly, the bare category index for flat) against a
    ///   five-threshold band lifted verbatim from `.asm`'s literal `CMP`/`JLE`/`JL`/`JGE` chain (see
    ///   [`Self::legacy_band`]) - not re-derived algebraically, to avoid an off-by-one against real
    ///   vanilla's own branch structure. Because this accumulator is a real struct field rather than
    ///   scratch memory, a save whose `category_count` reaches row 14 (`>= 15`) has that row's migrated
    ///   value overwritten by its own straight read on that category's own turn - real vanilla behavior
    ///   this port reproduces exactly rather than "fixes", confirmed intentional-shaped: row 14's own
    ///   band position (linear index `0x55+14*12=0xfd` monthly, category `14` flat) always falls outside
    ///   every add/subtract band, so it never re-differences itself either way. No zero-fill tail here -
    ///   unlike every other reachable branch, an unreachable `[15..31)` region for a genuinely old save
    ///   simply keeps whatever [`Self::init`]/[`Self::reset_finance_info`] already zeroed it to.
    /// - `0x26 <= version < 0x47`: the same array shape [`Self::load`]'s Stage 7 fast path already
    ///   covers (raw reinterpreting `f32` reads, no int conversion, no migration adjustment - i.e. every
    ///   nested `if (param_2 < 0x19)` inside `ZooStatus_load.c`'s own `else` branch is unreachable dead
    ///   code once `version >= 0x26`, since `0x26 > 0x19`), but *without* this struct's own `>= 0x47`
    ///   fast path's hard `category_count`/`year_count` validation - vanilla's own bound checks here are
    ///   purely per-slot (`iVar17 < 0x1c9`/`iVar13 < 0x435`/`iVar17 < 0x1f`), silently discarding
    ///   whatever doesn't fit rather than failing the whole load, which matters for real backward
    ///   compatibility with saves whose category/year counts may not be this port's own `31`/`20`.
    /// - `version < 0x27`: [`Self::admission_price`] defaults to `49.0` (`0x42440000`) instead of being
    ///   read.
    /// - `version < 0x47`: [`Self::last_animal_escape_timestamp_low`]/`_high` are re-seeded from
    ///   [`GET_OLD_DATE`] instead of being read, and `load` returns immediately afterward without
    ///   attempting any further read - matching `ZooStatus_load.c`'s own early `return` in that branch.
    ///
    /// Two `i32` markers, written by [`Self::save`] as the fixed `31`/`20` constants matching this
    /// struct's own array geometry for a save *this port* produces, are read back for `version >= 0x17`
    /// as `category_count`/`year_count` and used as the array-region read's own loop bounds - matching
    /// vanilla's `local_8`/`local_4`. Vanilla bails out immediately, without touching the array regions
    /// or the tail fields at all, if any read up to and including these two markers fails
    /// (`if (local_19 == 0) return ...`) - reproduced here as an early `return 0`, reachable only once
    /// `version >= 0x17` (older saves never read these markers, so never hit this check).
    ///
    /// This struct's own `>= 0x47` fast path keeps its Stage 7 hard-failure behavior for a
    /// `category_count`/`year_count` that doesn't fit `31`/`20` unchanged (every save this port's own
    /// [`Self::save`] produces is exactly `31`/`20` by construction, and no other producer of a
    /// `version >= 0x47` save is expected to differ - see that branch's own history, kept verbatim). The
    /// `0x26 <= version < 0x47` and `0x17 <= version < 0x26` branches added this stage instead follow
    /// vanilla's own genuinely more permissive discard/zero-fill behavior throughout, since backward
    /// compatibility with a real foreign/historical save's differently-shaped region is the entire point
    /// of porting them. One deliberate, narrow divergence from a literal transcription: the `version <
    /// 0x19` migration's yearly-region accumulator write is guarded to `year < 20` (this struct's own
    /// row width) rather than replicated unguarded - a `year_count > 20` old save would have vanilla's
    /// own accumulator pointer walk *past* `yearly_history[14]`'s real bounds into adjacent struct
    /// memory, which this port cannot safely reproduce without genuine unsafe out-of-bounds writes for
    /// an edge case no real save is expected to hit (year counts only ever grew *to* 20, never past it).
    pub fn load(&self, file: *const u32, version: u32) -> u32 {
        if version <= 0xc {
            return self.load_tail(version, file, true);
        }

        let mut ok = read_bytes_at(::core::ptr::addr_of!(self.rating_check_elapsed).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.message_check_elapsed).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.newguest_check_elapsed).cast_mut(), file);

        if version < 0x17 {
            let mut raw: i32 = 0;
            ok &= read_bytes(&mut raw, file);
            write_live!(self, finance_check_pending, raw > 360_000);
        } else {
            ok &= read_bytes_at(::core::ptr::addr_of!(self.finance_check_pending).cast_mut(), file);
        }

        ok &= read_bytes_at(::core::ptr::addr_of!(self.zoo_rating_current).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.field_0x48).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.field_0x50).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.field_0x54).cast_mut(), file);

        if version < 0x18 {
            let mut discard: i32 = 0;
            ok &= read_bytes(&mut discard, file);
        }

        ok &= read_bytes_at(::core::ptr::addr_of!(self.donation_count_this_period).cast_mut(), file);

        if version < 0x17 {
            return self.load_tail(version, file, ok);
        }

        ok &= read_bytes_at(::core::ptr::addr_of!(self.current_month_index).cast_mut(), file);
        ok &= read_bytes_at(::core::ptr::addr_of!(self.current_year_index).cast_mut(), file);

        let mut category_count: i32 = 0;
        let mut year_count: i32 = 0;
        ok &= read_bytes(&mut category_count, file);
        ok &= read_bytes(&mut year_count, file);

        if !ok {
            return 0;
        }

        if version < 0x26 {
            ok &= self.load_history_legacy_migration(file, version, category_count, year_count);
        } else if version < 0x47 {
            ok &= self.load_history_compat(file, category_count, year_count);
        } else {
            if category_count < 0
                || year_count < 0
                || category_count as usize > self.monthly_history.len()
                || year_count as usize > self.yearly_history[0].len()
            {
                error!(
                    "ZooStatus::load: category_count={category_count}/year_count={year_count} out of range for this port's {}-category/{}-year history regions",
                    self.monthly_history.len(),
                    self.yearly_history[0].len()
                );
                return 0;
            }
            let category_count = category_count as usize;
            let year_count = year_count as usize;

            for category in 0..category_count {
                for month in 0..12 {
                    ok &= read_bytes_at(::core::ptr::addr_of!(self.monthly_history[category][month]).cast_mut(), file);
                }
            }
            for category in 0..category_count {
                for year in 0..year_count {
                    ok &= read_bytes_at(::core::ptr::addr_of!(self.yearly_history[category][year]).cast_mut(), file);
                }
            }
            for category in 0..category_count {
                ok &= read_bytes_at(::core::ptr::addr_of!(self.flat_totals[category]).cast_mut(), file);
            }

            // Vanilla zero-fills every remaining category/year row when an older/foreign save wrote
            // fewer than this struct's own 31 categories (`ZooStatus_load.c`'s tail `do`/`while`) -
            // real behavior, not a migration guess. Never exercised by this port's own round-trip
            // (`save` always writes `31`/`20`), kept for a save written by some other build with a
            // shorter region.
            for category in category_count..self.monthly_history.len() {
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.monthly_history[category]), [0.0; 12]) };
            }
            for category in category_count..self.yearly_history.len() {
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.yearly_history[category]), [0.0; 20]) };
            }
            for category in category_count..self.flat_totals.len() {
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.flat_totals[category]), 0.0) };
            }
        }

        self.load_tail(version, file, ok)
    }

    /// `0x26 <= version < 0x47` array-region read for [`Self::load`]: the same shape as `load`'s own
    /// `>= 0x47` fast path (raw reinterpreting `f32` reads, no migration adjustment - real vanilla's own
    /// nested `if (param_2 < 0x19)` is dead code once `version >= 0x26`), but bounds-checked per slot
    /// rather than hard-failing on an out-of-range `category_count`/`year_count`, matching
    /// `ZooStatus_load.c`'s own `else` branch (`iVar17 < 0x1c9`/`iVar13 < 0x435`/`iVar17 < 0x1f` inline
    /// discards) - real backward-compatibility behavior for a foreign/historical save whose region
    /// doesn't match this port's own `31`-category/`20`-year geometry. Every slot is still read
    /// (discarded if out of bounds) to keep the file cursor aligned with vanilla's own read count, and
    /// every row from `category_count` up to `31` is zero-filled afterward exactly like the `>= 0x47`
    /// path's own tail loop (`ZooStatus_load.c`'s shared tail `do`/`while`, `.asm` label `.1599a3`).
    fn load_history_compat(&self, file: *const u32, category_count: i32, year_count: i32) -> bool {
        let mut ok = true;

        for category in 0..category_count.max(0) {
            for month in 0..12 {
                let mut raw: f32 = 0.0;
                ok &= read_bytes(&mut raw, file);
                if (category as usize) < 31 {
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.monthly_history[category as usize][month]), raw) };
                }
            }
        }
        for category in 0..category_count.max(0) {
            for year in 0..year_count.max(0) {
                let mut raw: f32 = 0.0;
                ok &= read_bytes(&mut raw, file);
                if (category as usize) < 31 && (year as usize) < 20 {
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.yearly_history[category as usize][year as usize]), raw) };
                }
            }
        }
        for category in 0..category_count.max(0) {
            let mut raw: f32 = 0.0;
            ok &= read_bytes(&mut raw, file);
            if (category as usize) < 31 {
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.flat_totals[category as usize]), raw) };
            }
        }

        let filled = category_count.clamp(0, 31) as usize;
        for category in filled..self.monthly_history.len() {
            unsafe { write_live_ptr(::core::ptr::addr_of!(self.monthly_history[category]), [0.0; 12]) };
        }
        for category in filled..self.yearly_history.len() {
            unsafe { write_live_ptr(::core::ptr::addr_of!(self.yearly_history[category]), [0.0; 20]) };
        }
        for category in filled..self.flat_totals.len() {
            unsafe { write_live_ptr(::core::ptr::addr_of!(self.flat_totals[category]), 0.0) };
        }

        ok
    }

    /// `0x17 <= version < 0x26` array-region read for [`Self::load`] - the real pre-migration path, see
    /// [`Self::load`]'s own doc comment for the full evidence trail (`.asm` labels `.184eba`
    /// monthly/`.184f84` yearly/`.18505c` flat). Every slot is a genuine `i32`->`f32` *conversion*
    /// (`FILD`, not a reinterpreting copy), written into row/column `category`/`month`|`year` if it
    /// fits this struct's own `31`-category/`20`-year geometry (discarded, not hard-failed, otherwise -
    /// real vanilla saves from this era could exceed either), and, for `version < 0x19` only, also folds
    /// into the shared row-14 accumulator per [`Self::legacy_band`]'s verdict for that slot's position.
    /// No zero-fill tail - see [`Self::load`]'s own doc comment for why none is needed here.
    fn load_history_legacy_migration(&self, file: *const u32, version: u32, category_count: i32, year_count: i32) -> bool {
        let mut ok = true;

        for category in 0..category_count.max(0) {
            let row_base = 0x55 + category * 0xc;
            for month in 0..12usize {
                let mut raw: i32 = 0;
                ok &= read_bytes(&mut raw, file);
                if (category as usize) < 31 {
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.monthly_history[category as usize][month]), raw as f32) };
                }
                if version < 0x19 && let Some(add) = Self::legacy_band(row_base, 0x79, 0xd9, 0xf1, 0x91, 0xcd) {
                    let current = self.monthly_history[14][month];
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.monthly_history[14][month]), if add { current + raw as f32 } else { current - raw as f32 }) };
                }
            }
        }
        for category in 0..category_count.max(0) {
            let row_base = 0x1c9 + category * 0x14;
            for year in 0..year_count.max(0) as usize {
                let mut raw: i32 = 0;
                ok &= read_bytes(&mut raw, file);
                if (category as usize) < 31 && year < 20 {
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.yearly_history[category as usize][year]), raw as f32) };
                }
                if version < 0x19 && year < 20 && let Some(add) = Self::legacy_band(row_base, 0x205, 0x2a5, 0x2cd, 0x22d, 0x291) {
                    let current = self.yearly_history[14][year];
                    unsafe { write_live_ptr(::core::ptr::addr_of!(self.yearly_history[14][year]), if add { current + raw as f32 } else { current - raw as f32 }) };
                }
            }
        }
        for category in 0..category_count.max(0) {
            let mut raw: i32 = 0;
            ok &= read_bytes(&mut raw, file);
            if (category as usize) < 31 {
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.flat_totals[category as usize]), raw as f32) };
            }
            if version < 0x19 && let Some(add) = Self::legacy_band(category, 3, 0xb, 0xd, 5, 0xa) {
                let current = self.flat_totals[14];
                unsafe { write_live_ptr(::core::ptr::addr_of!(self.flat_totals[14]), if add { current + raw as f32 } else { current - raw as f32 }) };
            }
        }

        ok
    }

    /// Mirrors `ZooStatus_load.asm`'s literal band-check control flow used by the pre-`0x19` history
    /// migration (`.184efe`-`.184f3a` for monthly, `.184fd5`-`.185014` for yearly, `.185089`-`.1850cb`
    /// for flat) - same five-threshold shape in all three, different literal thresholds per region.
    /// `x` is the region's own outer-loop position (a flat float-index for monthly/yearly, the bare
    /// category index for flat). Returns `Some(true)` to add, `Some(false)` to subtract, `None` to
    /// leave the target untouched - matching the real `CMP`/`JLE`/`JL`/`JGE` chain exactly rather than
    /// an algebraically-simplified re-derivation, to avoid an off-by-one against real vanilla.
    fn legacy_band(x: i32, subtract_le: i32, subtract_ge: i32, subtract_le2: i32, add_ge: i32, add_le: i32) -> Option<bool> {
        if x <= subtract_le {
            return Some(false);
        }
        if x >= subtract_ge && x <= subtract_le2 {
            return Some(false);
        }
        if x < add_ge || x > add_le {
            return None;
        }
        Some(true)
    }

    /// Shared tail for every [`Self::load`] version range (`ZooStatus_load.asm`'s `.13d5bc`/`.13d5b8`
    /// labels, reached by every branch above): [`Self::admission_price`] for `version >= 0x27`, else a
    /// hardcoded `49.0` default; then, for `version >= 0x47`, [`Self::last_animal_escape_timestamp_low`]/
    /// `_high` read from file and the accumulated `ok` returned, or for `version < 0x47`, those two
    /// fields re-seeded from [`GET_OLD_DATE`] and an **immediate** return - vanilla's own `version < 0x47`
    /// branch returns right after the seed with no further read, which this mirrors exactly.
    fn load_tail(&self, version: u32, file: *const u32, mut ok: bool) -> u32 {
        if version < 0x27 {
            write_live!(self, admission_price, 49.0);
        } else {
            ok &= read_bytes_at(::core::ptr::addr_of!(self.admission_price).cast_mut(), file);
        }

        if version < 0x47 {
            let old_date = get_old_date() as u64;
            write_live!(self, last_animal_escape_timestamp_low, old_date as u32);
            write_live!(self, last_animal_escape_timestamp_high, (old_date >> 32) as u32);
            return ok as u32;
        }

        ok &= unsafe {
            DEALLOCATE.hooked()(::core::ptr::addr_of!(self.last_animal_escape_timestamp_low).cast_mut() as *const u32, 8, 1, file as *const u8) == 1
        };

        ok as u32
    }
}
