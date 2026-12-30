//! Scripted player-action driver for the determinism runner (`orchestrator/plans/scripted-actions-plan.md`).
//!
//! Reads a line-based script from `OPENZT_SIM_SCRIPT`, runs each action at its scheduled tick through the
//! game's own UI/mapview entry points (`.hooked()`), answers modal `BFUIMgr::confirmDialog` prompts from the
//! script (both on action lines and during simulation ticks), and writes `actions.tsv`.
//! Unmet `expect` outcomes are recorded in `actions.tsv` without stopping the run so `sim_trace.py` can still
//! compare traces, dump the first divergence, and fail the run at the end.

use std::{
    collections::{HashSet, VecDeque},
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
};

use openzt_detour::generated::{
    bfentity::SET_WORLD_POS,
    bfmap::{TILE_TO_WORLD, WORLD_TO_VIRTUAL},
    bfscenariomgr,
    ztcheat::INIT as INIT_CHEATS,
    bfuimgr::{GET_ELEMENT_0, GET_ELEMENT_1},
    standalone::{
        ADD_TRICK, CHANGE_MARKETING_FUNDING, CLICK_NCBUILDING_UPGRADE, CLICK_UNDO,
        COMMIT_IF_POSSIBLE, DECREASE_ADMISSION, FCLOSE, FOPEN, FORCE_RESEARCH, HIDE_SHOW_PANEL, INCREASE_ADMISSION,
        MOVE_TRICK_DOWN, MOVE_TRICK_UP, REMOVE_TRICK, SET_SHOW_TIMES, WRITE_BYTES_TO_FILE,
    },
    uielement::GET_SCREEN_POS,
    uilistbox,
    zoostatus,
    ztanimal::SET_EGG,
    ztassignhabitatmode,
    ztbuilding::{self, SET_COST},
    ztbuildingtype,
    zthabitat,
    ztmapview::{
        CANCEL_CURRENT_OPERATION, CANCEL_TERRAFORM, CHECK_MOUSE_OVER_ENTITY, HANDLE_LEFT_BUTTON_DOWN,
        HANDLE_LEFT_BUTTON_UP, HANDLE_MOUSE_MOVE, HANDLE_RIGHT_BUTTON_UP, PICK_UP_SELECTED_ENTITY,
        REMOVE_SELECTED_ENTITY, SET_BULLDOZER, SET_MAP_SELECTION_SIZE, SET_PLACE_GATE_MODE,
        SET_SELECTED_ENTITY_0, SET_TEMP_ENTITY, SET_VIEW_CENTER,
    },
    ztmarketing,
    ztresearchbranch,
    ztscenariomgr::SET_CASH,
    ztshowinfo,
    ztshowmgr,
    ztstaff::{CLEAR_ASSIGNED_HABITATS, GET_ASSIGNED_HABITAT, REMOVE_ASSIGNED_HABITAT_AT},
    ztterraformmode,
    ztui_gameopts,
    ztui_general::{GET_MAPVIEW, SET_TEMP_ENTITY_ROTATION},
    ztui_showpanel,
    ztui_tankmodify,
    ztworldmgr,
};

use super::{
    sim_trace::{
        create_entity_from_type, current_cash, start_game_mgr, temp_entity_valid, tile_sub_to_screen,
        tile_to_screen, with_pinned_client_cursor, world_entity_count,
    },
    synthetic_config::SyntheticConfig,
};
use crate::{
    globals::{get_module_base, globals},
    resource_manager::lazyresourcemap,
    save_trailer,
    util::{get_from_memory, low_byte_bool, save_to_memory, virtual_method},
    vanilla_string::{object_bytes, VanillaString},
    ztscenario::manager::mgr_offsets,
};

/// `GLOBAL_ZTScenarioMgr` (`0x00638ff8`).
const SCENARIO_MGR_RVA: u32 = 0x0023_8ff8;
/// `[AI] useAttractionAttractiveness` (`0x0063b088`), as `ZTApp::initInstance` leaves it.
const ATTRACTION_ATTRACTIVENESS_RVA: u32 = 0x0023_b088;

pub(crate) use crate::sim_script_parser::{
    ActionKind, AdmissionOp, AutoDialog, BulldozeTarget, DialogAnswer, EdgeDir, EntitySelector,
    Expect, FundingOp, MarketingOp, PlaceTarget, ReloadMode, RenameTarget, ResearchCategoryTarget,
    Script, ScriptAction, SearchAnchor, ShowAdmissionOp, ShowFrequency, ShowTrickOp, TankSalinity,
    TerrainTarget, TerraformOp, TerraformStyle, TickDialog, UnassignTarget,
};

// ---------------------------------------------------------------------------
// Modal dialog interception (`BFUIMgr::confirmDialog` overload 0, 0x004ff63c)
// ---------------------------------------------------------------------------

static DIALOG_INTERCEPT_ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct DialogState {
    queue: VecDeque<DialogAnswer>,
    used: Vec<DialogAnswer>,
    unexpected: Option<String>,
    auto_dialog: Option<AutoDialog>,
}

fn dialog_state() -> &'static Mutex<DialogState> {
    static STATE: OnceLock<Mutex<DialogState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(DialogState::default()))
}

pub(crate) fn enable_dialog_interception(auto_dialog: Option<AutoDialog>) {
    let mut state = dialog_state().lock().unwrap();
    state.queue.clear();
    state.used.clear();
    state.unexpected = None;
    state.auto_dialog = auto_dialog;
    DIALOG_INTERCEPT_ACTIVE.store(true, Ordering::Release);
}

pub(crate) fn disable_dialog_interception() {
    DIALOG_INTERCEPT_ACTIVE.store(false, Ordering::Release);
    let mut state = dialog_state().lock().unwrap();
    state.auto_dialog = None;
}

fn arm_dialogs(answers: &[DialogAnswer]) {
    let mut state = dialog_state().lock().unwrap();
    state.queue.clear();
    state.queue.extend(answers.iter().copied());
    state.used.clear();
    state.unexpected = None;
}

fn finish_dialogs() -> Result<Vec<DialogAnswer>, String> {
    let mut state = dialog_state().lock().unwrap();
    if let Some(err) = state.unexpected.take() {
        return Err(err);
    }
    if !state.queue.is_empty() {
        let leftover: Vec<String> = state.queue.drain(..).map(|d| d.to_string()).collect();
        return Err(format!("unused scripted dialog answer(s): {}", leftover.join(",")));
    }
    Ok(std::mem::take(&mut state.used))
}

pub(crate) fn arm_tick_dialogs(dialogs: &[&TickDialog]) {
    let answers: Vec<DialogAnswer> = dialogs.iter().flat_map(|d| d.answers.iter().copied()).collect();
    arm_dialogs(&answers);
}

pub(crate) fn finish_tick_dialogs(
    tick: u32,
    dialogs: &[&TickDialog],
    log: &mut Vec<ActionRecord>,
) -> Result<(), String> {
    let res = finish_dialogs();
    match res {
        Ok(used) => {
            if !dialogs.is_empty() || !used.is_empty() {
                let raw = if dialogs.is_empty() {
                    format!("{tick} <auto_dialog>")
                } else {
                    dialogs.iter().map(|d| d.raw.as_str()).collect::<Vec<_>>().join("; ")
                };
                let expect = if dialogs.is_empty() { Expect::Any } else { Expect::Ok };
                let used_str = used.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
                log.push(ActionRecord {
                    tick,
                    action: raw,
                    expect,
                    result: "ok".to_string(),
                    cash_delta: 0.0,
                    entity_delta: 0,
                    tile: "-".to_string(),
                    entity_tile: "-".to_string(),
                    entity: "-".to_string(),
                    dialogs: used_str,
                });
            }
            Ok(())
        }
        Err(e) => {
            let raw = if dialogs.is_empty() {
                format!("{tick} <tick>")
            } else {
                dialogs.iter().map(|d| d.raw.as_str()).collect::<Vec<_>>().join("; ")
            };
            log.push(ActionRecord {
                tick,
                action: raw,
                expect: Expect::Ok,
                result: "error".to_string(),
                cash_delta: 0.0,
                entity_delta: 0,
                tile: "-".to_string(),
                entity_tile: "-".to_string(),
                entity: "-".to_string(),
                dialogs: format!("error:{e}"),
            });
            Err(format!("tick {tick}: {e}"))
        }
    }
}

/// Called from `alert_recorder::detours::confirm_dialog`. Intercepts modal confirmation dialogs (`modal != 0`)
/// while a scripted determinism run is active; non-modal notifications (`modal == 0`) pass through untouched.
pub(crate) fn intercept_confirm_dialog(
    this: *const u32,
    id: i32,
    style: u32,
    modal: i8,
    _c: i8,
    _entity: i32,
) -> Option<u32> {
    if !DIALOG_INTERCEPT_ACTIVE.load(Ordering::Acquire) || modal == 0 {
        return None;
    }
    let mut state = dialog_state().lock().unwrap();
    let code = if let Some(answer) = state.queue.pop_front() {
        state.used.push(answer);
        answer.code()
    } else if let Some(policy) = state.auto_dialog {
        let answer = policy.answer_for_style(style);
        state.used.push(answer);
        answer.code()
    } else {
        if state.unexpected.is_none() {
            state.unexpected = Some(format!("unexpected modal confirmDialog(id={id:#x}, style={style})"));
        }
        DialogAnswer::Cancel.code()
    };
    if !this.is_null() {
        save_to_memory(this as u32 + 0x138, code);
    }
    Some(code)
}

// ---------------------------------------------------------------------------
// Entity & entity-type lookup (deterministic, entity-ID ordered)
// ---------------------------------------------------------------------------

fn type_label(etype: u32) -> String {
    let zt_type = String::from_utf8_lossy(&object_bytes(etype + 0x98)).into_owned();
    let zt_sub = String::from_utf8_lossy(&object_bytes(etype + 0xa4)).into_owned();
    if zt_sub.is_empty() { zt_type } else { format!("{zt_type}/{zt_sub}") }
}

pub(super) fn entity_type_matches(etype: u32, spec: &str) -> bool {
    let zt_type = object_bytes(etype + 0x98);
    let zt_sub = object_bytes(etype + 0xa4);
    if let Some((t, s)) = spec.split_once('/') {
        zt_type.eq_ignore_ascii_case(t.as_bytes()) && zt_sub.eq_ignore_ascii_case(s.as_bytes())
    } else {
        zt_type.eq_ignore_ascii_case(spec.as_bytes()) || zt_sub.eq_ignore_ascii_case(spec.as_bytes())
    }
}

pub(super) fn find_entity_type(spec: &str) -> Option<u32> {
    let world = globals().ztworldmgr();
    if let Some((t, s)) = spec.split_once('/') {
        let mut ptr = world.entity_type_array_start;
        while ptr < world.entity_type_array_end {
            let etype: u32 = get_from_memory(ptr);
            ptr += 4;
            if etype == 0 {
                continue;
            }
            if object_bytes(etype + 0x98).eq_ignore_ascii_case(t.as_bytes())
                && object_bytes(etype + 0xa4).eq_ignore_ascii_case(s.as_bytes())
            {
                return Some(etype);
            }
        }
        return None;
    }

    let mut exact_default = None;
    let mut non_transient_type = None;
    let mut non_transient_sub = None;
    let mut any_match = None;

    let mut ptr = world.entity_type_array_start;
    while ptr < world.entity_type_array_end {
        let etype: u32 = get_from_memory(ptr);
        ptr += 4;
        if etype == 0 {
            continue;
        }
        let zt_type = object_bytes(etype + 0x98);
        let zt_sub = object_bytes(etype + 0xa4);
        let default_sub = object_bytes(etype + 0x10);
        let is_transient = get_from_memory::<u8>(etype + 0x6d) != 0;

        if zt_type.eq_ignore_ascii_case(spec.as_bytes()) {
            if !is_transient && (zt_sub.is_empty() || zt_sub.eq_ignore_ascii_case(&default_sub)) && exact_default.is_none() {
                exact_default = Some(etype);
            }
            if !is_transient && non_transient_type.is_none() {
                non_transient_type = Some(etype);
            }
            if any_match.is_none() {
                any_match = Some(etype);
            }
        } else if zt_sub.eq_ignore_ascii_case(spec.as_bytes()) {
            if !is_transient && non_transient_sub.is_none() {
                non_transient_sub = Some(etype);
            }
            if any_match.is_none() {
                any_match = Some(etype);
            }
        }
    }
    exact_default.or(non_transient_type).or(non_transient_sub).or(any_match)
}

fn live_entities_sorted() -> Vec<(u32, u32)> {
    let world = globals().ztworldmgr();
    let mut out = Vec::new();
    let mut ptr = world.entity_array_start;
    while ptr < world.entity_array_end {
        let entity: u32 = get_from_memory(ptr);
        ptr += 4;
        if entity == 0 {
            continue;
        }
        let id: u32 = get_from_memory(entity + 0x124);
        out.push((id, entity));
    }
    out.sort_unstable_by_key(|&(id, _)| id);
    out
}

fn entity_id_set() -> HashSet<u32> {
    live_entities_sorted().into_iter().map(|(id, _)| id).collect()
}

fn entity_exists(target_id: u32) -> bool {
    let world = globals().ztworldmgr();
    let mut ptr = world.entity_array_start;
    while ptr < world.entity_array_end {
        let entity: u32 = get_from_memory(ptr);
        ptr += 4;
        if entity != 0 && get_from_memory::<u32>(entity + 0x124) == target_id {
            return true;
        }
    }
    false
}

