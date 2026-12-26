//! Scripted player-action driver for the determinism runner (`orchestrator/plans/scripted-actions-plan.md`).
//!
//! Reads a line-based script from `OPENZT_SIM_SCRIPT`, runs each action at its scheduled tick through the
//! game's own UI/mapview entry points (`.hooked()`), answers modal `BFUIMgr::confirmDialog` prompts from the
//! script, checks every action's `expect` outcome, and writes `actions.tsv`.

use std::{
    collections::{HashSet, VecDeque},
    fmt, fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
};

use openzt_detour::generated::{
    ztmapview::{
        CANCEL_CURRENT_OPERATION, HANDLE_LEFT_BUTTON_DOWN, HANDLE_LEFT_BUTTON_UP,
        HANDLE_MOUSE_MOVE, REMOVE_SELECTED_ENTITY, SET_SELECTED_ENTITY_0, SET_TEMP_ENTITY,
    },
    ztscenariomgr::SET_CASH,
    ztui_general::GET_MAPVIEW,
};

use super::sim_trace::{
    create_entity_from_type, current_cash, temp_entity_valid, tile_to_screen, world_entity_count,
};
use crate::{
    globals::globals,
    util::{get_from_memory, save_to_memory},
    vanilla_string::object_bytes,
};

/// Win32 `MessageBox` return codes used by `BFUIMgr::confirmDialog` (`0x004ff63c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogAnswer {
    Ok,
    Cancel,
    Yes,
    No,
    Code(u32),
}

impl DialogAnswer {
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "ok" => Ok(Self::Ok),
            "cancel" => Ok(Self::Cancel),
            "yes" => Ok(Self::Yes),
            "no" => Ok(Self::No),
            other => other
                .parse::<u32>()
                .map(Self::Code)
                .map_err(|_| format!("invalid dialog answer '{token}' (expected ok/cancel/yes/no or u32)")),
        }
    }

    pub(crate) fn code(self) -> u32 {
        match self {
            Self::Ok => 1,
            Self::Cancel => 2,
            Self::Yes => 6,
            Self::No => 7,
            Self::Code(c) => c,
        }
    }
}

impl fmt::Display for DialogAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => f.write_str("ok"),
            Self::Cancel => f.write_str("cancel"),
            Self::Yes => f.write_str("yes"),
            Self::No => f.write_str("no"),
            Self::Code(c) => write!(f, "{c}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect {
    Ok,
    Refused,
    Any,
}

impl Expect {
    fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "ok" => Ok(Self::Ok),
            "refused" => Ok(Self::Refused),
            "any" => Ok(Self::Any),
            _ => Err(format!("invalid expect value '{token}' (expected ok/refused/any)")),
        }
    }

    fn matches(self, result: &str) -> bool {
        match self {
            Self::Ok => result == "ok",
            Self::Refused => result == "refused",
            Self::Any => result == "ok" || result == "refused",
        }
    }
}

