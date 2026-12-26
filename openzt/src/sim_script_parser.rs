//! Pure-Rust parser for determinism player-action scripts (`openzt/resources/test/sim_scripts/`).
//!
//! Kept free of game/detour dependencies and compiled under `#[cfg(any(test, feature = "reimplementation-tests"))]`
//! so `./openzt.bat test` always runs its unit tests without needing `reimplementation-tests`.

use std::{fmt, fs, path::Path};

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
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "ok" => Ok(Self::Ok),
            "refused" => Ok(Self::Refused),
            "any" => Ok(Self::Any),
            _ => Err(format!("invalid expect value '{token}' (expected ok/refused/any)")),
        }
    }

    pub(crate) fn matches(self, result: &str) -> bool {
        match self {
            Self::Ok => result == "ok",
            Self::Refused => result == "refused",
            Self::Any => matches!(result, "ok" | "refused" | "unresolved"),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnassignTarget {
    All,
    Habitat(PlaceTarget),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ActionKind {
    Cash(f32),
    Place { type_spec: String, target: PlaceTarget },
    Remove { selector: EntitySelector },
    Move { selector: EntitySelector, target: PlaceTarget },
    CancelMove { selector: EntitySelector, preview_tile: Option<(i32, i32)> },
    AssignHabitat { selector: EntitySelector, target: PlaceTarget },
    UnassignHabitat { selector: EntitySelector, target: UnassignTarget },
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

/// Scripted answers for modal `BFUIMgr::confirmDialog` prompts raised during `updateSim` on `tick`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TickDialog {
    pub(crate) line_no: usize,
    pub(crate) tick: u32,
    pub(crate) raw: String,
    pub(crate) answers: Vec<DialogAnswer>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ScriptHeader {
    pub(crate) zoo: Option<String>,
    pub(crate) ticks: Option<u32>,
    pub(crate) dt: Option<u32>,
    pub(crate) save_every: Option<u32>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Script {
    pub(crate) header: ScriptHeader,
    pub(crate) actions: Vec<ScriptAction>,
    pub(crate) tick_dialogs: Vec<TickDialog>,
}

enum ParsedLine {
    Action(ScriptAction),
    TickDialog(TickDialog),
}

impl Script {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("failed to read script {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut header = ScriptHeader::default();
        let mut actions = Vec::new();
        let mut tick_dialogs = Vec::new();
        let mut seen_body = false;

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = raw_line.split('#').next().unwrap_or("").trim();
            if stripped.is_empty() {
                continue;
            }
            if try_parse_header_line(stripped, &mut header, seen_body).map_err(|e| format!("line {line_no}: {e}"))? {
                continue;
            }
            seen_body = true;
            match parse_body_line(line_no, stripped).map_err(|e| format!("line {line_no}: {e}"))? {
                ParsedLine::Action(action) => actions.push(action),
                ParsedLine::TickDialog(dialog) => tick_dialogs.push(dialog),
            }
        }
        Ok(Self { header, actions, tick_dialogs })
    }

    pub(crate) fn actions_at(&self, tick: u32) -> impl Iterator<Item = &ScriptAction> {
        self.actions.iter().filter(move |a| a.tick == tick)
    }

    pub(crate) fn tick_dialogs_at(&self, tick: u32) -> Vec<&TickDialog> {
        self.tick_dialogs.iter().filter(|d| d.tick == tick).collect()
    }

    pub(crate) fn max_tick(&self) -> Option<u32> {
        self.actions.iter().map(|a| a.tick).chain(self.tick_dialogs.iter().map(|d| d.tick)).max()
    }

    pub(crate) fn validate_max_tick(&self, max_ticks: u32) -> Result<(), String> {
        if let Some(action) = self.actions.iter().find(|a| a.tick > max_ticks) {
            return Err(format!(
                "script line {} has action at tick {}, which is past run tick count ({max_ticks})",
                action.line_no, action.tick
            ));
        }
        if let Some(dialog) = self.tick_dialogs.iter().find(|d| d.tick > max_ticks) {
            return Err(format!(
                "script line {} has tick dialog at tick {}, which is past run tick count ({max_ticks})",
                dialog.line_no, dialog.tick
            ));
        }
        Ok(())
    }
}

fn try_parse_header_line(line: &str, header: &mut ScriptHeader, seen_body: bool) -> Result<bool, String> {
    let mut parts = line.splitn(2, char::is_whitespace);
    let key = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().map(str::trim).unwrap_or("");
    let is_header = matches!(key.as_str(), "zoo" | "ticks" | "dt" | "save_every" | "save-every");
    if !is_header {
        return Ok(false);
    }
    if seen_body {
        return Err(format!("header directive '{key}' must appear before any action lines"));
    }
    if rest.is_empty() {
        return Err(format!("missing value for header directive '{key}'"));
    }
    match key.as_str() {
        "zoo" => {
            if header.zoo.is_some() {
                return Err("duplicate header directive 'zoo'".to_string());
            }
            header.zoo = Some(rest.to_string());
        }
        "ticks" => {
            if header.ticks.is_some() {
                return Err("duplicate header directive 'ticks'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid ticks value '{rest}'"))?;
            header.ticks = Some(val);
        }
        "dt" => {
            if header.dt.is_some() {
                return Err("duplicate header directive 'dt'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid dt value '{rest}'"))?;
            if val == 0 {
                return Err("dt must be greater than 0".to_string());
            }
            header.dt = Some(val);
        }
        "save_every" | "save-every" => {
            if header.save_every.is_some() {
                return Err("duplicate header directive 'save_every'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid save_every value '{rest}'"))?;
            if val == 0 {
                return Err("save_every must be greater than 0".to_string());
            }
            header.save_every = Some(val);
        }
        _ => unreachable!(),
    }
    Ok(true)
}

fn parse_coords(token: &str) -> Result<(i32, i32), String> {
    let (x, y) = token.split_once(',').ok_or_else(|| format!("expected 'x,y' coordinates, got '{token}'"))?;
    let tx = x.parse::<i32>().map_err(|_| format!("invalid x coordinate in '{token}'"))?;
    let ty = y.parse::<i32>().map_err(|_| format!("invalid y coordinate in '{token}'"))?;
    Ok((tx, ty))
}

fn parse_dialog_list(token: &str) -> Result<Vec<DialogAnswer>, String> {
    let mut answers = Vec::new();
    for part in token.split(',') {
        answers.push(DialogAnswer::parse(part)?);
    }
    if answers.is_empty() {
        return Err("empty dialog answer list".to_string());
    }
    Ok(answers)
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
                dialogs.extend(parse_dialog_list(val)?);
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

fn parse_place_target(tokens: &[&str], allow_to: bool) -> Result<(PlaceTarget, usize), String> {
    let mode = tokens
        .first()
        .ok_or_else(|| {
            if allow_to {
                "missing target ('to', 'at', or 'near')".to_string()
            } else {
                "missing target ('at' or 'near')".to_string()
            }
        })?
        .to_ascii_lowercase();
    match mode.as_str() {
        "at" => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            Ok((PlaceTarget::At(tx, ty), 2))
        }
        "to" if allow_to => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'to'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            Ok((PlaceTarget::At(tx, ty), 2))
        }
        "near" => {
            let anchor_tok = *tokens.get(1).ok_or("missing anchor after 'near'")?;
            let (anchor, mut pos) = if anchor_tok.eq_ignore_ascii_case("entrance") {
                (SearchAnchor::Entrance, 2)
            } else if anchor_tok.eq_ignore_ascii_case("entity") {
                let (sel, consumed) = parse_entity_selector(&tokens[1..])?;
                (SearchAnchor::Entity(sel), 1 + consumed)
            } else {
                let (tx, ty) = parse_coords(anchor_tok)?;
                (SearchAnchor::Tile(tx, ty), 2)
            };
            let mut radius = 12i32;
            if tokens.get(pos).map(|s| s.eq_ignore_ascii_case("radius")).unwrap_or(false) {
                let r_str = *tokens.get(pos + 1).ok_or("missing value after 'radius'")?;
                radius = r_str.parse::<i32>().map_err(|_| format!("invalid radius '{r_str}'"))?;
                if radius < 0 {
                    return Err(format!("radius must be non-negative, got {radius}"));
                }
                pos += 2;
            }
            Ok((PlaceTarget::Near { anchor, radius }, pos))
        }
        other => Err(if allow_to {
            format!("invalid target '{other}' (expected 'to', 'at', or 'near')")
        } else {
            format!("invalid place target '{other}' (expected 'at' or 'near')")
        }),
    }
}

fn parse_body_line(line_no: usize, line: &str) -> Result<ParsedLine, String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err("expected '<tick> <action> ...'".to_string());
    }
    let tick = tokens[0].parse::<u32>().map_err(|_| format!("invalid tick '{}'", tokens[0]))?;
    let verb = tokens[1].to_ascii_lowercase();
    let rest = &tokens[2..];

    if verb == "dialog" {
        if tick == 0 {
            return Err("tick dialog requires tick >= 1 (tick 0 does not step the simulation)".to_string());
        }
        if rest.len() != 1 {
            return Err("expected '<tick> dialog <answer>[,<answer>...]'".to_string());
        }
        let answers = parse_dialog_list(rest[0])?;
        return Ok(ParsedLine::TickDialog(TickDialog { line_no, tick, raw: line.to_string(), answers }));
    }

    let (kind, opt_start, require_expect) = match verb.as_str() {
        "cash" => {
            let amount_str = *rest.first().ok_or("missing amount for 'cash'")?;
            let amount = amount_str.parse::<f32>().map_err(|_| format!("invalid cash amount '{amount_str}'"))?;
            (ActionKind::Cash(amount), 1, false)
        }
        "place" => {
            let type_spec = (*rest.first().ok_or("missing entity type for 'place'")?).to_string();
            let (target, consumed) = parse_place_target(&rest[1..], false)?;
            (ActionKind::Place { type_spec, target }, 1 + consumed, true)
        }
        "remove" => {
            let (selector, consumed) = parse_entity_selector(rest)?;
            (ActionKind::Remove { selector }, consumed, true)
        }
        "move" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = parse_place_target(&rest[sel_consumed..], true)?;
            (ActionKind::Move { selector, target }, sel_consumed + tgt_consumed, true)
        }
        "cancel_move" => {
            let (selector, mut pos) = parse_entity_selector(rest)?;
            let preview_tile = if rest
                .get(pos)
                .map(|s| s.eq_ignore_ascii_case("to") || s.eq_ignore_ascii_case("at"))
                .unwrap_or(false)
            {
                let coord_tok = *rest.get(pos + 1).ok_or("missing coordinates after 'to'")?;
                pos += 2;
                Some(parse_coords(coord_tok)?)
            } else {
                None
            };
            (ActionKind::CancelMove { selector, preview_tile }, pos, true)
        }
        "assign_habitat" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = parse_place_target(&rest[sel_consumed..], false)?;
            (ActionKind::AssignHabitat { selector, target }, sel_consumed + tgt_consumed, true)
        }
        "unassign_habitat" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = if rest
                .get(sel_consumed)
                .map(|s| s.eq_ignore_ascii_case("all"))
                .unwrap_or(false)
            {
                (UnassignTarget::All, 1)
            } else {
                let (pt, n) = parse_place_target(&rest[sel_consumed..], false)?;
                (UnassignTarget::Habitat(pt), n)
            };
            (ActionKind::UnassignHabitat { selector, target }, sel_consumed + tgt_consumed, true)
        }
        other => return Err(format!("unknown action '{other}'")),
    };

    let (expect, dialogs) = parse_options(&rest[opt_start..], require_expect)?;
    Ok(ParsedLine::Action(ScriptAction { line_no, tick, raw: line.to_string(), kind, expect, dialogs }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header_and_stage2_script_lines() {
        let text = "\
            # header\n\
            zoo Saved Games/reimplementation-test-zoo.zoo\n\
            ticks 1030\n\
            dt 55\n\
            save_every 10\n\
            # setup\n\
            0 cash 50000\n\
            5 place bench near entrance radius 12 expect ok\n\
            10 place polarbr near entity polarbr 0 radius 6 expect ok\n\
            12 place polarbr at 0,0 expect refused\n\
            15 remove entity bench -1 expect ok\n\
            18 remove entity polarbr -1 dialog no expect refused\n\
            20 remove entity polarbr -1 dialog yes expect ok\n\
            25 remove at 10,20 type bench expect any\n\
            30 dialog ok,yes\n\
        ";
        let script = Script::parse(text).expect("valid script");
        assert_eq!(script.header.zoo.as_deref(), Some("Saved Games/reimplementation-test-zoo.zoo"));
        assert_eq!(script.header.ticks, Some(1030));
        assert_eq!(script.header.dt, Some(55));
        assert_eq!(script.header.save_every, Some(10));
        assert_eq!(script.actions.len(), 8);
        assert_eq!(script.tick_dialogs.len(), 1);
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
        assert_eq!(script.tick_dialogs[0].tick, 30);
        assert_eq!(script.tick_dialogs[0].answers, vec![DialogAnswer::Ok, DialogAnswer::Yes]);
        assert_eq!(script.max_tick(), Some(30));
    }

    #[test]
    fn rejects_missing_expect_on_player_actions() {
        assert!(Script::parse("5 place bench at 10,10").is_err());
        assert!(Script::parse("5 remove entity bench 0").is_err());
        assert!(Script::parse("0 cash 1000").is_ok());
    }

    #[test]
    fn validates_headers_and_tick_dialogs() {
        assert!(Script::parse("dt 0\n").is_err());
        assert!(Script::parse("save_every 0\n").is_err());
        assert!(Script::parse("ticks 10\nticks 20\n").is_err());
        assert!(Script::parse("0 cash 100\nticks 20\n").is_err());
        assert!(Script::parse("0 dialog ok\n").is_err());
        assert!(Script::parse("5 dialog\n").is_err());
        assert!(Script::parse("5 dialog ok extra\n").is_err());
        assert!(Script::parse("save-every 5\n5 dialog ok\n").is_ok());
    }

    #[test]
    fn expect_matches_unresolved_only_for_any() {
        assert!(Expect::Ok.matches("ok"));
        assert!(!Expect::Ok.matches("refused"));
        assert!(!Expect::Ok.matches("unresolved"));
        assert!(!Expect::Ok.matches("error"));

        assert!(!Expect::Refused.matches("ok"));
        assert!(Expect::Refused.matches("refused"));
        assert!(!Expect::Refused.matches("unresolved"));
        assert!(!Expect::Refused.matches("error"));

        assert!(Expect::Any.matches("ok"));
        assert!(Expect::Any.matches("refused"));
        assert!(Expect::Any.matches("unresolved"));
        assert!(!Expect::Any.matches("error"));
    }

    #[test]
    fn rejects_actions_and_dialogs_past_max_tick() {
        let script = Script::parse("10 cash 5000\n25 dialog ok\n").expect("valid script");
        assert!(script.validate_max_tick(25).is_ok());
        assert!(script.validate_max_tick(24).is_err());
        let action_script = Script::parse("10 place bench at 5,5 expect ok\n").expect("valid script");
        assert!(action_script.validate_max_tick(10).is_ok());
        assert!(action_script.validate_max_tick(9).is_err());
    }

    #[test]
    fn parses_move_and_cancel_move_actions() {
        let text = "\
            10 move entity polarbr -1 near entity lion 0 radius 8 expect ok\n\
            12 move entity polarbr -1 to 0,0 expect refused\n\
            14 cancel_move entity polarbr -1 expect ok\n\
            16 cancel_move entity polarbr -1 to 10,10 expect ok\n\
        ";
        let script = Script::parse(text).expect("valid move/cancel_move script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Move {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 8,
                },
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Move {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                target: PlaceTarget::At(0, 0),
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::CancelMove {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                preview_tile: None,
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::CancelMove {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                preview_tile: Some((10, 10)),
            }
        );
        assert!(Script::parse("10 move entity polarbr 0 to 5,5").is_err());
        assert!(Script::parse("10 cancel_move entity polarbr 0").is_err());
    }

    #[test]
    fn parses_assign_and_unassign_habitat_actions() {
        let text = "\
            10 assign_habitat entity keeper -1 near entity lion 0 radius 4 expect ok\n\
            12 assign_habitat entity keeper -1 at 0,0 expect refused\n\
            14 unassign_habitat entity keeper -1 near entity lion 0 expect ok\n\
            16 unassign_habitat entity keeper -1 all expect ok\n\
        ";
        let script = Script::parse(text).expect("valid staff habitat script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::AssignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 4,
                },
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::AssignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: PlaceTarget::At(0, 0),
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::UnassignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: UnassignTarget::Habitat(PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 12,
                }),
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::UnassignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: UnassignTarget::All,
            }
        );
        assert!(Script::parse("10 assign_habitat entity keeper 0 at 5,5").is_err());
        assert!(Script::parse("10 unassign_habitat entity keeper 0 all").is_err());
    }
}