/// `ZTAnimalType` vtable (`0x0063_0268`) and `lays_eggs` byte offset (`+0x404`).
const VTABLE_ZTANIMALTYPE: u32 = 0x0063_0268;
const ANIMAL_TYPE_LAYS_EGGS: u32 = 0x404;
/// `ZTAnimal::egg` (`isEgg`) byte offset (`+0x395`).
const ANIMAL_IS_EGG: u32 = 0x395;
/// `ZTMapView::field_0x3fc` (`ZTAssignHabitatMode*`).
const MAPVIEW_ASSIGN_HABITAT_MODE: u32 = 0x3fc;
/// `ZTMapView::field_0x40c` (`isMoving` flag set by `pickUpSelectedEntity`, cleared on place or cancel).
const MAPVIEW_IS_MOVING: u32 = 0x40c;
/// `ZTMapView::field_0x424` (entity under mouse cursor, populated by `BFMap::draw` / `ZTMapView::render`).
const MAPVIEW_HOVERED_ENTITY: u32 = 0x424;
/// `ZTMapView::field_0x428` (previous frame's hovered entity).
const MAPVIEW_PREV_HOVERED_ENTITY: u32 = 0x428;
/// `BFUIMgr` global hovered-UI-element pointer (`DAT_00638df0`), checked by `ZTMapView::checkMouseOverEntity`.
const BFUIMGR_HOVERED_ELEMENT: u32 = 0x0063_8df0;

fn strip_egg_spec(spec: &str) -> Option<&str> {
    let (base, sub) = spec.split_once('/')?;
    if sub.eq_ignore_ascii_case("egg") { Some(base) } else { None }
}

fn entity_matches_spec(ent: u32, etype: u32, spec: &str) -> bool {
    if let Some(base) = strip_egg_spec(spec) {
        if get_from_memory::<u32>(etype) != VTABLE_ZTANIMALTYPE {
            return false;
        }
        return object_bytes(etype + 0x98).eq_ignore_ascii_case(base.as_bytes())
            && get_from_memory::<u8>(ent + ANIMAL_IS_EGG) != 0;
    }
    entity_type_matches(etype, spec)
}

fn resolve_entity(selector: &EntitySelector) -> Option<(u32, u32)> {
    let entities = live_entities_sorted();
    match selector {
        EntitySelector::NthOfType { type_spec, index } => {
            let allow_transient = type_spec.contains('/');
            let matching: Vec<(u32, u32)> = entities
                .into_iter()
                .filter(|&(_, ent)| {
                    let etype: u32 = get_from_memory(ent + 0x128);
                    etype != 0
                        && (allow_transient || get_from_memory::<u8>(etype + 0x6d) == 0)
                        && entity_matches_spec(ent, etype, type_spec)
                })
                .collect();
            let pos = if *index >= 0 {
                *index as usize
            } else {
                matching.len().checked_sub((-*index) as usize)?
            };
            matching.get(pos).copied()
        }
        EntitySelector::AtTile { tx, ty, type_spec } => entities.into_iter().find(|&(_, ent)| {
            let x: i32 = get_from_memory(ent + 0x114);
            let y: i32 = get_from_memory(ent + 0x118);
            if (x >> 6) != *tx || (y >> 6) != *ty {
                return false;
            }
            let Some(spec) = type_spec else {
                return true;
            };
            let etype: u32 = get_from_memory(ent + 0x128);
            etype != 0 && entity_matches_spec(ent, etype, spec)
        }),
        EntitySelector::FenceAt { tx, ty, edge } => fence_on_tile_edge(*tx, *ty, *edge).map(|ent| {
            let id: u32 = get_from_memory(ent + 0x124);
            (id, ent)
        }),
    }
}

fn tile_edge_fence(tx: i32, ty: i32, dir: u32) -> Option<u32> {
    let world = globals().ztworldmgr();
    let map_x = world.map_x_size as i32;
    let map_y = world.map_y_size as i32;
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y || dir > 6 {
        return None;
    }
    let tile_addr = world.tile_array + ((map_x * ty + tx) as u32) * 0x8c;
    let fence: u32 = get_from_memory(tile_addr + 0x14 + (dir / 2) * 4);
    if fence != 0 { Some(fence) } else { None }
}

fn fence_on_tile_edge(tx: i32, ty: i32, edge: EdgeDir) -> Option<u32> {
    if let Some(f) = tile_edge_fence(tx, ty, edge.direction()) {
        return Some(f);
    }
    let (dx, dy, opp_dir) = edge.neighbor_opposite();
    tile_edge_fence(tx + dx, ty + dy, opp_dir)
}

fn live_entity_type_snapshot() -> Vec<(u32, u32)> {
    live_entities_sorted()
        .into_iter()
        .map(|(id, ent)| (id, get_from_memory::<u32>(ent + 0x128)))
        .collect()
}

fn spiral_tiles(cx: i32, cy: i32, radius: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for r in 0..=radius {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() == r || dy.abs() == r {
                    out.push((cx + dx, cy + dy));
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Action execution & actions.tsv recording
// ---------------------------------------------------------------------------

pub(crate) struct ActionRecord {
    pub(crate) tick: u32,
    pub(crate) action: String,
    pub(crate) expect: Expect,
    pub(crate) result: String,
    pub(crate) cash_delta: f32,
    pub(crate) entity_delta: isize,
    pub(crate) tile: String,
    pub(crate) entity_tile: String,
    pub(crate) entity: String,
    pub(crate) dialogs: String,
}

impl ActionRecord {
    pub(crate) const HEADER: &'static str =
        "tick\taction\texpect\tresult\tcash_delta\tentity_delta\ttile\tentity_tile\tentity\tdialogs";

    pub(crate) fn to_tsv_line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{}\t{}\t{}",
            self.tick,
            self.action,
            self.expect,
            self.result,
            self.cash_delta,
            self.entity_delta,
            self.tile,
            self.entity_tile,
            self.entity,
            self.dialogs
        )
    }
}

pub(crate) fn write_actions_tsv(directory: &Path, records: &[ActionRecord]) -> Result<(), String> {
    let mut out = String::from(ActionRecord::HEADER);
    out.push('\n');
    for rec in records {
        out.push_str(&rec.to_tsv_line());
        out.push('\n');
    }
    fs::write(directory.join("actions.tsv"), out).map_err(|e| e.to_string())
}

pub(crate) fn execute_action(action: &ScriptAction, log: &mut Vec<ActionRecord>) -> Result<(), String> {
    let cash_before = current_cash();
    let count_before = world_entity_count();
    arm_dialogs(&action.dialogs);

    let outcome = match &action.kind {
        ActionKind::Cash(amount) => exec_cash(*amount),
        ActionKind::Place { type_spec, rotation, target } => exec_place(type_spec, *rotation, target),
        ActionKind::Remove { selector } => exec_remove(selector),
        ActionKind::Move { selector, target } => exec_move(selector, target),
        ActionKind::CancelMove { selector, preview_tile } => exec_cancel_move(selector, *preview_tile),
        ActionKind::AssignHabitat { selector, target } => exec_assign_habitat(selector, target),
        ActionKind::UnassignHabitat { selector, target } => exec_unassign_habitat(selector, target),
        ActionKind::Bulldoze { target } => exec_bulldoze(target),
        ActionKind::Drag { type_spec, from, from_edge, to, to_edge } => {
            exec_drag(type_spec, *from, *from_edge, *to, *to_edge)
        }
        ActionKind::MoveGate { selector } => exec_move_gate(selector),
        ActionKind::SetPrice { selector, price } => exec_set_price(selector, *price),
        ActionKind::Paint { terrain, brush, target, cancel } => {
            exec_paint(terrain, *brush, target, *cancel)
        }
        ActionKind::Terraform { op, style, brush, steps, target, cancel } => {
            exec_terraform(*op, *style, *brush, *steps, target, *cancel)
        }
        ActionKind::TankFill { salinity, tx, ty } => exec_tank_fill(*salinity, *tx, *ty),
        ActionKind::TankDrain { tx, ty } => exec_tank_drain(*tx, *ty),
        ActionKind::TankHeight { delta, tx, ty } => exec_tank_height(*delta, *tx, *ty),
        ActionKind::TankBase { delta, tx, ty } => exec_tank_base(*delta, *tx, *ty),
        ActionKind::TankDragHeight { selector, delta } => exec_tank_drag_height(selector, *delta),
        ActionKind::ShowFrequency { frequency, tx, ty } => exec_show_frequency(*frequency, *tx, *ty),
        ActionKind::ShowAdmission { op, species, tx, ty } => exec_show_admission(*op, species, *tx, *ty),
        ActionKind::ShowTrick { op, species, tx, ty } => exec_show_trick(*op, species, *tx, *ty),
        ActionKind::Admission { op } => exec_admission(*op),
        ActionKind::Marketing { op } => exec_marketing(*op),
        ActionKind::ResearchFunding { branch, op } => exec_research_funding(branch, *op),
        ActionKind::ResearchCategory { branch, category, enabled } => {
            exec_research_category(branch, *category, *enabled)
        }
        ActionKind::Rename { target, name } => exec_rename(target, name),
        ActionKind::Upgrade { selector, index } => exec_upgrade(selector, *index),
        ActionKind::Undo => exec_undo(),
        ActionKind::ForceFence { type_spec, tx, ty, edge } => exec_force_fence(type_spec, *tx, *ty, *edge),
        ActionKind::ForceMove { selector, tx, ty } => exec_force_move(selector, *tx, *ty),
        ActionKind::StartScenario { path, cash } => exec_start_scenario(path, *cash),
        ActionKind::ForceResearch => exec_force_research(),
        ActionKind::TerraformMode { on } => exec_terraform_mode(*on),
        ActionKind::AddResource { resource, file } => exec_add_resource(resource, file),
        ActionKind::InitCheats => exec_init_cheats(),
        ActionKind::LoadResourceZoo { resource, rename } => exec_load_resource_zoo(resource, rename.as_ref()),
        ActionKind::AttractionAttractiveness { on } => exec_attraction_attractiveness(*on),
        ActionKind::Reload { mode } => exec_reload(*mode),
        ActionKind::Tolerance { command, argument } => super::tolerance::execute(command, argument).map(|detail| ExecOutcome {
            result: "ok".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: detail,
        }),
    };

    let dialog_res = finish_dialogs();
    let cash_after = current_cash();
    let count_after = world_entity_count();
    let cash_delta = cash_after - cash_before;
    let entity_delta = count_after as isize - count_before as isize;

    let (result, tile, entity_tile, entity, exec_err) = match (outcome, dialog_res) {
        (Ok(ok), Ok(used)) => {
            let dialogs = if used.is_empty() {
                "-".to_string()
            } else {
                used.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
            };
            (ok.result, ok.tile, ok.entity_tile, ok.entity, Ok(dialogs))
        }
        (Err(e), _) => ("error".to_string(), "-".to_string(), "-".to_string(), "-".to_string(), Err(e)),
        (Ok(ok), Err(e)) => ("error".to_string(), ok.tile, ok.entity_tile, ok.entity, Err(e)),
    };

    let dialogs_col = match &exec_err {
        Ok(d) => d.clone(),
        Err(e) => format!("error:{e}"),
    };

    let rec = ActionRecord {
        tick: action.tick,
        action: action.raw.clone(),
        expect: action.expect,
        result,
        cash_delta,
        entity_delta,
        tile,
        entity_tile,
        entity,
        dialogs: dialogs_col,
    };
    log.push(rec);

    // Execution and dialog-protocol errors abort the run immediately. Unmet `expect` outcomes are recorded
    // in `actions.tsv` without stopping the run so `sim_trace.py` still compares traces and dumps the first
    // divergence before failing at the end.
    if let Err(e) = exec_err {
        return Err(format!("script line {} (tick {}): {e}", action.line_no, action.tick));
    }
    Ok(())
}

struct ExecOutcome {
    result: String,
    tile: String,
    entity_tile: String,
    entity: String,
}

fn exec_cash(amount: f32) -> Result<ExecOutcome, String> {
    unsafe { SET_CASH.hooked()(amount) };
    Ok(ExecOutcome {
        result: "ok".to_string(),
        tile: "-".to_string(),
        entity_tile: "-".to_string(),
        entity: "-".to_string(),
    })
}

fn resolve_target_candidates(target: &PlaceTarget) -> Option<(Vec<(i32, i32)>, bool)> {
    match target {
        PlaceTarget::At(tx, ty) => Some((vec![(*tx, *ty)], false)),
        PlaceTarget::Near { anchor, radius } => {
            let (cx, cy) = match anchor {
                SearchAnchor::Tile(x, y) => (*x, *y),
                SearchAnchor::Entrance => {
                    let hab_mgr = globals().zthabitatmgr();
                    (hab_mgr.zoo_entrance_x as i32, hab_mgr.zoo_entrance_y as i32)
                }
                SearchAnchor::Entity(sel) => {
                    let (_, ent) = resolve_entity(sel)?;
                    let x: i32 = get_from_memory(ent + 0x114);
                    let y: i32 = get_from_memory(ent + 0x118);
                    (x >> 6, y >> 6)
                }
            };
            Some((spiral_tiles(cx, cy, *radius), true))
        }
    }
}

fn exec_place(type_spec: &str, rotation: Option<u32>, target: &PlaceTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let (entity_type, as_egg, label) = if let Some(base) = strip_egg_spec(type_spec) {
        let young_spec = format!("{base}/y");
        let Some(etype) = find_entity_type(&young_spec) else {
            return Err(format!("unknown egg animal type '{type_spec}' (missing '{young_spec}')"));
        };
        if get_from_memory::<u32>(etype) != VTABLE_ZTANIMALTYPE || get_from_memory::<u8>(etype + ANIMAL_TYPE_LAYS_EGGS) == 0 {
            return Err(format!("entity type '{type_spec}' does not lay eggs"));
        }
        (etype, true, format!("{base}/egg"))
    } else {
        let Some(etype) = find_entity_type(type_spec) else {
            return Err(format!("unknown entity type '{type_spec}'"));
        };
        (etype, false, type_label(etype))
    };

    let Some((candidates, search_mode)) = resolve_target_candidates(target) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: label,
        });
    };

    let entity = create_entity_from_type(entity_type);
    if entity == 0 {
        return Err(format!("BFEntityType::create returned null for '{label}'"));
    }
    if as_egg {
        unsafe { SET_EGG.hooked()(entity as *const u32, true) };
    }

    let first_valid_coord = candidates.iter().find_map(|&(tx, ty)| tile_to_screen(mapview, tx, ty).ok());
    let Some((_, initial_world)) = first_valid_coord else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: label,
        });
    };

    let ids_before = entity_id_set();
    let count_before = world_entity_count();

    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, entity as *const u32, &initial_world, false, true, true);
        if let Some(rot) = rotation {
            SET_TEMP_ENTITY_ROTATION.hooked()(rot);
        }
    }

    let chosen = if search_mode {
        let mut found = None;
        for &(tx, ty) in &candidates {
            let Ok(((sx, sy), _)) = tile_to_screen(mapview, tx, ty) else {
                continue;
            };
            unsafe {
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
            }
            if temp_entity_valid(mapview) {
                found = Some((tx, ty, sx, sy));
                break;
            }
        }
        found
    } else {
        let (tx, ty) = candidates[0];
        tile_to_screen(mapview, tx, ty).ok().map(|((sx, sy), _)| {
            unsafe {
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
            }
            (tx, ty, sx, sy)
        })
    };

    let Some((tx, ty, sx, sy)) = chosen else {
        unsafe {
            CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
            if rotation.is_some() {
                SET_TEMP_ENTITY_ROTATION.hooked()(0);
            }
        }
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: label,
        });
    };

    unsafe {
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
        CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
        if rotation.is_some() {
            SET_TEMP_ENTITY_ROTATION.hooked()(0);
        }
    }

    let count_after = world_entity_count();
    let tile_str = format!("({tx},{ty})");
    if count_after > count_before {
        let new_ent = live_entities_sorted()
            .into_iter()
            .rev()
            .find(|(id, _)| !ids_before.contains(id));
        let (entity_str, entity_tile) = match new_ent {
            Some((id, ent)) => {
                let ex = get_from_memory::<i32>(ent + 0x114) >> 6;
                let ey = get_from_memory::<i32>(ent + 0x118) >> 6;
                (format!("{label}#{id}"), format!("({ex},{ey})"))
            }
            None => (label, "-".to_string()),
        };
        Ok(ExecOutcome {
            result: "ok".to_string(),
            tile: tile_str,
            entity_tile,
            entity: entity_str,
        })
    } else {
        Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: label,
        })
    }
}