impl fmt::Display for Expect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => f.write_str("ok"),
            Self::Refused => f.write_str("refused"),
            Self::Any => f.write_str("any"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EntitySelector {
    /// N-th live entity matching `type_spec` in ascending entity-ID order (negative counts from the end).
    NthOfType { type_spec: String, index: i32 },
    /// First live entity (by entity ID) on tile `(tx, ty)`, optionally filtered by `type_spec`.
    AtTile { tx: i32, ty: i32, type_spec: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchAnchor {
    Tile(i32, i32),
    Entrance,
    Entity(EntitySelector),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlaceTarget {
    At(i32, i32),
    Near { anchor: SearchAnchor, radius: i32 },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ActionKind {
    Cash(f32),
    Place { type_spec: String, target: PlaceTarget },
    Remove { selector: EntitySelector },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScriptAction {
    pub(crate) line_no: usize,
    pub(crate) tick: u32,
    pub(crate) raw: String,
    pub(crate) kind: ActionKind,
    pub(crate) expect: Expect,
    pub(crate) dialogs: Vec<DialogAnswer>,
}

#[derive(Debug, Default)]
pub(crate) struct Script {
    pub(crate) actions: Vec<ScriptAction>,
}

impl Script {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("failed to read script {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut actions = Vec::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = raw_line.split('#').next().unwrap_or("").trim();
            if stripped.is_empty() {
                continue;
            }
            let action = parse_action_line(line_no, stripped).map_err(|e| format!("line {line_no}: {e}"))?;
            actions.push(action);
        }
        Ok(Self { actions })
    }

    pub(crate) fn actions_at(&self, tick: u32) -> impl Iterator<Item = &ScriptAction> {
        self.actions.iter().filter(move |a| a.tick == tick)
    }
}

fn parse_coords(token: &str) -> Result<(i32, i32), String> {
    let (x, y) = token.split_once(',').ok_or_else(|| format!("expected 'x,y' coordinates, got '{token}'"))?;
    let tx = x.parse::<i32>().map_err(|_| format!("invalid x coordinate in '{token}'"))?;
    let ty = y.parse::<i32>().map_err(|_| format!("invalid y coordinate in '{token}'"))?;
    Ok((tx, ty))
}

fn parse_options(tokens: &[&str], require_expect: bool) -> Result<(Expect, Vec<DialogAnswer>), String> {
    let mut expect: Option<Expect> = None;
    let mut dialogs: Vec<DialogAnswer> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i].to_ascii_lowercase().as_str() {
            "expect" => {
                let val = tokens.get(i + 1).ok_or("missing value after 'expect'")?;
                expect = Some(Expect::parse(val)?);
                i += 2;
            }
            "dialog" => {
                let val = tokens.get(i + 1).ok_or("missing value after 'dialog'")?;
                for part in val.split(',') {
                    dialogs.push(DialogAnswer::parse(part)?);
                }
                i += 2;
            }
            other => return Err(format!("unexpected option '{other}'")),
        }
    }
    let expect = match expect {
        Some(e) => e,
        None if require_expect => return Err("missing required 'expect ok|refused|any'".to_string()),
        None => Expect::Ok,
    };
    Ok((expect, dialogs))
}

fn parse_entity_selector(tokens: &[&str]) -> Result<(EntitySelector, usize), String> {
    let first = *tokens.first().ok_or("missing entity selector")?;
    match first.to_ascii_lowercase().as_str() {
        "entity" => {
            let type_spec = (*tokens.get(1).ok_or("missing type after 'entity'")?).to_string();
            let idx_str = *tokens.get(2).ok_or("missing index after 'entity <type>'")?;
            let index = idx_str.parse::<i32>().map_err(|_| format!("invalid entity index '{idx_str}'"))?;
            Ok((EntitySelector::NthOfType { type_spec, index }, 3))
        }
        "at" => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            if tokens.get(2).map(|s| s.eq_ignore_ascii_case("type")).unwrap_or(false) {
                let type_spec = (*tokens.get(3).ok_or("missing type after 'type'")?).to_string();
                Ok((EntitySelector::AtTile { tx, ty, type_spec: Some(type_spec) }, 4))
            } else {
                Ok((EntitySelector::AtTile { tx, ty, type_spec: None }, 2))
            }
        }
        other => Err(format!("invalid entity selector '{other}' (expected 'entity <type> <n>' or 'at <x,y>')")),
    }
}

fn parse_action_line(line_no: usize, line: &str) -> Result<ScriptAction, String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err("expected '<tick> <action> ...'".to_string());
    }
    let tick = tokens[0].parse::<u32>().map_err(|_| format!("invalid tick '{}'", tokens[0]))?;
    let verb = tokens[1].to_ascii_lowercase();
    let rest = &tokens[2..];

    let (kind, opt_start, require_expect) = match verb.as_str() {
        "cash" => {
            let amount_str = *rest.first().ok_or("missing amount for 'cash'")?;
            let amount = amount_str.parse::<f32>().map_err(|_| format!("invalid cash amount '{amount_str}'"))?;
            (ActionKind::Cash(amount), 1, false)
        }
        "place" => {
            let type_spec = (*rest.first().ok_or("missing entity type for 'place'")?).to_string();
            let mode = rest.get(1).ok_or("missing target ('at' or 'near') for 'place'")?.to_ascii_lowercase();
            match mode.as_str() {
                "at" => {
                    let coord_tok = *rest.get(2).ok_or("missing coordinates after 'at'")?;
                    let (tx, ty) = parse_coords(coord_tok)?;
                    (ActionKind::Place { type_spec, target: PlaceTarget::At(tx, ty) }, 3, true)
                }
                "near" => {
                    let anchor_tok = *rest.get(2).ok_or("missing anchor after 'near'")?;
                    let (anchor, mut pos) = if anchor_tok.eq_ignore_ascii_case("entrance") {
                        (SearchAnchor::Entrance, 3)
                    } else if anchor_tok.eq_ignore_ascii_case("entity") {
                        let (sel, consumed) = parse_entity_selector(&rest[2..])?;
                        (SearchAnchor::Entity(sel), 2 + consumed)
                    } else {
                        let (tx, ty) = parse_coords(anchor_tok)?;
                        (SearchAnchor::Tile(tx, ty), 3)
                    };
                    let mut radius = 12i32;
                    if rest.get(pos).map(|s| s.eq_ignore_ascii_case("radius")).unwrap_or(false) {
                        let r_str = *rest.get(pos + 1).ok_or("missing value after 'radius'")?;
                        radius = r_str.parse::<i32>().map_err(|_| format!("invalid radius '{r_str}'"))?;
                        if radius < 0 {
                            return Err(format!("radius must be non-negative, got {radius}"));
                        }
                        pos += 2;
                    }
                    (ActionKind::Place { type_spec, target: PlaceTarget::Near { anchor, radius } }, pos, true)
                }
                other => return Err(format!("invalid place target '{other}' (expected 'at' or 'near')")),
            }
        }
        "remove" => {
            let (selector, consumed) = parse_entity_selector(rest)?;
            (ActionKind::Remove { selector }, consumed, true)
        }
        other => return Err(format!("unknown action '{other}'")),
    };

    let (expect, dialogs) = parse_options(&rest[opt_start..], require_expect)?;
    Ok(ScriptAction { line_no, tick, raw: line.to_string(), kind, expect, dialogs })
}

// ---------------------------------------------------------------------------
// Modal dialog interception (`BFUIMgr::confirmDialog` overload 0, 0x004ff63c)
// ---------------------------------------------------------------------------

static DIALOG_INTERCEPT_ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct DialogState {
    queue: VecDeque<DialogAnswer>,
    used: Vec<DialogAnswer>,
    unexpected: Option<String>,
}

fn dialog_state() -> &'static Mutex<DialogState> {
    static STATE: OnceLock<Mutex<DialogState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(DialogState::default()))
}

pub(crate) fn enable_dialog_interception() {
    let mut state = dialog_state().lock().unwrap();
    state.queue.clear();
    state.used.clear();
    state.unexpected = None;
    DIALOG_INTERCEPT_ACTIVE.store(true, Ordering::Release);
}

pub(crate) fn disable_dialog_interception() {
    DIALOG_INTERCEPT_ACTIVE.store(false, Ordering::Release);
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

pub(crate) fn check_unexpected_dialog() -> Result<(), String> {
    let mut state = dialog_state().lock().unwrap();
    if let Some(err) = state.unexpected.take() {
        return Err(err);
    }
    Ok(())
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

fn entity_type_matches(etype: u32, spec: &str) -> bool {
    let zt_type = object_bytes(etype + 0x98);
    let zt_sub = object_bytes(etype + 0xa4);
    if let Some((t, s)) = spec.split_once('/') {
        zt_type.eq_ignore_ascii_case(t.as_bytes()) && zt_sub.eq_ignore_ascii_case(s.as_bytes())
    } else {
        zt_type.eq_ignore_ascii_case(spec.as_bytes()) || zt_sub.eq_ignore_ascii_case(spec.as_bytes())
    }
}

fn find_entity_type(spec: &str) -> Option<u32> {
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
                        && entity_type_matches(etype, type_spec)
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
            etype != 0 && entity_type_matches(etype, spec)
        }),
    }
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
    pub(crate) entity: String,
    pub(crate) dialogs: String,
}