fn exec_start_scenario(path: &str, cash: i32) -> Result<ExecOutcome, String> {
    let path_cstr = std::ffi::CString::new(path).map_err(|e| format!("scenario path contains NUL: {e}"))?;
    unsafe { ztui_gameopts::START_NEW_GAME.hooked()(path_cstr.as_ptr(), cash) };
    let manager: u32 = get_from_memory(get_module_base("zoo.exe") as u32 + SCENARIO_MGR_RVA);
    let loaded = object_bytes(manager + mgr_offsets::PATH);
    let running = get_from_memory::<u32>(manager + mgr_offsets::STATE) == 0;
    Ok(ExecOutcome {
        result: if running && loaded.eq_ignore_ascii_case(path.as_bytes()) { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: "-".to_string(),
        entity: path.to_string(),
    })
}

/// The developer panel's "force research" button.
fn exec_force_research() -> Result<ExecOutcome, String> {
    unsafe { FORCE_RESEARCH.hooked()() };
    Ok(ExecOutcome {
        result: "ok".to_string(),
        tile: "-".to_string(),
        entity_tile: "-".to_string(),
        entity: "-".to_string(),
    })
}

fn exec_terraform_mode(on: bool) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let mode: u32 = get_from_memory(mapview + MAPVIEW_TERRAFORM_MODE);
    if mode == 0 {
        return Err("ZTMapView+0x3f8 (ZTTerraformMode) is null".to_string());
    }
    unsafe {
        if on {
            SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
            ztterraformmode::ACTIVATE.hooked()(mode as *const u32);
        } else {
            ztterraformmode::EXIT_OVERRIDE.hooked()(mode as *const u32);
        }
    }
    Ok(ExecOutcome {
        result: if (get_from_memory::<u8>(mode + 0x04) != 0) == on { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: "-".to_string(),
        entity: "-".to_string(),
    })
}

fn done(entity: String) -> Result<ExecOutcome, String> {
    Ok(ExecOutcome { result: "ok".to_string(), tile: "-".to_string(), entity_tile: "-".to_string(), entity })
}

fn exec_add_resource(resource: &str, file: &Path) -> Result<ExecOutcome, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("failed to read {}: {e}", file.display()))?;
    // Registered for the rest of the process: the game may read it again on a reload.
    std::mem::forget(SyntheticConfig::from_bytes(resource, &bytes));
    done(resource.to_string())
}

/// Loads a zoo held in an archive, which `fopen` cannot open, through a copy beside the trace.
fn exec_load_resource_zoo(resource: &str, rename: Option<&(String, String)>) -> Result<ExecOutcome, String> {
    let (_, bytes) = lazyresourcemap::get_file(&resource.to_lowercase()).ok_or_else(|| format!("no resource '{resource}'"))?;
    let mut bytes = bytes.into_vec();
    if let Some((old, new)) = rename {
        // A zoo writes a string as its length word, then its bytes.
        let saved = |name: &str| [&(name.len() as u32).to_le_bytes()[..], name.as_bytes()].concat();
        let (old, new) = (saved(old), saved(new));
        let mut at = 0;
        while at + old.len() <= bytes.len() {
            if bytes[at..].starts_with(&old) {
                bytes.splice(at..at + old.len(), new.iter().copied());
                at += new.len();
            } else {
                at += 1;
            }
        }
    }
    let temp_dir = std::env::var_os("OPENZT_SIM_TRACE").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let path = temp_dir.join("resource_tmp.zoo");
    fs::write(&path, &bytes).map_err(|e| format!("failed to write {}: {e}", path.display()))?;
    let loaded = load_zoo_file(&path);
    let _ = fs::remove_file(&path);
    Ok(ExecOutcome {
        result: if loaded.is_ok() { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: "-".to_string(),
        entity: resource.to_string(),
    })
}

fn exec_init_cheats() -> Result<ExecOutcome, String> {
    unsafe { INIT_CHEATS.hooked()() };
    done("-".to_string())
}

fn exec_attraction_attractiveness(on: bool) -> Result<ExecOutcome, String> {
    save_to_memory(get_module_base("zoo.exe") as u32 + ATTRACTION_ATTRACTIVENESS_RVA, u32::from(on));
    done("-".to_string())
}

fn move_to_tile_centre(entity: u32, tile: u32) {
    let world_address = globals().ztworldmgr_ptr() as u32;
    let mut centre = [0i32; 3];
    let sub_tile = [32i32, 32, 0];
    unsafe {
        let position = TILE_TO_WORLD.hooked()((world_address + 8) as *const u32, centre.as_mut_ptr(), (tile + 0x34) as *const i32, sub_tile.as_ptr());
        SET_WORLD_POS.hooked()(entity as *const u32, position.cast::<glam::IVec3>());
    }
}

fn exec_force_move(selector: &EntitySelector, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let world = globals().ztworldmgr();
    let (map_x, map_y) = (world.map_x_size as i32, world.map_y_size as i32);
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return Err(format!("force_move tile ({tx},{ty}) is off the map"));
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Err("force_move: no such entity".to_string());
    };
    move_to_tile_centre(entity, world.tile_array + ((map_x * ty + tx) as u32) * 0x8c);
    done(format!("#{id}"))
}

/// What placing a fence does after its checks: a new fence on the tile edge, added to the world.
fn exec_force_fence(type_spec: &str, tx: i32, ty: i32, edge: EdgeDir) -> Result<ExecOutcome, String> {
    let Some(entity_type) = find_entity_type(type_spec) else {
        return Err(format!("unknown entity type '{type_spec}'"));
    };
    let world = globals().ztworldmgr();
    let (map_x, map_y) = (world.map_x_size as i32, world.map_y_size as i32);
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return Err(format!("force_fence tile ({tx},{ty}) is off the map"));
    }
    let tile = world.tile_array + ((map_x * ty + tx) as u32) * 0x8c;
    let entity = create_entity_from_type(entity_type);
    if entity == 0 {
        return Err(format!("BFEntityType::create returned null for '{type_spec}'"));
    }
    let world_address = globals().ztworldmgr_ptr() as u32;
    move_to_tile_centre(entity, tile);
    unsafe {
        save_to_memory(entity + 0x12c, edge.direction());
        let add_entity: unsafe extern "thiscall" fn(u32, u32) -> u32 = virtual_method(world_address, 0x18);
        add_entity(world_address, entity);
    }
    let added = tile_edge_fence(tx, ty, edge.direction()) == Some(entity);
    let tile_str = format!("({tx},{ty})");
    Ok(ExecOutcome {
        result: if added { "ok" } else { "refused" }.to_string(),
        tile: tile_str.clone(),
        entity_tile: tile_str,
        entity: type_label(entity_type),
    })
}

fn exec_remove(selector: &EntitySelector) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let tile_str = format!("({tx},{ty})");
    let entity_str = format!("{label}#{id}");

    unsafe {
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true);
        REMOVE_SELECTED_ENTITY.hooked()(mapview as *const u32, 0);
    }

    let removed = !entity_exists(id);
    let result = if removed { "ok" } else { "refused" };
    Ok(ExecOutcome {
        result: result.to_string(),
        tile: tile_str.clone(),
        entity_tile: tile_str,
        entity: entity_str,
    })
}

fn exec_move(selector: &EntitySelector, target: &PlaceTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let entity_str = format!("{label}#{id}");
    let orig_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let orig_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let orig_tile_str = format!("({orig_tx},{orig_ty})");

    let Some((candidates, search_mode)) = resolve_target_candidates(target) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: orig_tile_str,
            entity: entity_str,
        });
    };

    unsafe {
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true);
        PICK_UP_SELECTED_ENTITY.hooked()(mapview as *const u32);
    }

    if get_from_memory::<u8>(mapview + MAPVIEW_IS_MOVING) == 0 {
        unsafe { SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true) };
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: orig_tile_str,
            entity: entity_str,
        });
    }

    let chosen = if search_mode {
        let mut found = None;
        for &(tx, ty) in &candidates {
            if tx == orig_tx && ty == orig_ty {
                continue;
            }
            let Ok(((sx, sy), _)) = tile_to_screen(mapview, tx, ty) else {
                continue;
            };
            unsafe {
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
            }
            if temp_entity_valid(mapview) {
                found = Some((tx, ty, sx, sy));
                break;
            }
        }
        found
    } else {
        let (tx, ty) = candidates[0];
        tile_to_screen(mapview, tx, ty).ok().map(|((sx, sy), _)| {
            unsafe {
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
            }
            (tx, ty, sx, sy)
        })
    };

    let Some((tx, ty, sx, sy)) = chosen else {
        unsafe {
            HANDLE_RIGHT_BUTTON_UP.hooked()(mapview as *const u32, 0, 0, 0);
            SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
        }
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: orig_tile_str,
            entity: entity_str,
        });
    };

    unsafe {
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
    }

    let tile_str = format!("({tx},{ty})");
    if get_from_memory::<u8>(mapview + MAPVIEW_IS_MOVING) == 0 {
        unsafe {
            CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
            SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
        }
        let new_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
        let new_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
        Ok(ExecOutcome {
            result: "ok".to_string(),
            tile: tile_str,
            entity_tile: format!("({new_tx},{new_ty})"),
            entity: entity_str,
        })
    } else {
        unsafe {
            HANDLE_RIGHT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
            SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
        }
        let cur_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
        let cur_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
        Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: format!("({cur_tx},{cur_ty})"),
            entity: entity_str,
        })
    }
}

fn exec_cancel_move(selector: &EntitySelector, preview_tile: Option<(i32, i32)>) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let entity_str = format!("{label}#{id}");
    let orig_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let orig_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let orig_tile_str = format!("({orig_tx},{orig_ty})");

    unsafe {
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true);
        PICK_UP_SELECTED_ENTITY.hooked()(mapview as *const u32);
    }

    if get_from_memory::<u8>(mapview + MAPVIEW_IS_MOVING) == 0 {
        unsafe { SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true) };
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: orig_tile_str.clone(),
            entity_tile: orig_tile_str,
            entity: entity_str,
        });
    }

    let preview = preview_tile.unwrap_or((orig_tx + 1, orig_ty));
    let (sx, sy) = tile_to_screen(mapview, preview.0, preview.1)
        .or_else(|_| tile_to_screen(mapview, orig_tx, orig_ty))
        .map(|(screen, _)| screen)
        .unwrap_or((0, 0));

    unsafe {
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx, sy);
        HANDLE_RIGHT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
    }

    let cur_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let cur_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let cancelled = get_from_memory::<u8>(mapview + MAPVIEW_IS_MOVING) == 0 && entity_exists(id);
    Ok(ExecOutcome {
        result: if cancelled { "ok" } else { "refused" }.to_string(),
        tile: orig_tile_str,
        entity_tile: format!("({cur_tx},{cur_ty})"),
        entity: entity_str,
    })
}

/// Resolve the real (non-zoo-wide) `ZTHabitat*` covering tile `(tx, ty)`, matching
/// `ZTAssignHabitatMode::checkMouseOverEntity` (`0x00471d52`).
fn habitat_at_tile(tx: i32, ty: i32) -> Option<u32> {
    let world = globals().ztworldmgr();
    let map_x = world.map_x_size as i32;
    let map_y = world.map_y_size as i32;
    if tx < 0 || ty < 0 || tx >= map_x || ty >= map_y {
        return None;
    }
    let tile_addr = world.tile_array + ((map_x * ty + tx) as u32) * 0x8c;
    let grid_x: i32 = get_from_memory(tile_addr + 0x34);
    let grid_y: i32 = get_from_memory(tile_addr + 0x38);
    if grid_x < 0 || grid_y < 0 {
        return None;
    }
    let hab_mgr = globals().zthabitatmgr_ptr() as u32;
    let grid_rows: u32 = get_from_memory(hab_mgr + 0x28);
    if grid_rows == 0 {
        return None;
    }
    let row_ptr: u32 = get_from_memory(grid_rows + (grid_x as u32) * 0x0c);
    if row_ptr == 0 {
        return None;
    }
    let hab: u32 = get_from_memory(row_ptr + (grid_y as u32) * 0x28);
    if hab == 0 || get_from_memory::<u8>(hab + 0x2c) != 0 {
        return None;
    }
    Some(hab)
}