impl ActionRecord {
    pub(crate) const HEADER: &'static str = "tick\taction\texpect\tresult\tcash_delta\tentity_delta\ttile\tentity\tdialogs";

    pub(crate) fn to_tsv_line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{:.2}\t{}\t{}\t{}\t{}",
            self.tick,
            self.action,
            self.expect,
            self.result,
            self.cash_delta,
            self.entity_delta,
            self.tile,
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
        ActionKind::Place { type_spec, target } => exec_place(type_spec, target),
        ActionKind::Remove { selector } => exec_remove(selector),
    };

    let dialog_res = finish_dialogs();
    let cash_after = current_cash();
    let count_after = world_entity_count();
    let cash_delta = cash_after - cash_before;
    let entity_delta = count_after as isize - count_before as isize;

    let (result, tile, entity, exec_err) = match (outcome, dialog_res) {
        (Ok(ok), Ok(used)) => {
            let dialogs = if used.is_empty() {
                "-".to_string()
            } else {
                used.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
            };
            (ok.result, ok.tile, ok.entity, Ok(dialogs))
        }
        (Err(e), _) => ("error".to_string(), "-".to_string(), "-".to_string(), Err(e)),
        (Ok(ok), Err(e)) => ("error".to_string(), ok.tile, ok.entity, Err(e)),
    };

    let dialogs_col = match &exec_err {
        Ok(d) => d.clone(),
        Err(e) => format!("error:{e}"),
    };

    let rec = ActionRecord {
        tick: action.tick,
        action: action.raw.clone(),
        expect: action.expect,
        result: result.clone(),
        cash_delta,
        entity_delta,
        tile,
        entity,
        dialogs: dialogs_col,
    };
    log.push(rec);

    if let Err(e) = exec_err {
        return Err(format!("script line {} (tick {}): {e}", action.line_no, action.tick));
    }
    if !action.expect.matches(&result) {
        return Err(format!(
            "script line {} (tick {}): '{}' expected {}, got {result}",
            action.line_no, action.tick, action.raw, action.expect
        ));
    }
    Ok(())
}

struct ExecOutcome {
    result: String,
    tile: String,
    entity: String,
}

fn exec_cash(amount: f32) -> Result<ExecOutcome, String> {
    unsafe { SET_CASH.hooked()(amount) };
    Ok(ExecOutcome { result: "ok".to_string(), tile: "-".to_string(), entity: "-".to_string() })
}