fn assigned_habitats(staff: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut idx = 0i32;
    loop {
        let hab = unsafe { GET_ASSIGNED_HABITAT.hooked()(staff as *const u32, idx) } as u32;
        if hab == 0 {
            break;
        }
        out.push(hab);
        idx += 1;
    }
    out
}

fn is_staff_entity(mapview: u32, entity: u32) -> bool {
    let mode: u32 = get_from_memory(mapview + MAPVIEW_ASSIGN_HABITAT_MODE);
    if mode == 0 {
        return false;
    }
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true);
        ztassignhabitatmode::ACTIVATE.hooked()(mode as *const u32);
    }
    let active = get_from_memory::<u8>(mode + 0x04) != 0;
    if active {
        unsafe { ztassignhabitatmode::EXIT_OVERRIDE.hooked()(mode as *const u32) };
    }
    unsafe { SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true) };
    active
}

fn exec_assign_habitat(selector: &EntitySelector, target: &PlaceTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let entity_str = format!("{label}#{id}");
    let staff_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let staff_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let staff_tile_str = format!("({staff_tx},{staff_ty})");

    let Some((candidates, search_mode)) = resolve_target_candidates(target) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: staff_tile_str,
            entity: entity_str,
        });
    };

    let mode: u32 = get_from_memory(mapview + MAPVIEW_ASSIGN_HABITAT_MODE);
    if mode == 0 {
        return Err("ZTMapView+0x3fc (ZTAssignHabitatMode*) is null".to_string());
    }

    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, entity as *const u32, true);
        ztassignhabitatmode::ACTIVATE.hooked()(mode as *const u32);
    }

    if get_from_memory::<u8>(mode + 0x04) == 0 {
        unsafe { SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true) };
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: staff_tile_str,
            entity: entity_str,
        });
    }

    let chosen = if search_mode {
        candidates
            .iter()
            .copied()
            .find(|&(tx, ty)| habitat_at_tile(tx, ty).is_some())
            .and_then(|(tx, ty)| tile_to_screen(mapview, tx, ty).ok().map(|((sx, sy), _)| (tx, ty, sx, sy)))
    } else {
        let (tx, ty) = candidates[0];
        tile_to_screen(mapview, tx, ty).ok().map(|((sx, sy), _)| (tx, ty, sx, sy))
    };

    let Some((tx, ty, sx, sy)) = chosen else {
        unsafe {
            ztassignhabitatmode::EXIT_OVERRIDE.hooked()(mode as *const u32);
            SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
        }
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: staff_tile_str,
            entity: entity_str,
        });
    };

    let count_before = assigned_habitats(entity).len();
    with_pinned_client_cursor(sx, sy, || unsafe {
        ztassignhabitatmode::CHECK_MOUSE_OVER_ENTITY.hooked()(mode as *const u32, std::ptr::null());
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
    });
    unsafe {
        ztassignhabitatmode::EXIT_OVERRIDE.hooked()(mode as *const u32);
        SET_SELECTED_ENTITY_0.hooked()(mapview as *const u32, std::ptr::null(), true);
    }

    let count_after = assigned_habitats(entity).len();
    Ok(ExecOutcome {
        result: if count_after > count_before { "ok" } else { "refused" }.to_string(),
        tile: format!("({tx},{ty})"),
        entity_tile: staff_tile_str,
        entity: entity_str,
    })
}

fn exec_unassign_habitat(selector: &EntitySelector, target: &UnassignTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let entity_str = format!("{label}#{id}");
    let staff_tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let staff_ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let staff_tile_str = format!("({staff_tx},{staff_ty})");

    if !is_staff_entity(mapview, entity) {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: staff_tile_str,
            entity: entity_str,
        });
    }

    match target {
        UnassignTarget::All => {
            let count_before = assigned_habitats(entity).len();
            if count_before == 0 {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: "-".to_string(),
                    entity_tile: staff_tile_str,
                    entity: entity_str,
                });
            }
            unsafe { CLEAR_ASSIGNED_HABITATS.hooked()(entity as *const u32) };
            let count_after = assigned_habitats(entity).len();
            Ok(ExecOutcome {
                result: if count_after < count_before { "ok" } else { "refused" }.to_string(),
                tile: "-".to_string(),
                entity_tile: staff_tile_str,
                entity: entity_str,
            })
        }
        UnassignTarget::Habitat(place_target) => {
            let Some((candidates, search_mode)) = resolve_target_candidates(place_target) else {
                return Ok(ExecOutcome {
                    result: "unresolved".to_string(),
                    tile: "-".to_string(),
                    entity_tile: staff_tile_str,
                    entity: entity_str,
                });
            };
            let chosen = if search_mode {
                candidates
                    .iter()
                    .copied()
                    .find_map(|(tx, ty)| habitat_at_tile(tx, ty).map(|hab| (tx, ty, hab)))
            } else {
                let (tx, ty) = candidates[0];
                habitat_at_tile(tx, ty).map(|hab| (tx, ty, hab))
            };
            let Some((tx, ty, hab)) = chosen else {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: "-".to_string(),
                    entity_tile: staff_tile_str,
                    entity: entity_str,
                });
            };
            let list = assigned_habitats(entity);
            let Some(idx) = list.iter().position(|&h| h == hab) else {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: format!("({tx},{ty})"),
                    entity_tile: staff_tile_str,
                    entity: entity_str,
                });
            };
            unsafe { REMOVE_ASSIGNED_HABITAT_AT.hooked()(entity as *const u32, idx as i32) };
            let still_assigned = assigned_habitats(entity).contains(&hab);
            Ok(ExecOutcome {
                result: if !still_assigned { "ok" } else { "refused" }.to_string(),
                tile: format!("({tx},{ty})"),
                entity_tile: staff_tile_str,
                entity: entity_str,
            })
        }
    }
}

fn exec_bulldoze(target: &BulldozeTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    match target {
        BulldozeTarget::Entity(selector) => {
            let Some((id, entity)) = resolve_entity(selector) else {
                return Ok(ExecOutcome {
                    result: "unresolved".to_string(),
                    tile: "-".to_string(),
                    entity_tile: "-".to_string(),
                    entity: "-".to_string(),
                });
            };
            let etype: u32 = get_from_memory(entity + 0x128);
            let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
            let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
            let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
            let tile_str = format!("({tx},{ty})");
            let entity_str = format!("{label}#{id}");
            let Ok(((sx, sy), _)) = tile_to_screen(mapview, tx, ty) else {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: tile_str.clone(),
                    entity_tile: tile_str,
                    entity: entity_str,
                });
            };

            let count_before = world_entity_count();
            let prev_hovered_ui: u32 = get_from_memory(BFUIMGR_HOVERED_ELEMENT);
            unsafe {
                SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
                SET_BULLDOZER.hooked()(mapview as *const u32, 1);
            }
            save_to_memory(BFUIMGR_HOVERED_ELEMENT, mapview);
            save_to_memory(mapview + MAPVIEW_HOVERED_ENTITY, entity);
            save_to_memory(mapview + MAPVIEW_PREV_HOVERED_ENTITY, 0u32);
            with_pinned_client_cursor(sx, sy, || unsafe {
                CHECK_MOUSE_OVER_ENTITY.hooked()(mapview as *const u32);
                HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
                HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
            });
            save_to_memory(BFUIMGR_HOVERED_ELEMENT, prev_hovered_ui);
            save_to_memory(mapview + MAPVIEW_HOVERED_ENTITY, 0u32);
            save_to_memory(mapview + MAPVIEW_PREV_HOVERED_ENTITY, 0u32);
            unsafe { SET_BULLDOZER.hooked()(mapview as *const u32, 0) };

            let removed = !entity_exists(id) || world_entity_count() < count_before;
            Ok(ExecOutcome {
                result: if removed { "ok" } else { "refused" }.to_string(),
                tile: tile_str.clone(),
                entity_tile: tile_str,
                entity: entity_str,
            })
        }
        BulldozeTarget::Rect { x1, y1, x2, y2 } => {
            let tile_str = format!("({x1},{y1})->({x2},{y2})");
            let (Ok(((sx1, sy1), _)), Ok(((sx2, sy2), _))) =
                (tile_to_screen(mapview, *x1, *y1), tile_to_screen(mapview, *x2, *y2))
            else {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: tile_str,
                    entity_tile: "-".to_string(),
                    entity: "rect".to_string(),
                });
            };
            let count_before = world_entity_count();
            unsafe {
                SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
                SET_BULLDOZER.hooked()(mapview as *const u32, 1);
                HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx1, sy1);
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx2, sy2);
                HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx2, sy2);
                SET_BULLDOZER.hooked()(mapview as *const u32, 0);
            }
            let removed = world_entity_count() < count_before;
            Ok(ExecOutcome {
                result: if removed { "ok" } else { "refused" }.to_string(),
                tile: tile_str,
                entity_tile: "-".to_string(),
                entity: "rect".to_string(),
            })
        }
    }
}

fn exec_drag(
    type_spec: &str,
    from: (i32, i32),
    from_edge: Option<EdgeDir>,
    to: (i32, i32),
    to_edge: Option<EdgeDir>,
) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some(entity_type) = find_entity_type(type_spec) else {
        return Err(format!("unknown entity type '{type_spec}'"));
    };
    let label = type_label(entity_type);
    let tile_str = format!("({},{})->({},{})", from.0, from.1, to.0, to.1);

    let (sub_x1, sub_y1) = from_edge.map(EdgeDir::sub_tile_pos).unwrap_or((32, 32));
    let (sub_x2, sub_y2) = to_edge.or(from_edge).map(EdgeDir::sub_tile_pos).unwrap_or((32, 32));
    let (Ok(((sx1, sy1), w1)), Ok(((sx2, sy2), _))) = (
        tile_sub_to_screen(mapview, from.0, from.1, sub_x1, sub_y1),
        tile_sub_to_screen(mapview, to.0, to.1, sub_x2, sub_y2),
    ) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: label,
        });
    };

    let entity = create_entity_from_type(entity_type);
    if entity == 0 {
        return Err(format!("BFEntityType::create returned null for '{label}'"));
    }

    let snapshot_before = live_entity_type_snapshot();
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, entity as *const u32, &w1, false, true, true);
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx1, sy1);
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx1, sy1);
        // Prime `ZTMapView::doSnake`'s static last-tile cache (`DAT_0063b838..0063b854`) at the
        // drag start so repeating a drag to the same end tile (e.g. after `undo`) does not early-out.
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx1, sy1);
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx2, sy2);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx2, sy2);
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
        CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
    }

    let snapshot_after = live_entity_type_snapshot();
    let changed = snapshot_after != snapshot_before;
    Ok(ExecOutcome {
        result: if changed { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("({},{})", to.0, to.1),
        entity: label,
    })
}

fn exec_move_gate(selector: &EntitySelector) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let old_etype: u32 = get_from_memory(entity + 0x128);
    let label = if old_etype != 0 { type_label(old_etype) } else { "unknown".to_string() };
    let old_is_gate = old_etype != 0 && object_bytes(old_etype + 0xa4).starts_with(b"g");
    let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let rot: u32 = get_from_memory(entity + 0x12c);
    let tile_str = format!("({tx},{ty})");
    let entity_str = format!("{label}#{id}");

    let Ok(((sx, sy), _)) = tile_to_screen(mapview, tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str.clone(),
            entity_tile: tile_str,
            entity: entity_str,
        });
    };

    let prev_hovered_ui: u32 = get_from_memory(BFUIMGR_HOVERED_ELEMENT);
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
        SET_PLACE_GATE_MODE.hooked()(mapview as *const u32, true);
    }
    save_to_memory(BFUIMGR_HOVERED_ELEMENT, mapview);
    save_to_memory(mapview + MAPVIEW_HOVERED_ENTITY, entity);
    save_to_memory(mapview + MAPVIEW_PREV_HOVERED_ENTITY, 0u32);
    with_pinned_client_cursor(sx, sy, || unsafe {
        CHECK_MOUSE_OVER_ENTITY.hooked()(mapview as *const u32);
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
    });
    save_to_memory(BFUIMGR_HOVERED_ELEMENT, prev_hovered_ui);
    save_to_memory(mapview + MAPVIEW_HOVERED_ENTITY, 0u32);
    save_to_memory(mapview + MAPVIEW_PREV_HOVERED_ENTITY, 0u32);
    unsafe { SET_PLACE_GATE_MODE.hooked()(mapview as *const u32, false) };

    let cur_fence = tile_edge_fence(tx, ty, rot).unwrap_or(0);
    let moved = if cur_fence != 0 {
        let cur_etype: u32 = get_from_memory(cur_fence + 0x128);
        let cur_is_gate = cur_etype != 0 && object_bytes(cur_etype + 0xa4).starts_with(b"g");
        cur_is_gate && (!old_is_gate || cur_fence != entity || cur_etype != old_etype)
    } else {
        false
    };
    Ok(ExecOutcome {
        result: if moved { "ok" } else { "refused" }.to_string(),
        tile: tile_str.clone(),
        entity_tile: tile_str,
        entity: entity_str,
    })
}

/// `ZTBuildingType::hideCostChange` (`+0x197`, checked by `showCBuildingInfo`) and
/// `isChargedBuilding` (`+0x23d`, checked by `ZTMapView::setSelectedEntity` to open `cbuildinginfo` vs `ncbuildinginfo`).
const BUILDING_TYPE_HIDE_COST_CHANGE: u32 = 0x197;
const BUILDING_TYPE_IS_CHARGED: u32 = 0x23d;

fn is_ztbuilding_type(etype: u32) -> bool {
    if etype == 0 {
        return false;
    }
    let cast_token = unsafe { ztbuildingtype::GET_CLASS.hooked()(std::ptr::null()) } as *const i8;
    let vtable: u32 = get_from_memory(etype);
    let is_cast_class_addr: u32 = get_from_memory(vtable + 0x1c);
    let is_cast_class: unsafe extern "thiscall" fn(*const u32, *const i8) -> u32 =
        unsafe { std::mem::transmute(is_cast_class_addr) };
    crate::util::low_byte_bool(unsafe { is_cast_class(etype as *const u32, cast_token) })
}

fn exec_set_price(selector: &EntitySelector, price: f32) -> Result<ExecOutcome, String> {
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let tile_str = format!("({tx},{ty})");
    let entity_str = format!("{label}#{id}");

    if !is_ztbuilding_type(etype)
        || get_from_memory::<u8>(etype + BUILDING_TYPE_IS_CHARGED) == 0
        || get_from_memory::<u8>(etype + BUILDING_TYPE_HIDE_COST_CHANGE) != 0
    {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str.clone(),
            entity_tile: tile_str,
            entity: entity_str,
        });
    }

    unsafe { SET_COST.hooked()(entity as *const u32, price) };
    Ok(ExecOutcome {
        result: "ok".to_string(),
        tile: tile_str.clone(),
        entity_tile: tile_str,
        entity: entity_str,
    })
}

// ---------------------------------------------------------------------------
// Stage 6: Terrain painting and elevation terraforming (`ZTTerraformMode`)
// ---------------------------------------------------------------------------

const MAPVIEW_TERRAFORM_MODE: u32 = 0x3f8;
const TF_ACTIVE: u32 = 0x4;
const TF_STEPWISE: u32 = 0x9;
const TF_FLATTEN: u32 = 0xa;
const TF_BRUSH_SIZE: u32 = 0x10;
const TF_IS_PAINT: u32 = 0x14;
const TF_TERRAIN_TYPE: u32 = 0x18;
const BFTERRAINTYPEINFO_STRIDE: u32 = 0x30;

/// Resolves a terrain name or numeric `type_id` against `GLOBAL_ZTAdvTerrainMgr`'s `BFTerrainTypeInfo` array.
/// Returns `(array_index, label)` where `array_index` is what `ZTTerraformMode::mbr_0x18` expects.
fn resolve_terrain_type(spec: &str) -> Result<(u32, String), String> {
    let mgr = globals().ztadvterrainmgr_ptr() as u32;
    let start: u32 = get_from_memory(mgr + 0x10);
    let end: u32 = get_from_memory(mgr + 0x14);
    if start == 0 || end < start {
        return Err("ZTAdvTerrainMgr terrain type array is empty".to_string());
    }
    let count = (end - start) / BFTERRAINTYPEINFO_STRIDE;

    struct Entry {
        idx: u32,
        type_id: u32,
        water: u32,
        icon: String,
    }
    let mut entries = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let addr = start + idx * BFTERRAINTYPEINFO_STRIDE;
        let type_id: u32 = get_from_memory(addr + 0x4);
        let water: u32 = get_from_memory(addr + 0x10);
        let icon = String::from_utf8_lossy(&object_bytes(addr + 0x24)).into_owned();
        entries.push(Entry { idx, type_id, water, icon });
    }

    if let Ok(num) = spec.parse::<u32>() {
        if let Some(e) = entries.iter().find(|e| e.type_id == num) {
            return Ok((e.idx, format!("terrain:{num}")));
        }
        return Err(format!("unknown terrain type_id '{num}' (count={count})"));
    }

    let lower = spec.to_ascii_lowercase();
    let paintable = |e: &&Entry| !matches!(e.type_id, 0xc | 0x10 | 0x11);

    if matches!(lower.as_str(), "water" | "fresh_water" | "freshwater") {
        if let Some(e) = entries
            .iter()
            .filter(paintable)
            .find(|e| e.water > 0 && (e.icon.to_ascii_lowercase().contains("fwater") || e.icon.to_ascii_lowercase().contains("fresh")))
            .or_else(|| entries.iter().filter(paintable).find(|e| e.water > 0))
        {
            return Ok((e.idx, format!("water({})", e.type_id)));
        }
    }
    if matches!(lower.as_str(), "salt_water" | "saltwater") {
        if let Some(e) = entries
            .iter()
            .filter(paintable)
            .find(|e| e.water > 0 && (e.icon.to_ascii_lowercase().contains("swater") || e.icon.to_ascii_lowercase().contains("salt")))
            .or_else(|| entries.iter().filter(paintable).filter(|e| e.water > 0).nth(1))
        {
            return Ok((e.idx, format!("salt_water({})", e.type_id)));
        }
    }

    // Exact path-segment match on icon_string first, then substring match.
    if let Some(e) = entries.iter().filter(paintable).find(|e| {
        e.icon
            .to_ascii_lowercase()
            .split(['/', '\\', '_', '-'])
            .any(|seg| seg == lower)
    }) {
        return Ok((e.idx, format!("{spec}({})", e.type_id)));
    }
    if let Some(e) = entries
        .iter()
        .filter(paintable)
        .find(|e| e.icon.to_ascii_lowercase().contains(&lower))
    {
        return Ok((e.idx, format!("{spec}({})", e.type_id)));
    }

    let avail: Vec<String> = entries
        .iter()
        .map(|e| format!("{}(w={},icon={})", e.type_id, e.water, e.icon))
        .collect();
    Err(format!("unknown terrain type '{spec}' (available: {})", avail.join(", ")))
}

/// Captures per-tile terrain type, water flags, corner shape, cliff sides, and elevation across the map.
fn snapshot_map_terrain() -> Vec<(u8, u8, u8, u8, i32)> {
    let map = globals().ztworldmgr_ptr() as u32 + 0x8;
    let w: i32 = get_from_memory(map + 0x2c);
    let h: i32 = get_from_memory(map + 0x30);
    let tiles: u32 = get_from_memory(map + 0x38);
    if w <= 0 || h <= 0 || tiles == 0 {
        return Vec::new();
    }
    let total = (w * h) as usize;
    let mut out = Vec::with_capacity(total);
    for i in 0..total {
        let tile = tiles + (i as u32) * 0x8c;
        let ttype: u8 = get_from_memory(tile + 0x80);
        let shape: u8 = get_from_memory(tile + 0x81);
        let sides: u8 = get_from_memory(tile + 0x82);
        let flags: u8 = get_from_memory(tile + 0x83);
        let elev: i32 = get_from_memory(tile + 0x3c);
        out.push((ttype, shape, sides, flags, elev));
    }
    out
}

fn resolve_terrain_target(target: &TerrainTarget) -> Option<((i32, i32), Option<(i32, i32)>, String)> {
    match target {
        TerrainTarget::At(tx, ty) => Some(((*tx, *ty), None, format!("({tx},{ty})"))),
        TerrainTarget::AtEntity(sel) => {
            let (_, ent) = resolve_entity(sel)?;
            let tx = get_from_memory::<i32>(ent + 0x114) >> 6;
            let ty = get_from_memory::<i32>(ent + 0x118) >> 6;
            Some(((tx, ty), None, format!("({tx},{ty})")))
        }
        TerrainTarget::Stroke { from, to } => {
            Some((*from, Some(*to), format!("({},{})->({},{})", from.0, from.1, to.0, to.1)))
        }
    }
}

fn center_mapview_on(mapview: u32, tx: i32, ty: i32) {
    let map = globals().ztworldmgr_ptr() as u32 + 0x8;
    let w: i32 = get_from_memory(map + 0x2c);
    let h: i32 = get_from_memory(map + 0x30);
    let cx = tx.clamp(0, (w - 1).max(0));
    let cy = ty.clamp(0, (h - 1).max(0));
    unsafe { SET_VIEW_CENTER.hooked()(mapview as *const u32, cx, cy as u32) };
}

const GLOBAL_BFUIMGR_ADDR: u32 = 0x00638de0;

fn mapview_hit_at(mapview: u32, sx: i32, sy: i32) -> bool {
    let elem = unsafe { GET_ELEMENT_1.hooked()(GLOBAL_BFUIMGR_ADDR as *const u32, sx as u32, sy as u32) } as u32;
    elem == mapview
}

fn finish_terraform_mode(mapview: u32, tf_mode: u32, cancel: bool) {
    unsafe {
        if cancel {
            CANCEL_TERRAFORM.hooked()(mapview as *const u32, true);
        } else {
            COMMIT_IF_POSSIBLE.hooked()(1);
        }
        if get_from_memory::<u8>(tf_mode + TF_ACTIVE) != 0 {
            ztterraformmode::EXIT_OVERRIDE.hooked()(tf_mode as *const u32);
        }
    }
}

fn exec_paint(
    terrain: &str,
    brush: u32,
    target: &TerrainTarget,
    cancel: bool,
) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let (terrain_idx, terrain_label) = resolve_terrain_type(terrain)?;
    let Some(((x1, y1), to, tile_str)) = resolve_terrain_target(target) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: terrain_label,
        });
    };

    let (cx, cy) = match to {
        Some((x2, y2)) => ((x1 + x2) / 2, (y1 + y2) / 2),
        None => (x1, y1),
    };
    center_mapview_on(mapview, cx, cy);

    let Ok(((sx1, sy1), _)) = tile_to_screen(mapview, x1, y1) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: terrain_label,
        });
    };
    let end_screen = match to {
        Some((x2, y2)) => match tile_to_screen(mapview, x2, y2) {
            Ok((s, _)) => Some(s),
            Err(_) => {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: tile_str,
                    entity_tile: "-".to_string(),
                    entity: terrain_label,
                });
            }
        },
        None => None,
    };

    let tf_mode: u32 = get_from_memory(mapview + MAPVIEW_TERRAFORM_MODE);
    if tf_mode == 0 {
        return Err("ZTMapView+0x3f8 (ZTTerraformMode) is null".to_string());
    }

    let before = snapshot_map_terrain();
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
    }
    save_to_memory(tf_mode + TF_IS_PAINT, 1u32);
    save_to_memory(tf_mode + TF_TERRAIN_TYPE, terrain_idx);
    unsafe {
        ztterraformmode::ACTIVATE.hooked()(tf_mode as *const u32);
        SET_MAP_SELECTION_SIZE.hooked()(mapview as *const u32, brush);
    }
    save_to_memory(tf_mode + TF_BRUSH_SIZE, brush);

    unsafe {
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx1, sy1);
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx1, sy1);
        if let Some((sx2, sy2)) = end_screen {
            let direct_hit = mapview_hit_at(mapview, sx2, sy2);
            HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx2, sy2);
            if !direct_hit {
                if let Some((x2, y2)) = to {
                    let segs = (x2 - x1).abs().max((y2 - y1).abs()).max(1);
                    for step in 1..=segs {
                        let tx = x1 + (x2 - x1) * step / segs;
                        let ty = y1 + (y2 - y1) * step / segs;
                        if let Ok((s, _)) = tile_to_screen(mapview, tx, ty) {
                            ztterraformmode::DO_TERRAIN_PAINT.hooked()(tf_mode as *const u32, s.0, s.1, false);
                        }
                    }
                }
            }
            HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx2, sy2);
        } else {
            HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx1, sy1);
        }
    }

    let preview_changed = snapshot_map_terrain() != before;
    finish_terraform_mode(mapview, tf_mode, cancel);
    let after = snapshot_map_terrain();
    let ok = if cancel { preview_changed && after == before } else { after != before };

    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("brush={brush}"),
        entity: terrain_label,
    })
}

fn exec_terraform(
    op: TerraformOp,
    style: TerraformStyle,
    brush: u32,
    steps: u32,
    target: &TerrainTarget,
    cancel: bool,
) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let op_label = format!(
        "{}/{}",
        match op {
            TerraformOp::Raise => "raise",
            TerraformOp::Lower => "lower",
            TerraformOp::Flatten => "flatten",
        },
        match style {
            TerraformStyle::Smooth => "smooth",
            TerraformStyle::Cliff => "cliff",
        }
    );

    let Some(((x1, y1), to, tile_str)) = resolve_terrain_target(target) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };

    let (cx, cy) = match to {
        Some((x2, y2)) => ((x1 + x2) / 2, (y1 + y2) / 2),
        None => (x1, y1),
    };
    center_mapview_on(mapview, cx, cy);

    let Ok(((sx1, sy1), _)) = tile_to_screen(mapview, x1, y1) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };

    let tf_mode: u32 = get_from_memory(mapview + MAPVIEW_TERRAFORM_MODE);
    if tf_mode == 0 {
        return Err("ZTMapView+0x3f8 (ZTTerraformMode) is null".to_string());
    }

    let before = snapshot_map_terrain();
    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
    }
    save_to_memory(tf_mode + TF_IS_PAINT, 0u32);
    save_to_memory(tf_mode + TF_STEPWISE, match style { TerraformStyle::Smooth => 1u8, TerraformStyle::Cliff => 0u8 });
    save_to_memory(tf_mode + TF_FLATTEN, u8::from(op == TerraformOp::Flatten));
    unsafe {
        ztterraformmode::ACTIVATE.hooked()(tf_mode as *const u32);
        SET_MAP_SELECTION_SIZE.hooked()(mapview as *const u32, brush);
    }
    save_to_memory(tf_mode + TF_BRUSH_SIZE, brush);

    let map = globals().ztworldmgr_ptr() as u32 + 0x8;
    let zoom: i32 = get_from_memory(map + 0xc);
    let step_px = match zoom {
        -2 => 8,
        2 => 32,
        _ => 16,
    };

    unsafe {
        HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 0, sx1, sy1);
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx1, sy1);
        match op {
            TerraformOp::Raise | TerraformOp::Lower => {
                let dy = (steps as i32) * step_px * if op == TerraformOp::Raise { -1 } else { 1 };
                let direct_hit = mapview_hit_at(mapview, sx1, sy1 + dy);
                HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx1, sy1 + dy);
                if !direct_hit {
                    ztterraformmode::DO_TERRAFORM.hooked()(tf_mode as *const u32, sx1, sy1 + dy);
                }
                HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx1, sy1 + dy);
            }
            TerraformOp::Flatten => {
                let mut last_s = (sx1, sy1);
                if let Some((x2, y2)) = to {
                    let segs = (x2 - x1).abs().max((y2 - y1).abs()).max(1);
                    for step in 1..=segs {
                        let tx = x1 + (x2 - x1) * step / segs;
                        let ty = y1 + (y2 - y1) * step / segs;
                        if let Ok((s, _)) = tile_to_screen(mapview, tx, ty) {
                            let direct_hit = mapview_hit_at(mapview, s.0, s.1);
                            HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, s.0, s.1);
                            if !direct_hit {
                                ztterraformmode::DO_TERRAFORM.hooked()(tf_mode as *const u32, s.0, s.1);
                            }
                            last_s = s;
                        }
                    }
                }
                HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, last_s.0, last_s.1);
            }
        }
    }

    let preview_changed = snapshot_map_terrain() != before;
    finish_terraform_mode(mapview, tf_mode, cancel);
    let after = snapshot_map_terrain();
    let ok = if cancel { preview_changed && after == before } else { after != before };

    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("brush={brush}"),
        entity: op_label,
    })
}