fn exec_place(type_spec: &str, target: &PlaceTarget) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some(entity_type) = find_entity_type(type_spec) else {
        return Err(format!("unknown entity type '{type_spec}'"));
    };
    let label = type_label(entity_type);

    let (candidates, search_mode) = match target {
        PlaceTarget::At(tx, ty) => (vec![(*tx, *ty)], false),
        PlaceTarget::Near { anchor, radius } => {
            let (cx, cy) = match anchor {
                SearchAnchor::Tile(x, y) => (*x, *y),
                SearchAnchor::Entrance => {
                    let hab_mgr = globals().zthabitatmgr();
                    (hab_mgr.zoo_entrance_x as i32, hab_mgr.zoo_entrance_y as i32)
                }
                SearchAnchor::Entity(sel) => {
                    let Some((_, ent)) = resolve_entity(sel) else {
                        return Ok(ExecOutcome {
                            result: "refused".to_string(),
                            tile: "-".to_string(),
                            entity: label,
                        });
                    };
                    let x: i32 = get_from_memory(ent + 0x114);
                    let y: i32 = get_from_memory(ent + 0x118);
                    (x >> 6, y >> 6)
                }
            };
            (spiral_tiles(cx, cy, *radius), true)
        }
    };

    let entity = create_entity_from_type(entity_type);
    if entity == 0 {
        return Err(format!("BFEntityType::create returned null for '{label}'"));
    }

    let first_valid_coord = candidates.iter().find_map(|&(tx, ty)| tile_to_screen(mapview, tx, ty).ok());
    let Some((_, initial_world)) = first_valid_coord else {
        return Ok(ExecOutcome { result: "refused".to_string(), tile: "-".to_string(), entity: label });
    };

    let ids_before = entity_id_set();
    let count_before = world_entity_count();

    unsafe {
        SET_TEMP_ENTITY.hooked()(mapview as *const u32, entity as *const u32, &initial_world, false, true, true);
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
        unsafe { CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0) };
        return Ok(ExecOutcome { result: "refused".to_string(), tile: "-".to_string(), entity: label });
    };

    unsafe {
        HANDLE_LEFT_BUTTON_DOWN.hooked()(mapview as *const u32, 1, sx, sy);
        HANDLE_LEFT_BUTTON_UP.hooked()(mapview as *const u32, 0, sx, sy);
        CANCEL_CURRENT_OPERATION.hooked()(mapview as *const u32, 0);
    }

    let count_after = world_entity_count();
    let tile_str = format!("({tx},{ty})");
    if count_after > count_before {
        let new_id = live_entities_sorted()
            .into_iter()
            .rev()
            .find(|(id, _)| !ids_before.contains(id))
            .map(|(id, _)| id);
        let entity_str = match new_id {
            Some(id) => format!("{label}#{id}"),
            None => label,
        };
        Ok(ExecOutcome { result: "ok".to_string(), tile: tile_str, entity: entity_str })
    } else {
        Ok(ExecOutcome { result: "refused".to_string(), tile: tile_str, entity: label })
    }
}

fn exec_remove(selector: &EntitySelector) -> Result<ExecOutcome, String> {
    let mapview = unsafe { GET_MAPVIEW.hooked()() } as u32;
    if mapview == 0 {
        return Err("getMapview() returned null".to_string());
    }
    let Some((id, entity)) = resolve_entity(selector) else {
        return Ok(ExecOutcome { result: "refused".to_string(), tile: "-".to_string(), entity: "-".to_string() });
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
    Ok(ExecOutcome { result: result.to_string(), tile: tile_str, entity: entity_str })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stage2_script_lines() {
        let text = "\
            # setup\n\
            0 cash 50000\n\
            5 place bench near entrance radius 12 expect ok\n\
            10 place polarbr near entity polarbr 0 radius 6 expect ok\n\
            12 place polarbr at 0,0 expect refused\n\
            15 remove entity bench -1 expect ok\n\
            18 remove entity polarbr -1 dialog no expect refused\n\
            20 remove entity polarbr -1 dialog yes expect ok\n\
            25 remove at 10,20 type bench expect any\n\
        ";
        let script = Script::parse(text).expect("valid script");
        assert_eq!(script.actions.len(), 8);
        assert_eq!(script.actions[0].tick, 0);
        assert_eq!(script.actions[0].kind, ActionKind::Cash(50000.0));
        assert_eq!(script.actions[0].expect, Expect::Ok);
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Place {
                type_spec: "bench".to_string(),
                target: PlaceTarget::Near { anchor: SearchAnchor::Entrance, radius: 12 },
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::Place {
                type_spec: "polarbr".to_string(),
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: 0 }),
                    radius: 6,
                },
            }
        );
        assert_eq!(script.actions[5].dialogs, vec![DialogAnswer::No]);
        assert_eq!(script.actions[5].expect, Expect::Refused);
        assert_eq!(script.actions[6].dialogs, vec![DialogAnswer::Yes]);
        assert_eq!(script.actions[7].expect, Expect::Any);
    }

    #[test]
    fn rejects_missing_expect_on_player_actions() {
        assert!(Script::parse("5 place bench at 10,10").is_err());
        assert!(Script::parse("5 remove entity bench 0").is_err());
        assert!(Script::parse("0 cash 1000").is_ok());
    }
}