// ---------------------------------------------------------------------------
// Stage 7: Tanks (`ZTUI::tankmodify` and `ZTTankHeightMode`)
// ---------------------------------------------------------------------------

const MAPVIEW_TANK_HEIGHT_MODE: u32 = 0x400;
const TANK_HEIGHT_OFFSET: u32 = 0x184;
const TANK_WATER_LEVEL_OFFSET: u32 = 0x188;
const TANK_IS_FILLED_OFFSET: u32 = 0x198;
const TANKWALL_HEIGHT_OFFSET: u32 = 0x454;

/// `ZTUI::tankmodify::drainTank` (`0x00611487`, renamed in Ghidra from `FUN_00611487`).
/// Replace with `ztui_tankmodify::DRAIN_TANK.hooked()` once `generated.rs` is regenerated.
const ZTUI_TANKMODIFY_DRAIN_TANK_ADDR: u32 = 0x0061_1487;

fn is_tank_exhibit(hab: u32) -> bool {
    if hab == 0 {
        return false;
    }
    let vtable: u32 = get_from_memory(hab);
    let fn_addr: u32 = get_from_memory(vtable + 0x20);
    let is_tank: unsafe extern "thiscall" fn(*const u32) -> u32 = unsafe { std::mem::transmute(fn_addr) };
    crate::util::low_byte_bool(unsafe { is_tank(hab as *const u32) })
}

fn tank_at_tile(tx: i32, ty: i32) -> Option<u32> {
    let hab = habitat_at_tile(tx, ty)?;
    is_tank_exhibit(hab).then_some(hab)
}

fn tank_base_elev(tank: u32) -> i32 {
    let list_head: u32 = get_from_memory(tank + 0x40);
    if list_head == 0 {
        return 0;
    }
    let first_node: u32 = get_from_memory(list_head);
    if first_node == 0 || first_node == list_head {
        return 0;
    }
    let tile: u32 = get_from_memory(first_node + 8);
    if tile == 0 { 0 } else { get_from_memory::<i32>(tile + 0x3c) }
}

fn exec_tank_fill(salinity: TankSalinity, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let sal_label = match salinity {
        TankSalinity::Fresh => "fresh",
        TankSalinity::Salt => "salt",
    };
    let Some(tank) = tank_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: format!("tank/{sal_label}"),
        });
    };

    unsafe { ztui_tankmodify::SET_TANK.hooked()(tank) };
    let already_filled = get_from_memory::<u8>(tank + TANK_IS_FILLED_OFFSET) != 0;
    let water_level: i32 = get_from_memory(tank + TANK_WATER_LEVEL_OFFSET);
    if already_filled || water_level >= 1 {
        unsafe { ztui_tankmodify::SET_TANK.hooked()(0) };
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: format!("wl={water_level}"),
            entity: format!("tank/{sal_label}"),
        });
    }

    let sal_code = match salinity {
        TankSalinity::Fresh => 0,
        TankSalinity::Salt => 1,
    };
    unsafe {
        ztui_tankmodify::FILL_TANK.hooked()(sal_code);
        ztui_tankmodify::SET_TANK.hooked()(0);
    }
    let now_filled = get_from_memory::<u8>(tank + TANK_IS_FILLED_OFFSET) != 0;
    let new_wl: i32 = get_from_memory(tank + TANK_WATER_LEVEL_OFFSET);
    Ok(ExecOutcome {
        result: if now_filled { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("wl={new_wl}"),
        entity: format!("tank/{sal_label}"),
    })
}

fn exec_tank_drain(tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let Some(tank) = tank_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: "tank/drain".to_string(),
        });
    };

    unsafe { ztui_tankmodify::SET_TANK.hooked()(tank) };
    if get_from_memory::<u8>(tank + TANK_IS_FILLED_OFFSET) == 0 {
        unsafe { ztui_tankmodify::SET_TANK.hooked()(0) };
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "drained".to_string(),
            entity: "tank/drain".to_string(),
        });
    }

    let drain_tank: unsafe extern "stdcall" fn() = unsafe { std::mem::transmute(ZTUI_TANKMODIFY_DRAIN_TANK_ADDR) };
    unsafe {
        drain_tank();
        ztui_tankmodify::SET_TANK.hooked()(0);
    }
    let now_drained = get_from_memory::<u8>(tank + TANK_IS_FILLED_OFFSET) == 0;
    Ok(ExecOutcome {
        result: if now_drained { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: if now_drained { "drained" } else { "blocked" }.to_string(),
        entity: "tank/drain".to_string(),
    })
}

fn exec_tank_height(delta: i32, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let Some(tank) = tank_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: format!("tank/h{delta:+}"),
        });
    };

    unsafe { ztui_tankmodify::SET_TANK.hooked()(tank) };
    let before_h: i32 = get_from_memory(tank + TANK_HEIGHT_OFFSET);
    unsafe {
        ztui_tankmodify::ADJUST_TANK_HEIGHT.hooked()(delta);
        ztui_tankmodify::SET_TANK.hooked()(0);
    }
    let after_h: i32 = get_from_memory(tank + TANK_HEIGHT_OFFSET);
    Ok(ExecOutcome {
        result: if after_h != before_h { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("h={before_h}->{after_h}"),
        entity: format!("tank/h{delta:+}"),
    })
}

fn exec_tank_base(delta: i32, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let Some(tank) = tank_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: format!("tank/base{delta:+}"),
        });
    };

    unsafe { ztui_tankmodify::SET_TANK.hooked()(tank) };
    let before_b = tank_base_elev(tank);
    unsafe {
        ztui_tankmodify::ADJUST_TANK_BASE.hooked()(delta);
        ztui_tankmodify::SET_TANK.hooked()(0);
    }
    let after_b = tank_base_elev(tank);
    Ok(ExecOutcome {
        result: if after_b != before_b { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("base={before_b}->{after_b}"),
        entity: format!("tank/base{delta:+}"),
    })
}

fn exec_tank_drag_height(selector: &EntitySelector, delta: i32) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let tile_str = format!("({tx},{ty})");
    let entity_str = format!("{label}#{id}");

    let Some(tank) = tank_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: entity_str,
        });
    };

    let height_mode: u32 = get_from_memory(mapview + MAPVIEW_TANK_HEIGHT_MODE);
    if height_mode == 0 {
        return Err("ZTMapView+0x400 (ZTTankHeightMode) is null".to_string());
    }

    center_mapview_on(mapview, tx, ty);
    let map_ptr: u32 = get_from_memory(mapview + 0x360);
    if map_ptr == 0 {
        return Err("ZTMapView+0x360 (BFMap*) is null".to_string());
    }

    let world_arr = [
        get_from_memory::<i32>(entity + 0x114),
        get_from_memory::<i32>(entity + 0x118),
        get_from_memory::<i32>(entity + 0x11c),
    ];
    let mut virt = [0i32; 3];
    unsafe { WORLD_TO_VIRTUAL.hooked()(map_ptr as *const u32, virt.as_mut_ptr(), world_arr.as_ptr()) };
    let mut elem = [0i32; 2];
    unsafe { GET_SCREEN_POS.hooked()(mapview as *const u32, elem.as_mut_ptr()) };
    let scroll_x: i32 = get_from_memory(map_ptr + 0x14);
    let scroll_y: i32 = get_from_memory(map_ptr + 0x18);
    let zoom: i32 = get_from_memory(map_ptr + 0xc);
    let step_px = if zoom >= 2 {
        zoom << 4
    } else if zoom < -1 {
        -16 / zoom
    } else {
        16
    };

    let wall_h: i32 = get_from_memory(entity + TANKWALL_HEIGHT_OFFSET);
    let sx = virt[0] - scroll_x + elem[0];
    let sy = virt[1] - scroll_y + elem[1] - wall_h * step_px;

    let before_h: i32 = get_from_memory(tank + TANK_HEIGHT_OFFSET);
    let saved_hover: u32 = get_from_memory(mapview + 0x424);
    let saved_hover2: u32 = get_from_memory(mapview + 0x428);

    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, std::ptr::null(), std::ptr::null(), false, true, true);
    }
    save_to_memory(mapview + 0x424, entity);
    save_to_memory(mapview + 0x428, 0u32);

    with_pinned_client_cursor(sx, sy, || unsafe {
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
    });

    let active = get_from_memory::<u8>(height_mode + 0x4) != 0;
    if active {
        let end_sy = sy - delta * step_px;
        unsafe {
            HANDLE_MOUSE_MOVE.hooked()(mapview as *const u32, 1, sx, end_sy);
            HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, end_sy);
        }
    } else {
        unsafe {
            HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
        }
    }

    save_to_memory(mapview + 0x424, saved_hover);
    save_to_memory(mapview + 0x428, saved_hover2);

    let after_h: i32 = get_from_memory(tank + TANK_HEIGHT_OFFSET);
    Ok(ExecOutcome {
        result: if active && after_h != before_h { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("h={before_h}->{after_h}"),
        entity: entity_str,
    })
}

// ---------------------------------------------------------------------------
// Stage 7a: Shows (`ZTUI::showpanel`, `ZTShowInfo`)
// ---------------------------------------------------------------------------

/// `DAT_00642c58`: 4-element `i32` show frequency table (`never=-1`, `infrequent`, `frequent`, `continuous`).
const SHOW_FREQ_TABLE_RVA: u32 = 0x0024_2c58;
/// `DAT_00642c68`: `Cost/maxShowAdmission` float loaded by `ZTUI::showpanel::init`.
const SHOW_MAX_ADMISSION_RVA: u32 = 0x0024_2c68;
/// `DAT_00642c6c`: `Cost/minShowAdmission` float loaded by `ZTUI::showpanel::init`.
const SHOW_MIN_ADMISSION_RVA: u32 = 0x0024_2c6c;
/// `GLOBAL_BFUIMgr` (`0x00638de0`).
const SHOW_GLOBAL_BFUIMGR_RVA: u32 = 0x0023_8de0;

const SHOW_AVAIL_LISTBOX_ID: i32 = 0x2b67;
const SHOW_ASSIGNED_LISTBOX_ID: i32 = 0x2b6b;

fn show_dat(rva: u32) -> u32 {
    get_module_base("zoo.exe") as u32 + rva
}

fn show_info_at_tile(tx: i32, ty: i32) -> Option<(u32, u32)> {
    let hab = habitat_at_tile(tx, ty)?;
    let show_id = unsafe { zthabitat::GET_SHOW_INFO_ID.hooked()(hab as *const u32) } as u16;
    if show_id == 0 {
        return None;
    }
    let show_mgr = globals().ztshowmgr_ptr();
    if show_mgr.is_null() {
        return None;
    }
    let show_info = unsafe { ztshowmgr::GET_SHOW_INFO.hooked()(show_mgr as *const u32, show_id) } as u32;
    if show_info == 0 { None } else { Some((hab, show_info)) }
}

fn unit_type_species_id(unit_type: u32) -> u32 {
    let vtable: u32 = get_from_memory(unit_type);
    let fn_addr: u32 = get_from_memory(vtable + 0x20);
    let get_id: unsafe extern "thiscall" fn(*const u32) -> u32 = unsafe { std::mem::transmute(fn_addr) };
    unsafe { get_id(unit_type as *const u32) }
}

fn read_listbox_trick_ids(listbox: u32) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut i = 0i32;
    loop {
        let item = unsafe { uilistbox::GET_ITEM.hooked()(listbox as *const u32, i) };
        if item == 0 {
            break;
        }
        ids.push(get_from_memory::<u32>(item + 0x1c));
        i += 1;
    }
    ids
}

fn exec_show_frequency(frequency: ShowFrequency, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let label = format!("show/freq/{}", frequency.label());
    let Some((hab, show_info)) = show_info_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: label,
        });
    };

    let idx = frequency.index();
    let target_freq: i32 = get_from_memory(show_dat(SHOW_FREQ_TABLE_RVA) + (idx as u32) * 4);
    let before_freq: i32 = get_from_memory(show_info + 0x68);

    unsafe {
        ztui_showpanel::SET_EXHIBIT.hooked()(hab as i32);
        SET_SHOW_TIMES.hooked()(idx);
        ztui_showpanel::SET_EXHIBIT.hooked()(0);
    }

    let after_freq: i32 = get_from_memory(show_info + 0x68);
    Ok(ExecOutcome {
        result: if after_freq == target_freq { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("freq={before_freq}->{after_freq}"),
        entity: label,
    })
}

fn exec_show_admission(op: ShowAdmissionOp, species: &str, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let op_label = match op {
        ShowAdmissionOp::Inc => format!("show/adm/inc/{species}"),
        ShowAdmissionOp::Dec => format!("show/adm/dec/{species}"),
        ShowAdmissionOp::Set(p) => format!("show/adm/{p:.2}/{species}"),
    };
    let Some(unit_type) = find_entity_type(species) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };
    let Some((hab, show_info)) = show_info_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };

    let species_id = unit_type_species_id(unit_type);
    let num_units = unsafe { ztshowinfo::GET_NUM_UNITS.hooked()(show_info as *const u32, species_id) };
    if num_units <= 0 {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "no_species".to_string(),
            entity: op_label,
        });
    }

    let before = unsafe { ztshowinfo::GET_ADMISSION.hooked()(show_info as *const u32, species_id) };
    unsafe {
        ztui_showpanel::SET_EXHIBIT.hooked()(hab as i32);
        ztui_showpanel::SET_SPECIES.hooked()(unit_type as i32);
        match op {
            ShowAdmissionOp::Inc => {
                INCREASE_ADMISSION.hooked()(0x2b61);
            }
            ShowAdmissionOp::Dec => {
                // `decreaseAdmission` (`0x00615576`) takes `int param_1` (element id `0x2b62`), retyped in Ghidra;
                // pass the raw 32-bit pattern until `generated.rs` is regenerated.
                DECREASE_ADMISSION.hooked()(f32::from_bits(0x2b62));
            }
            ShowAdmissionOp::Set(price) => {
                let max_adm: f32 = get_from_memory(show_dat(SHOW_MAX_ADMISSION_RVA));
                let min_adm: f32 = get_from_memory(show_dat(SHOW_MIN_ADMISSION_RVA));
                let clamped = price.clamp(min_adm, max_adm);
                ztshowinfo::SET_ADMISSION.hooked()(show_info as *const u32, clamped, species_id);
            }
        }
        ztui_showpanel::SET_EXHIBIT.hooked()(0);
    }

    let after = unsafe { ztshowinfo::GET_ADMISSION.hooked()(show_info as *const u32, species_id) };
    let ok = match op {
        ShowAdmissionOp::Inc | ShowAdmissionOp::Dec => (after - before).abs() > 1e-4,
        ShowAdmissionOp::Set(_) => true,
    };
    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("adm={before:.2}->{after:.2}"),
        entity: op_label,
    })
}

fn exec_show_trick(op: ShowTrickOp, species: &str, tx: i32, ty: i32) -> Result<ExecOutcome, String> {
    let tile_str = format!("({tx},{ty})");
    let op_label = match op {
        ShowTrickOp::Add(i) => format!("show/trick/add/{i}/{species}"),
        ShowTrickOp::Remove(i) => format!("show/trick/remove/{i}/{species}"),
        ShowTrickOp::Up(i) => format!("show/trick/up/{i}/{species}"),
        ShowTrickOp::Down(i) => format!("show/trick/down/{i}/{species}"),
    };
    let Some(unit_type) = find_entity_type(species) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };
    let Some((hab, show_info)) = show_info_at_tile(tx, ty) else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "-".to_string(),
            entity: op_label,
        });
    };

    let species_id = unit_type_species_id(unit_type);
    let num_units = unsafe { ztshowinfo::GET_NUM_UNITS.hooked()(show_info as *const u32, species_id) };
    if num_units <= 0 {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str,
            entity_tile: "no_species".to_string(),
            entity: op_label,
        });
    }

    let ui_mgr = show_dat(SHOW_GLOBAL_BFUIMGR_RVA) as *const u32;
    let avail_lb = unsafe { GET_ELEMENT_0.hooked()(ui_mgr, SHOW_AVAIL_LISTBOX_ID) } as u32;
    let assigned_lb = unsafe { GET_ELEMENT_0.hooked()(ui_mgr, SHOW_ASSIGNED_LISTBOX_ID) } as u32;
    if avail_lb == 0 || assigned_lb == 0 {
        return Err("showpanel trick listboxes (0x2b67 / 0x2b6b) are not loaded".to_string());
    }

    unsafe {
        ztui_showpanel::SET_EXHIBIT.hooked()(hab as i32);
        ztui_showpanel::SET_SPECIES.hooked()(unit_type as i32);
    }

    let before = read_listbox_trick_ids(assigned_lb);
    let mut attempted = true;
    unsafe {
        match op {
            ShowTrickOp::Add(idx) => {
                if uilistbox::GET_ITEM.hooked()(avail_lb as *const u32, idx) == 0 {
                    attempted = false;
                } else {
                    uilistbox::SET_SELECTED.hooked()(avail_lb as *const u32, idx, 1);
                    ADD_TRICK.hooked()(0);
                }
            }
            ShowTrickOp::Remove(idx) => {
                if uilistbox::GET_ITEM.hooked()(assigned_lb as *const u32, idx) == 0 {
                    attempted = false;
                } else {
                    uilistbox::SET_SELECTED.hooked()(assigned_lb as *const u32, idx, 1);
                    REMOVE_TRICK.hooked()(0);
                }
            }
            ShowTrickOp::Up(idx) => {
                if uilistbox::GET_ITEM.hooked()(assigned_lb as *const u32, idx) == 0 {
                    attempted = false;
                } else {
                    uilistbox::SET_SELECTED.hooked()(assigned_lb as *const u32, idx, 1);
                    MOVE_TRICK_UP.hooked()(0);
                }
            }
            ShowTrickOp::Down(idx) => {
                if uilistbox::GET_ITEM.hooked()(assigned_lb as *const u32, idx) == 0 {
                    attempted = false;
                } else {
                    uilistbox::SET_SELECTED.hooked()(assigned_lb as *const u32, idx, 1);
                    MOVE_TRICK_DOWN.hooked()(0);
                }
            }
        }
    }

    let after = read_listbox_trick_ids(assigned_lb);
    let changed = attempted && after != before;

    unsafe {
        HIDE_SHOW_PANEL.hooked()(0);
        ztui_showpanel::SET_EXHIBIT.hooked()(0);
    }

    Ok(ExecOutcome {
        result: if changed { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("tricks={}->{}", before.len(), after.len()),
        entity: op_label,
    })
}

// ---------------------------------------------------------------------------
// Stage 8: Management panels (admission, marketing, research/conservation,
//          renames, building upgrades)
// ---------------------------------------------------------------------------

/// `ZooStatus::admission_price` offset (`+0x1150` from `ZooStatus`, which lives at `GLOBAL_ZTGameMgr + 0x10`).
const ZOO_STATUS_ADMISSION_PRICE: u32 = 0x1150;
/// `increaseAdmissionPrice` (`0x00616e56`) / `decreaseAdmissionPrice` (`0x00616e85`) step (`DAT_00630d58`).
const ADMISSION_PRICE_STEP: f32 = 0.25;
/// `changeMarketingFunding` (`0x00589a3e`) element IDs for decrease (`0xfd4`) and increase (`0xfd5`).
const MARKETING_DEC_ELEM_ID: i32 = 0xfd4;
const MARKETING_INC_ELEM_ID: i32 = 0xfd5;
/// `clickNCBuildingUpgrade` (`0x00617ff2`) base element ID (`param_1 - 0x1217` = upgrade index).
const NCBUILDING_UPGRADE_BASE_ID: i32 = 0x1217;

fn exec_admission(op: AdmissionOp) -> Result<ExecOutcome, String> {
    let label = match op {
        AdmissionOp::Inc => "admission/inc".to_string(),
        AdmissionOp::Dec => "admission/dec".to_string(),
        AdmissionOp::Set(p) => format!("admission/{p:.2}"),
    };
    let gm = globals().ztgamemgr_ptr() as u32;
    if gm == 0 {
        return Err("GLOBAL_ZTGameMgr is null".to_string());
    }
    let zoo_status = gm + 0x10;
    let before: f32 = get_from_memory(zoo_status + ZOO_STATUS_ADMISSION_PRICE);
    let target = match op {
        AdmissionOp::Inc => before + ADMISSION_PRICE_STEP,
        AdmissionOp::Dec => before - ADMISSION_PRICE_STEP,
        AdmissionOp::Set(p) => p,
    };
    unsafe {
        zoostatus::SET_ADULT_ADMISSION_PRICE.hooked()(zoo_status as *const u32, target);
        zoostatus::SHOW_PRICES.hooked()(zoo_status as *const u32);
    }
    let after: f32 = get_from_memory(zoo_status + ZOO_STATUS_ADMISSION_PRICE);
    let ok = match op {
        AdmissionOp::Inc | AdmissionOp::Dec => (after - before).abs() > 1e-4,
        AdmissionOp::Set(_) => true,
    };
    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: format!("adm={before:.2}->{after:.2}"),
        entity: label,
    })
}

fn exec_marketing(op: MarketingOp) -> Result<ExecOutcome, String> {
    let label = match op {
        MarketingOp::Inc => "marketing/inc".to_string(),
        MarketingOp::Dec => "marketing/dec".to_string(),
        MarketingOp::Set(lvl) => format!("marketing/{lvl}"),
    };
    let mgr = globals().ztmarketingmgr_ptr() as u32;
    let mkt: u32 = if mgr != 0 { get_from_memory(mgr + 0x0c) } else { 0 };
    if mkt == 0 {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "no_marketing".to_string(),
            entity: label,
        });
    }
    let before: u32 = get_from_memory(mkt + 0x0c);
    let vec_start: u32 = get_from_memory(mkt + 0x10);
    let vec_end: u32 = get_from_memory(mkt + 0x14);
    let count = vec_end.saturating_sub(vec_start) / 0x0c;

    let ok = match op {
        MarketingOp::Inc => {
            unsafe { CHANGE_MARKETING_FUNDING.hooked()(MARKETING_INC_ELEM_ID) };
            get_from_memory::<u32>(mkt + 0x0c) != before
        }
        MarketingOp::Dec => {
            unsafe { CHANGE_MARKETING_FUNDING.hooked()(MARKETING_DEC_ELEM_ID) };
            get_from_memory::<u32>(mkt + 0x0c) != before
        }
        MarketingOp::Set(lvl) => {
            if lvl >= count {
                false
            } else {
                unsafe { ztmarketing::SET_FUNDING_LEVEL.hooked()(mkt as *const u32, lvl) };
                true
            }
        }
    };
    let after: u32 = get_from_memory(mkt + 0x0c);
    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: format!("lvl={before}->{after}"),
        entity: label,
    })
}

/// Resolves a `ZTResearchBranch*` from `GLOBAL_ZTResearchMgr->branch_array` by numeric index or
/// case-insensitive substring of its cached display name (`+0x10`).
fn resolve_research_branch(spec: &str) -> Result<Option<u32>, String> {
    let mgr = globals().ztresearchmgr_ptr() as u32;
    if mgr == 0 {
        return Err("GLOBAL_ZTResearchMgr is null".to_string());
    }
    let start: u32 = get_from_memory(mgr + 0x0c);
    let end: u32 = get_from_memory(mgr + 0x10);
    let count = (end.saturating_sub(start) / 4) as usize;
    if let Ok(idx) = spec.parse::<usize>() {
        if idx >= count {
            return Ok(None);
        }
        let branch: u32 = get_from_memory(start + (idx as u32) * 4);
        return Ok(if branch != 0 { Some(branch) } else { None });
    }
    let needle = spec.to_ascii_lowercase();
    for i in 0..count {
        let branch: u32 = get_from_memory(start + (i as u32) * 4);
        if branch == 0 {
            continue;
        }
        let name = String::from_utf8_lossy(&object_bytes(branch + 0x10)).to_ascii_lowercase();
        if name.contains(&needle) {
            return Ok(Some(branch));
        }
    }
    Ok(None)
}

fn exec_research_funding(branch_spec: &str, op: FundingOp) -> Result<ExecOutcome, String> {
    let op_str = match op {
        FundingOp::Inc => "inc",
        FundingOp::Dec => "dec",
    };
    let label = format!("research/{branch_spec}/{op_str}");
    let Some(branch) = resolve_research_branch(branch_spec)? else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "no_branch".to_string(),
            entity: label,
        });
    };
    let before: i32 = get_from_memory(branch + 0x44);
    unsafe {
        match op {
            FundingOp::Inc => ztresearchbranch::INCREASE_FUNDING.hooked()(branch as *const u32),
            FundingOp::Dec => ztresearchbranch::DECREASE_FUNDING.hooked()(branch as *const u32),
        }
    }
    let after: i32 = get_from_memory(branch + 0x44);
    Ok(ExecOutcome {
        result: if after != before { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: format!("lvl={before}->{after}"),
        entity: label,
    })
}

fn exec_research_category(
    branch_spec: &str,
    category: ResearchCategoryTarget,
    enabled: bool,
) -> Result<ExecOutcome, String> {
    let cat_str = match category {
        ResearchCategoryTarget::Index(i) => i.to_string(),
        ResearchCategoryTarget::All => "all".to_string(),
    };
    let state_str = if enabled { "on" } else { "off" };
    let label = format!("research/{branch_spec}/cat/{cat_str}/{state_str}");
    let Some(branch) = resolve_research_branch(branch_spec)? else {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "no_branch".to_string(),
            entity: label,
        });
    };
    let cat_start: u32 = get_from_memory(branch + 0x38);
    let cat_end: u32 = get_from_memory(branch + 0x3c);
    let cat_count = (cat_end.saturating_sub(cat_start) / 4) as usize;
    let target_byte = enabled as u8;

    let mut changed = 0usize;
    match category {
        ResearchCategoryTarget::Index(idx) => {
            if idx >= cat_count {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: "-".to_string(),
                    entity_tile: format!("oob={idx}/{cat_count}"),
                    entity: label,
                });
            }
            let cat_ptr: u32 = get_from_memory(cat_start + (idx as u32) * 4);
            if cat_ptr != 0 {
                let before: u8 = get_from_memory(cat_ptr + 0x34);
                if (before != 0) != enabled {
                    save_to_memory(cat_ptr + 0x34, target_byte);
                    changed = 1;
                }
            }
        }
        ResearchCategoryTarget::All => {
            for i in 0..cat_count {
                let cat_ptr: u32 = get_from_memory(cat_start + (i as u32) * 4);
                if cat_ptr != 0 {
                    let before: u8 = get_from_memory(cat_ptr + 0x34);
                    if (before != 0) != enabled {
                        save_to_memory(cat_ptr + 0x34, target_byte);
                        changed += 1;
                    }
                }
            }
        }
    }

    Ok(ExecOutcome {
        result: if changed > 0 { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: format!("changed={changed}/{cat_count}"),
        entity: label,
    })
}

fn exec_rename(target: &RenameTarget, name: &str) -> Result<ExecOutcome, String> {
    match target {
        RenameTarget::Entity(selector) => {
            let Some((id, entity)) = resolve_entity(selector) else {
                return Ok(ExecOutcome {
                    result: "unresolved".to_string(),
                    tile: "-".to_string(),
                    entity_tile: "-".to_string(),
                    entity: "-".to_string(),
                });
            };
            let etype: u32 = get_from_memory(entity + 0x128);
            let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
            let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
            let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
            let tile_str = format!("({tx},{ty})");
            let entity_str = format!("{label}#{id}");

            let before = object_bytes(entity + 0x108);
            let vstr = VanillaString::new(name);
            let vtable: u32 = get_from_memory(entity);
            let set_name_addr: u32 = get_from_memory(vtable + 0x1c);
            let set_name: unsafe extern "thiscall" fn(*const u32, *const u32) =
                unsafe { std::mem::transmute(set_name_addr) };
            unsafe { set_name(entity as *const u32, vstr.as_ptr()) };
            let after = object_bytes(entity + 0x108);
            let ok = after == name.as_bytes() || after != before;
            Ok(ExecOutcome {
                result: if ok { "ok" } else { "refused" }.to_string(),
                tile: tile_str.clone(),
                entity_tile: tile_str,
                entity: entity_str,
            })
        }
        RenameTarget::Habitat(tx, ty) => {
            let tile_str = format!("({tx},{ty})");
            let Some(hab) = habitat_at_tile(*tx, *ty) else {
                return Ok(ExecOutcome {
                    result: "refused".to_string(),
                    tile: tile_str,
                    entity_tile: "no_habitat".to_string(),
                    entity: "habitat".to_string(),
                });
            };
            let before = object_bytes(hab + 0x154);
            let vstr = VanillaString::new(name);
            unsafe { zthabitat::SET_NAME.hooked()(hab as *const u32, vstr.as_ptr()) };
            let after = object_bytes(hab + 0x154);
            let ok = after == name.as_bytes() || after != before;
            Ok(ExecOutcome {
                result: if ok { "ok" } else { "refused" }.to_string(),
                tile: tile_str.clone(),
                entity_tile: tile_str,
                entity: "habitat".to_string(),
            })
        }
    }
}

fn building_upgrade_count(etype: u32) -> u32 {
    let head: u32 = get_from_memory(etype + 0x168);
    if head == 0 {
        return 0;
    }
    let mut node: u32 = get_from_memory(head);
    let mut count = 0u32;
    while node != 0 && node != head && count < 64 {
        node = get_from_memory(node);
        count += 1;
    }
    count
}

fn exec_upgrade(selector: &EntitySelector, index: u32) -> Result<ExecOutcome, String> {
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome {
            result: "unresolved".to_string(),
            tile: "-".to_string(),
            entity_tile: "-".to_string(),
            entity: "-".to_string(),
        });
    };
    let etype: u32 = get_from_memory(entity + 0x128);
    let label = if etype != 0 { type_label(etype) } else { "unknown".to_string() };
    let tx = get_from_memory::<i32>(entity + 0x114) >> 6;
    let ty = get_from_memory::<i32>(entity + 0x118) >> 6;
    let tile_str = format!("({tx},{ty})");
    let entity_str = format!("{label}#{id}");

    if !is_ztbuilding_type(etype) {
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: tile_str.clone(),
            entity_tile: "not_building".to_string(),
            entity: entity_str,
        });
    }

    let count = building_upgrade_count(etype);
    let before: u32 = get_from_memory(entity + 0x188);
    let ok = if index < count {
        let mapview = unsafe { GET_MAPVIEW.hooked()() };
        if mapview.is_null() {
            return Err("ZTUI::general::getMapview() returned null".to_string());
        }
        unsafe {
            SET_SELECTED_ENTITY_0.hooked()(mapview, entity as *const u32, false);
            CLICK_NCBUILDING_UPGRADE.hooked()(NCBUILDING_UPGRADE_BASE_ID + index as i32);
        }
        get_from_memory::<u32>(entity + 0x188) == index
    } else {
        let ret = unsafe { ztbuilding::USE_UPGRADE.hooked()(entity as *const std::ffi::c_void, index) };
        low_byte_bool(ret)
    };
    let after: u32 = get_from_memory(entity + 0x188);
    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: tile_str,
        entity_tile: format!("upg={before}->{after}/{count}"),
        entity: entity_str,
    })
}

/// Number of `ZTUndoAction` entries currently in `ZTMapView`'s undo buffer (`ZTMapView+0x37c` list sentinel).
fn undo_buffer_count(mapview: u32) -> usize {
    let head: u32 = get_from_memory(mapview + 0x37c);
    if head == 0 {
        return 0;
    }
    let mut count = 0usize;
    let mut node: u32 = get_from_memory(head);
    while node != 0 && node != head && count < 10_000 {
        count += 1;
        node = get_from_memory(node);
    }
    count
}

fn exec_undo() -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("ZTUI::general::getMapview() returned null".to_string());
    }
    let before = undo_buffer_count(mapview);
    if before == 0 {
        // Matches the disabled Undo button (`0x433`) when `ZTUndoBuffer` is empty.
        return Ok(ExecOutcome {
            result: "refused".to_string(),
            tile: "-".to_string(),
            entity_tile: "undo=0".to_string(),
            entity: "empty".to_string(),
        });
    }
    unsafe {
        CLICK_UNDO.hooked()();
    }
    let after = undo_buffer_count(mapview);
    // `ZTMapView::undoLastAction` clears the buffer on completion; a failed single-entity
    // case-2 undo (`placeEntityOnMap` returns null -> `confirmDialog` 0x9f) returns early
    // without calling `clearUndoActions`, leaving `after > 0`.
    let ok = after == 0;
    Ok(ExecOutcome {
        result: if ok { "ok" } else { "refused" }.to_string(),
        tile: "-".to_string(),
        entity_tile: format!("undo={before}->{after}"),
        entity: if ok { format!("undone:{before}") } else { format!("remaining:{after}") },
    })
}

/// Vanilla `savefile_TZFB_header` (`0x00635064` = `0x42465a54` `'TZFB'`).
const SAVEFILE_TZFB_HEADER_RVA: u32 = 0x235064;
/// Vanilla `savefile_version` (`0x00635068` = `0x0000006a`).
const SAVEFILE_VERSION_RVA: u32 = 0x235068;
/// Vanilla `ZTApp+0x4cc` language ID (`0x00638614`).
const APP_LANG_ID_RVA: u32 = 0x238614;
/// Vanilla `ExpansionID` (`0x00638d4c`).
const EXPANSION_ID_RVA: u32 = 0x238d4c;
/// Vanilla `GLOBAL_ZTScenarioMgr` (`0x00638ff8`).
const GLOBAL_ZTSCENARIOMGR_RVA: u32 = 0x238ff8;

/// Saves the live zoo to a temporary `.zoo` file and loads it back ([`save_zoo_file`], [`load_zoo_file`]).
/// For `BadHeader`/`BadVersion`, writes an invalid 16-byte file and feeds it to `ZTUI::gameopts::loadFile`
/// so the game's own header/version rejection path runs without tearing down the live zoo.
fn exec_reload(mode: ReloadMode) -> Result<ExecOutcome, String> {
    let temp_dir = std::env::var_os("OPENZT_SIM_TRACE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let temp_path = temp_dir.join("reload_tmp.zoo");
    let path_cstr = std::ffi::CString::new(temp_path.to_string_lossy().as_bytes())
        .map_err(|e| format!("reload temp path contains NUL: {e}"))?;

    match mode {
        ReloadMode::BadHeader | ReloadMode::BadVersion => {
            let bytes: [u8; 16] = match mode {
                ReloadMode::BadHeader => [
                    b'B', b'A', b'D', b'!', 0x6a, 0, 0, 0, 0x09, 0x04, 0, 0, 0, 0, 0, 0,
                ],
                ReloadMode::BadVersion => [
                    b'T', b'Z', b'F', b'B', 0xff, 0, 0, 0, 0x09, 0x04, 0, 0, 0, 0, 0, 0,
                ],
                ReloadMode::Normal => unreachable!(),
            };
            fs::write(&temp_path, bytes)
                .map_err(|e| format!("reload: failed to write {}: {e}", temp_path.display()))?;
            let file = unsafe { FOPEN.hooked()(path_cstr.as_ptr() as u32, c"rb".as_ptr()) };
            if file.is_null() {
                let _ = fs::remove_file(&temp_path);
                return Err(format!("reload: fopen(rb) failed for {}", temp_path.display()));
            }
            let load_ret = unsafe { ztui_gameopts::LOAD_FILE.hooked()(file as *const u8) };
            unsafe { FCLOSE.hooked()(file) };
            let _ = fs::remove_file(&temp_path);
            let ok = low_byte_bool(load_ret);
            let label = if mode == ReloadMode::BadHeader { "bad_header" } else { "bad_version" };
            return Ok(ExecOutcome {
                result: if ok { "ok" } else { "refused" }.to_string(),
                tile: "-".to_string(),
                entity_tile: label.to_string(),
                entity: "reload".to_string(),
            });
        }
        ReloadMode::Normal => {}
    }

    // 1. Save to temporary file via the game's own save path.
    let saved_bytes = match save_zoo_file(&temp_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let _ = fs::remove_file(&temp_path);
            return Ok(ExecOutcome {
                result: "refused".to_string(),
                tile: "-".to_string(),
                entity_tile: "save_failed".to_string(),
                entity: "reload".to_string(),
            });
        }
    };

    // 2. Reload from the temporary file via the game's own load path.
    let loaded = load_zoo_file(&temp_path);
    let _ = fs::remove_file(&temp_path);
    loaded.map_err(|error| format!("reload: {error} ({saved_bytes} bytes)"))?;

    Ok(ExecOutcome {
        result: "ok".to_string(),
        tile: "-".to_string(),
        entity_tile: format!("bytes={saved_bytes}"),
        entity: "reload".to_string(),
    })
}

fn c_path(path: &Path) -> Result<std::ffi::CString, String> {
    std::ffi::CString::new(path.to_string_lossy().as_bytes()).map_err(|e| format!("path contains NUL: {e}"))
}

/// Writes the live zoo to `path` using the exact sequence from `ZTUI::gameopts::saveGame` (`0x004769ac`), minus the
/// Win32 file picker and the `zoo.ini` write. Returns the file's size without the save trailer, which only the port
/// writes, so that it compares with vanilla's.
pub(super) fn save_zoo_file(path: &Path) -> Result<u64, String> {
    let base = get_module_base("zoo.exe") as u32;
    let tzfb_ptr = (base + SAVEFILE_TZFB_HEADER_RVA) as *const u32;
    let ver_ptr = (base + SAVEFILE_VERSION_RVA) as *const u32;
    let lang_id: u32 = get_from_memory(base + APP_LANG_ID_RVA);

    let path_cstr = c_path(path)?;
    let file = unsafe { FOPEN.hooked()(path_cstr.as_ptr() as u32, c"wb".as_ptr()) };
    if file.is_null() {
        return Err(format!("fopen(wb) failed for {}", path.display()));
    }
    let world = globals().ztworldmgr_ptr();
    let saved = save_trailer::with_vanilla_expansion(|| unsafe {
        let expansion_id: u32 = get_from_memory(base + EXPANSION_ID_RVA);
        let mut ok = WRITE_BYTES_TO_FILE.hooked()(tzfb_ptr, 4, 1, file as *const i8) == 1;
        if ok {
            ok = WRITE_BYTES_TO_FILE.hooked()(ver_ptr, 4, 1, file as *const i8) == 1;
        }
        if ok {
            ok = WRITE_BYTES_TO_FILE.hooked()(&lang_id as *const u32, 4, 1, file as *const i8) == 1;
        }
        if ok {
            ok = WRITE_BYTES_TO_FILE.hooked()(&expansion_id as *const u32, 4, 1, file as *const i8) == 1;
        }
        if ok {
            ztworldmgr::REMOVE_TRANSIENTS.hooked()(world as i32);
            ok = ztworldmgr::SAVE.hooked()(world as *const u32, file);
            ztworldmgr::RESTORE_ALL_TANK_OWNED_TRANSIENTS.hooked()(world as i32);
        }
        FCLOSE.hooked()(file);
        ok
    });
    if !saved {
        return Err(format!("saving to {} failed", path.display()));
    }
    fs::read(path).map(|bytes| save_trailer::world_data_length(&bytes) as u64).map_err(|e| e.to_string())
}

/// Loads `path` over the live zoo using the exact sequence from `ZTUI::gameopts::loadGame` (`0x004cc0d7`):
/// `BFScenarioMgr::abortScenario` + `ZTUI::gameopts::loadFile` + `ZTGameMgr::start`.
pub(super) fn load_zoo_file(path: &Path) -> Result<(), String> {
    let base = get_module_base("zoo.exe") as u32;
    let path_cstr = c_path(path)?;
    let file = unsafe { FOPEN.hooked()(path_cstr.as_ptr() as u32, c"rb".as_ptr()) };
    if file.is_null() {
        return Err(format!("fopen(rb) failed for {}", path.display()));
    }
    let scenario_mgr: u32 = get_from_memory(base + GLOBAL_ZTSCENARIOMGR_RVA);
    if scenario_mgr != 0 {
        unsafe { bfscenariomgr::ABORT_SCENARIO.hooked()(scenario_mgr as *const u32) };
    }
    let load_ret = unsafe { ztui_gameopts::LOAD_FILE.hooked()(file as *const u8) };
    unsafe { FCLOSE.hooked()(file) };
    if !low_byte_bool(load_ret) {
        return Err("ZTUI::gameopts::loadFile failed".to_string());
    }
    start_game_mgr(globals().ztgamemgr_ptr() as u32);
    Ok(())
}
